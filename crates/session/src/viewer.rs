use crate::clipboard::is_about_clipboard;
use crate::files::{self, Files, JOBS, Job, Transfer};
use crate::line::{tidy, write};
use crate::link::{Place, Who, find};
use crate::tunnel::{Tunnel, Tunnels, is_about_tunnels};
use bloodshare_host::{Decoder, Packet, Picture, Recorder, Speaker, save_png, unpack};
use bloodshare_wire::{
    Entry, Error, Identity, Message, PATIENCE, PeerKey, Permissions, Purpose, ServerAddress, Until,
    connect,
};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Longer than the host gives a person to answer.
const ANSWER: Duration = Duration::from_secs(70);

/// The computer to look at.
#[derive(Clone)]
pub enum Target {
    /// In this network.
    Address(SocketAddr),
    /// Anywhere, found by the server.
    Server(ServerAddress, Who),
}

pub enum ViewerEvent {
    /// Connected. A person at the other computer now decides.
    Asking,
    /// The unattended password opens too, with a code from the authenticator app when `code`.
    /// Answer with [`Message::Unlock`].
    PasswordOpens {
        code: bool,
    },
    /// The password or the code was wrong, or it was too early. Seconds until the next try.
    Wrong {
        wait_s: u32,
    },
    Opened(Permissions),
    Refused,
    /// What this side may do from now on.
    Allowed(Permissions),
    Picture(Picture),
    /// How many displays the other computer has.
    Displays(u8),
    /// The person there wrote something.
    Chat(String),
    /// About what was copied there, for [`SharedClipboard::hear`](crate::SharedClipboard::hear).
    Clipboard(Message),
    /// What is in a folder there. The empty path stands for the drives.
    Folder {
        path: String,
        entries: Vec<Entry>,
        problem: Option<String>,
    },
    Transfer(Transfer),
    /// Something that was asked for did not work there.
    Notice(String),
    /// Whether the screen is hidden from whoever is there.
    Privacy(bool),
    /// What computer it is: names and values.
    Information(Vec<(String, String)>),
    /// The key it shows when it looks at others, if that is another one.
    OtherKey(PeerKey),
    /// Its network cards, for waking it later.
    Adapters(Vec<[u8; 6]>),
    /// A picture or a recording is on the disk, or not. After a recording failed it is over.
    Kept(Result<PathBuf, String>),
    /// The other side ended the session.
    Ended,
    /// In words for the person at this computer.
    Failed(String),
}

/// One session, looked at from here. Dropping it ends the session.
pub struct Viewer {
    messages: Option<mpsc::Sender<Message>>,
    work: mpsc::SyncSender<Job>,
    transfers: AtomicU32,
    keep: mpsc::Sender<Keep>,
    tunnels: Arc<Tunnels>,
    /// The connection until the session opens; from then on the writer closes it.
    place: Place,
}

impl Viewer {
    /// Returns at once; `events` hears the rest, from another thread. `trust` gets the key that
    /// the other computer proved, before that computer learns anything. An `Err` stops with that
    /// message.
    pub fn connect(
        target: Target,
        me: Arc<Identity>,
        name: String,
        trust: impl FnOnce(PeerKey) -> Result<(), String> + Send + 'static,
        events: impl Fn(ViewerEvent) + Send + Sync + 'static,
    ) -> Self {
        let (send, messages) = mpsc::channel();
        let place = Place::default();
        let shared = place.clone();
        let events: Events = Arc::new(events);
        let (work, jobs) = mpsc::sync_channel(JOBS);
        let (keep, kept) = mpsc::channel();
        let tunnels = Tunnels::new(send.clone());
        let through = tunnels.clone();
        let (told, paste) = (events.clone(), events.clone());
        let files = Files::new(
            send.clone(),
            Box::new(move |t| told(ViewerEvent::Transfer(t))),
            Box::new(move |m| paste(ViewerEvent::Clipboard(m))),
            None,
        );
        std::thread::spawn(move || files.serve(jobs, || true));
        let (tell, heard) = (send.clone(), work.clone());
        std::thread::spawn(move || {
            let line = Line {
                messages,
                tell,
                work: heard,
                kept,
                tunnels: through.clone(),
            };
            if let Err(e) = look(&target, &me, name, trust, &events, &shared, line) {
                events(ViewerEvent::Failed(e));
            }
            through.end(true);
        });
        Self {
            messages: Some(send),
            work,
            transfers: AtomicU32::new(0),
            keep,
            tunnels,
            place,
        }
    }

    /// For an open session, and before that only [`Message::Unlock`]: the other computer ends the
    /// connection for anything else.
    pub fn send(&self, message: Message) {
        if let Some(m) = &self.messages {
            m.send(message).ok();
        }
    }

    /// Fetches a file, or a folder with all that is in it, into a folder here. Gives the number that
    /// [`Transfer`] will carry.
    pub fn take(&self, path: String, folder: bool, into: PathBuf) -> u32 {
        let id = self.transfers.fetch_add(1, Ordering::Relaxed);
        let job = if folder {
            Job::TakeFolder { id, path, into }
        } else {
            Job::Take { id, path, into }
        };
        self.work.send(job).ok();
        id
    }

    /// Puts a file or a folder from here into a folder there.
    pub fn leave(&self, from: PathBuf, folder: String) -> u32 {
        let id = self.transfers.fetch_add(1, Ordering::Relaxed);
        self.work.send(Job::Leave { id, from, folder }).ok();
        id
    }

    /// For files that are copied here, so that they can be pasted there. [`Transfer`] carries the
    /// number [`PASTE`](crate::PASTE) for them, whichever way they go.
    pub fn offer(&self) -> impl Fn(Vec<PathBuf>) + Send + 'static {
        let work = self.work.clone();
        move |files| drop(work.send(Job::Offer(files)))
    }

    pub fn cancel(&self, id: u32) {
        self.work.send(Job::Cancel(id)).ok();
    }

    /// Saves the next picture as PNG.
    pub fn save_picture(&self, path: PathBuf) {
        self.keep.send(Keep::Picture(path)).ok();
    }

    /// Records to this MP4 file from now on, or ends the recording. A display of another size goes
    /// on in a file of its own.
    pub fn record(&self, path: Option<PathBuf>) {
        if path.is_some() {
            self.send(Message::KeyFrame);
        }
        self.keep.send(Keep::Recording(path)).ok();
    }

    /// Programs here that connect to `port` on this computer reach `to` and `to_port` as the other
    /// computer sees them. Port 0 takes a free one.
    pub fn tunnel(&self, port: u16, to: String, to_port: u16) -> std::io::Result<Tunnel> {
        self.tunnels.listen(port, to, to_port)
    }

    /// For other threads that send, such as the one that takes the keys.
    pub fn sender(&self) -> Option<mpsc::Sender<Message>> {
        self.messages.clone()
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.send(Message::End);
        self.place.close();
    }
}

type Events = Arc<dyn Fn(ViewerEvent) + Send + Sync>;

struct Line {
    messages: mpsc::Receiver<Message>,
    tell: mpsc::Sender<Message>,
    work: mpsc::SyncSender<Job>,
    kept: mpsc::Receiver<Keep>,
    tunnels: Arc<Tunnels>,
}

enum Keep {
    Picture(PathBuf),
    /// `None` ends it.
    Recording(Option<PathBuf>),
}

/// What is kept of the pictures of a session.
struct Album<'a> {
    asked: mpsc::Receiver<Keep>,
    events: &'a Events,
    picture: Option<PathBuf>,
    /// Where the next recording goes. It begins with the next key frame.
    next: Option<PathBuf>,
    /// The file, when it began, and the size of its pictures.
    now: Option<(Recorder, PathBuf, Instant, (usize, usize))>,
    /// How many files the recording has.
    files: usize,
}

impl Album<'_> {
    fn say(&self, result: Result<PathBuf, String>) {
        (self.events)(ViewerEvent::Kept(result));
    }

    fn listen(&mut self) {
        while let Ok(k) = self.asked.try_recv() {
            match k {
                Keep::Picture(path) => self.picture = Some(path),
                Keep::Recording(path) => {
                    self.finish();
                    self.next = path;
                    self.files = 0;
                }
            }
        }
    }

    fn finish(&mut self) {
        if let Some((recorder, path, ..)) = self.now.take() {
            let done = recorder.finish();
            self.say(done.map(|()| path).map_err(|e| e.message()));
        }
    }

    fn film(&mut self, packet: &Packet, size: (usize, usize)) {
        if let Some((_, path, _, old)) = &self.now
            && *old != size
        {
            self.next = Some(path.clone());
            self.finish();
        }
        if let (None, true, Some(first)) = (&self.now, packet.key_frame, &self.next) {
            let mut path = first.clone();
            self.files += 1;
            if self.files > 1 {
                let stem = first.file_stem().unwrap_or_default().to_string_lossy();
                path.set_file_name(format!("{stem} ({}).mp4", self.files));
            }
            self.next = None;
            match Recorder::start(&path, size.0, size.1, packet) {
                Ok(r) => self.now = Some((r, path, Instant::now(), size)),
                Err(e) => self.say(Err(e.message())),
            }
        }
        if let Some((recorder, _, since, _)) = &mut self.now
            && let Err(e) = recorder.add(packet, since.elapsed())
        {
            self.now = None;
            self.say(Err(e.message()));
        }
    }

    fn save(&mut self, picture: &Picture) {
        if let Some(path) = self.picture.take() {
            let saved = save_png(picture, &path);
            self.say(saved.map(|()| path).map_err(|e| e.message()));
        }
    }
}

impl Drop for Album<'_> {
    /// A recording is whole also when the session breaks.
    fn drop(&mut self) {
        self.finish();
    }
}

#[allow(clippy::too_many_arguments, reason = "called once")]
fn look(
    target: &Target,
    me: &Identity,
    name: String,
    trust: impl FnOnce(PeerKey) -> Result<(), String>,
    events: &Events,
    place: &Place,
    line: Line,
) -> Result<(), String> {
    let words = |e: Error| e.to_string();
    let io = |e: std::io::Error| e.to_string();
    let (stream, (key, mut sender, mut receiver)) = match target {
        Target::Address(address) => {
            let stream = TcpStream::connect_timeout(address, PATIENCE)
                .map_err(|e| format!("No Bloodshare answers at {address}: {e}"))?;
            let stream = Arc::new(stream);
            stream.set_nodelay(true).map_err(io)?;
            if !place.hold(&stream) {
                return Ok(());
            }
            let opened = connect(&mut Until::patient(&stream), me, Purpose::Session);
            (stream, opened.map_err(words)?)
        }
        Target::Server(server, who) => match find(server, me, who, place)? {
            Some(found) => found,
            None => return Ok(()),
        },
    };
    trust(key)?;
    sender
        .send(&mut Until::patient(&stream), &Message::Ask { name })
        .map_err(words)?;
    events(ViewerEvent::Asking);

    stream.set_write_timeout(Some(PATIENCE)).map_err(io)?;
    let Line {
        messages,
        tell,
        work,
        kept,
        tunnels,
    } = line;
    let to = stream.clone();
    std::thread::spawn(move || {
        write(&to, sender, messages);
        // The other computer closes the connection, or this one does.
        std::thread::sleep(Duration::from_secs(1));
        to.shutdown(Shutdown::Both).ok();
    });
    let _close = Close(&stream);
    let mut limited = Until(&stream, Instant::now() + ANSWER);
    let permissions = loop {
        match receiver.receive(&mut limited).map_err(words)? {
            Message::Accepted { permissions } => break permissions,
            Message::Refused => {
                events(ViewerEvent::Refused);
                return Ok(());
            }
            Message::PasswordOpens { code } => events(ViewerEvent::PasswordOpens { code }),
            Message::Wrong { wait_s } => events(ViewerEvent::Wrong { wait_s }),
            _ => return Err(Error::Malformed.to_string()),
        }
    };
    stream.set_read_timeout(Some(PATIENCE)).map_err(io)?;
    if !place.release() {
        return Ok(());
    }
    events(ViewerEvent::Opened(permissions));

    let mut decoder = Decoder::new().map_err(|e| e.to_string())?;
    let mut ear = Ear::default();
    let mut album = Album {
        asked: kept,
        events,
        picture: None,
        next: None,
        now: None,
        files: 0,
    };
    loop {
        let message = match receiver.receive(&mut &*stream) {
            // A later version knows more. That is no reason to end.
            Err(Error::Malformed) => continue,
            m => m.map_err(words)?,
        };
        match message {
            Message::Video {
                width,
                height,
                key_frame,
                data,
            } => {
                album.listen();
                let packet = Packet { data, key_frame };
                album.film(&packet, (width.into(), height.into()));
                let pictures = decoder.decode(&packet.data, width.into(), height.into());
                for p in pictures.map_err(|e| format!("The picture cannot be shown: {e}"))? {
                    album.save(&p);
                    events(ViewerEvent::Picture(p));
                }
                tell.send(Message::Seen).ok();
            }
            Message::Sound { data } => ear.hear(&data),
            Message::Allowed { permissions } => events(ViewerEvent::Allowed(permissions)),
            Message::Displays { count } => events(ViewerEvent::Displays(count)),
            Message::Chat { text } => events(ViewerEvent::Chat(tidy(&text))),
            m if is_about_clipboard(&m) => events(ViewerEvent::Clipboard(m)),
            Message::Folder {
                path,
                entries,
                problem,
            } => events(ViewerEvent::Folder {
                path,
                entries,
                problem,
            }),
            Message::Notice { text } => events(ViewerEvent::Notice(tidy(&text))),
            Message::Privacy { on } => events(ViewerEvent::Privacy(on)),
            Message::Information { lines } => {
                let tidy = |(name, value): (String, String)| (tidy(&name), tidy(&value));
                events(ViewerEvent::Information(
                    lines.into_iter().map(tidy).collect(),
                ));
            }
            Message::OtherKey { key } => events(ViewerEvent::OtherKey(key)),
            Message::Adapters { macs } => events(ViewerEvent::Adapters(macs)),
            // Only the controlled computer opens connections for the other.
            Message::TunnelOpen { .. } => {}
            m if is_about_tunnels(&m) => tunnels.hear(m),
            m if files::is_about_files(&m) => {
                work.send(Job::Heard(m)).ok();
            }
            Message::End => {
                events(ViewerEvent::Ended);
                return Ok(());
            }
            _ => return Err(Error::Malformed.to_string()),
        }
    }
}

/// Plays what the other computer plays.
#[derive(Default)]
struct Ear {
    speaker: Option<Speaker>,
    /// When opening last failed. It is not tried for every sound.
    failed: Option<Instant>,
}

impl Ear {
    fn hear(&mut self, data: &[u8]) {
        let Some(samples) = unpack(data) else { return };
        let recent = |t: Instant| t.elapsed() < Duration::from_secs(1);
        if self.speaker.is_none() && !self.failed.is_some_and(recent) {
            self.speaker = Speaker::open().ok();
            self.failed = self.speaker.is_none().then(Instant::now);
        }
        if self
            .speaker
            .as_mut()
            .is_some_and(|s| s.play(&samples).is_err())
        {
            self.speaker = None;
        }
    }
}

struct Close<'a>(&'a TcpStream);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        self.0.shutdown(Shutdown::Both).ok();
    }
}
