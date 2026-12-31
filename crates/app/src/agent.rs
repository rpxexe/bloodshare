//! Bloodshare once it is installed. The agent, which the service starts, takes the sessions and
//! holds the settings of the computer. The window of the person here talks to it over a pipe.

use crate::computers::now;
use crate::store::Store;
use crate::{PORT, own_address};
use bloodshare_host::{
    Input, Pipe, PipeListener, become_agent, is_at_screen, is_signed_in, start_for_person,
    wait_for_end_of,
};
use bloodshare_session::{Access, Grant, Host, HostEvent, Online, Request};
use bloodshare_wire::{Alias, DeviceId, Message, PeerKey, Permissions, ServerAddress};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) const PIPE: &str = "Bloodshare";
/// The longest line either side reads. The list of computers is the longest thing in one.
const LONGEST: u64 = 4 * 1024 * 1024;
/// News that a window has not read yet. One that is so far behind has stopped.
const BEHIND: usize = 256;
const MOST_WINDOWS: usize = 16;
const NOT_ADMIN: &str = "Only an administrator can change this.";

/// From a window to the agent.
#[derive(Serialize, Deserialize)]
pub(crate) enum Order {
    /// Comes first. The key that the person at the window shows when they look at others.
    /// The command line shows none.
    Me(Option<PeerKey>),
    /// `None` refuses.
    Answer(u64, Option<Permissions>),
    Allow(Permissions),
    EndSession,
    Chat(String),
    Expect(PeerKey, Permissions),
    /// These three only count from an administrator.
    SetAccess(Access),
    SetServer(Option<String>),
    SetAlias(Option<Alias>),
}

/// The settings and the state of the computer.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub(crate) key: PeerKey,
    pub(crate) address: Result<IpAddr, String>,
    /// Without the secrets, unless `admin`.
    pub(crate) access: Access,
    pub(crate) server: Option<String>,
    pub(crate) alias: Option<Alias>,
    /// Whether this window may change the settings.
    pub(crate) admin: bool,
}

/// From the agent to a window.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum News {
    /// Comes first, and again whenever something in it changes.
    Hello(Hello),
    Asked {
        number: u64,
        key: PeerKey,
        name: String,
        address: Option<SocketAddr>,
    },
    Withdrawn,
    Opened {
        key: PeerKey,
        name: String,
        permissions: Permissions,
        address: Option<SocketAddr>,
    },
    SwitchSides {
        id: Option<u32>,
        key: Option<PeerKey>,
    },
    /// Only to the window that let the guest in: move the mouse and keyboard with its rights.
    Hands(Option<Message>),
    Chat(String),
    Closed {
        problem: Option<String>,
    },
    Server(Result<DeviceId, String>),
    Alias(Result<Option<Alias>, String>),
    Notice(String),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write(pipe: &Pipe, what: &impl Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(what)?;
    line.push(b'\n');
    let mut pipe = pipe;
    pipe.write_all(&line)
}

/// Gives each line to `hear` until the other side ends or says something else.
fn read<T: for<'de> Deserialize<'de>>(pipe: &Pipe, mut hear: impl FnMut(T)) {
    let mut lines = BufReader::new(pipe);
    loop {
        let mut line = Vec::new();
        let got = (&mut lines).take(LONGEST).read_until(b'\n', &mut line);
        if got.is_err() || line.last() != Some(&b'\n') {
            return;
        }
        let Ok(what) = serde_json::from_slice(&line) else {
            return;
        };
        hear(what);
    }
}

struct Window {
    number: u64,
    out: mpsc::SyncSender<News>,
    pipe: Arc<Pipe>,
    admin: bool,
    /// It shows things to a person, and is not the command line.
    shows: bool,
}

/// What the agent knows, and tells every window.
struct Told {
    key: PeerKey,
    windows: Vec<Window>,
    address: Result<IpAddr, String>,
    access: Access,
    server: Option<ServerAddress>,
    alias: Option<Alias>,
    id: Result<DeviceId, String>,
    request: Option<(u64, Request)>,
    /// The [`News::Opened`] of the session that is open.
    guest: Option<News>,
    /// The window that let the guest in, and moves the mouse and keyboard for it.
    hands: Option<u64>,
    /// Requests and windows are numbered.
    count: u64,
    started: Option<Instant>,
}

impl Told {
    fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    fn tell(&mut self, news: &News) {
        self.windows.retain(|w| {
            let heard = w.out.try_send(news.clone()).is_ok();
            if !heard {
                w.pipe.close();
            }
            heard
        });
    }

    /// The window that moves the mouse and keyboard for a guest whom a person let in.
    fn lends_hands(&self) -> Option<&Window> {
        let mut all = self.windows.iter();
        // Never an administrator's: whoever such a window lets in does not need it.
        all.find(|w| Some(w.number) == self.hands && !w.admin)
    }

    fn hello(&self, admin: bool) -> News {
        News::Hello(Hello {
            key: self.key,
            address: self.address.clone(),
            access: if admin {
                self.access.clone()
            } else {
                self.access.without_secrets()
            },
            server: self.server.as_ref().map(ToString::to_string),
            alias: self.alias.clone(),
            admin,
        })
    }

    fn tell_settings(&mut self) {
        for w in &self.windows {
            // One that does not read is dropped at the next news.
            w.out.try_send(self.hello(w.admin)).ok();
        }
    }

    fn asked(number: u64, r: &Request) -> News {
        News::Asked {
            number,
            key: r.key,
            name: r.name.clone(),
            address: r.address,
        }
    }

    fn hear(&mut self, event: HostEvent) {
        let news = match event {
            HostEvent::Asked(r) => {
                let number = self.next();
                let news = Self::asked(number, &r);
                self.request = Some((number, r));
                news
            }
            HostEvent::Withdrawn => {
                self.request = None;
                News::Withdrawn
            }
            HostEvent::Opened {
                key,
                name,
                permissions,
                address,
            } => {
                let news = News::Opened {
                    key,
                    name,
                    permissions,
                    address,
                };
                self.request = None;
                self.guest = Some(news.clone());
                news
            }
            HostEvent::SwitchSides { id, key } => News::SwitchSides { id, key },
            HostEvent::Hands(message) => {
                if let Some(w) = self.lends_hands() {
                    // Lost words could leave a key down, so a window that is behind goes.
                    if w.out.try_send(News::Hands(message)).is_err() {
                        w.pipe.close();
                    }
                }
                return;
            }
            HostEvent::Chat(text) => News::Chat(text),
            HostEvent::Closed { problem } => {
                self.guest = None;
                News::Closed { problem }
            }
            HostEvent::Server(id) => {
                self.id = id.clone();
                News::Server(id)
            }
            HostEvent::Alias(alias) => {
                if let Ok(a) = &alias {
                    self.alias = a.clone();
                }
                News::Alias(alias)
            }
        };
        self.tell(&news);
    }

    /// Whether the person here has to see something and has no window that shows it.
    fn needs_window(&mut self) -> bool {
        let waits = self.request.is_some() || self.guest.is_some();
        let recent = |t: Instant| t.elapsed() < Duration::from_secs(10);
        let needs =
            waits && !self.windows.iter().any(|w| w.shows) && !self.started.is_some_and(recent);
        if needs {
            self.started = Some(Instant::now());
        }
        needs
    }
}

pub(crate) struct Agent {
    store: Store,
    host: Host,
    told: Arc<Mutex<Told>>,
    online: Mutex<Option<Online>>,
}

impl Agent {
    pub(crate) fn new(store: Store) -> Result<Arc<Self>, String> {
        let me = Arc::new(store.identity().map_err(|e| e.to_string())?);
        // Nobody gets in with settings that cannot be read. An administrator can set new ones.
        let access = store.access().unwrap_or_else(|_| Access::closed());
        let told = Arc::new(Mutex::new(Told {
            key: me.public(),
            windows: Vec::new(),
            address: Err("Starting".into()),
            access: access.clone(),
            server: store.server().unwrap_or_default(),
            alias: store.alias(),
            id: Err("Connecting to the server.".into()),
            request: None,
            guest: None,
            hands: None,
            // So that a late answer to an agent before this one fits no question.
            count: now(),
            started: None,
        }));
        let (hears, saves) = (told.clone(), store.clone());
        let host = Host::for_system(me, access, move |e| {
            if let HostEvent::Alias(Ok(alias)) = &e {
                saves.set_alias(alias.as_ref()).ok();
            }
            lock(&hears).hear(e);
        });
        Ok(Arc::new(Self {
            store,
            host,
            told,
            online: Mutex::default(),
        }))
    }

    /// Lets others reach this computer. Another Bloodshare can still hold the port, such as the one
    /// that was used before the installation, so it is tried again.
    pub(crate) fn listen(&self, port: u16) {
        let listener = loop {
            match TcpListener::bind(("0.0.0.0", port)) {
                Ok(l) => break l,
                Err(e) => {
                    let mut told = lock(&self.told);
                    let news = format!("Others cannot connect to this computer: {e}");
                    if told.address.as_ref().err() != Some(&news) {
                        told.address = Err(news);
                        told.tell_settings();
                    }
                }
            }
            thread::sleep(Duration::from_secs(2));
        };
        let port = listener.local_addr().map_or(port, |a| a.port());
        self.host.listen(listener);
        if let Ok(socket) = UdpSocket::bind(("0.0.0.0", port)) {
            self.host.be_found(socket, crate::own_name(), port);
        }
        // Networks come and go, and right after the start of Windows there may be none yet.
        loop {
            let address = own_address().ok_or("This computer is not on a network".to_owned());
            let mut told = lock(&self.told);
            if told.address != address {
                told.address = address;
                told.tell_settings();
                drop(told);
                self.go_online(port);
            } else {
                drop(told);
            }
            thread::sleep(Duration::from_secs(10));
        }
    }

    fn go_online(&self, port: u16) {
        let (server, near, alias) = {
            let told = lock(&self.told);
            let near = told.address.as_ref().ok().copied();
            (told.server.clone(), near, told.alias.clone())
        };
        let near = near.map(|ip| SocketAddr::new(ip, port));
        *lock(&self.online) = server.map(|s| self.host.go_online(s, near, alias));
    }

    /// Talks to windows for as long as the program runs.
    pub(crate) fn serve(self: &Arc<Self>, mut listener: PipeListener) {
        loop {
            match listener.accept() {
                // Each has a thread and may send long lines.
                Ok(pipe) if Arc::strong_count(self) < MOST_WINDOWS => {
                    let agent = self.clone();
                    thread::spawn(move || agent.talk(Arc::new(pipe)));
                }
                Ok(_) | Err(_) => thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    fn talk(&self, pipe: Arc<Pipe>) {
        let mut window = None;
        read(&pipe, |order| match (order, window) {
            (Order::Me(key), None) => window = Some(self.welcome(&pipe, key)),
            (order, Some((number, admin))) => self.obey(order, number, admin),
            // Without its first word it is no window of ours.
            (_, None) => pipe.close(),
        });
        if let Some((number, _)) = window {
            let mut told = lock(&self.told);
            told.windows.retain(|w| w.number != number);
            if told.hands == Some(number) {
                told.hands = told
                    .windows
                    .iter()
                    .find(|w| w.shows && !w.admin)
                    .map(|w| w.number);
            }
        }
    }

    /// Gives the number of the window, and whether it is an administrator's.
    fn welcome(&self, pipe: &Arc<Pipe>, key: Option<PeerKey>) -> (u64, bool) {
        if let Some(key) = key {
            self.host.set_other_key(key);
        }
        let admin = pipe.is_admin();
        let (out, news) = mpsc::sync_channel(BEHIND);
        let to = pipe.clone();
        thread::spawn(move || {
            for n in news {
                if write(&to, &n).is_err() {
                    return;
                }
            }
        });
        let mut told = lock(&self.told);
        let number = told.next();
        let asked = told.request.as_ref().map(|(n, r)| Told::asked(*n, r));
        let server = told.server.is_some().then(|| News::Server(told.id.clone()));
        let first = [Some(told.hello(admin)), server, asked, told.guest.clone()];
        for n in first.into_iter().flatten() {
            out.try_send(n).ok();
        }
        told.windows.push(Window {
            number,
            out,
            pipe: pipe.clone(),
            admin,
            shows: key.is_some(),
        });
        if key.is_some() && !admin && told.lends_hands().is_none() {
            told.hands = Some(number);
        }
        (number, admin)
    }

    fn obey(&self, order: Order, from: u64, admin: bool) {
        // A window lends a guest no more rights than it has. Otherwise any program here could let
        // itself in and answer the prompts for an administrator.
        let grant = |permissions| Grant {
            permissions,
            as_person: !admin,
        };
        let done = match order {
            Order::Me(_) => Ok(()),
            Order::Answer(number, permissions) => {
                let mut told = lock(&self.told);
                let request = told.request.take_if(|(n, _)| *n == number);
                if request.is_some() {
                    told.hands = Some(from);
                }
                drop(told);
                // Dropping it refuses.
                if let (Some((_, r)), Some(p)) = (request, permissions) {
                    r.grant(grant(p));
                }
                Ok(())
            }
            Order::Allow(p) => {
                if self.host.allow(p)
                    && let Some(News::Opened { permissions, .. }) = &mut lock(&self.told).guest
                {
                    *permissions = p;
                }
                Ok(())
            }
            Order::EndSession => {
                self.host.end_session();
                Ok(())
            }
            Order::Chat(text) => {
                self.host.chat(text);
                Ok(())
            }
            Order::Expect(key, permissions) => {
                lock(&self.told).hands = Some(from);
                self.host.expect(key, grant(permissions));
                Ok(())
            }
            _ if !admin => Err(NOT_ADMIN.to_owned()),
            Order::SetAccess(access) => self.set_access(access),
            Order::SetServer(line) => self.set_server(line),
            Order::SetAlias(alias) => match &*lock(&self.online) {
                Some(o) => o.set_alias(alias),
                None => Err("Set a server first.".into()),
            },
        };
        if let Err(why) = done {
            let mut told = lock(&self.told);
            for w in &mut told.windows {
                if w.number == from {
                    w.out.try_send(News::Notice(why.clone())).ok();
                }
            }
        }
    }

    fn set_access(&self, access: Access) -> Result<(), String> {
        let saved = self.store.set_access(&access);
        saved.map_err(|e| format!("The access settings cannot be saved: {e}"))?;
        self.host.set_access(access.clone());
        let mut told = lock(&self.told);
        told.access = access;
        told.tell_settings();
        Ok(())
    }

    fn set_server(&self, line: Option<String>) -> Result<(), String> {
        let server = match line {
            Some(l) => Some(ServerAddress::parse(&l).ok_or("That is no server line.")?),
            None => None,
        };
        let saved = self.store.set_server(server.as_ref());
        saved.map_err(|e| format!("The server cannot be saved: {e}"))?;
        // The name was given by the old server.
        self.store.set_alias(None).ok();
        {
            let mut told = lock(&self.told);
            told.server = server;
            told.alias = None;
            told.id = Err("Connecting to the server.".into());
            told.tell_settings();
        }
        self.go_online(PORT);
        Ok(())
    }

    fn leave(&self) -> ! {
        self.host.end_session();
        // Lets go of keys that the guest held, and tells it.
        thread::sleep(Duration::from_millis(300));
        std::process::exit(0)
    }
}

/// Runs until the service with this process number ends, or another person gets the screen.
pub(crate) fn run(service: u32) -> Result<(), String> {
    become_agent();
    let agent = Agent::new(Store::of_computer()?)?;
    let watcher = agent.clone();
    thread::spawn(move || {
        wait_for_end_of(service);
        watcher.leave();
    });
    let watcher = agent.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            if !is_at_screen() {
                watcher.leave();
            }
            // Nobody is looked at without seeing it.
            if is_signed_in() && lock(&watcher.told).needs_window() {
                start_for_person(&[]).ok();
            }
        }
    });
    let doors = agent.clone();
    thread::spawn(move || doors.listen(PORT));
    // Another program can have taken the name. That must not keep out those with the password.
    let listener = loop {
        match PipeListener::new(PIPE, true) {
            Ok(l) => break l,
            Err(_) => thread::sleep(Duration::from_secs(1)),
        }
    };
    agent.serve(listener);
    Ok(())
}

/// The window's end of the pipe. `None` while there is no agent.
#[derive(Clone, Default)]
pub(crate) struct Line(Arc<Mutex<Option<Arc<Pipe>>>>);

/// What comes to a window.
pub(crate) enum Word {
    News(News),
    /// The same as [`News::Asked`], to be answered.
    Asked(Request),
    /// The agent is gone, for a moment or for good.
    Gone,
}

impl Line {
    pub(crate) fn say(&self, order: &Order) {
        let pipe = lock(&self.0).clone();
        if let Some(p) = pipe {
            // One that broke is noticed by who reads.
            write(&p, order).ok();
        }
    }

    /// Talks to the agent, and to the next one when that ends, while `hear` says yes.
    pub(crate) fn open(
        name: &str,
        system: bool,
        me: Option<PeerKey>,
        hear: impl Fn(Word) -> bool + Send + 'static,
    ) -> Self {
        let line = Self::default();
        let (own, name) = (line.clone(), name.to_owned());
        thread::spawn(move || {
            loop {
                if let Ok(pipe) = Pipe::connect(&name, system).map(Arc::new) {
                    *lock(&own.0) = Some(pipe.clone());
                    own.say(&Order::Me(me));
                    let mut hands = Input::default();
                    read(&pipe, |news| match news {
                        News::Hands(Some(m)) => drop(hands.apply(&m)),
                        // Dropping the old ones lets go of what they hold.
                        News::Hands(None) => hands = Input::default(),
                        news => drop(hear(own.word(news))),
                    });
                    drop(hands);
                    *lock(&own.0) = None;
                    if !hear(Word::Gone) {
                        return;
                    }
                }
                thread::sleep(Duration::from_millis(500));
            }
        });
        line
    }

    fn word(&self, news: News) -> Word {
        let News::Asked {
            number,
            key,
            name,
            address,
        } = news
        else {
            return Word::News(news);
        };
        let (request, answered) = Request::new(key, name, address);
        let line = self.clone();
        thread::spawn(move || {
            line.say(&Order::Answer(
                number,
                answered.recv().ok().map(|g| g.permissions),
            ))
        });
        Word::Asked(request)
    }
}

/// Where this computer's own sessions are taken: in this program, or by the agent.
pub(crate) enum Desk {
    Own(Host),
    Service(Line),
}

impl Desk {
    pub(crate) fn set_access(&self, access: Access) {
        match self {
            Self::Own(h) => h.set_access(access),
            Self::Service(l) => l.say(&Order::SetAccess(access)),
        }
    }

    pub(crate) fn end_session(&self) {
        match self {
            Self::Own(h) => h.end_session(),
            Self::Service(l) => l.say(&Order::EndSession),
        }
    }

    pub(crate) fn allow(&self, permissions: Permissions) -> bool {
        match self {
            Self::Own(h) => h.allow(permissions),
            Self::Service(l) => {
                l.say(&Order::Allow(permissions));
                true
            }
        }
    }

    pub(crate) fn expect(&self, key: PeerKey, permissions: Permissions) {
        match self {
            Self::Own(h) => h.expect(
                key,
                Grant {
                    permissions,
                    as_person: false,
                },
            ),
            Self::Service(l) => l.say(&Order::Expect(key, permissions)),
        }
    }

    pub(crate) fn chat(&self, text: String) {
        match self {
            Self::Own(h) => h.chat(text),
            Self::Service(l) => l.say(&Order::Chat(text)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bloodshare_session::{Target, Unattended, Viewer, ViewerEvent};
    use bloodshare_wire::Identity;

    const LONG: Duration = Duration::from_secs(10);

    fn until<T>(words: &mpsc::Receiver<Word>, pick: impl Fn(Word) -> Option<T>) -> T {
        let end = Instant::now() + LONG;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if let Some(t) = pick(words.recv_timeout(left).expect("a word")) {
                return t;
            }
        }
    }

    fn hello(words: &mpsc::Receiver<Word>) -> Hello {
        until(words, |w| match w {
            Word::News(News::Hello(h)) => Some(h),
            _ => None,
        })
    }

    #[test]
    fn a_window_answers_for_the_agent_and_may_not_change_the_settings() {
        let number = std::process::id();
        let folder = std::env::temp_dir().join(format!("bloodshare-agent-{number}"));
        let store = Store::at(folder.clone()).unwrap();
        let mut access = Access::default();
        let password = Unattended::new("a long password", Permissions::LOOK).unwrap();
        access.unattended = Some(password);
        store.set_access(&access).unwrap();
        let agent = Agent::new(store).unwrap();
        // Any free port, on this computer only.
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = tcp.local_addr().unwrap();
        agent.host.listen(tcp);
        let name = format!("bloodshare-agent-{number}");
        let listener = PipeListener::new(&name, false).unwrap();
        let serving = agent.clone();
        thread::spawn(move || serving.serve(listener));

        // Asked before there is any window.
        let (event, events) = mpsc::channel();
        let look = || {
            let event = event.clone();
            let me = Arc::new(Identity::generate().unwrap());
            Viewer::connect(
                Target::Address(address),
                me,
                "Friend".into(),
                |_| Ok(()),
                move |e| {
                    event.send(e).ok();
                },
            )
        };
        let viewer = look();
        let end = Instant::now() + LONG;
        while !lock(&agent.told).needs_window() {
            assert!(Instant::now() < end, "a person must be asked");
            thread::sleep(Duration::from_millis(10));
        }

        let (send, words) = mpsc::channel();
        let me = PeerKey([4; 32]);
        let line = Line::open(&name, false, Some(me), move |w| send.send(w).is_ok());
        let first = hello(&words);
        assert_eq!(first.key, lock(&agent.told).key);
        let request = until(&words, |w| match w {
            Word::Asked(r) => Some(r),
            _ => None,
        });
        assert_eq!(request.name, "Friend");
        request.accept(Permissions::LOOK);
        until(&words, |w| match w {
            Word::News(News::Opened { permissions, .. }) => {
                assert_eq!(permissions, Permissions::LOOK);
                Some(())
            }
            _ => None,
        });
        {
            let mut told = lock(&agent.told);
            told.windows[0].admin = false;
            assert!(told.lends_hands().is_some());
            told.windows[0].admin = true;
            assert!(told.lends_hands().is_none(), "it has more rights to lend");
            told.windows[0].admin = first.admin;
        }
        let mut keys = events.iter().filter_map(|e| match e {
            ViewerEvent::OtherKey(k) => Some(k),
            _ => None,
        });
        assert_eq!(keys.next(), Some(me));
        line.say(&Order::EndSession);
        until(&words, |w| {
            matches!(w, Word::News(News::Closed { problem: None })).then_some(())
        });
        drop(viewer);

        // Closing the window without an answer is no answer, and refusing is one.
        let _viewer = look();
        let request = until(&words, |w| match w {
            Word::Asked(r) => Some(r),
            _ => None,
        });
        drop(request);
        until(&words, |w| {
            matches!(w, Word::News(News::Withdrawn)).then_some(())
        });

        line.say(&Order::SetAccess(Access::closed()));
        if first.admin {
            assert!(hello(&words).access.only_listed);
        } else {
            let shown = serde_json::to_string(&first.access).unwrap();
            assert!(!shown.contains("argon2"), "{shown}");
            let why = until(&words, |w| match w {
                Word::News(News::Notice(why)) => Some(why),
                _ => None,
            });
            assert_eq!(why, NOT_ADMIN);
            assert!(!lock(&agent.told).access.only_listed);
        }
        agent.set_access(Access::closed()).unwrap();
        assert!(hello(&words).access.only_listed);
        assert!(agent.store.access().unwrap().only_listed);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
