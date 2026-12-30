//! Connections of other programs that go through a session: a program on the viewer's side reaches
//! a port that the controlled computer can reach.

use bloodshare_wire::Message;
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

/// How much of one connection is under way. More would hold up the pictures.
const AHEAD: u64 = 256 * 1024;
const PART: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 64;
const CONNECT: Duration = Duration::from_secs(10);

pub(crate) fn is_about_tunnels(m: &Message) -> bool {
    matches!(
        m,
        Message::TunnelOpen { .. }
            | Message::TunnelOpened { .. }
            | Message::TunnelPart { .. }
            | Message::TunnelGot { .. }
            | Message::TunnelClose { .. }
    )
}

struct Pipe {
    stream: Arc<TcpStream>,
    /// Bytes for the program. Gone once the other side has no more.
    write: Option<mpsc::Sender<Vec<u8>>>,
    /// What came for the program, and how much of it the program has.
    came: u64,
    written: Arc<Flow>,
    /// How much the other side has of what went there.
    got: Arc<Flow>,
}

/// A count that grows, and wakes who waits for that. `None` when it is over.
struct Flow(Mutex<Option<u64>>, Condvar);

impl Flow {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(Some(0)), Condvar::new()))
    }

    /// What is over stays over.
    fn set(&self, to: Option<u64>) {
        let mut now = lock(&self.0);
        if now.is_some() {
            *now = to;
        }
        drop(now);
        self.1.notify_all();
    }

    fn is_over(&self) -> bool {
        lock(&self.0).is_none()
    }

    fn now(&self) -> u64 {
        lock(&self.0).unwrap_or(0)
    }

    /// Waits until less than [`AHEAD`] is under way. `false` when it is over.
    fn wait_for_room(&self, sent: u64) -> bool {
        let full = |got: &mut Option<u64>| got.is_some_and(|g| sent.saturating_sub(g) >= AHEAD);
        let guard = lock(&self.0);
        let guard = self.1.wait_while(guard, full);
        guard.unwrap_or_else(PoisonError::into_inner).is_some()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// All connections of one session, on either side.
pub(crate) struct Tunnels {
    tell: mpsc::Sender<Message>,
    /// `None` once the session is over.
    pipes: Mutex<Option<HashMap<u32, Pipe>>>,
    /// Accepted here, while the other side connects.
    waiting: Mutex<HashMap<u32, TcpStream>>,
    opening: Mutex<usize>,
    next: AtomicU32,
}

impl Tunnels {
    pub(crate) fn new(tell: mpsc::Sender<Message>) -> Arc<Self> {
        Arc::new(Self {
            tell,
            pipes: Mutex::new(Some(HashMap::new())),
            waiting: Mutex::default(),
            opening: Mutex::new(0),
            next: AtomicU32::new(0),
        })
    }

    fn say(&self, message: Message) {
        self.tell.send(message).ok();
    }

    fn close(&self, id: u32, why: &str) {
        let why = why.to_owned();
        self.say(Message::TunnelClose { id, why });
    }

    /// Ends what is open now. With `for_good`, nothing opens any more.
    pub(crate) fn end(&self, for_good: bool) {
        let mut pipes = lock(&self.pipes);
        for p in pipes.iter().flat_map(HashMap::values) {
            p.got.set(None);
            p.stream.shutdown(Shutdown::Both).ok();
        }
        if for_good {
            *pipes = None;
        } else if let Some(p) = &mut *pipes {
            p.clear();
        }
        lock(&self.waiting).clear();
    }

    /// On the controlled computer.
    pub(crate) fn open(self: &Arc<Self>, id: u32, host: String, port: u16) {
        let count = lock(&self.pipes).as_ref().map_or(0, HashMap::len);
        let mut opening = lock(&self.opening);
        if count + *opening >= MAX_CONNECTIONS {
            return self.close(id, "Too many connections at once.");
        }
        *opening += 1;
        drop(opening);
        let me = self.clone();
        thread::spawn(move || {
            let connected = reach(&host, port);
            *lock(&me.opening) -= 1;
            match connected {
                Ok(stream) => {
                    if me.join(id, stream, true).is_none() {
                        me.close(id, "This number is taken.");
                    }
                }
                Err(e) => me.close(id, &format!("{host}:{port} cannot be reached: {e}")),
            }
        });
    }

    /// Lets the bytes flow. `None` when the session is over or the number is taken.
    fn join(self: &Arc<Self>, id: u32, stream: TcpStream, tell: bool) -> Option<()> {
        stream.set_nodelay(true).ok();
        let stream = Arc::new(stream);
        let (write, bytes) = mpsc::channel::<Vec<u8>>();
        let (got, written) = (Flow::new(), Flow::new());
        {
            let mut pipes = lock(&self.pipes);
            let pipes = pipes.as_mut()?;
            if pipes.contains_key(&id) {
                return None;
            }
            let pipe = Pipe {
                stream: stream.clone(),
                write: Some(write),
                came: 0,
                written: written.clone(),
                got: got.clone(),
            };
            pipes.insert(id, pipe);
        }
        if tell {
            self.say(Message::TunnelOpened { id });
        }
        let (me, to) = (self.clone(), stream.clone());
        let writer = thread::spawn(move || {
            let mut count = 0;
            let mut broken = false;
            for b in bytes {
                count += b.len() as u64;
                // A program that left still gets its bytes counted, or the other side would wait.
                broken = broken || (&*to).write_all(&b).is_err();
                written.set(Some(count));
                me.say(Message::TunnelGot { id, bytes: count });
            }
            to.shutdown(Shutdown::Write).ok();
        });
        let me = self.clone();
        thread::spawn(move || {
            let mut sent = 0;
            let mut data = vec![0; PART];
            while got.wait_for_room(sent) {
                match (&*stream).read(&mut data) {
                    Ok(0) | Err(_) => break,
                    // Windows can still give what came after the connection was shut.
                    Ok(_) if got.is_over() => break,
                    Ok(n) => {
                        sent += n as u64;
                        let data = data[..n].to_vec();
                        me.say(Message::TunnelPart { id, data });
                    }
                }
            }
            me.close(id, "");
            // The other way may still have something to say.
            writer.join().ok();
            if let Some(p) = &mut *lock(&me.pipes) {
                p.remove(&id);
            }
        });
        Some(())
    }

    /// All but `TunnelOpen`, which only the controlled computer obeys.
    pub(crate) fn hear(self: &Arc<Self>, message: Message) {
        match message {
            Message::TunnelOpened { id } => {
                let waiting = lock(&self.waiting).remove(&id);
                if let Some(s) = waiting {
                    self.join(id, s, false);
                }
            }
            Message::TunnelPart { id, data } => {
                let mut pipes = lock(&self.pipes);
                let Some(p) = pipes.as_mut().and_then(|p| p.get_mut(&id)) else {
                    return;
                };
                p.came += data.len() as u64;
                // Twice what an honest other side has under way.
                if p.came - p.written.now() > 2 * AHEAD {
                    p.write = None;
                    p.stream.shutdown(Shutdown::Both).ok();
                } else if let Some(w) = &p.write {
                    w.send(data).ok();
                }
            }
            Message::TunnelGot { id, bytes } => {
                if let Some(p) = lock(&self.pipes).as_ref().and_then(|p| p.get(&id)) {
                    p.got.set(Some(bytes));
                }
            }
            Message::TunnelClose { id, .. } => {
                // Dropping a connection that never opened tells the program here.
                lock(&self.waiting).remove(&id);
                if let Some(p) = lock(&self.pipes).as_mut().and_then(|p| p.get_mut(&id)) {
                    p.write = None;
                }
            }
            _ => {}
        }
    }

    /// On the viewer's side: takes connections to `port` on this computer only, and leads them to
    /// `to` and `to_port` as the other computer sees them. Port 0 takes a free one.
    pub(crate) fn listen(
        self: &Arc<Self>,
        port: u16,
        to: String,
        to_port: u16,
    ) -> std::io::Result<Tunnel> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (me, stopped) = (self.clone(), stop.clone());
        thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) && lock(&me.pipes).is_some() {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let id = me.next.fetch_add(1, Ordering::Relaxed);
                        lock(&me.waiting).insert(id, stream);
                        me.say(Message::TunnelOpen {
                            id,
                            host: to.clone(),
                            port: to_port,
                        });
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(30));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
        });
        Ok(Tunnel { port, stop })
    }
}

fn reach(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let mut last = ErrorKind::NotFound.into();
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Takes new connections until it is dropped. Those that are open go on.
pub struct Tunnel {
    /// Where programs on this computer connect to.
    pub port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
