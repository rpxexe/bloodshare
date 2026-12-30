//! Both sides on this computer. They look at the real screen, and never touch the real mouse or
//! keyboard: what a guest does is only noted.

use super::*;
use bloodshare_server::Server;
use bloodshare_wire::{DeviceId, Identity, Message, PeerKey, Permissions, Secret, ServerAddress};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Windows lets a program take the picture of a display only once at a time.
static SCREEN: Mutex<()> = Mutex::new(());
const LONG: Duration = Duration::from_secs(10);

struct Rig {
    host: Host,
    events: mpsc::Receiver<HostEvent>,
    done: mpsc::Receiver<Message>,
    address: SocketAddr,
}

fn rig() -> Rig {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (event, events) = mpsc::channel();
    let (did, done) = mpsc::channel();
    let host = Host::with(
        Arc::new(Identity::generate().unwrap()),
        Access::default(),
        Arc::new(move |e| {
            event.send(e).ok();
        }),
        Arc::new(move || {
            let did = did.clone();
            Box::new(move |m| {
                did.send(m.clone()).ok();
            })
        }),
    );
    host.listen(listener);
    Rig {
        host,
        events,
        done,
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
    request.accept(Permissions { input: true });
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
    rig.asked().accept(Permissions { input: false });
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
    request.accept(Permissions { input: true });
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
    let folder = std::env::temp_dir().join(format!("bloodshare-{name}-{}", std::process::id()));
    let server = Server::open(&folder).unwrap();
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
        let online = self.host.go_online(hub.address.clone(), near);
        match self.events.recv_timeout(LONG).unwrap() {
            HostEvent::Server(Ok(id)) => (online, id),
            HostEvent::Server(Err(e)) => panic!("not online: {e}"),
            _ => panic!("expected an ID"),
        }
    }
}

/// Also gives the key that the viewer was shown.
fn call(
    server: ServerAddress,
    id: DeviceId,
) -> (Viewer, mpsc::Receiver<ViewerEvent>, mpsc::Receiver<PeerKey>) {
    let (event, events) = mpsc::channel();
    let (show, shown) = mpsc::channel();
    let v = Viewer::connect(
        Target::Id(server, id),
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
    request.accept(Permissions { input: true });
    wait(&seen, "picture", |e| matches!(e, ViewerEvent::Picture(_)));
    viewer.send(MOVE);
    assert_eq!(rig.done.recv_timeout(LONG).unwrap(), MOVE);
    rig.host.end_session();
    wait(&seen, "end", |e| matches!(e, ViewerEvent::Ended));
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
        unattended: Some(Unattended::new("open sesame now", false).unwrap()),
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
