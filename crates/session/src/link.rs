//! The way through the server: being found there, and finding others.

use crate::host::{Host, HostEvent, Shared};
use bloodshare_wire::{
    DeviceId, Error, FromServer, Identity, Opened, PATIENCE, PeerKey, Purpose, ServerAddress,
    Ticket, ToServer, Until, connect,
};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

/// The server gives up on a computer after 70 seconds without a word.
const PING: Duration = Duration::from_secs(25);
const SILENCE: Duration = Duration::from_secs(60);
/// In one network a connection opens in milliseconds or not at all.
const NEAR: Duration = Duration::from_millis(1500);
const FIRST_WAIT: Duration = Duration::from_secs(2);
const LAST_WAIT: Duration = Duration::from_secs(60);

/// The connection that a thread is waiting on, so that another thread can end the wait. `Err`
/// once it was closed, so that a connection that opens later closes at once.
///
/// Shared and not `try_clone`d: Windows can take a copy of a fresh connection for one that is not
/// connected, and then `shutdown` does nothing.
#[derive(Clone)]
pub(crate) struct Place(Arc<Mutex<Held>>);

type Held = Result<Option<Arc<TcpStream>>, ()>;

/// An open connection and the channel on it.
type Way = (Arc<TcpStream>, Opened);

impl Default for Place {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Ok(None))))
    }
}

impl Place {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `false` when it was closed already.
    pub(crate) fn hold(&self, stream: &Arc<TcpStream>) -> bool {
        let mut place = self.lock();
        let open = place.is_ok();
        if open {
            *place = Ok(Some(stream.clone()));
        }
        open
    }

    /// From now on [`Self::close`] leaves the connection alone. `false` when it was closed already.
    pub(crate) fn release(&self) -> bool {
        let mut place = self.lock();
        let open = place.is_ok();
        if open {
            *place = Ok(None);
        }
        open
    }

    pub(crate) fn close(&self) {
        let mut place = self.lock();
        if let Ok(Some(s)) = &*place {
            s.shutdown(Shutdown::Both).ok();
        }
        *place = Err(());
    }

    fn is_closed(&self) -> bool {
        self.lock().is_err()
    }
}

/// Opens a line to the server, and makes sure that it is the right one. `None` when `place` was
/// closed.
fn dial(server: &ServerAddress, me: &Identity, place: &Place) -> Result<Option<Way>, String> {
    let host = &server.host;
    let failed = |e: std::io::Error| format!("The server {host} does not answer: {e}");
    let mut last = std::io::ErrorKind::NotFound.into();
    let mut open = None;
    for address in host.to_socket_addrs().map_err(failed)? {
        match TcpStream::connect_timeout(&address, PATIENCE) {
            Ok(s) => {
                open = Some(s);
                break;
            }
            Err(e) => last = e,
        }
    }
    let stream = Arc::new(open.ok_or(last).map_err(failed)?);
    stream.set_nodelay(true).map_err(failed)?;
    if !place.hold(&stream) {
        return Ok(None);
    }
    let opened = connect(&mut Until::patient(&stream), me, Purpose::Server)
        .map_err(|e| format!("The server {host} cannot be used: {e}"))?;
    if opened.0 != server.key {
        return Err(format!(
            "The server {host} does not have the key you were given for it, so nothing was sent."
        ));
    }
    Ok(Some((stream, opened)))
}

const TOO_MANY: &str = "Too many tries from this network. Wait a few minutes.";

/// Opens a channel to the computer with this ID: directly if it is in the same network, and
/// through the server if not. `None` when `place` was closed.
pub(crate) fn find(
    server: &ServerAddress,
    me: &Identity,
    id: DeviceId,
    place: &Place,
) -> Result<Option<Way>, String> {
    let words = |e: Error| e.to_string();
    let away = || format!("{id} is not online.");
    let Some((stream, (_, mut sender, mut receiver))) = dial(server, me, place)? else {
        return Ok(None);
    };
    let mut limited = Until::patient(&stream);
    sender
        .send(&mut limited, &ToServer::Call { id })
        .map_err(words)?;
    let (key, near) = match receiver.receive(&mut limited).map_err(words)? {
        FromServer::Found { key, near } => (PeerKey(key), near),
        FromServer::Unavailable => return Err(away()),
        FromServer::TooMany => return Err(TOO_MANY.into()),
        _ => return Err(Error::Malformed.to_string()),
    };

    if let Some((direct, opened)) = near.and_then(|a| connect_near(a, me)) {
        // Another computer can have that address in this network.
        if opened.0 == key {
            return Ok(place.hold(&direct).then_some((direct, opened)));
        }
    }

    sender
        .send(&mut Until::patient(&stream), &ToServer::Relay)
        .map_err(words)?;
    // The server itself waits that long for the other computer.
    let mut limited = Until(&stream, std::time::Instant::now() + 2 * PATIENCE);
    match receiver.receive(&mut limited).map_err(words)? {
        FromServer::Joined => {}
        FromServer::Unavailable => return Err(away()),
        _ => return Err(Error::Malformed.to_string()),
    }
    let opened = connect(&mut Until::patient(&stream), me, Purpose::Session).map_err(words)?;
    if opened.0 != key {
        return Err("Another computer answered than the one that was called.".into());
    }
    Ok(Some((stream, opened)))
}

fn connect_near(address: SocketAddr, me: &Identity) -> Option<Way> {
    let stream = Arc::new(TcpStream::connect_timeout(&address, NEAR).ok()?);
    stream.set_nodelay(true).ok()?;
    let mut limited = Until(&stream, std::time::Instant::now() + 2 * NEAR);
    let opened = connect(&mut limited, me, Purpose::Session).ok()?;
    Some((stream, opened))
}

/// Keeps this computer reachable through the server. Dropping it goes offline.
pub struct Online(Place);

impl Drop for Online {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl Host {
    /// `near` is where this computer listens in its own network. News comes as
    /// [`HostEvent::Server`].
    pub fn go_online(&self, server: ServerAddress, near: Option<SocketAddr>) -> Online {
        let place = Place::default();
        let (shared, here) = (self.shared.clone(), place.clone());
        std::thread::spawn(move || {
            let mut wait = FIRST_WAIT;
            loop {
                let mut was_online = false;
                let ended = stay(&shared, &server, near, &here, &mut was_online);
                if here.is_closed() {
                    return;
                }
                (shared.events)(HostEvent::Server(Err(ended)));
                if was_online {
                    wait = FIRST_WAIT;
                }
                std::thread::sleep(wait);
                if here.is_closed() {
                    return;
                }
                wait = (2 * wait).min(LAST_WAIT);
            }
        });
        Online(place)
    }
}

/// Returns why the line ended.
fn stay(
    shared: &Arc<Shared>,
    server: &ServerAddress,
    near: Option<SocketAddr>,
    place: &Place,
    was_online: &mut bool,
) -> String {
    let mut run = || -> Result<(), String> {
        let words = |e: Error| format!("The line to the server broke: {e}");
        let Some((stream, (_, mut sender, mut receiver))) = dial(server, &shared.me, place)? else {
            return Ok(());
        };
        let mut limited = Until::patient(&stream);
        sender
            .send(&mut limited, &ToServer::Online { near })
            .map_err(words)?;
        match receiver.receive(&mut limited).map_err(words)? {
            FromServer::Id(id) => (shared.events)(HostEvent::Server(Ok(id))),
            FromServer::TooMany => return Err(TOO_MANY.into()),
            _ => return Err(Error::Malformed.to_string()),
        }
        *was_online = true;
        stream
            .set_read_timeout(Some(SILENCE))
            .and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
            .map_err(|e| e.to_string())?;
        std::thread::scope(|scope| {
            let (stop, stopped) = mpsc::channel::<()>();
            let stream = &*stream;
            scope.spawn(move || {
                while stopped.recv_timeout(PING) == Err(mpsc::RecvTimeoutError::Timeout) {
                    // The loop below notices a line that broke.
                    sender.send(&mut &*stream, &ToServer::Ping).ok();
                }
            });
            // Dropped at the end of the loop below, however it ends.
            let _stop = stop;
            loop {
                match receiver.receive(&mut &*stream).map_err(words)? {
                    FromServer::Pong => {}
                    FromServer::Incoming { ticket } => {
                        let (server, me) = (server.clone(), shared.me.clone());
                        shared.serve(move || Ok((pick_up(&server, &me, ticket)?, None)));
                    }
                    _ => return Err(Error::Malformed.to_string()),
                }
            }
        })
    };
    run().err().unwrap_or_default()
}

fn pick_up(
    server: &ServerAddress,
    me: &Identity,
    ticket: Ticket,
) -> Result<Arc<TcpStream>, String> {
    let words = |e: Error| e.to_string();
    let dialled = dial(server, me, &Place::default())?;
    let (stream, (_, mut sender, mut receiver)) = dialled.ok_or("closed")?;
    let mut limited = Until::patient(&stream);
    sender
        .send(&mut limited, &ToServer::Take { ticket })
        .map_err(words)?;
    match receiver.receive(&mut limited).map_err(words)? {
        FromServer::Joined => Ok(stream),
        _ => Err(Error::Malformed.to_string()),
    }
}
