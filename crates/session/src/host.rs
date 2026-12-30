use crate::Access;
use crate::files::{self, Files, JOBS, Job};
use crate::line::{tidy, write};
use crate::rules::{Action, Guest, Tries};
use crate::tunnel::{Tunnels, is_about_tunnels};
use bloodshare_host::{
    Board, Clipboard, Curtain, Encoder, Input, Listener, MAX_CLIPBOARD, Picture, Screen, adapters,
    displays, information, pack, recycle,
};
use bloodshare_wire::{
    DeviceId, Error, Identity, Message, PATIENCE, PeerKey, Permissions, Purpose, Quality, Receiver,
    Until, accept,
};
use std::io::ErrorKind;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// How many pictures may be under way to the viewer.
///
/// shortcut: a fixed number, so 30 a second need an answer within 130 ms. Upgrade by measuring
/// the way there and back when far connections are too slow.
const AHEAD: u32 = 4;
const LOOK_FOR_DISPLAYS: Duration = Duration::from_secs(2);
/// The most a viewer may say at once in a session: a long text to paste.
const MAX_WORDS: usize = MAX_CLIPBOARD + 1024;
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
        permissions: Permissions,
        /// `None` when it came through the server.
        address: Option<SocketAddr>,
    },
    /// The guest wants this computer to look at the guest's instead. With the number of its ID.
    SwitchSides { id: Option<u32> },
    /// The guest wrote something.
    Chat(String),
    /// `problem` says why, when it was this computer that could not go on.
    Closed { problem: Option<String> },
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
/// Makes what acts on this computer for a guest: mouse, keyboard, clipboard, drawing, curtain,
/// and locking.
type Apply = Arc<dyn Fn(Rules, mpsc::Sender<Message>) -> Act + Send + Sync>;
type Act = Box<dyn FnMut(&Message) + Send>;

fn complain(say: &mpsc::Sender<Message>, what: &str, why: &str) {
    let text = format!("{what}: {why}");
    say.send(Message::Notice { text }).ok();
}

/// Rules stay whole when a thread that held them panicked, as every change is one assignment.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The guest who has the place, or asks for it.
#[derive(Clone)]
struct Guests {
    rules: Rules,
    /// Reaches the viewer once the session is open.
    tell: Arc<Mutex<Option<mpsc::Sender<Message>>>>,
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
    guest: Mutex<Option<Guests>>,
    access: Mutex<Access>,
    tries: Mutex<AllTries>,
    /// A computer that may come in without a question until then.
    expected: Mutex<Option<(PeerKey, Permissions, Instant)>>,
    pub(crate) open: Arc<AtomicUsize>,
}

impl Host {
    /// `events` is called from other threads.
    pub fn new(
        me: Arc<Identity>,
        access: Access,
        events: impl Fn(HostEvent) + Send + Sync + 'static,
    ) -> Self {
        let apply: Apply = Arc::new(|rules, tell| {
            let mut input = Input::default();
            let mut display = 0;
            let mut board: Option<Board> = None;
            let mut curtain: Option<Curtain> = None;
            let say = tell.clone();
            let clipboard = Clipboard::start(
                move || lock(&rules).allows(Action::Clipboard),
                move |text| {
                    tell.send(Message::Clipboard { text }).ok();
                },
            );
            Box::new(move |m| match m {
                Message::Clipboard { text } => clipboard.put(text.clone()),
                Message::Draw { begins, x, y } => {
                    if board.is_none() {
                        board = Board::open().ok();
                    }
                    if let Some(b) = &board {
                        b.point(*begins, display, *x, *y);
                    }
                }
                Message::WipeDrawing => board = None,
                Message::SetPrivacy { on: false } => drop(curtain.take()),
                Message::SetPrivacy { on: true } => {
                    let back = say.clone();
                    let closed = Curtain::close(move || {
                        back.send(Message::Privacy { on: false }).ok();
                    });
                    match closed {
                        Ok(c) => {
                            say.send(Message::Privacy { on: true }).ok();
                            drop(curtain.replace(c));
                        }
                        Err(e) => complain(&say, "The screen cannot be hidden", &e.message()),
                    }
                }
                Message::Lock => {
                    if let Err(e) = bloodshare_host::lock() {
                        complain(&say, "It cannot be locked", &e);
                    }
                }
                Message::Restart => {
                    if let Err(e) = bloodshare_host::restart() {
                        complain(&say, "It cannot be restarted", &e);
                    }
                }
                m => {
                    if let Message::ShowDisplay { index } = m {
                        display = usize::from(*index);
                    }
                    input.apply(m);
                }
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
                expected: Mutex::default(),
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
        if let Some(guest) = &*lock(&self.shared.guest) {
            lock(&guest.rules).end();
        }
    }

    /// Changes what the guest may do, if a session is open. It counts from this moment.
    pub fn allow(&self, permissions: Permissions) -> bool {
        let guest = lock(&self.shared.guest).clone();
        let Some(guest) = guest.filter(|g| lock(&g.rules).change(permissions)) else {
            return false;
        };
        guest.say(Message::Allowed { permissions });
        true
    }

    /// Lets the computer with this key in once without a question, if it comes within a minute.
    /// For when the person here has just asked it to look.
    pub fn expect(&self, key: PeerKey, permissions: Permissions) {
        let until = Instant::now() + Duration::from_secs(60);
        *lock(&self.shared.expected) = Some((key, permissions, until));
    }

    /// Writes to the guest, if a session is open.
    pub fn chat(&self, text: String) {
        if let Some(guest) = &*lock(&self.shared.guest) {
            guest.say(Message::Chat { text });
        }
    }
}

impl Guests {
    fn say(&self, message: Message) {
        if let Some(tell) = &*lock(&self.tell) {
            tell.send(message).ok();
        }
    }
}

impl Shared {
    fn is_expected(&self, key: PeerKey) -> Option<Permissions> {
        let now = Instant::now();
        let it = lock(&self.expected).take_if(|(k, _, until)| *k == key && now < *until);
        it.map(|(_, permissions, _)| permissions)
    }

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
    slot: &'a Mutex<Option<Guests>>,
    guest: Guests,
}

impl<'a> Seat<'a> {
    fn take(slot: &'a Mutex<Option<Guests>>) -> Option<Self> {
        let mut place = lock(slot);
        if place.is_some() {
            return None;
        }
        let guest = Guests {
            rules: Arc::new(Mutex::new(Guest::ask())),
            tell: Arc::default(),
        };
        *place = Some(guest.clone());
        Some(Self { slot, guest })
    }
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        lock(&self.guest.rules).end();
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

    let expected = shared.is_expected(key);
    if expected.is_none() && !lock(&shared.access).may_ask(key) {
        return sender.send(&mut &*stream, &Message::Refused);
    }
    let Some(seat) = Seat::take(&shared.guest) else {
        return sender.send(&mut &*stream, &Message::Refused);
    };
    let (answer, answered) = mpsc::channel();
    if let Some(p) = expected {
        answer.send(p).ok();
    } else {
        events(HostEvent::Asked(Request {
            key,
            name: name.clone(),
            address,
            answer,
        }));
    }
    let code = lock(&shared.access)
        .unattended
        .as_ref()
        .filter(|_| expected.is_none())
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
    let answer = wait_for_answer(stream, &seat.guest.rules, &answered, &mut try_password);
    let Some((permissions, by_password)) = answer else {
        events(HostEvent::Withdrawn);
        return sender.send(&mut &*stream, &Message::Refused);
    };
    if by_password {
        events(HostEvent::Withdrawn);
    }
    stream.set_write_timeout(Some(PATIENCE))?;
    sender.send(&mut &*stream, &Message::Accepted { permissions })?;
    events(HostEvent::Opened {
        key,
        name,
        permissions,
        address,
    });

    // The viewer says something after every picture, and there are at least two a second.
    stream.set_read_timeout(Some(PATIENCE))?;
    let (tell, words) = mpsc::channel();
    *lock(&seat.guest.tell) = Some(tell.clone());
    let room = Room::new(seat.guest.rules.clone(), tell, &shared.apply);
    let problem = std::thread::scope(|scope| {
        let macs = adapters();
        room.say(Message::Adapters { macs });
        // When it ends it closes the connection, which wakes `obey`.
        scope.spawn(|| write(stream, sender, words));
        let screen = scope.spawn(|| {
            let problem = show(&room);
            room.say(Message::End);
            problem
        });
        scope.spawn(|| play(&room));
        let (work, jobs) = mpsc::sync_channel(JOBS);
        scope.spawn(|| {
            let files = Files::new(room.tell.clone(), Box::new(|_| {}), Some(recycle));
            files.serve(jobs, || room.allows(Action::Files));
        });
        obey(stream, &mut receiver, &room, shared, &work);
        lock(&seat.guest.rules).end();
        room.tunnels.end(true);
        // For when `show` could not.
        room.say(Message::End);
        drop(work);
        screen
            .join()
            .unwrap_or_else(|_| Some("The screen could not be sent.".into()))
    });
    drop(seat);
    events(HostEvent::Closed { problem });
    Ok(())
}

/// What the threads of one session share.
struct Room {
    rules: Rules,
    tell: mpsc::Sender<Message>,
    /// Pictures that the viewer has not shown yet.
    flying: AtomicU32,
    display: AtomicU8,
    quality: Mutex<Quality>,
    wants_sound: AtomicBool,
    wants_key_frame: AtomicBool,
    tunnels: Arc<Tunnels>,
    /// Locked before the rules, never after them.
    hands: Mutex<Hands>,
}

/// What acts on this computer for the guest.
struct Hands {
    make: Box<dyn Fn() -> Act + Send>,
    act: Act,
    /// What the guest has used and may not go on with once it is taken away.
    used: Vec<Action>,
}

impl Room {
    fn new(rules: Rules, tell: mpsc::Sender<Message>, apply: &Apply) -> Self {
        let (apply, to_rules, say) = (apply.clone(), rules.clone(), tell.clone());
        let make = Box::new(move || apply(to_rules.clone(), say.clone()));
        Self {
            hands: Mutex::new(Hands {
                act: make(),
                make,
                used: Vec::new(),
            }),
            rules,
            tunnels: Tunnels::new(tell.clone()),
            tell,
            flying: AtomicU32::new(0),
            display: AtomicU8::new(0),
            quality: Mutex::default(),
            wants_sound: AtomicBool::new(false),
            wants_key_frame: AtomicBool::new(false),
        }
    }

    fn allows(&self, action: Action) -> bool {
        lock(&self.rules).allows(action)
    }

    /// Does what the guest asks, if it may.
    fn act(&self, action: Action, message: &Message) {
        let mut hands = lock(&self.hands);
        // The lock is held on purpose: once `end_session` returns, nothing more happens.
        let rules = lock(&self.rules);
        if rules.allows(action) {
            if !hands.used.contains(&action) {
                hands.used.push(action);
            }
            (hands.act)(message);
        }
    }

    /// Ends what is no longer allowed: closes tunnels, lets go of the keys that the guest still
    /// held, wipes its drawing, opens the curtain. Must not wait for a word from the guest.
    fn take_back(&self) {
        if !self.allows(Action::Tunnel) {
            self.tunnels.end(false);
        }
        let mut hands = lock(&self.hands);
        if hands.used.iter().all(|a| self.allows(*a)) {
            return;
        }
        hands.used.clear();
        // The old ones go first, as they undo what they did.
        hands.act = Box::new(|_| {});
        if self.allows(Action::View) {
            hands.act = (hands.make)();
            let index = self.display.load(Ordering::Relaxed);
            (hands.act)(&Message::ShowDisplay { index });
        }
    }

    fn say(&self, message: Message) {
        self.tell.send(message).ok();
    }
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
            Ok(p) => return lock(rules).accept(p).then_some((p, false)),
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
                    return lock(rules).accept(p).then_some((p, true));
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
    room: &Room,
    shared: &Shared,
    work: &mpsc::SyncSender<Job>,
) {
    loop {
        let message = match receiver.receive_up_to(MAX_WORDS, &mut stream) {
            Ok(m) => m,
            // A later version knows more. That is no reason to end.
            Err(Error::Malformed) => continue,
            Err(_) => return,
        };
        if !room.allows(Action::View) {
            // It is over. What still comes is read all the same, or Windows would throw away the
            // last word to the viewer.
            continue;
        }
        room.take_back();
        match message {
            Message::PointerTo { .. }
            | Message::PointerButton { .. }
            | Message::Wheel { .. }
            | Message::Key { .. }
            | Message::Draw { .. }
            | Message::WipeDrawing => room.act(Action::Input, &message),
            Message::Clipboard { .. } => room.act(Action::Clipboard, &message),
            Message::SetPrivacy { .. } => room.act(Action::Privacy, &message),
            Message::Lock | Message::Restart => room.act(Action::Restart, &message),
            Message::KeyFrame => room.wants_key_frame.store(true, Ordering::Relaxed),
            Message::AskInformation => {
                if room.allows(Action::Input) {
                    let lines = information();
                    room.say(Message::Information { lines });
                }
            }
            Message::SwitchSides { id } => (shared.events)(HostEvent::SwitchSides { id }),
            Message::TunnelOpen { id, host, port } => {
                if room.allows(Action::Tunnel) {
                    room.tunnels.open(id, host, port);
                } else {
                    let why = "The other computer does not allow this.".into();
                    room.say(Message::TunnelClose { id, why });
                }
            }
            m if is_about_tunnels(&m) => room.tunnels.hear(m),
            Message::ShowDisplay { index } => {
                room.display.store(index, Ordering::Relaxed);
                (lock(&room.hands).act)(&message);
            }
            Message::Seen => {
                let less = |n: u32| n.checked_sub(1);
                room.flying
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, less)
                    .ok();
            }
            Message::SetQuality { quality } => *lock(&room.quality) = quality,
            Message::WantSound { on } => room.wants_sound.store(on, Ordering::Relaxed),
            Message::Chat { text } => (shared.events)(HostEvent::Chat(tidy(&text))),
            m if files::is_about_files(&m) => {
                if work.send(Job::Heard(m)).is_err() {
                    return;
                }
            }
            _ => return,
        }
    }
}

/// Sends the screen until the rules no longer allow it. Only so many pictures are under way, so a
/// slow connection gets fewer pictures instead of older ones.
fn show(room: &Room) -> Option<String> {
    let send = || -> Result<(), Box<dyn std::error::Error>> {
        let mut shown = 0;
        let mut count = displays()?.len();
        let tell_count = |count: usize| {
            let count = u8::try_from(count).unwrap_or(u8::MAX);
            room.say(Message::Displays { count });
        };
        tell_count(count);
        let mut looked = Instant::now();
        let mut screen = Some(Screen::open(0)?);
        let mut picture = Picture::default();
        let mut encoder: Option<(Encoder, Quality)> = None;
        let mut sent = Instant::now();
        while room.allows(Action::View) {
            room.take_back();
            if looked.elapsed() > LOOK_FOR_DISPLAYS {
                looked = Instant::now();
                let now = displays()?.len();
                if now != count {
                    count = now;
                    tell_count(count);
                    screen = None;
                }
            }
            let wanted = room.display.load(Ordering::Relaxed);
            if wanted != shown || screen.is_none() {
                shown = wanted;
                // The old one goes first, as Windows allows only one for each display.
                drop(screen.take());
                screen = Some(Screen::open(shown.into())?);
                picture = Picture::default();
            }
            if room.flying.load(Ordering::Relaxed) >= AHEAD {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            }
            let quality = *lock(&room.quality);
            // Bits for each pixel, in twentieths: about 5 Mbit/s for 1366x768 when balanced.
            let (fps, share) = match quality {
                Quality::Fast => (15, 2),
                Quality::Balanced => (30, 3),
                Quality::Sharp => (30, 8),
            };
            let frame = Duration::from_secs(1) / fps;
            let screen = screen.as_mut().expect("opened above");
            let changed = screen.next(frame, &mut picture)?;
            if picture.width == 0 || !changed && sent.elapsed() < REPEAT {
                continue;
            }
            std::thread::sleep(frame.saturating_sub(sent.elapsed()));
            sent = Instant::now();
            let size = (picture.width, picture.height);
            if !matches!(&encoder, Some((e, q)) if e.size() == size && *q == quality) {
                let bits = size.0 as u32 * size.1 as u32 * fps / 20 * share;
                encoder = Some((Encoder::new(size.0, size.1, fps, bits)?, quality));
            }
            let (encoder, _) = encoder.as_mut().expect("made above");
            if room.wants_key_frame.swap(false, Ordering::Relaxed) {
                encoder.ask_for_key_frame()?;
            }
            for p in encoder.encode(&picture)? {
                let (width, height) = (size.0.try_into()?, size.1.try_into()?);
                room.flying.fetch_add(1, Ordering::Relaxed);
                room.say(Message::Video {
                    width,
                    height,
                    key_frame: p.key_frame,
                    data: p.data,
                });
            }
        }
        Ok(())
    };
    let problem = send().err().map(|e| e.to_string());
    room.take_back();
    problem
}

/// Sends what this computer plays, while the viewer wants it and may have it.
fn play(room: &Room) {
    let mut listener = None;
    while room.allows(Action::View) {
        std::thread::sleep(Duration::from_millis(20));
        if !room.wants_sound.load(Ordering::Relaxed) || !room.allows(Action::Hear) {
            listener = None;
            continue;
        }
        let Some(l) = &mut listener else {
            // Without speakers there is nothing to hear. They may come.
            match Listener::open() {
                Ok(l) => listener = Some(l),
                Err(_) => std::thread::sleep(Duration::from_secs(1)),
            }
            continue;
        };
        let mut samples = Vec::new();
        if l.next(&mut samples).is_err() {
            listener = None;
        }
        for part in samples.chunks(2 * 960) {
            if part.iter().any(|s| *s != 0) {
                room.say(Message::Sound { data: pack(part) });
            }
        }
    }
}
