//! Both sides on this computer. They look at the real screen, and never touch the real mouse or
//! keyboard: what a guest does is only noted.

use super::{TransferState as State, *};
use bloodshare_server::Server;
use bloodshare_wire::{
    Alias, DeviceId, Identity, Message, PeerKey, Permissions, Quality, Release, ReleaseKey, Secret,
    ServerAddress, Version,
};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Windows lets a program take the picture of a display only once at a time.
static SCREEN: Mutex<()> = Mutex::new(());
const LONG: Duration = Duration::from_secs(10);

/// As if these files were copied on the host.
type Offer = Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>;

struct Rig {
    host: Host,
    events: mpsc::Receiver<HostEvent>,
    done: mpsc::Receiver<Message>,
    offer: Arc<Mutex<Option<Offer>>>,
    address: SocketAddr,
}

impl Drop for Rig {
    /// Waits until the session has let go of the screen, which the next test needs.
    fn drop(&mut self) {
        self.host.end_session();
        let until = Instant::now() + LONG;
        while self.host.shared.open.load(Ordering::Relaxed) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn rig() -> Rig {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (event, events) = mpsc::channel();
    let (did, done) = mpsc::channel();
    let offer = Arc::new(Mutex::new(None));
    let offers = offer.clone();
    let host = Host::with(
        Arc::new(Identity::generate().unwrap()),
        Access::default(),
        Arc::new(move |e| {
            event.send(e).ok();
        }),
        Arc::new(move |_, _, _, offer| {
            *offers.lock().unwrap() = Some(offer);
            let did = did.clone();
            Box::new(move |m| {
                did.send(m.clone()).ok();
            })
        }),
        false,
    );
    host.listen(listener);
    Rig {
        host,
        events,
        done,
        offer,
        address,
    }
}

impl Rig {
    fn viewer(&self) -> (Viewer, mpsc::Receiver<ViewerEvent>) {
        self.viewer_as(Identity::generate().unwrap())
    }

    fn viewer_as(&self, me: Identity) -> (Viewer, mpsc::Receiver<ViewerEvent>) {
        let (event, events) = mpsc::channel();
        let me = Arc::new(me);
        let v = Viewer::connect(
            Target::Address(self.address),
            me,
            "Desk\n".into(),
            |_| Ok(()),
            move |e| {
                event.send(e).ok();
            },
        );
        (v, events)
    }

    fn asked(&self) -> Request {
        match self.events.recv_timeout(LONG).unwrap() {
            HostEvent::Asked(r) => r,
            _ => panic!("expected a request"),
        }
    }
}

fn wait(events: &mpsc::Receiver<ViewerEvent>, what: &str, is: impl Fn(&ViewerEvent) -> bool) {
    let until = Instant::now() + LONG;
    while let Ok(e) = events.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if let ViewerEvent::Failed(why) = &e {
            panic!("waiting for {what}: {why}");
        }
        if is(&e) {
            return;
        }
        assert!(
            !matches!(e, ViewerEvent::Ended),
            "waiting for {what}: the session ended"
        );
    }
    panic!("no {what}");
}

const MOVE: Message = Message::PointerTo { x: 9, y: 9 };

#[test]
fn an_accepted_viewer_sees_the_screen_and_its_input_counts_until_the_host_ends_it() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    let request = rig.asked();
    assert_eq!(request.name, "Desk");
    request.accept(Permissions::ALL);
    wait(
        &seen,
        "opening",
        |e| matches!(e, ViewerEvent::Opened(p) if p.input),
    );
    wait(
        &seen,
        "picture",
        |e| matches!(e, ViewerEvent::Picture(p) if p.width > 0),
    );
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);

    rig.host.end_session();
    viewer.send(MOVE);
    wait(&seen, "end", |e| matches!(e, ViewerEvent::Ended));
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Opened { .. })
    ));
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Closed { problem: None })
    ));
    assert!(
        rig.done.try_recv().is_err(),
        "input after the end must do nothing"
    );
}

#[test]
fn a_viewer_who_may_only_look_cannot_use_the_mouse_and_leaving_frees_the_place() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::LOOK);
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    viewer.send(MOVE);
    let (_second, second_seen) = rig.viewer();
    wait(&second_seen, "refusal while busy", |e| {
        matches!(e, ViewerEvent::Refused)
    });
    drop(viewer);
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Opened { .. })
    ));
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Closed { problem: None })
    ));
    assert!(
        rig.done.try_recv().is_err(),
        "a guest who may only look moved the mouse"
    );
    let (_third, _) = rig.viewer();
    rig.asked();
}

#[test]
fn a_refused_viewer_is_told_and_sees_nothing_and_one_who_leaves_takes_the_question_along() {
    let rig = rig();
    let (_viewer, seen) = rig.viewer();
    drop(rig.asked());
    wait(&seen, "refusal", |e| {
        assert!(!matches!(
            e,
            ViewerEvent::Picture(_) | ViewerEvent::Opened(_)
        ));
        matches!(e, ViewerEvent::Refused)
    });
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Withdrawn)
    ));

    let (viewer, _) = rig.viewer();
    let request = rig.asked();
    drop(viewer);
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Withdrawn)
    ));
    request.accept(Permissions::ALL);
    assert!(rig.events.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn an_untrusted_key_stops_before_the_host_is_asked() {
    let rig = rig();
    let (event, events) = mpsc::channel();
    let me = Arc::new(Identity::generate().unwrap());
    let changed = |_| Err("changed".to_owned());
    let _v = Viewer::connect(
        Target::Address(rig.address),
        me,
        "Desk".into(),
        changed,
        move |e| {
            event.send(e).ok();
        },
    );
    assert!(matches!(events.recv_timeout(LONG), Ok(ViewerEvent::Failed(e)) if e == "changed"));
    assert!(rig.events.recv_timeout(Duration::from_millis(500)).is_err());
}

struct Hub {
    address: ServerAddress,
    folder: std::path::PathBuf,
}

impl Drop for Hub {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

fn hub(name: &str) -> Hub {
    hub_at(name, None)
}

fn hub_at(name: &str, proxy: Option<String>) -> Hub {
    let folder = std::env::temp_dir().join(format!("bloodshare-{name}-{}", std::process::id()));
    let server = Server::open(&folder, None, proxy).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let key = server.key();
    std::thread::spawn(move || server.run(&listener));
    Hub {
        address: ServerAddress { host, key },
        folder,
    }
}

impl Rig {
    fn online(&self, hub: &Hub, near: Option<SocketAddr>) -> (Online, DeviceId) {
        let online = self.host.go_online(hub.address.clone(), near, None);
        match self.events.recv_timeout(LONG).unwrap() {
            HostEvent::Server(Ok(id)) => (online, id),
            HostEvent::Server(Err(e)) => panic!("not online: {e}"),
            _ => panic!("expected an ID"),
        }
    }
}

impl From<DeviceId> for Who {
    fn from(id: DeviceId) -> Self {
        Self::Id(id)
    }
}

/// Also gives the key that the viewer was shown.
fn call(
    server: ServerAddress,
    who: impl Into<Who>,
) -> (Viewer, mpsc::Receiver<ViewerEvent>, mpsc::Receiver<PeerKey>) {
    let who = who.into();
    let (event, events) = mpsc::channel();
    let (show, shown) = mpsc::channel();
    let v = Viewer::connect(
        Target::Server(server, who),
        Arc::new(Identity::generate().unwrap()),
        "Desk".into(),
        move |key| {
            show.send(key).ok();
            Ok(())
        },
        move |e| {
            event.send(e).ok();
        },
    );
    (v, events, shown)
}

#[test]
fn a_call_by_id_goes_through_the_server_when_there_is_no_direct_way() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let (hub, rig) = (hub("relay"), rig());
    let (_online, id) = rig.online(&hub, None);
    let (viewer, seen, shown) = call(hub.address.clone(), id);
    let request = rig.asked();
    assert_eq!(request.address, None);
    assert_eq!(shown.recv().unwrap(), rig.host.shared.me.public());
    request.accept(Permissions::ALL);
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);
    rig.host.end_session();
    wait(&seen, "end", |e| matches!(e, ViewerEvent::Ended));
}

#[test]
fn a_server_at_a_web_host_does_the_same_and_keeps_ids_and_names_when_its_disk_is_emptied() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut hub, rig) = (hub("web"), rig());
    hub.address.host = format!("ws://{}", hub.address.host);
    let (online, id) = rig.online(&hub, Some(rig.address));
    let desk = Alias::parse("web-desk").unwrap();
    online.set_alias(Some(desk.clone())).unwrap();
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Alias(Ok(Some(_))))
    ));
    drop(online);

    // Another server with the same key and an empty folder.
    let folder = hub.folder.join("again");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(hub.folder.join("server.key"), folder.join("server.key")).unwrap();
    let server = Server::open(&folder, None, None).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    hub.address.host = format!("ws://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || server.run(&listener));
    let _online = rig
        .host
        .go_online(hub.address.clone(), None, Some(desk.clone()));
    assert!(matches!(rig.events.recv_timeout(LONG), Ok(HostEvent::Server(Ok(i))) if i == id));
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Alias(Ok(Some(_))))
    ));

    let (viewer, seen, shown) = call(hub.address.clone(), Who::Alias(desk));
    let request = rig.asked();
    assert_eq!(request.address, None);
    assert_eq!(shown.recv().unwrap(), rig.host.shared.me.public());
    request.accept(Permissions::ALL);
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);
    rig.host.end_session();
    wait(&seen, "end", |e| matches!(e, ViewerEvent::Ended));
}

#[test]
fn a_server_at_a_web_host_refuses_a_caller_that_the_host_does_not_name() {
    let mut hub = hub_at("nameless", Some("X-Caller".into()));
    let me = Identity::generate().unwrap();
    assert!(newest(&hub.address, &me).is_err(), "a plain line");
    hub.address.host = format!("ws://{}", hub.address.host);
    let why = newest(&hub.address, &me).unwrap_err();
    assert!(why.contains("500"), "{why}");
}

/// `BLOODSHARE_TEST_SERVER` is the line of a server that runs somewhere.
#[test]
#[ignore = "needs a server"]
fn a_session_goes_through_a_real_server() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let line = std::env::var("BLOODSHARE_TEST_SERVER").unwrap();
    let hub = Hub {
        address: ServerAddress::parse(&line).unwrap(),
        folder: "no such folder".into(),
    };
    let rig = rig();
    let (_online, id) = rig.online(&hub, None);
    let (viewer, seen, shown) = call(hub.address.clone(), id);
    let request = rig.asked();
    assert_eq!(request.address, None);
    assert_eq!(shown.recv().unwrap(), rig.host.shared.me.public());
    request.accept(Permissions::ALL);
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    let sent = std::time::Instant::now();
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);
    println!("a movement took {:?}", sent.elapsed());
    let (mut pictures, since) = (0, std::time::Instant::now());
    while since.elapsed() < Duration::from_secs(5) {
        let event = seen.recv_timeout(Duration::from_secs(5));
        pictures += u32::from(matches!(event, Ok(ViewerEvent::Picture(_))));
    }
    println!("{pictures} pictures in 5 seconds");
    rig.host.end_session();
    wait(&seen, "end", |e| matches!(e, ViewerEvent::Ended));
}

#[test]
fn a_computer_is_called_by_its_name_once_the_server_gave_it_one() {
    let (hub, rig, other) = (hub("alias"), rig(), rig());
    let (online, _) = rig.online(&hub, Some(rig.address));
    let (second, _) = other.online(&hub, None);
    let desk = Alias::parse("Front-Desk").unwrap();
    let answer = |rig: &Rig| match rig.events.recv_timeout(LONG).unwrap() {
        HostEvent::Alias(a) => a,
        _ => panic!("expected a word about the name"),
    };
    let (_v, events, _) = call(hub.address.clone(), Who::Alias(desk.clone()));
    assert!(matches!(
        events.recv_timeout(LONG),
        Ok(ViewerEvent::Failed(_))
    ));
    online.set_alias(Some(desk.clone())).unwrap();
    assert_eq!(answer(&rig), Ok(Some(desk.clone())));
    second.set_alias(Some(desk.clone())).unwrap();
    assert!(answer(&other).is_err(), "it is taken");
    let (_v, _seen, _) = call(hub.address.clone(), Who::Alias(desk.clone()));
    assert_eq!(rig.asked().name, "Desk");
    online.set_alias(None).unwrap();
    while !matches!(
        rig.events.recv_timeout(LONG).unwrap(),
        HostEvent::Alias(Ok(None))
    ) {}
    second.set_alias(Some(desk.clone())).unwrap();
    assert_eq!(answer(&other), Ok(Some(desk)));
}

#[test]
fn the_server_hands_out_a_release_and_none_when_it_has_none() {
    let hub = hub("release");
    let me = Identity::generate().unwrap();
    assert_eq!(newest(&hub.address, &me), Ok(None));
    assert!(fetch_release(&hub.address, &me).is_err());
    let release = Release {
        version: Version(9, 1, 0),
        program: (0..200_000).map(|i| i as u8).collect(),
        library: vec![1; 10],
    };
    std::fs::write(hub.folder.join("release"), release.sign(&[5; 32]).unwrap()).unwrap();
    assert_eq!(newest(&hub.address, &me), Ok(Some(release.version)));
    let file = fetch_release(&hub.address, &me).unwrap();
    let key = ReleaseKey::from_hex(&Release::public_key(&[5; 32])).unwrap();
    assert_eq!(Release::open(&file, &key).unwrap(), release);
}

#[test]
fn a_computer_is_found_in_the_network_unless_it_hides() {
    let rig = rig();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let to = socket.local_addr().unwrap();
    let port = rig.address.port();
    rig.host.be_found(socket, "Desk".into(), port);
    let key = rig.host.shared.me.public();
    let found = nearby::ask(to, None).unwrap();
    let one = Nearby {
        key,
        name: "Desk".into(),
        address: rig.address,
    };
    assert_eq!(found, [one]);
    assert_eq!(nearby::ask(to, Some(key)).unwrap(), [], "that is this one");
    rig.host.set_access(Access {
        hidden: true,
        ..Access::default()
    });
    assert_eq!(nearby::ask(to, None).unwrap(), []);
}

#[test]
fn a_viewer_who_leaves_while_the_server_passes_on_takes_the_question_along() {
    let (hub, rig) = (hub("leave"), rig());
    let (_online, id) = rig.online(&hub, None);
    let (viewer, _seen, _) = call(hub.address.clone(), id);
    let _request = rig.asked();
    drop(viewer);
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Withdrawn)
    ));
}

#[test]
fn a_call_by_id_goes_direct_when_it_can_and_not_to_a_stranger_at_that_address() {
    let (hub, rig, stranger) = (hub("direct"), rig(), self::rig());
    let (online, id) = rig.online(&hub, Some(rig.address));
    let (viewer, _seen, _) = call(hub.address.clone(), id);
    assert!(rig.asked().address.is_some());
    drop((viewer, online));
    while !matches!(rig.events.recv_timeout(LONG), Ok(HostEvent::Withdrawn)) {}

    let (_online, again) = rig.online(&hub, Some(stranger.address));
    assert_eq!(again, id, "an ID stays with its key");
    let (_viewer, _seen, shown) = call(hub.address.clone(), id);
    assert_eq!(rig.asked().address, None);
    assert_eq!(shown.recv().unwrap(), rig.host.shared.me.public());
    assert!(stranger.events.try_recv().is_err());
}

#[test]
fn nobody_is_reached_at_an_unknown_id_or_by_a_false_server_or_after_going_offline() {
    let (hub, rig) = (hub("refuse"), rig());
    let fails = |server: ServerAddress, id| {
        let (_v, events, shown) = call(server, id);
        match events.recv_timeout(LONG) {
            Ok(ViewerEvent::Failed(why)) => println!("{why}"),
            Ok(ViewerEvent::Asking) => panic!("{id} was reached"),
            Ok(_) => panic!("{id} answered"),
            Err(e) => panic!("no word about {id}: {e}"),
        }
        assert!(shown.try_recv().is_err());
    };
    let (online, id) = rig.online(&hub, None);
    let other = if id.number() == 100_000_000 {
        100_000_001
    } else {
        100_000_000
    };
    fails(hub.address.clone(), DeviceId::new(other).unwrap());
    let key = PeerKey([7; 32]);
    fails(
        ServerAddress {
            key,
            ..hub.address.clone()
        },
        id,
    );
    drop(online);
    // Time for the server to see the line close.
    std::thread::sleep(Duration::from_millis(500));
    fails(hub.address.clone(), id);
}

fn unlock(password: &str) -> Message {
    Message::Unlock {
        password: Secret(password.into()),
        code: String::new(),
    }
}

#[test]
fn the_password_opens_with_nobody_there_and_wrong_ones_soon_cost_time() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let friend = Identity::generate().unwrap();
    let mut access = Access {
        unattended: Some(Unattended::new("open sesame now", Permissions::LOOK).unwrap()),
        ..Access::default()
    };
    access.put(friend.public(), "Friend".into(), false);
    rig.host.set_access(access);

    let (viewer, seen) = rig.viewer();
    let _nobody_answers = rig.asked();
    wait(&seen, "offer", |e| {
        matches!(e, ViewerEvent::PasswordOpens { code: false })
    });
    for n in 1..=5 {
        viewer.send(unlock("open sesame"));
        wait(&seen, "refusal", |e| {
            assert!(!matches!(e, ViewerEvent::Opened(_)));
            matches!(e, ViewerEvent::Wrong { wait_s } if (*wait_s > 0) == (n == 5))
        });
    }
    // Too early now, so even the right one does not count.
    viewer.send(unlock("open sesame now"));
    wait(&seen, "refusal", |e| {
        assert!(!matches!(e, ViewerEvent::Opened(_)));
        matches!(e, ViewerEvent::Wrong { wait_s: 1.. })
    });
    drop(viewer);
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Withdrawn)
    ));

    // A computer on the list is not kept out by the stranger's tries.
    let (viewer, seen) = rig.viewer_as(friend);
    let _nobody_answers = rig.asked();
    viewer.send(unlock("open sesame now"));
    wait(
        &seen,
        "opening",
        |e| matches!(e, ViewerEvent::Opened(p) if !p.input),
    );
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    viewer.send(MOVE);
    std::thread::sleep(Duration::from_millis(200));
    assert!(rig.done.try_recv().is_err(), "only looking was allowed");
}

#[test]
fn a_blocked_or_unlisted_computer_is_refused_without_asking_anyone() {
    let rig = rig();
    let foe = Identity::generate().unwrap();
    let mut access = Access::default();
    access.put(foe.public(), "Foe".into(), true);
    rig.host.set_access(access);
    let (_v, seen) = rig.viewer_as(foe);
    wait(&seen, "refusal", |e| matches!(e, ViewerEvent::Refused));
    rig.host.set_access(Access::closed());
    let (_v, seen) = rig.viewer();
    wait(&seen, "refusal", |e| matches!(e, ViewerEvent::Refused));
    assert!(rig.events.try_recv().is_err());
}

#[test]
fn a_password_that_was_not_asked_for_opens_nothing() {
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    let _request = rig.asked();
    viewer.send(unlock(""));
    wait(&seen, "refusal", |e| {
        assert!(!matches!(e, ViewerEvent::Opened(_)));
        matches!(e, ViewerEvent::Wrong { .. })
    });
}

fn next<T>(
    events: &mpsc::Receiver<ViewerEvent>,
    what: &str,
    pick: impl Fn(ViewerEvent) -> Option<T>,
) -> T {
    let until = Instant::now() + LONG;
    while let Ok(e) = events.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if let ViewerEvent::Failed(why) = &e {
            panic!("waiting for {what}: {why}");
        }
        if let Some(t) = pick(e) {
            return t;
        }
    }
    panic!("no {what}");
}

/// How the transfer ended.
fn end_of(events: &mpsc::Receiver<ViewerEvent>, id: u32) -> State {
    next(events, "end of a transfer", |e| match e {
        ViewerEvent::Transfer(t) if t.id == id && t.state != State::Going => Some(t.state),
        _ => None,
    })
}

#[test]
fn files_go_both_ways_whole_and_never_over_another_or_without_permission() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("bloodshare-files-{}", std::process::id()));
    let (here, there) = (root.join("here"), root.join("there"));
    std::fs::create_dir_all(&here).unwrap();
    std::fs::create_dir_all(there.join("sub")).unwrap();
    // More than is under way at once, and no round number.
    let big: Vec<u8> = (0..700_001_u32).map(|i| ((i * 31) >> 3) as u8).collect();
    std::fs::write(there.join("big.bin"), &big).unwrap();
    std::fs::write(here.join("big.bin"), "mine").unwrap();
    std::fs::write(here.join("empty.txt"), "").unwrap();
    let folder = there.to_str().unwrap().to_owned();

    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    let listing = || {
        viewer.send(Message::ListFolder {
            path: folder.clone(),
        });
        next(&seen, "folder", |e| match e {
            ViewerEvent::Folder {
                entries, problem, ..
            } => Some((entries, problem)),
            _ => None,
        })
    };
    let (entries, problem) = listing();
    let names: Vec<_> = entries
        .iter()
        .map(|e| (&*e.name, e.folder, e.size))
        .collect();
    assert_eq!(names[0].0, "sub");
    assert_eq!(names[1], ("big.bin", false, 700_001));
    assert_eq!(problem, None);

    let id = viewer.take(format!("{folder}\\big.bin"), false, here.clone());
    let State::Done(Some(path)) = end_of(&seen, id) else {
        panic!("not taken")
    };
    assert_eq!(path, here.join("big (1).bin"));
    assert!(std::fs::read(&path).unwrap() == big);
    assert_eq!(std::fs::read(here.join("big.bin")).unwrap(), b"mine");

    let id = viewer.leave(path, folder.clone());
    assert_eq!(end_of(&seen, id), State::Done(None));
    assert!(std::fs::read(there.join("big (1).bin")).unwrap() == big);
    let id = viewer.leave(here.join("empty.txt"), folder.clone());
    assert_eq!(end_of(&seen, id), State::Done(None));
    assert_eq!(std::fs::read(there.join("empty.txt")).unwrap(), b"");
    let id = viewer.take(format!("{folder}\\missing"), false, here.clone());
    assert!(matches!(end_of(&seen, id), State::Failed(_)));

    let less = Permissions {
        files: false,
        ..Permissions::ALL
    };
    assert!(rig.host.allow(less));
    wait(
        &seen,
        "less",
        |e| matches!(e, ViewerEvent::Allowed(p) if *p == less),
    );
    let id = viewer.leave(here.join("big.bin"), folder.clone());
    assert!(matches!(end_of(&seen, id), State::Failed(_)));
    let id = viewer.take(format!("{folder}\\big.bin"), false, here.clone());
    assert!(matches!(end_of(&seen, id), State::Failed(_)));
    let (entries, problem) = listing();
    assert!(entries.is_empty() && problem.is_some());
    let count = |p: &std::path::Path| std::fs::read_dir(p).unwrap().count();
    assert_eq!(
        (count(&here), count(&there)),
        (3, 4),
        "nothing half is left"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn copied_files_can_be_pasted_on_the_other_side_if_they_are_not_too_large() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("bloodshare-copied-{}", std::process::id()));
    std::fs::create_dir_all(root.join("Ordner").join("leer")).unwrap();
    std::fs::write(root.join("a.txt"), "one").unwrap();
    std::fs::write(root.join("Ordner").join("b.txt"), vec![7; 300_000]).unwrap();
    let copied = vec![root.join("a.txt"), root.join("Ordner")];
    let check = |paths: &[String]| {
        let [folder, file] = paths else {
            panic!("{paths:?}")
        };
        let folder = std::path::Path::new(folder);
        assert!(folder.ends_with("Ordner") && !folder.starts_with(&root));
        assert!(folder.join("leer").is_dir());
        assert_eq!(std::fs::read(folder.join("b.txt")).unwrap(), [7; 300_000]);
        assert_eq!(std::fs::read(file).unwrap(), b"one");
    };

    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    viewer.offer()(copied.clone());
    assert_eq!(end_of(&seen, PASTE), State::Done(None));
    let Message::PasteFiles { paths } = rig.done.recv_timeout(LONG).unwrap() else {
        panic!("not pasted there")
    };
    check(&paths);

    let offer = rig.offer.lock().unwrap().clone().unwrap();
    offer(copied.clone());
    let paths = next(&seen, "files", |e| match e {
        ViewerEvent::Clipboard(Message::PasteFiles { paths }) => Some(paths),
        _ => None,
    });
    check(&paths);
    assert!(matches!(end_of(&seen, PASTE), State::Done(Some(_))));

    let large = root.join("large.bin");
    let file = std::fs::File::create(&large).unwrap();
    file.set_len(256 * 1024 * 1024 + 1).unwrap();
    drop(file);
    viewer.offer()(vec![large.clone()]);
    assert!(matches!(end_of(&seen, PASTE), State::Failed(why) if why.contains("Files panel")));
    offer(vec![large]);
    wait(
        &seen,
        "notice",
        |e| matches!(e, ViewerEvent::Notice(t) if t.contains("Files panel")),
    );

    let less = Permissions {
        files: false,
        ..Permissions::ALL
    };
    assert!(rig.host.allow(less));
    viewer.offer()(copied);
    assert!(matches!(end_of(&seen, PASTE), State::Failed(_)));
    assert!(rig.done.try_recv().is_err());
    let place = std::path::Path::new(&paths[0]).ancestors().nth(2).unwrap();
    assert!(place.ends_with("Bloodshare clipboard test"));
    std::fs::remove_dir_all(place).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn whole_folders_go_both_ways_and_things_there_can_be_made_and_renamed() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("bloodshare-tree-{}", std::process::id()));
    let (here, there) = (root.join("here"), root.join("there"));
    std::fs::create_dir_all(&here).unwrap();
    std::fs::create_dir_all(there.join("box\\deep\\er")).unwrap();
    std::fs::create_dir_all(there.join("box\\empty")).unwrap();
    // More than go at once.
    for i in 0..30 {
        std::fs::write(there.join(format!("box\\{i}.txt")), i.to_string()).unwrap();
    }
    std::fs::write(there.join("box\\deep\\er\\x.bin"), vec![7; 100_000]).unwrap();
    let folder = there.to_str().unwrap().to_owned();
    let same = |a: &std::path::Path| {
        (0..30)
            .all(|i| std::fs::read_to_string(a.join(format!("{i}.txt"))).unwrap() == i.to_string())
            && std::fs::read(a.join("deep\\er\\x.bin")).unwrap() == vec![7; 100_000]
            && a.join("empty").is_dir()
    };

    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    let id = viewer.take(format!("{folder}\\box"), true, here.clone());
    assert_eq!(end_of(&seen, id), State::Done(Some(here.join("box"))));
    assert!(same(&here.join("box")));

    std::fs::rename(here.join("box"), here.join("back")).unwrap();
    let id = viewer.leave(here.join("back"), folder.clone());
    assert_eq!(end_of(&seen, id), State::Done(None));
    assert!(same(&there.join("back")));
    let id = viewer.take(format!("{folder}\\nothing"), true, here.clone());
    assert!(matches!(end_of(&seen, id), State::Failed(_)));

    let after = |m: Message| {
        viewer.send(m);
        next(&seen, "folder", |e| match e {
            ViewerEvent::Folder {
                path,
                entries,
                problem,
            } => {
                assert_eq!(path, folder);
                let names: Vec<_> = entries.into_iter().map(|e| e.name).collect();
                Some((names, problem.is_some()))
            }
            _ => None,
        })
    };
    let path = |name: &str| format!("{folder}\\{name}");
    let make = |name: &str| Message::MakeFolder {
        path: path(name),
        show: true,
    };
    let rename = |from: &str, to: &str| Message::Rename {
        path: path(from),
        name: to.into(),
    };
    let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(after(make("new")), (names(&["back", "box", "new"]), false));
    assert_eq!(after(make("new")), (names(&["back", "box", "new"]), true));
    let two = names(&["back", "box", "newer"]);
    assert_eq!(after(rename("new", "newer")), (two.clone(), false));
    for (from, to) in [("newer", "box"), ("newer", "..\\out"), ("gone", "a")] {
        assert_eq!(after(rename(from, to)), (two.clone(), true), "{from} {to}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn chat_and_settings_work_and_what_is_taken_away_counts_at_once() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    assert!(!rig.host.allow(Permissions::ALL), "nobody is here");
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    let displays = next(&seen, "displays", |e| match e {
        ViewerEvent::Displays(n) => Some(n),
        _ => None,
    });
    assert!(displays >= 1);
    rig.host.chat("hello".into());
    wait(
        &seen,
        "chat",
        |e| matches!(e, ViewerEvent::Chat(t) if t == "hello"),
    );
    viewer.send(Message::Chat {
        text: "hi\x07\nyou".into(),
    });
    let heard = std::iter::from_fn(|| rig.events.recv_timeout(LONG).ok())
        .find_map(|e| match e {
            HostEvent::Chat(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(heard, "hi\nyou");

    // The picture goes on after each change, and one that does not exist gives the main display.
    for quality in [Quality::Fast, Quality::Sharp] {
        viewer.send(Message::SetQuality { quality });
        for _ in 0..6 {
            wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
        }
    }
    viewer.send(Message::ShowDisplay { index: 200 });
    for _ in 0..6 {
        wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    }
    assert_eq!(
        rig.done.recv_timeout(LONG).unwrap(),
        Message::ShowDisplay { index: 200 }
    );

    let paste = Message::Clipboard { text: "x".into() };
    viewer.send(paste.clone());
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), paste);
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);
    assert!(rig.host.allow(Permissions::LOOK));
    viewer.send(paste);
    viewer.send(MOVE);
    // Said again to the fresh hands, so that they know the display.
    assert_eq!(
        rig.done.recv_timeout(LONG).unwrap(),
        Message::ShowDisplay { index: 200 }
    );
    assert!(rig.done.recv_timeout(Duration::from_millis(500)).is_err());
}

/// Plays a tone too quiet to hear. Run with `--ignored` on a computer with speakers.
#[test]
#[ignore = "needs speakers"]
fn sound_comes_only_when_wanted_and_allowed() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let mut stream = std::net::TcpStream::connect(rig.address).unwrap();
    let me = Identity::generate().unwrap();
    let opened = bloodshare_wire::connect(&mut stream, &me, bloodshare_wire::Purpose::Session);
    let (_, mut sender, mut receiver) = opened.unwrap();
    let name = "Ear".into();
    sender.send(&mut stream, &Message::Ask { name }).unwrap();
    rig.asked().accept(Permissions::ALL);
    let mut speaker = bloodshare_host::Speaker::open().unwrap();
    let tone: Vec<i16> = (0..9600)
        .flat_map(|i| [if i / 48 % 2 == 0 { 8 } else { -8 }; 2])
        .collect();
    let mut count = |set: &dyn Fn(&mut bloodshare_wire::Sender, &mut std::net::TcpStream)| {
        set(&mut sender, &mut stream);
        let (begin, mut sounds) = (Instant::now(), 0);
        while begin.elapsed() < Duration::from_secs(2) {
            if speaker.left().unwrap() < Duration::from_millis(50) {
                speaker.play(&tone).unwrap();
            }
            match receiver.receive(&mut stream).unwrap() {
                Message::Sound { .. } if begin.elapsed() > Duration::from_millis(500) => {
                    sounds += 1;
                }
                Message::Video { .. } => sender.send(&mut stream, &Message::Seen).unwrap(),
                _ => {}
            }
        }
        sounds
    };
    assert_eq!(count(&|_, _| ()), 0, "not wanted");
    let on = |s: &mut bloodshare_wire::Sender, to: &mut std::net::TcpStream| {
        s.send(to, &Message::WantSound { on: true }).unwrap();
    };
    assert!(count(&on) > 20);
    rig.host.allow(Permissions::LOOK);
    assert_eq!(count(&|_, _| ()), 0, "not allowed");
}

#[test]
fn a_tunnel_carries_both_ways_and_needs_permission() {
    use std::io::{Read, Write};
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    // Sends back what it hears, and one word more once the other side has finished.
    let echo = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = echo.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in echo.incoming() {
            let mut s = s.unwrap();
            std::thread::spawn(move || {
                let mut to = s.try_clone().unwrap();
                std::io::copy(&mut s, &mut to).ok();
                to.write_all(b"bye").ok();
            });
        }
    });
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    let tunnel = viewer.tunnel(0, "127.0.0.1".into(), port).unwrap();
    let through = |data: Vec<u8>| {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", tunnel.port)).unwrap();
        s.set_read_timeout(Some(LONG)).unwrap();
        let mut to = s.try_clone().unwrap();
        let writer = std::thread::spawn(move || {
            to.write_all(&data).ok();
            to.shutdown(std::net::Shutdown::Write).ok();
        });
        let mut back = Vec::new();
        let result = s.read_to_end(&mut back);
        writer.join().unwrap();
        result.map(|_| back)
    };
    // More than is under way at once.
    let data: Vec<u8> = (0..1_000_000_u32).map(|i| (i >> 4) as u8).collect();
    let back = through(data.clone()).unwrap();
    assert!(back.len() == data.len() + 3 && back.starts_with(&data) && back.ends_with(b"bye"));

    let nowhere = viewer.tunnel(0, "127.0.0.1".into(), 1).unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", nowhere.port)).unwrap();
    s.set_read_timeout(Some(LONG)).unwrap();
    assert!(!matches!(s.read(&mut [0]), Ok(1..)));

    // One that is open ends as soon as it is no longer allowed.
    let mut s = std::net::TcpStream::connect(("127.0.0.1", tunnel.port)).unwrap();
    s.set_read_timeout(Some(LONG)).unwrap();
    s.write_all(b"x").unwrap();
    assert_eq!(s.read(&mut [0]).unwrap(), 1);
    assert!(rig.host.allow(Permissions::CONTROL));
    assert!(!matches!(s.read(&mut [0]), Ok(1..)));
    assert!(!through(b"hello".to_vec()).is_ok_and(|b| !b.is_empty()));
}

#[test]
fn a_picture_and_a_recording_are_kept_and_the_computer_describes_itself() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = std::env::temp_dir().join(format!("bloodshare-kept-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    let kept = |what| {
        next(&seen, what, |e| match e {
            ViewerEvent::Kept(r) => Some(r.unwrap()),
            _ => None,
        })
    };
    let (png, mp4) = (folder.join("a.png"), folder.join("a.mp4"));
    viewer.save_picture(png.clone());
    assert_eq!(kept("a picture"), png);
    viewer.record(Some(mp4.clone()));
    std::thread::sleep(Duration::from_millis(1500));
    viewer.record(None);
    assert_eq!(kept("a recording"), mp4);
    assert!(
        std::fs::read(&mp4)
            .unwrap()
            .windows(4)
            .any(|w| w == b"moov")
    );
    // Also when the session ends in between.
    let second = folder.join("b.mp4");
    viewer.record(Some(second.clone()));
    std::thread::sleep(Duration::from_millis(1500));
    viewer.send(Message::AskInformation);
    let lines = next(&seen, "information", |e| match e {
        ViewerEvent::Information(l) => Some(l),
        _ => None,
    });
    assert!(lines.len() > 5);
    rig.host.end_session();
    assert_eq!(kept("the last recording"), second);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn locking_drawing_and_hiding_need_their_own_permission() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::ALL);
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    let draw = Message::Draw {
        begins: true,
        x: 1,
        y: 2,
    };
    let all = [
        (draw, 0),
        (Message::SecureAttention, 0),
        (Message::SetPrivacy { on: true }, 7),
        (Message::Lock, 6),
        (Message::Restart, 6),
    ];
    for (m, bit) in &all {
        viewer.send(m.clone());
        assert_eq!(rig.done.recv_timeout(LONG).unwrap(), *m);
        rig.host.allow(Permissions::from_bits(0xFF & !(1 << bit)));
        viewer.send(m.clone());
        // New hands were made, as the old ones may hold something.
        let shown = rig.done.recv_timeout(LONG).unwrap();
        assert_eq!(shown, Message::ShowDisplay { index: 0 });
        assert!(rig.done.recv_timeout(Duration::from_millis(300)).is_err());
        rig.host.allow(Permissions::ALL);
    }
}

#[test]
fn an_expected_computer_comes_in_once_without_a_question() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let me = || Identity::generate().unwrap();
    let friend = me();
    let copy = || Identity::from_parts(friend.private(), &friend.public().0).unwrap();
    let mut closed = Access::closed();
    closed.only_listed = true;
    rig.host.set_access(closed);
    let look = Grant {
        permissions: Permissions::LOOK,
        as_person: false,
    };
    rig.host.expect(friend.public(), look);
    let (_stranger, seen) = rig.viewer();
    wait(&seen, "refusal", |e| matches!(e, ViewerEvent::Refused));
    let (viewer, seen) = rig.viewer_as(copy());
    let look = Permissions::LOOK;
    wait(
        &seen,
        "opening",
        |e| matches!(e, ViewerEvent::Opened(p) if *p == look),
    );
    drop(viewer);
    while !matches!(
        rig.events.recv_timeout(LONG).unwrap(),
        HostEvent::Closed { .. }
    ) {}
    let (_again, seen) = rig.viewer_as(copy());
    wait(&seen, "refusal", |e| matches!(e, ViewerEvent::Refused));
}

#[test]
fn each_side_learns_the_key_that_the_other_shows_in_its_other_part() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let [before, later, viewers] = [1, 2, 3].map(|n| PeerKey([n; 32]));
    rig.host.set_other_key(before);
    let (viewer, seen) = rig.viewer();
    rig.asked().accept(Permissions::LOOK);
    wait(
        &seen,
        "the key",
        |e| matches!(e, ViewerEvent::OtherKey(k) if *k == before),
    );
    rig.host.set_other_key(later);
    wait(
        &seen,
        "the new key",
        |e| matches!(e, ViewerEvent::OtherKey(k) if *k == later),
    );
    viewer.send(Message::SwitchSides { id: None });
    viewer.send(Message::OtherKey { key: viewers });
    viewer.send(Message::SwitchSides { id: Some(7) });
    let mut offers = Vec::new();
    while offers.len() < 2 {
        if let HostEvent::SwitchSides { id, key } = rig.events.recv_timeout(LONG).unwrap() {
            offers.push((id, key));
        }
    }
    assert_eq!(offers, [(None, None), (Some(7), Some(viewers))]);
}

#[test]
fn a_guest_let_in_by_a_person_gets_no_more_rights_than_that_person() {
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let (event, events) = mpsc::channel();
    // The real hands, which must not touch the mouse here.
    let host = Host::for_system(
        Arc::new(Identity::generate().unwrap()),
        Access::default(),
        move |e| {
            event.send(e).ok();
        },
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    host.listen(listener);
    let (_, done) = mpsc::channel();
    let rig = Rig {
        host,
        events,
        done,
        offer: Arc::default(),
        address,
    };
    let (viewer, seen) = rig.viewer();
    rig.asked().grant(Grant {
        permissions: Permissions::ALL,
        as_person: true,
    });
    wait(&seen, "opening", |e| matches!(e, ViewerEvent::Opened(_)));
    viewer.send(Message::SecureAttention);
    wait(
        &seen,
        "a refusal",
        |e| matches!(e, ViewerEvent::Notice(t) if t.contains("administrator")),
    );
    viewer.send(MOVE);
    let hands = || loop {
        if let HostEvent::Hands(m) = rig.events.recv_timeout(LONG).unwrap() {
            return m;
        }
    };
    assert_eq!(hands(), Some(MOVE));
    rig.host.allow(Permissions::LOOK);
    assert_eq!(hands(), None, "what is held is let go");
}

#[test]
fn a_guest_who_never_stops_talking_does_not_keep_the_place() {
    use bloodshare_wire::{Purpose, connect};
    use std::io::Write;
    let _screen = SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rig = rig();
    let mut stream = std::net::TcpStream::connect(rig.address).unwrap();
    let me = Identity::generate().unwrap();
    let (_, mut sender, _receiver) = connect(&mut stream, &me, Purpose::Session).unwrap();
    let ask = Message::Ask {
        name: "Drip".into(),
    };
    sender.send(&mut stream, &ask).unwrap();
    rig.asked().accept(Permissions::LOOK);
    assert!(matches!(
        rig.events.recv_timeout(LONG),
        Ok(HostEvent::Opened { .. })
    ));
    // The beginning of a long packet, of which a byte comes now and then.
    stream.write_all(&[0xFF, 0xFF]).unwrap();
    std::thread::spawn(move || {
        while stream.write_all(&[0]).is_ok() {
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    std::thread::sleep(Duration::from_millis(300));
    rig.host.end_session();
    let closed = rig.events.recv_timeout(Duration::from_secs(5));
    assert!(matches!(closed, Ok(HostEvent::Closed { .. })));
}
