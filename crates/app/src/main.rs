#![windows_subsystem = "windows"]

mod access;
mod agent;
mod command;
mod computers;
mod install;
mod store;
mod theme;
mod toast;
mod tools;
mod view;

use agent::{Desk, Hello, Line, News, Order, PIPE, Word};
use bloodshare_host::{KeyGrab, is_running, start_as_admin};
use bloodshare_session::{
    Access, Host, HostEvent, Nearby, Online, PASTE, Request, SharedClipboard, Target, Viewer,
    ViewerEvent, Who, fetch_release, newest,
};
use bloodshare_wire::{
    Alias, DeviceId, Identity, Message, PeerKey, Permissions, Quality, Secret, ServerAddress,
    Version,
};
use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{AppSpec, NativeSurface, OverlayHandle, SecretInput, TextEdit, Tx, Waker};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use store::Store;
use toast::Toast;
use tools::{Chat, Folder, Guest, Side, Tools};

const PORT: u16 = 47820;
/// How often a server is asked for a new version.
const DAY: Duration = Duration::from_secs(24 * 3600);
/// A computer that restarts is called again this often, and for so long.
const CALL_AGAIN: Duration = Duration::from_secs(5);
const RESTARTS: Duration = Duration::from_secs(10 * 60);

enum Event {
    Host(HostEvent),
    /// With the number of the attempt, so that a late word of an old one is not taken for new.
    Viewer(u64, ViewerEvent),
    /// The key at an address is not the one known from before.
    KeyChanged(u64, PeerKey),
    KeySeen(u64, PeerKey),
    /// From the installed Bloodshare.
    Service(Word),
    Nearby(Result<Vec<Nearby>, String>),
    /// The server has a newer Bloodshare.
    Newer(Version),
    /// The installation or the new version is in its place, and that program takes over. Or why not.
    Placed(Result<(), String>),
    /// Time to call a computer that restarts, if nothing else was called since.
    Again(u64),
}

/// The Bloodshare that is installed here, which this window talks to.
struct Service {
    key: PeerKey,
    /// Whether this window may change the settings of the computer.
    admin: bool,
}

/// A computer that restarts, and is called until it is back.
struct Returning {
    target: Target,
    key: Option<PeerKey>,
    until: Instant,
}

/// The pages of the window.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Place {
    #[default]
    Gate,
    Wards,
    Keep,
}

struct State {
    /// `None` when this computer has no key it can use. Then nothing works, and `notice` says why.
    own: Option<Own>,
    name: String,
    /// Where others reach this computer, or why they cannot.
    address: Result<IpAddr, String>,
    server: Option<Server>,
    access: Access,
    page: access::Page,
    server_line: TextEdit,
    /// The name that this computer has at its server.
    alias: Option<Alias>,
    alias_line: TextEdit,
    computers: computers::Computers,
    /// `None` before the installed Bloodshare said its first word, and when there is none.
    service: Option<Service>,
    /// What the command line says to connect to.
    first: Option<String>,
    returning: Option<Returning>,
    newer: Option<Version>,
    /// The server that is asked for new versions.
    asked_newer: Option<ServerAddress>,
    /// While something is installed.
    placing: bool,
    events: (mpsc::Sender<Event>, mpsc::Receiver<Event>),
    wake: Option<Waker>,
    /// `None` when others cannot connect here.
    desk: Option<Desk>,
    request: Option<Request>,
    guest: Option<Guest>,
    /// Whether the window has the attention of the person.
    front: Arc<AtomicBool>,
    /// What was typed: an ID or an address.
    target: TextEdit,
    looking: Option<Looking>,
    attempts: u64,
    changed: Option<(Target, PeerKey)>,
    notice: String,
    looks: store::Looks,
    /// Shows messages while their chat is out of sight. `None` in tests.
    toast: Option<OverlayHandle<Toast>>,
}

struct Own {
    store: Store,
    me: Arc<Identity>,
}

/// The server that this computer uses.
struct Server {
    address: ServerAddress,
    /// This computer's ID, or why it has none now.
    id: Result<DeviceId, String>,
    /// `None` when others cannot connect here. Calling others works all the same.
    /// Nor when the installed Bloodshare holds the line.
    online: Option<Online>,
}

/// How a computer is shown.
fn label(target: &Target) -> String {
    match target {
        Target::Address(a) => a.ip().to_string(),
        Target::Server(_, who) => who.to_string(),
    }
}

/// How a computer is called in the list of known keys. Each server has IDs of its own.
fn file_name(target: &Target) -> String {
    match target {
        Target::Address(a) => a.to_string(),
        Target::Server(server, Who::Id(id)) => format!("{}@{}", id.number(), server.host),
        Target::Server(server, Who::Alias(alias)) => format!("{alias}@{}", server.host),
    }
}

/// A session with another computer, from the first try on.
struct Looking {
    attempt: u64,
    target: Target,
    key: Option<PeerKey>,
    /// The key it shows when it looks at us, if that is another one.
    other_key: Option<PeerKey>,
    /// Set once the other side let us in.
    open: Option<Permissions>,
    asking: bool,
    /// The other side takes a password too; `true` when it also wants a code.
    password_opens: Option<bool>,
    password: SecretInput,
    code: TextEdit,
    /// What came of the last password.
    answer: String,
    out: mpsc::Sender<Message>,
    surface: NativeSurface,
    /// Width and height of the last picture, in the high and low half.
    size: Arc<AtomicU64>,
    displays: u8,
    display: u8,
    quality: Quality,
    sound: bool,
    side: Side,
    chat: Chat,
    folder: Folder,
    tools: Tools,
    /// Shown above the picture.
    news: String,
    /// Off while the person types something for this computer.
    keys_go: Arc<AtomicBool>,
    keys: Option<KeyGrab>,
    clipboard: Option<SharedClipboard>,
    viewer: Option<Viewer>,
}

impl Looking {
    fn new(
        attempt: u64,
        target: Target,
        out: mpsc::Sender<Message>,
        surface: NativeSurface,
        size: Arc<AtomicU64>,
    ) -> Self {
        Self {
            attempt,
            target,
            key: None,
            other_key: None,
            open: None,
            asking: false,
            password_opens: None,
            password: SecretInput::default(),
            code: TextEdit::default(),
            answer: String::new(),
            out,
            surface,
            size,
            displays: 1,
            display: 0,
            quality: Quality::default(),
            sound: true,
            side: Side::None,
            chat: Chat::default(),
            folder: Folder::default(),
            tools: Tools::default(),
            news: String::new(),
            keys_go: Arc::new(AtomicBool::new(true)),
            keys: None,
            clipboard: None,
            viewer: None,
        }
    }

    /// Shares the keyboard and the clipboard as far as the other computer allows it.
    fn allow(&mut self, permissions: Permissions, front: &Arc<AtomicBool>) {
        self.open = Some(permissions);
        if !permissions.record && self.tools.recording {
            self.record();
        }
        if !permissions.input {
            self.tools.drawing = false;
            self.keys = None;
        } else if self.keys.is_none() {
            let out = self.out.clone();
            let grab = KeyGrab::start(self.keys_go.clone(), move |scan_code, extended, down| {
                out.send(Message::Key {
                    scan_code,
                    extended,
                    down,
                })
                .ok();
            });
            match grab {
                Ok(k) => self.keys = Some(k),
                Err(e) => self.news = format!("The keyboard cannot be shared: {e}"),
            }
        }
        if !permissions.clipboard {
            self.clipboard = None;
        } else if let (None, Some(viewer)) = (&self.clipboard, &self.viewer) {
            let front = front.clone();
            self.clipboard = Some(SharedClipboard::start(
                // Who copies something and then connects wants to paste it there.
                true,
                move || front.load(Ordering::Relaxed),
                self.out.clone(),
                viewer.offer(),
            ));
        }
    }
}

fn init() -> State {
    let mut notice = String::new();
    let own = Store::open().and_then(|store| {
        let me = Arc::new(store.identity()?);
        Ok(Own { store, me })
    });
    let own = own
        .map_err(|e| {
            notice = format!("This computer's key cannot be used, so Bloodshare is off: {e}")
        })
        .ok();
    State::new(own, notice)
}

/// The address that this computer has on its network. Nothing is sent: connecting a UDP socket
/// only makes Windows choose the way.
fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn setup(s: &mut State, wake: Waker) {
    s.wake = Some(wake.clone());
    let Some(own) = &s.own else {
        s.address = Err("Off".into());
        return;
    };
    s.looks = own.store.looks();
    match own.store.contacts() {
        Ok(list) => s.computers.list = list,
        Err(e) => s.notice = format!("The list of computers cannot be read: {e}"),
    }
    if let Some(command::Command::Window { target, page }) =
        command::parse(std::env::args_os().skip(1))
    {
        s.first = target;
        s.page.place = page;
    }
    if is_running() {
        let send = s.events.0.clone();
        let line = Line::open(PIPE, true, Some(own.me.public()), move |w| {
            let heard = send.send(Event::Service(w)).is_ok();
            wake();
            heard
        });
        s.desk = Some(Desk::Service(line));
        return;
    }
    install::sweep();
    s.alias = own.store.alias();
    s.access = own.store.access().unwrap_or_else(|e| {
        s.page.unreadable = true;
        s.notice = format!(
            "The access settings cannot be read, so nobody can connect to this computer: {e}. \
             To start anew, close Bloodshare and delete {}.",
            own.store.access_file().display()
        );
        Access::closed()
    });
    match bind() {
        Ok(listener) => {
            let send = s.events.0.clone();
            let host = Host::new(own.me.clone(), s.access.clone(), move |e| {
                send.send(Event::Host(e)).ok();
                wake();
            });
            host.listen(listener);
            if let Ok(socket) = UdpSocket::bind(("0.0.0.0", PORT)) {
                host.be_found(socket, s.name.clone(), PORT);
            }
            s.desk = Some(Desk::Own(host));
            s.address = own_address().ok_or_else(|| "This computer is not on a network".into());
        }
        Err(e) => s.address = Err(format!("Others cannot connect to this computer: {e}")),
    }
    match own.store.server() {
        Ok(server) => s.use_server(server),
        Err(e) => s.notice = format!("The server setting cannot be read: {e}"),
    }
    s.connect_first();
}

fn own_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Unnamed computer".into())
}

/// The Bloodshare that this one takes over from may still hold the port for a moment.
fn bind() -> std::io::Result<TcpListener> {
    let since = Instant::now();
    loop {
        let bound = TcpListener::bind(("0.0.0.0", PORT));
        if bound.is_ok() || since.elapsed() > Duration::from_secs(1) {
            return bound;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// An address with or without a port.
fn address(typed: &str) -> Option<SocketAddr> {
    let typed = typed.trim();
    typed
        .parse()
        .ok()
        .or_else(|| Some(SocketAddr::new(typed.parse().ok()?, PORT)))
}

impl State {
    fn new(own: Option<Own>, notice: String) -> Self {
        Self {
            own,
            name: own_name(),
            address: Err("Starting".into()),
            server: None,
            access: Access::default(),
            page: access::Page::default(),
            server_line: TextEdit::default(),
            alias: None,
            alias_line: TextEdit::default(),
            computers: computers::Computers::default(),
            service: None,
            first: None,
            returning: None,
            newer: None,
            asked_newer: None,
            placing: false,
            events: mpsc::channel(),
            wake: None,
            desk: None,
            request: None,
            guest: None,
            front: Arc::default(),
            target: TextEdit::default(),
            looking: None,
            attempts: 0,
            changed: None,
            notice,
            looks: store::Looks::default(),
            toast: None,
        }
    }

    /// The key that others see when they look at this computer.
    fn key(&self) -> Option<PeerKey> {
        let own = self.own.as_ref().map(|o| o.me.public());
        self.service.as_ref().map(|s| s.key).or(own)
    }

    fn is_installed(&self) -> bool {
        matches!(self.desk, Some(Desk::Service(_)))
    }

    /// Whether the settings of this computer can be changed from this window.
    fn may_set(&self) -> bool {
        !self.is_installed() || self.service.as_ref().is_some_and(|s| s.admin)
    }

    /// Goes where the command line says, once it can be known what is meant.
    fn connect_first(&mut self) {
        if let Some(typed) = self.first.take() {
            self.target = TextEdit::new(typed);
            self.connect();
        }
    }

    fn connect(&mut self) {
        if let Some(target) = self.typed_target() {
            self.connect_to(target, None);
        }
    }

    /// Says what is wrong when there is none.
    fn typed_target(&mut self) -> Option<Target> {
        let typed = &self.target.text;
        let known = self.named(typed).and_then(|c| self.target_of(&c.computer));
        if let Some(target) = known.or_else(|| address(typed).map(Target::Address)) {
            return Some(target);
        }
        let id = DeviceId::parse(typed).map(Who::Id);
        match (
            id.or_else(|| Alias::parse(typed).map(Who::Alias)),
            &self.server,
        ) {
            (Some(who), Some(s)) => return Some(Target::Server(s.address.clone(), who)),
            (Some(_), None) => {
                self.notice = "To connect by ID or name, set a server first.".into();
            }
            (None, _) => {
                self.notice =
                    "Type an ID of nine digits, a name, or an address such as 192.168.1.20.".into();
            }
        }
        None
    }

    /// Wakes the computer that was typed, if a session with it told how.
    fn wake_up(&mut self) {
        let (Some(target), Some(own)) = (self.typed_target(), &self.own) else {
            return;
        };
        self.notice = match own.store.adapters(&file_name(&target)) {
            Ok(macs) if macs.is_empty() => {
                "That is not known for this computer. Connect to it once while it is awake.".into()
            }
            Ok(macs) => match macs.into_iter().try_for_each(bloodshare_host::wake) {
                Ok(()) => "Called it. Waking works only within one network, and may take a \
                           minute."
                    .into(),
                Err(e) => format!("It cannot be called: {e}"),
            },
            Err(e) => format!("The list of network cards cannot be read: {e}"),
        };
    }

    fn save_server(&mut self) {
        let Some(own) = &self.own else { return };
        let typed = self.server_line.text.trim();
        let server = ServerAddress::parse(typed);
        if server.is_none() && !typed.is_empty() {
            self.notice =
                "That is no server line. It looks like name:47821#key or wss://name#key, as the \
                 server prints it."
                    .into();
            return;
        }
        if let Some(Desk::Service(line)) = &self.desk {
            // The answer has the server in it.
            line.say(&Order::SetServer(server.map(|s| s.to_string())));
            self.notice.clear();
            return;
        }
        let saved = own.store.set_server(server.as_ref());
        // The name was given by the old server.
        let saved = saved.and_then(|()| own.store.set_alias(None));
        match saved {
            Ok(()) => {
                self.alias = None;
                self.notice.clear();
                self.use_server(server);
            }
            Err(e) => self.notice = format!("The server cannot be saved: {e}"),
        }
    }

    fn use_server(&mut self, server: Option<ServerAddress>) {
        self.server_line = TextEdit::default();
        self.server = server.map(|address| {
            let near = self.address.as_ref().ok();
            let near = near.map(|ip| SocketAddr::new(*ip, PORT));
            let online = match &self.desk {
                Some(Desk::Own(h)) => Some(h.go_online(address.clone(), near, self.alias.clone())),
                _ => None,
            };
            Server {
                online,
                address,
                id: Err("Connecting to the server.".into()),
            }
        });
        self.ask_newer();
    }

    /// Asks the server for this name, or gives the one it had back.
    fn save_alias(&mut self, typed: String) {
        let alias = Alias::parse(&typed);
        if alias.is_none() && !typed.trim().is_empty() {
            self.notice = "A name has 3 to 32 letters, digits and hyphens, and begins with a \
                           letter."
                .into();
            return;
        }
        let online = self.server.as_ref().and_then(|s| s.online.as_ref());
        self.notice.clear();
        match (&self.desk, online) {
            (Some(Desk::Service(line)), _) => line.say(&Order::SetAlias(alias)),
            (_, Some(o)) => {
                if let Err(e) = o.set_alias(alias) {
                    self.notice = e;
                }
            }
            _ => {}
        }
    }

    /// Asks the server now and once a day whether there is a newer Bloodshare.
    fn ask_newer(&mut self) {
        let (Some(server), Some(own), Some(wake)) = (&self.server, &self.own, &self.wake) else {
            return;
        };
        if install::release_key().is_none() || self.asked_newer.as_ref() == Some(&server.address) {
            return;
        }
        self.asked_newer = Some(server.address.clone());
        let (server, me) = (server.address.clone(), own.me.clone());
        let (send, wake) = (self.events.0.clone(), wake.clone());
        std::thread::spawn(move || {
            loop {
                // It is only an offer. That there is none now is no news.
                if let Ok(Some(v)) = newest(&server, &me)
                    && install::is_newer(v)
                {
                    send.send(Event::Newer(v)).ok();
                    return wake();
                }
                std::thread::sleep(DAY);
            }
        });
    }

    /// Does something that takes a while and puts a program in its place, which then takes over.
    fn place(&mut self, act: impl FnOnce() -> Result<(), String> + Send + 'static) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        self.placing = true;
        self.notice.clear();
        let send = self.events.0.clone();
        std::thread::spawn(move || {
            send.send(Event::Placed(act())).ok();
            wake();
        });
    }

    fn install(&mut self) {
        self.place(|| as_admin(&[command::INSTALL.as_ref()]));
    }

    fn update(&mut self) {
        let (Some(server), Some(own)) = (&self.server, &self.own) else {
            return;
        };
        let (server, me) = (server.address.clone(), own.me.clone());
        self.place(move || {
            let file = fetch_release(&server, &me)?;
            if !bloodshare_host::is_installed() {
                return install::update(&file);
            }
            let path = std::env::temp_dir().join("bloodshare-release");
            std::fs::write(&path, file).map_err(|e| format!("{}: {e}", path.display()))?;
            let done = as_admin(&[command::UPDATE.as_ref(), path.as_os_str()]);
            std::fs::remove_file(path).ok();
            done
        });
    }

    /// Starts the program that was just put in its place, and ends this one.
    fn hand_over(&mut self) {
        let program = if bloodshare_host::is_installed() {
            install::program()
        } else {
            std::env::current_exe().map_err(|e| e.to_string())
        };
        let started = program.and_then(|p| {
            let started = std::process::Command::new(p).spawn();
            started.map_err(|e| e.to_string())
        });
        match started {
            Ok(_) => std::process::exit(0),
            Err(e) => self.notice = format!("It is in its place but does not start: {e}"),
        }
    }

    /// Opens the settings in a window that may change them.
    fn become_admin(&mut self) {
        let page = match self.page.place {
            Place::Keep => command::SERVER,
            _ => command::SETTINGS,
        };
        match start_as_admin(&[page.as_ref()]) {
            Ok(_) => std::process::exit(0),
            Err(e) => self.notice = e,
        }
    }

    /// Calls a computer again in a moment. It restarts, so it does not answer yet.
    fn call_again(&mut self) {
        let (Some(r), Some(wake)) = (&self.returning, self.wake.clone()) else {
            return;
        };
        self.notice = format!(
            "{} restarts. It is called until it is back.",
            label(&r.target)
        );
        let (send, attempt) = (self.events.0.clone(), self.attempts);
        std::thread::spawn(move || {
            std::thread::sleep(CALL_AGAIN);
            send.send(Event::Again(attempt)).ok();
            wake();
        });
    }

    fn hear_service(&mut self, word: Word) {
        let news = match word {
            Word::Asked(r) => return self.hear(Event::Host(HostEvent::Asked(r))),
            Word::Gone => {
                self.service = None;
                (self.request, self.guest) = (None, None);
                self.address = Err("The Bloodshare service does not answer now.".into());
                return;
            }
            Word::News(n) => n,
        };
        let event = match news {
            News::Hello(h) => return self.meet(h),
            News::Notice(text) => {
                self.notice = text;
                return;
            }
            // `Word::Asked` stands for it.
            News::Asked { .. } => return,
            // `Line` does what it says.
            News::Hands(_) => return,
            News::Withdrawn => HostEvent::Withdrawn,
            News::Opened {
                key,
                name,
                permissions,
                address,
            } => HostEvent::Opened {
                key,
                name,
                permissions,
                address,
            },
            News::SwitchSides { id, key } => HostEvent::SwitchSides { id, key },
            News::Chat(text) => HostEvent::Chat(text),
            News::Closed { problem } => HostEvent::Closed { problem },
            News::Server(id) => HostEvent::Server(id),
            News::Alias(alias) => HostEvent::Alias(alias),
        };
        self.hear(Event::Host(event));
    }

    /// Takes the settings of the computer as the installed Bloodshare has them.
    fn meet(&mut self, hello: Hello) {
        let Hello {
            key,
            address,
            access,
            server,
            alias,
            admin,
        } = hello;
        self.service = Some(Service { key, admin });
        (self.address, self.access, self.alias) = (address, access, alias);
        let server = server.and_then(|s| ServerAddress::parse(&s));
        // The ID comes by itself, and only once.
        if self.server.as_ref().map(|s| &s.address) != server.as_ref() {
            self.use_server(server);
        }
        self.connect_first();
    }

    /// With `expected`, only a computer with that key will do.
    fn connect_to(&mut self, target: Target, expected: Option<PeerKey>) {
        let (Some(own), Some(wake)) = (&self.own, &self.wake) else {
            return;
        };
        let known = match own.store.known_key(&file_name(&target)) {
            Ok(k) => expected.map(|k| k.hex()).or(k),
            Err(e) => {
                self.notice = format!("The list of known computers cannot be read: {e}");
                return;
            }
        };
        self.notice.clear();
        self.changed = None;
        self.returning = None;
        self.attempts += 1;
        let attempt = self.attempts;
        let surface = NativeSurface::new();
        surface.set_waker(wake.clone());
        // The first picture of all takes the graphics card seconds to get ready for. This black one
        // is shown while the other side answers, so that the real one comes without delay.
        let black = [vec![16; 4], vec![128; 2]];
        let color = ColorInfo::default();
        surface
            .push_bytes(ByteFrame::new(2, 2, Format::Nv12Video, color, black), 1)
            .ok();
        let size = Arc::new(AtomicU64::new(0));

        let (send, wake_trust) = (self.events.0.clone(), wake.clone());
        let trust = move |key: PeerKey| {
            let same = known.is_none_or(|k| k == key.hex());
            let event = if same {
                Event::KeySeen
            } else {
                Event::KeyChanged
            };
            send.send(event(attempt, key)).ok();
            wake_trust();
            if same {
                Ok(())
            } else {
                Err("The key of this computer has changed.".to_owned())
            }
        };
        let (send, wake) = (self.events.0.clone(), wake.clone());
        let (to, shape) = (surface.clone(), size.clone());
        let count = AtomicU64::new(1);
        let events = move |e| {
            let ViewerEvent::Picture(p) = e else {
                send.send(Event::Viewer(attempt, e)).ok();
                return wake();
            };
            shape.store((p.width as u64) << 32 | p.height as u64, Ordering::Relaxed);
            let (w, h) = (p.width as u32, p.height as u32);
            let color = ColorInfo::default();
            let frame = ByteFrame::new(w, h, Format::Nv12Video, color, [p.luma, p.chroma]);
            // It checks sizes, which `Picture` already holds to.
            to.push_bytes(frame, count.fetch_add(1, Ordering::Relaxed) + 1)
                .ok();
        };
        let viewer = Viewer::connect(
            target.clone(),
            own.me.clone(),
            self.name.clone(),
            trust,
            events,
        );
        let out = viewer.sender().expect("a new viewer takes messages");
        let mut looking = Looking::new(attempt, target, out, surface, size);
        looking.viewer = Some(viewer);
        self.looking = Some(looking);
    }

    /// Goes on with the new key, after the person was told what it can mean.
    fn trust_changed(&mut self) {
        let (Some((target, key)), Some(own)) = (self.changed.take(), &self.own) else {
            return;
        };
        match own.store.remember(&file_name(&target), Some(key)) {
            Ok(()) => self.connect_to(target, None),
            Err(e) => self.notice = format!("The new key cannot be saved: {e}"),
        }
    }

    fn answer(&mut self, permissions: Option<Permissions>) {
        if let (Some(request), Some(p)) = (self.request.take(), permissions) {
            request.accept(p);
        }
    }

    fn hear(&mut self, event: Event) {
        match event {
            Event::Host(HostEvent::Asked(r)) => self.request = Some(r),
            Event::Host(HostEvent::Withdrawn) => self.request = None,
            Event::Host(HostEvent::Opened {
                key,
                name,
                permissions,
                address,
            }) => {
                // Another window can have answered.
                self.request = None;
                self.guest = Some(Guest {
                    key,
                    name,
                    permissions,
                    address,
                    offers: None,
                    chat: Chat::default(),
                });
            }
            // Only the installed Bloodshare needs help with them, and not here.
            Event::Host(HostEvent::Hands(_)) => {}
            Event::Host(HostEvent::Chat(text)) => {
                let front = self.front.load(Ordering::Relaxed);
                let here = front && self.looking.is_none() && self.page.place == Place::Gate;
                if let Some(g) = &mut self.guest {
                    if !(here && g.chat.open) {
                        toast::show(&self.toast, Side::None, &g.name, &text);
                    }
                    g.chat.add(false, text);
                }
            }
            Event::Host(HostEvent::SwitchSides { id, key }) => {
                if let Some(g) = &mut self.guest {
                    g.offers = Some((id, key));
                }
            }
            Event::Host(HostEvent::Closed { problem }) => {
                self.guest = None;
                if let Some(p) = problem {
                    self.notice =
                        format!("The session ended, because the screen cannot be sent: {p}");
                }
            }
            Event::Host(HostEvent::Server(id)) => {
                if let (Ok(id), Some(own), false) = (&id, &self.own, self.is_installed()) {
                    // For the command line only, and written again at the next start.
                    own.store.set_id(Some(*id)).ok();
                }
                if let Some(s) = &mut self.server {
                    s.id = id;
                }
            }
            Event::Host(HostEvent::Alias(Ok(alias))) => {
                // The server repeats the name on every new line, maybe while someone types here.
                if self.alias != alias {
                    self.alias_line = TextEdit::default();
                }
                if let (Some(own), false) = (&self.own, self.is_installed())
                    && let Err(e) = own.store.set_alias(alias.as_ref())
                {
                    self.notice = format!("The name cannot be saved: {e}");
                }
                self.alias = alias;
            }
            Event::Host(HostEvent::Alias(Err(why))) => self.notice = why,
            Event::Service(word) => self.hear_service(word),
            Event::Nearby(found) => self.hear_nearby(found),
            Event::Newer(version) => self.newer = Some(version),
            Event::Placed(done) => {
                self.placing = false;
                match done {
                    Ok(()) => self.hand_over(),
                    Err(why) => self.notice = why,
                }
            }
            Event::Again(attempt) => {
                if attempt == self.attempts
                    && self.looking.is_none()
                    && let Some(r) = self.returning.take()
                {
                    self.connect_to(r.target.clone(), r.key);
                    self.returning = Some(r);
                }
            }
            Event::KeySeen(attempt, key) => {
                if let Some(l) = self.current(attempt) {
                    l.key = Some(key);
                }
            }
            Event::KeyChanged(attempt, key) => {
                if let Some(target) = self.current(attempt).map(|l| l.target.clone()) {
                    self.changed = Some((target, key));
                    self.looking = None;
                }
            }
            Event::Viewer(attempt, event) => self.hear_viewer(attempt, event),
        }
    }

    fn current(&mut self, attempt: u64) -> Option<&mut Looking> {
        self.looking.as_mut().filter(|l| l.attempt == attempt)
    }

    fn hear_viewer(&mut self, attempt: u64, event: ViewerEvent) {
        let (front, toast) = (self.front.clone(), self.toast.clone());
        let Some(l) = self.current(attempt) else {
            return;
        };
        match event {
            ViewerEvent::Asking => {
                l.asking = true;
                self.returning = None;
            }
            ViewerEvent::PasswordOpens { code } => l.password_opens = Some(code),
            ViewerEvent::Wrong { wait_s: 0 } => l.answer = "That did not open it.".into(),
            ViewerEvent::Wrong { wait_s } => {
                l.answer = format!("That did not open it. The next try counts in {wait_s} s.");
            }
            ViewerEvent::Opened(permissions) => {
                l.allow(permissions, &front);
                l.out.send(Message::WantSound { on: l.sound }).ok();
                let (computer, key) = (file_name(&l.target), l.key);
                let own = self.own.as_ref();
                let saved = own.map(|o| o.store.remember(&computer, key));
                if let Some(Err(e)) = saved {
                    self.notice = format!("This computer cannot be remembered: {e}");
                }
                self.was_at(computer);
            }
            ViewerEvent::Refused => self.stop("The other computer said no, or nobody answered."),
            ViewerEvent::Ended => self.over("The other computer ended the session."),
            ViewerEvent::Failed(why) => self.over(&why),
            ViewerEvent::OtherKey(key) => l.other_key = Some(key),
            ViewerEvent::Allowed(permissions) => {
                l.allow(permissions, &front);
                l.news = "The other computer changed what you may do.".into();
            }
            ViewerEvent::Displays(count) => {
                l.displays = count;
                if l.display >= count {
                    l.display = 0;
                }
            }
            ViewerEvent::Chat(text) => {
                if l.side != Side::Chat || !front.load(Ordering::Relaxed) {
                    toast::show(&toast, Side::Chat, &label(&l.target), &text);
                }
                l.chat.add(false, text);
            }
            ViewerEvent::Clipboard(m) => {
                if let Some(c) = &mut l.clipboard {
                    c.hear(&m);
                }
            }
            ViewerEvent::Folder {
                path,
                entries,
                problem,
            } => l.folder.show(path, entries, problem),
            ViewerEvent::Transfer(t) if t.id == PASTE => l.news = tools::copied(&t),
            ViewerEvent::Transfer(t) => {
                if l.folder.hear(t) {
                    l.look_into(l.folder.path.clone());
                }
            }
            ViewerEvent::Picture(_) => {}
            ViewerEvent::Notice(text) => l.news = text,
            ViewerEvent::Privacy(on) => l.tools.hidden = on,
            ViewerEvent::Information(lines) => l.tools.information = lines,
            ViewerEvent::Adapters(macs) => {
                let computer = file_name(&l.target);
                let saved = self
                    .own
                    .as_ref()
                    .map(|o| o.store.set_adapters(&computer, &macs));
                if let Some(Err(e)) = saved {
                    self.notice = format!("How to wake this computer cannot be saved: {e}");
                }
            }
            ViewerEvent::Kept(Ok(path)) => l.news = format!("Saved as {}", path.display()),
            ViewerEvent::Kept(Err(why)) => {
                l.tools.recording = false;
                l.news = format!("It cannot be saved: {why}");
            }
        }
    }

    /// Sends the password that was typed for the other computer.
    fn unlock(&mut self) {
        let Some(l) = &mut self.looking else { return };
        let password = l.password.take_secret().expose_secret(str::to_owned);
        if password.is_empty() {
            return;
        }
        let code = std::mem::take(&mut l.code).text.clone();
        l.answer = "Trying the password.".into();
        let password = Secret(password);
        l.out.send(Message::Unlock { password, code }).ok();
    }

    /// The session ended there. A computer that was told to restart is called again.
    fn over(&mut self, why: &str) {
        if let Some(l) = &self.looking
            && l.tools.restarted.is_some_and(|t| t.elapsed() < RESTARTS)
        {
            self.returning = Some(Returning {
                target: l.target.clone(),
                key: l.key,
                until: Instant::now() + RESTARTS,
            });
        }
        self.stop(why);
        self.returning.take_if(|r| r.until <= Instant::now());
        self.call_again();
    }

    fn stop(&mut self, notice: &str) {
        self.looking = None;
        self.notice = notice.into();
    }
}

/// Lets a program with the rights of an administrator do something, and waits for it. That program
/// says itself what went wrong.
fn as_admin(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    match start_as_admin(args)?.wait() {
        Ok(0) => Ok(()),
        _ => Err("It did not work, and nothing was changed here.".into()),
    }
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut heard = false;
    while let Ok(event) = s.events.1.try_recv() {
        if matches!(
            event,
            Event::Host(HostEvent::Asked(_)) | Event::Service(Word::Asked(_))
        ) {
            tx.focus_window("main");
        }
        s.hear(event);
        heard = true;
    }
    if heard {
        // What came moves to its place as if a hand had done it.
        tx.animated();
    }
    let light = s.light();
    let open = s.looking.as_ref().filter(|l| l.open.is_some());
    // The orb is out of sight in a session, where only files on their way have blood in them.
    let moving = match open {
        Some(l) => l.folder.is_moving(),
        None => s.page.place == Place::Gate && light != theme::Light::Dark,
    };
    if let Some(next) = theme::flow(now, light, moving) {
        tx.wake_at(next);
    }
    heard
}

fn main() {
    match command::parse(std::env::args_os().skip(1)) {
        Some(command::Command::Window { .. }) => {}
        other => std::process::exit(command::run(other)),
    }
    rune::set_app_icon_resource(1);
    let spec = AppSpec {
        min_size: Some((680.0, 440.0)),
        setup: Some(setup),
        poll: Some(poll),
        fonts: &theme::FONTS,
        families: theme::FAMILIES,
        ..AppSpec::new("Bloodshare", (1120.0, 740.0), init, view::view)
    };
    let mut app =
        rune::App::new(spec).titlebar(rune::Titlebar::new(bloodlust_art::TOP).own_frame(true));
    let toast = toast::add(&mut app);
    app.init(move || State {
        toast: Some(toast),
        ..init()
    })
    .run();
}
