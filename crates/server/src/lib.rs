//! Gives computers their IDs, finds them for each other, and passes bytes on when there is no
//! direct way between them. What it passes on is encrypted between the two computers.
//!
//! shortcut: one thread for each open line, at most 4096. Upgrade to asynchronous I/O when one
//! server is to hold more computers than that.

mod limits;
mod registry;
mod relay;

use bloodshare_wire::{
    DeviceId, Error, FromServer, Identity, MAX_RELEASE, PATIENCE, PeerKey, Purpose, Receiver,
    Release, Sender, Ticket, ToServer, Until, accept, web,
};
use limits::{Limits, Place, network};
use registry::{Aliases, Registry};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

/// No message to the server comes near this.
const SHORT: usize = 256;
/// How much of a release goes into one message.
const PART: u64 = 32 * 1024;
/// Computers say something every 25 seconds.
const SILENCE: Duration = Duration::from_secs(70);
/// A line needs little: its buffers are on the heap.
const STACK: usize = 256 * 1024;

/// Every change under these locks is a single step, so they stay whole when a thread panicked.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Server {
    me: Identity,
    registry: Mutex<Registry>,
    aliases: Mutex<Aliases>,
    /// The newest Bloodshare, for those who have an older one. It may be missing.
    release: PathBuf,
    online: Mutex<HashMap<DeviceId, Computer>>,
    calls: Mutex<HashMap<Ticket, Call>>,
    limits: Arc<Limits>,
    lines: AtomicU64,
    proxy: Option<String>,
}

#[derive(Clone)]
struct Computer {
    key: PeerKey,
    line: Arc<Line>,
    /// Tells this line from a later one of the same computer.
    number: u64,
    seen: IpAddr,
    near: Option<SocketAddr>,
}

struct Line {
    stream: TcpStream,
    sender: Mutex<Sender>,
}

impl Line {
    fn say(&self, message: &FromServer) -> Result<(), Error> {
        lock(&self.sender).send(&mut &self.stream, message)
    }
}

/// Someone waits for `key` to pick up.
struct Call {
    key: PeerKey,
    picked_up: mpsc::Sender<PickedUp>,
}

struct PickedUp {
    stream: TcpStream,
    sender: Sender,
    _place: Place,
}

/// A computer that just connected, and has shown its key.
struct Caller {
    stream: TcpStream,
    key: PeerKey,
    sender: Sender,
    receiver: Receiver,
    seen: IpAddr,
    place: Place,
}

/// Whether two computers can be told each other's inner address: when both come out of the same
/// router, or when both stand beside this server in one private network.
fn same_network(a: IpAddr, b: IpAddr) -> bool {
    network(a) == network(b) || is_private(a) && is_private(b)
}

fn is_private(a: IpAddr) -> bool {
    match a.to_canonical() {
        IpAddr::V4(a) => {
            // 100.64.0.0/10, where Tailscale has its addresses.
            let [first, second, ..] = a.octets();
            let shared = first == 100 && second & 0xC0 == 64;
            shared || a.is_private() || a.is_loopback() || a.is_link_local()
        }
        IpAddr::V6(a) => a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local(),
    }
}

impl Server {
    /// Reads or makes the server's key and list of IDs in `folder`. `me` is the key when it is
    /// not kept there.
    ///
    /// `proxy` is for a server at a web host, where every line comes from that host: the header
    /// that names the real caller. The host must not let callers set it themselves.
    pub fn open(
        folder: &Path,
        me: Option<Identity>,
        proxy: Option<String>,
    ) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let me = match me {
            Some(me) => me,
            None => registry::identity(&folder.join("server.key"))?,
        };
        Ok(Arc::new(Self {
            registry: Mutex::new(Registry::open(&folder.join("ids.txt"), me.private())?),
            me,
            aliases: Mutex::new(Aliases::open(&folder.join("aliases.txt"))?),
            release: folder.join("release"),
            online: Mutex::default(),
            calls: Mutex::default(),
            limits: Arc::default(),
            lines: AtomicU64::new(0),
            proxy,
        }))
    }

    pub fn key(&self) -> PeerKey {
        self.me.public()
    }

    /// Serves for as long as the program runs.
    pub fn run(self: &Arc<Self>, listener: &TcpListener) {
        loop {
            let Ok((stream, from)) = listener.accept() else {
                // Out of handles, say. Trying again at once would only burn the processor.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            let Some(mut place) = self.limits.open() else {
                continue;
            };
            // At a web host the caller is known only from what it says first.
            if self.proxy.is_none() && !place.belongs_to(from.ip()) {
                continue;
            }
            let server = self.clone();
            // A thread that cannot start costs this line and not the server.
            thread::Builder::new()
                .stack_size(STACK)
                .spawn(move || {
                    // How a line failed is of use only to the other end, which sees it close.
                    let _ = server.serve(stream, from.ip(), place);
                })
                .ok();
        }
    }

    fn serve(
        &self,
        mut stream: TcpStream,
        mut seen: IpAddr,
        mut place: Place,
    ) -> Result<(), Error> {
        stream.set_nodelay(true)?;
        if web::is_web(&stream)? {
            let Some((inside, caller)) = web::answer(stream, self.proxy.as_deref())? else {
                return Ok(());
            };
            stream = inside;
            if let Some(caller) = caller {
                seen = caller;
                if !place.belongs_to(caller) {
                    return Ok(());
                }
            }
        } else if self.proxy.is_some() {
            return Err(Error::Malformed);
        }
        let mut limited = Until::patient(&stream);
        let (key, sender, mut receiver) = accept(&mut limited, &self.me, Purpose::Server)?;
        let first = receiver.receive_up_to(SHORT, &mut limited)?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let caller = Caller {
            stream,
            key,
            sender,
            receiver,
            seen,
            place,
        };
        match first {
            ToServer::Online { near } => self.online(caller, near),
            ToServer::Call { id } => self.call(caller, |_| Some(id)),
            ToServer::CallAlias { alias } => self.call(caller, |s| lock(&s.aliases).id(&alias)),
            ToServer::AskRelease => self.hand_out(caller),
            ToServer::Take { ticket } => self.take(caller, ticket),
            ToServer::Ping | ToServer::Relay | ToServer::SetAlias { .. } | ToServer::GetRelease => {
                Err(Error::Malformed)
            }
        }
    }

    fn online(&self, mut c: Caller, near: Option<SocketAddr>) -> Result<(), Error> {
        let known = lock(&self.registry).id(c.key);
        let id = match known {
            Some(id) => id,
            None if c.place.may_get_id() => {
                let mut registry = lock(&self.registry);
                // Another line of the same computer may have been faster.
                match registry.id(c.key) {
                    Some(id) => id,
                    None => registry
                        .add(c.key)
                        .inspect_err(|e| eprintln!("an ID cannot be saved: {e}"))?,
                }
            }
            None => return c.sender.send(&mut &c.stream, &FromServer::TooMany),
        };
        let line = Arc::new(Line {
            stream: c.stream,
            sender: Mutex::new(c.sender),
        });
        line.say(&FromServer::Id(id))?;
        let number = self.lines.fetch_add(1, Ordering::Relaxed);
        let computer = Computer {
            key: c.key,
            line: line.clone(),
            number,
            seen: c.seen,
            // Callers connect there, so it must not lead them out of their own network.
            near: near.filter(|a| is_private(a.ip())),
        };
        let old = lock(&self.online).insert(id, computer);
        if let Some(old) = old {
            old.line.stream.shutdown(Shutdown::Both).ok();
        }
        let ended = self.keep(&line, &mut c.receiver, id, &c.place);
        let mut online = lock(&self.online);
        if online.get(&id).is_some_and(|o| o.number == number) {
            online.remove(&id);
        }
        ended
    }

    fn keep(
        &self,
        line: &Line,
        receiver: &mut Receiver,
        id: DeviceId,
        place: &Place,
    ) -> Result<(), Error> {
        line.stream.set_read_timeout(Some(SILENCE))?;
        loop {
            match receiver.receive_up_to(SHORT, &mut &line.stream)? {
                ToServer::Ping => line.say(&FromServer::Pong)?,
                // It tells whether a name is taken, so it counts as a call.
                ToServer::SetAlias { .. } if !place.may_call() => line.say(&FromServer::TooMany)?,
                ToServer::SetAlias { alias } => {
                    let set = lock(&self.aliases)
                        .set(id, alias)
                        .inspect_err(|e| eprintln!("an alias cannot be saved: {e}"))?;
                    line.say(&FromServer::AliasSet(set))?;
                }
                _ => return Err(Error::Malformed),
            }
        }
    }

    fn call(&self, mut c: Caller, id: impl FnOnce(&Self) -> Option<DeviceId>) -> Result<(), Error> {
        if !c.place.may_call() {
            return c.sender.send(&mut &c.stream, &FromServer::TooMany);
        }
        let id = id(self);
        let Some(other) = id.and_then(|id| lock(&self.online).get(&id).cloned()) else {
            return c.sender.send(&mut &c.stream, &FromServer::Unavailable);
        };
        let found = FromServer::Found {
            key: other.key.0,
            near: other.near.filter(|_| same_network(c.seen, other.seen)),
        };
        c.sender.send(&mut &c.stream, &found)?;
        let mut limited = Until::patient(&c.stream);
        let ToServer::Relay = c.receiver.receive_up_to(SHORT, &mut limited)? else {
            return Err(Error::Malformed);
        };
        let Some(mut host) = self.ring(&other) else {
            return c.sender.send(&mut &c.stream, &FromServer::Unavailable);
        };
        host.sender.send(&mut &host.stream, &FromServer::Joined)?;
        c.sender.send(&mut &c.stream, &FromServer::Joined)?;
        relay::pass_on(&c.stream, &host.stream);
        Ok(())
    }

    /// Tells which version there is, and sends it to those who want it. It is read each time, so
    /// that the owner can replace it while the server runs.
    fn hand_out(&self, mut c: Caller) -> Result<(), Error> {
        if !c.place.may_call() {
            return c.sender.send(&mut &c.stream, &FromServer::TooMany);
        }
        let found = File::open(&self.release).ok().and_then(|mut file| {
            let size = file.metadata().ok()?.len();
            let mut head = [0; 128];
            let n = file.read(&mut head).ok()?;
            file.rewind().ok()?;
            let version = Release::claimed_version(&head[..n])?;
            let fits = size <= MAX_RELEASE as u64;
            Some((file, version, fits.then_some(size as u32)?))
        });
        let Some((file, version, size)) = found else {
            return c.sender.send(&mut &c.stream, &FromServer::Unavailable);
        };
        let release = FromServer::Release { version, size };
        c.sender.send(&mut &c.stream, &release)?;
        let mut limited = Until::patient(&c.stream);
        let ToServer::GetRelease = c.receiver.receive_up_to(SHORT, &mut limited)? else {
            return Err(Error::Malformed);
        };
        if !c.place.may_download() {
            return c.sender.send(&mut &c.stream, &FromServer::TooMany);
        }
        let mut rest = file.take(size.into());
        loop {
            let mut data = Vec::new();
            if (&mut rest).take(PART).read_to_end(&mut data)? == 0 {
                return Ok(());
            }
            let part = FromServer::ReleasePart { data };
            c.sender.send(&mut &c.stream, &part)?;
        }
    }

    /// Asks a computer to pick up, and waits for it.
    fn ring(&self, other: &Computer) -> Option<PickedUp> {
        let mut ticket = Ticket::default();
        getrandom::fill(&mut ticket).ok()?;
        let (picked_up, waiting) = mpsc::channel();
        let call = Call {
            key: other.key,
            picked_up,
        };
        lock(&self.calls).insert(ticket, call);
        let rung = other.line.say(&FromServer::Incoming { ticket });
        let host = rung.ok().and_then(|()| waiting.recv_timeout(PATIENCE).ok());
        lock(&self.calls).remove(&ticket);
        host
    }

    fn take(&self, c: Caller, ticket: Ticket) -> Result<(), Error> {
        let mut calls = lock(&self.calls);
        if calls.get(&ticket).is_none_or(|call| call.key != c.key) {
            return Err(Error::Malformed);
        }
        if let Some(call) = calls.remove(&ticket) {
            call.picked_up
                .send(PickedUp {
                    stream: c.stream,
                    sender: c.sender,
                    _place: c.place,
                })
                .ok();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computers_of_one_tailscale_network_may_know_their_inner_addresses() {
        let same = |a: &str, b: &str| same_network(a.parse().unwrap(), b.parse().unwrap());
        assert!(same("100.64.0.5", "100.100.1.2"));
        assert!(same("192.168.1.2", "100.64.0.1") && same("8.8.8.8", "8.8.8.8"));
        assert!(same("2001:db8::1", "2001:db8::2") && !same("2001:db8::1", "2001:db8:1::1"));
        assert!(!same("100.63.0.1", "100.128.0.1") && !same("8.8.8.8", "100.64.0.1"));
    }
}
