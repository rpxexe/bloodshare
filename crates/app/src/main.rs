#![windows_subsystem = "windows"]

mod access;
mod store;
mod tools;
mod view;

use bloodshare_host::{Clipboard, KeyGrab};
use bloodshare_session::{Access, Host, HostEvent, Online, Request, Target, Viewer, ViewerEvent};
use bloodshare_wire::{
    DeviceId, Identity, Message, PeerKey, Permissions, Quality, Secret, ServerAddress,
};
use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{AppSpec, NativeSurface, SecretInput, TextEdit, Tx, Waker};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use store::Store;
use tools::{Chat, Folder, Guest, Side, Tools};

const PORT: u16 = 47820;

enum Event {
    Host(HostEvent),
    /// With the number of the attempt, so that a late word of an old one is not taken for new.
    Viewer(u64, ViewerEvent),
    /// The key at an address is not the one known from before.
    KeyChanged(u64, PeerKey),
    KeySeen(u64, PeerKey),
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
    events: (mpsc::Sender<Event>, mpsc::Receiver<Event>),
    wake: Option<Waker>,
    host: Option<Host>,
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
    _online: Option<Online>,
}

/// How a computer is shown.
fn label(target: &Target) -> String {
    match target {
        Target::Address(a) => a.ip().to_string(),
        Target::Id(_, id) => id.to_string(),
    }
}

/// How a computer is called in the list of known keys. Each server has IDs of its own.
fn file_name(target: &Target) -> String {
    match target {
        Target::Address(a) => a.to_string(),
        Target::Id(server, id) => format!("{}@{}", id.number(), server.host),
    }
}

/// A session with another computer, from the first try on.
struct Looking {
    attempt: u64,
    target: Target,
    key: Option<PeerKey>,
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
    clipboard: Option<Clipboard>,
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
        } else if self.clipboard.is_none() {
            let (front, out) = (front.clone(), self.out.clone());
            self.clipboard = Some(Clipboard::start(
                move || front.load(Ordering::Relaxed),
                move |text| {
                    out.send(Message::Clipboard { text }).ok();
                },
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
    s.access = own.store.access().unwrap_or_else(|e| {
        s.page.unreadable = true;
        s.notice = format!(
            "The access settings cannot be read, so nobody can connect to this computer: {e}. \
             To start anew, close Bloodshare and delete {}.",
            own.store.access_file().display()
        );
        Access::closed()
    });
    match TcpListener::bind(("0.0.0.0", PORT)) {
        Ok(listener) => {
            let send = s.events.0.clone();
            let host = Host::new(own.me.clone(), s.access.clone(), move |e| {
                send.send(Event::Host(e)).ok();
                wake();
            });
            host.listen(listener);
            s.host = Some(host);
            s.address = own_address().ok_or_else(|| "This computer is not on a network".into());
        }
        Err(e) => s.address = Err(format!("Others cannot connect to this computer: {e}")),
    }
    match own.store.server() {
        Ok(server) => s.use_server(server),
        Err(e) => s.notice = format!("The server setting cannot be read: {e}"),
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
            name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Unnamed computer".into()),
            address: Err("Starting".into()),
            server: None,
            access: Access::default(),
            page: access::Page::default(),
            server_line: TextEdit::default(),
            events: mpsc::channel(),
            wake: None,
            host: None,
            request: None,
            guest: None,
            front: Arc::default(),
            target: TextEdit::default(),
            looking: None,
            attempts: 0,
            changed: None,
            notice,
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
        match (address(typed), DeviceId::parse(typed), &self.server) {
            (Some(a), ..) => return Some(Target::Address(a)),
            (_, Some(id), Some(server)) => return Some(Target::Id(server.address.clone(), id)),
            (_, Some(_), None) => {
                self.notice = "To connect by ID, set a server first.".into();
            }
            _ => {
                self.notice =
                    "Type an ID of nine digits, or an address such as 192.168.1.20.".into();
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
                "That is no server line. It looks like name:47821#key, as the server prints it."
                    .into();
            return;
        }
        match own.store.set_server(server.as_ref()) {
            Ok(()) => {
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
            let online = self.host.as_ref();
            Server {
                _online: online.map(|h| h.go_online(address.clone(), near)),
                address,
                id: Err("Connecting to the server.".into()),
            }
        });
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
                self.guest = Some(Guest {
                    key,
                    name,
                    permissions,
                    address,
                    offers: None,
                    chat: Chat::default(),
                });
            }
            Event::Host(HostEvent::Chat(text)) => {
                if let Some(g) = &mut self.guest {
                    g.chat.open = true;
                    g.chat.add(false, text);
                }
            }
            Event::Host(HostEvent::SwitchSides { id }) => {
                if let Some(g) = &mut self.guest {
                    g.offers = Some(id);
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
                if let Some(s) = &mut self.server {
                    s.id = id;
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
        let front = self.front.clone();
        let Some(l) = self.current(attempt) else {
            return;
        };
        match event {
            ViewerEvent::Asking => l.asking = true,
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
            }
            ViewerEvent::Refused => self.stop("The other computer said no, or nobody answered."),
            ViewerEvent::Ended => self.stop("The other computer ended the session."),
            ViewerEvent::Failed(why) => self.stop(&why),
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
                l.side = Side::Chat;
                l.chat.add(false, text);
            }
            ViewerEvent::Clipboard(text) => {
                if let Some(c) = &l.clipboard {
                    c.put(text);
                }
            }
            ViewerEvent::Folder {
                path,
                entries,
                problem,
            } => l.folder.show(path, entries, problem),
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

    fn stop(&mut self, notice: &str) {
        self.looking = None;
        self.notice = notice.into();
    }
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut heard = false;
    while let Ok(event) = s.events.1.try_recv() {
        if matches!(event, Event::Host(HostEvent::Asked(_) | HostEvent::Chat(_))) {
            tx.focus_window("main");
        }
        s.hear(event);
        heard = true;
    }
    heard
}

fn main() {
    rune::run(AppSpec {
        min_size: Some((640.0, 420.0)),
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new("Bloodshare", (960.0, 600.0), init, view::view)
    });
}
