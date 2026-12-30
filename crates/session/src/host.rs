use crate::Access;
use crate::rules::{Action, Guest, Tries};
use bloodshare_host::{Encoder, Input, Picture, Screen};
use bloodshare_wire::{
    DeviceId, Error, Identity, Message, PATIENCE, PeerKey, Permissions, Purpose, Receiver, Sender,
    Until, accept,
};
use std::io::ErrorKind;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

const FPS: u32 = 30;
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / FPS as u64);
/// An unchanged screen is still sent this often. It sharpens the picture, and tells the viewer
/// that the connection lives.
const REPEAT: Duration = Duration::from_millis(500);
/// Strangers can connect before anyone accepts them, so only so many at a time.
const MAX_CONNECTIONS: usize = 8;
const MAX_NAME: usize = 64;
/// The most a viewer may say before it is let in.
const SHORT: usize = 2048;

pub enum HostEvent {
    /// Someone wants in. Nothing is shown to them before [`Request::accept`].
    Asked(Request),
    /// The last request needs no answer any more: refused, too late, or the viewer left.
    Withdrawn,
    Opened {
        key: PeerKey,
        name: String,
    },
    /// `problem` says why, when it was this computer that could not go on.
    Closed {
        problem: Option<String>,
    },
    /// The line to the server: this computer's ID while it is open, or why it is not. A line that
    /// broke is tried again.
    Server(Result<DeviceId, String>),
}

pub struct Request {
    pub key: PeerKey,
    /// What the other side calls itself. Anyone can claim any name.
    pub name: String,
    /// `None` when it came through the server.
    pub address: Option<SocketAddr>,
    answer: mpsc::Sender<Permissions>,
}

impl Request {
    /// Lets the viewer in. Dropping the request refuses it.
    pub fn accept(self, permissions: Permissions) {
        self.answer.send(permissions).ok();
    }
}

type Rules = Arc<Mutex<Guest>>;
type Events = Arc<dyn Fn(HostEvent) + Send + Sync>;
type Apply = Arc<dyn Fn() -> Box<dyn FnMut(&Message)> + Send + Sync>;

/// Rules stay whole when a thread that held them panicked, as every change is one assignment.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets viewers in, whichever way they come. One guest at a time.
pub struct Host {
    pub(crate) shared: Arc<Shared>,
}

/// Computers on the list count apart from strangers, so that a stranger who guesses cannot keep
/// them out.
#[derive(Default)]
struct AllTries {
    listed: Tries,
    strangers: Tries,
    /// The time step of the last code that opened. A code opens only once.
    last_code: u64,
}

impl AllTries {
    fn of(&mut self, listed: bool) -> &mut Tries {
        if listed {
            &mut self.listed
        } else {
            &mut self.strangers
        }
    }
}

pub(crate) struct Shared {
    pub(crate) me: Arc<Identity>,
    pub(crate) events: Events,
    apply: Apply,
    guest: Mutex<Option<Rules>>,
    access: Mutex<Access>,
    tries: Mutex<AllTries>,
    open: Arc<AtomicUsize>,
}

impl Host {
    /// `events` is called from other threads.
    pub fn new(
        me: Arc<Identity>,
        access: Access,
        events: impl Fn(HostEvent) + Send + Sync + 'static,
    ) -> Self {
        let apply: Apply = Arc::new(|| {
            let mut input = Input::default();
            Box::new(move |m| {
                input.apply(m);
            })
        });
        Self::with(me, access, Arc::new(events), apply)
    }

    pub(crate) fn with(me: Arc<Identity>, access: Access, events: Events, apply: Apply) -> Self {
        Self {
            shared: Arc::new(Shared {
                me,
                events,
                apply,
                guest: Mutex::new(None),
                access: Mutex::new(access),
                tries: Mutex::default(),
                open: Arc::default(),
            }),
        }
    }

    /// Waits for viewers that connect directly, for as long as the program runs.
    pub fn listen(&self, listener: TcpListener) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            loop {
                match listener.accept() {
                    Ok((stream, from)) => shared.serve(move || Ok((Arc::new(stream), Some(from)))),
                    // Out of handles, say. Trying again at once would only burn the processor.
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        });
    }

    /// From now on these rules count. A session that is open stays open.
    pub fn set_access(&self, access: Access) {
        *lock(&self.shared.access) = access;
    }

    /// Ends the session, if there is one. From this moment nothing the guest sends has effect.
    pub fn end_session(&self) {
        if let Some(rules) = &*lock(&self.shared.guest) {
            lock(rules).end();
        }
    }
}

impl Shared {
    /// What the password allows, or how long to wait for the next try.
    fn unlock(&self, key: PeerKey, password: &str, code: &str) -> Result<Permissions, Duration> {
        let access = lock(&self.access).clone();
        let listed = access.is_listed(key);
        let last_code = {
            let mut all = lock(&self.tries);
            if !all.of(listed).start() {
                return Err(all.of(listed).wait());
            }
            all.last_code
        };
        // Slow on purpose, so not under the lock.
        let right = access.unlock(password, code, last_code);
        let mut all = lock(&self.tries);
        match right {
            Some((permissions, code)) => {
                all.last_code = code.max(all.last_code);
                all.of(listed).succeed();
                Ok(permissions)
            }
            None => Err(all.of(listed).wait()),
        }
    }

    /// Takes one viewer in a thread of its own; `open` gets the connection there.
    pub(crate) fn serve(
        self: &Arc<Self>,
        open: impl FnOnce() -> Result<(Arc<TcpStream>, Option<SocketAddr>), String> + Send + 'static,
    ) {
        if self.open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            return;
        }
        self.open.fetch_add(1, Ordering::Relaxed);
        let (shared, count) = (self.clone(), Counted(self.open.clone()));
        std::thread::spawn(move || {
            let _count = count;
            // How it failed is of use only to the viewer, who sees the connection end.
            if let Ok((stream, from)) = open() {
                let _ = receive(&stream, from, &shared);
                stream.shutdown(Shutdown::Both).ok();
            }
        });
    }
}

struct Counted(Arc<AtomicUsize>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Holds the one place for a guest, and frees it however the session ends.
struct Seat<'a> {
    slot: &'a Mutex<Option<Rules>>,
    rules: Rules,
}

impl<'a> Seat<'a> {
    fn take(slot: &'a Mutex<Option<Rules>>) -> Option<Self> {
        let mut guest = lock(slot);
        if guest.is_some() {
            return None;
        }
        let rules = Arc::new(Mutex::new(Guest::ask()));
        *guest = Some(rules.clone());
        Some(Self { slot, rules })
    }
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        lock(&self.rules).end();
        *lock(self.slot) = None;
    }
}

fn receive(stream: &TcpStream, address: Option<SocketAddr>, shared: &Shared) -> Result<(), Error> {
    let events = &shared.events;
    stream.set_nodelay(true)?;
    let mut limited = Until::patient(stream);
    let (key, mut sender, mut receiver) = accept(&mut limited, &shared.me, Purpose::Session)?;
    let Message::Ask { name } = receiver.receive(&mut limited)? else {
        return Err(Error::Malformed);
    };
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    stream.set_write_timeout(Some(PATIENCE))?;

    if !lock(&shared.access).may_ask(key) {
        return sender.send(&mut &*stream, &Message::Refused);
    }
    let Some(seat) = Seat::take(&shared.guest) else {
        return sender.send(&mut &*stream, &Message::Refused);
    };
    let (answer, answered) = mpsc::channel();
    events(HostEvent::Asked(Request {
        key,
        name: name.clone(),
        address,
        answer,
    }));
    let code = lock(&shared.access)
        .unattended
        .as_ref()
        .map(|u| u.two_factor.is_some());
    if let Some(code) = code {
        sender.send(&mut &*stream, &Message::PasswordOpens { code })?;
    }
    let mut try_password = |stream: &TcpStream| -> Result<Option<Permissions>, Error> {
        let mut limited = Until::patient(stream);
        let Message::Unlock { password, code } = receiver.receive_up_to(SHORT, &mut limited)?
        else {
            return Err(Error::Malformed);
        };
        let opened = shared.unlock(key, &password.0, &code);
        if let Err(wait) = opened {
            let wait_s = wait.as_secs_f32().ceil() as u32;
            sender.send(&mut limited, &Message::Wrong { wait_s })?;
        }
        Ok(opened.ok())
    };
    let answer = wait_for_answer(stream, &seat.rules, &answered, &mut try_password);
    let Some((permissions, by_password)) = answer else {
        events(HostEvent::Withdrawn);
        return sender.send(&mut &*stream, &Message::Refused);
    };
    if by_password {
        events(HostEvent::Withdrawn);
    }
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(Some(PATIENCE))?;
    sender.send(&mut &*stream, &Message::Accepted { permissions })?;
    events(HostEvent::Opened { key, name });

    let problem = std::thread::scope(|scope| {
        let screen = scope.spawn(|| {
            let problem = show(stream, sender, &seat.rules);
            // Also wakes the loop below, which waits for the viewer.
            stream.shutdown(Shutdown::Both).ok();
            problem
        });
        obey(
            stream,
            &mut receiver,
            &seat.rules,
            (shared.apply)().as_mut(),
        );
        lock(&seat.rules).end();
        screen
            .join()
            .unwrap_or_else(|_| Some("The screen could not be sent.".into()))
    });
    drop(seat);
    events(HostEvent::Closed { problem });
    Ok(())
}

/// `None` when the answer was no, or did not come in time, or the viewer left. `true` when the
/// password opened and not the person here.
fn wait_for_answer(
    stream: &TcpStream,
    rules: &Mutex<Guest>,
    answered: &mpsc::Receiver<Permissions>,
    try_password: &mut dyn FnMut(&TcpStream) -> Result<Option<Permissions>, Error>,
) -> Option<(Permissions, bool)> {
    loop {
        match answered.recv_timeout(Duration::from_millis(200)) {
            Ok(p) => return lock(rules).accept(p.input).then_some((p, false)),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                lock(rules).refuse();
                return None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        // Trying a password changes it.
        stream
            .set_read_timeout(Some(Duration::from_millis(1)))
            .ok()?;
        match stream.peek(&mut [0]) {
            Ok(0) => return None,
            Ok(_) => {
                if let Some(p) = try_password(stream).ok()? {
                    return lock(rules).accept(p.input).then_some((p, true));
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return None,
        }
        if !lock(rules).still_asking() {
            return None;
        }
    }
}

/// Does what the viewer asks, until it leaves or the session is ended here.
fn obey(
    mut stream: &TcpStream,
    receiver: &mut Receiver,
    rules: &Mutex<Guest>,
    apply: &mut dyn FnMut(&Message),
) {
    while let Ok(message) = receiver.receive(&mut stream) {
        match message {
            Message::PointerTo { .. }
            | Message::PointerButton { .. }
            | Message::Wheel { .. }
            | Message::Key { .. } => {
                // The lock is held on purpose: once `end_session` returns, nothing more happens.
                let rules = lock(rules);
                if rules.allows(Action::Input) {
                    apply(&message);
                }
            }
            _ => return,
        }
    }
}

/// Sends the screen until the rules no longer allow it. Sending waits for the connection, so a
/// slow one gets fewer pictures instead of older ones.
///
/// shortcut: what the system itself holds back in its send buffer still arrives late. Upgrade
/// with quality settings in step 5, by measuring the way there and back.
fn show(mut stream: &TcpStream, mut sender: Sender, rules: &Mutex<Guest>) -> Option<String> {
    let mut send = || -> Result<(), Box<dyn std::error::Error>> {
        let mut screen = Screen::open()?;
        let mut picture = Picture::default();
        let mut encoder: Option<Encoder> = None;
        let mut sent = Instant::now();
        while lock(rules).allows(Action::View) {
            let changed = screen.next(FRAME, &mut picture)?;
            if picture.width == 0 || !changed && sent.elapsed() < REPEAT {
                continue;
            }
            std::thread::sleep(FRAME.saturating_sub(sent.elapsed()));
            sent = Instant::now();
            let size = (picture.width, picture.height);
            if encoder.as_ref().is_none_or(|e| e.size() != size) {
                // About 5 Mbit/s for 1366x768 and 9 for 1920x1080.
                let bits = size.0 as u32 * size.1 as u32 * FPS / 20 * 3;
                encoder = Some(Encoder::new(size.0, size.1, FPS, bits)?);
            }
            for p in encoder.as_mut().expect("made above").encode(&picture)? {
                let (width, height) = (size.0.try_into()?, size.1.try_into()?);
                let video = Message::Video {
                    width,
                    height,
                    key_frame: p.key_frame,
                    data: p.data,
                };
                sender.send(&mut stream, &video)?;
            }
        }
        Ok(())
    };
    // A connection that broke is no problem of this computer.
    let problem = send()
        .err()
        .filter(|e| !e.is::<Error>())
        .map(|e| e.to_string());
    sender.send(&mut stream, &Message::End).ok();
    problem
}
