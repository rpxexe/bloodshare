//! The same bytes inside WebSocket messages, for a server that a web host only lets speak HTTP.
//!
//! The rest of the program keeps a plain connection: its other end is in this process, where two
//! threads pack and unpack what goes over it. Those bytes are encrypted already, so nothing here
//! has to keep them secret.
//!
//! shortcut: two threads and two more sockets for each line. Upgrade when one web server is to
//! hold more than some hundred computers.

use crate::{PATIENCE, Until};
use std::io::{self, Empty, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use tungstenite::handshake::derive_accept_key;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

/// What goes into one message.
const PART: usize = 32 * 1024;
/// The longest message that is taken.
const MOST: usize = 1024 * 1024;
/// The longest request that opens a line.
const HEAD: usize = 16 * 1024;

/// Reads from one place and writes to another, whole pieces at a time, so that what two threads
/// write never mixes.
struct Halves<R, W>(R, Arc<Mutex<W>>);

impl<R: Read, W> Read for Halves<R, W> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.0.read(to)
    }
}

impl<R, W: Write> Write for Halves<R, W> {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        let mut to = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        to.write_all(from)?;
        Ok(from.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut to = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        to.flush()
    }
}

fn wrong(why: impl ToString) -> io::Error {
    io::Error::other(why.to_string())
}

/// Two ends of one connection inside this computer.
fn pair() -> io::Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let ours = TcpStream::connect(listener.local_addr()?)?;
    let me = ours.local_addr()?;
    loop {
        let (other, from) = listener.accept()?;
        // Another program here could have been faster.
        if from == me {
            ours.set_nodelay(true)?;
            other.set_nodelay(true)?;
            return Ok((ours, other));
        }
    }
}

/// The plain connection that stands for the WebSocket on `reader` and `writer`, which are the two
/// halves of what goes over `socket`. The WebSocket must be open already.
fn carry<R, W>(role: Role, socket: Arc<TcpStream>, reader: R, writer: W) -> io::Result<TcpStream>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    socket.set_read_timeout(None)?;
    // A thread must not wait for ever for a computer that stopped reading.
    socket.set_write_timeout(Some(3 * PATIENCE))?;
    let (ours, inside) = pair()?;
    let inside = Arc::new(inside);
    let writer = Arc::new(Mutex::new(writer));
    let config = WebSocketConfig::default()
        .max_message_size(Some(MOST))
        .max_frame_size(Some(MOST));
    let (over, is_over) = mpsc::channel::<()>();

    let mut out: WebSocket<Halves<Empty, W>> =
        WebSocket::from_raw_socket(Halves(io::empty(), writer.clone()), role, Some(config));
    let (from, line) = (inside.clone(), socket.clone());
    thread::Builder::new().spawn(move || {
        let mut buffer = vec![0; PART];
        while let Ok(n @ 1..) = (&*from).read(&mut buffer) {
            if out.send(Message::binary(buffer[..n].to_vec())).is_err() {
                break;
            }
        }
        // Nothing more is taken from this side. What the other side still sends gets a moment.
        from.shutdown(Shutdown::Read).ok();
        let _ = out.close(None).and_then(|()| out.flush());
        line.shutdown(Shutdown::Write).ok();
        is_over.recv_timeout(PATIENCE).ok();
        line.shutdown(Shutdown::Both).ok();
    })?;

    let mut into: WebSocket<Halves<R, W>> =
        WebSocket::from_raw_socket(Halves(reader, writer), role, Some(config));
    let to = inside.clone();
    let reading = thread::Builder::new().spawn(move || {
        let _over = over;
        loop {
            match into.read() {
                Ok(Message::Binary(data)) => {
                    if (&*to).write_all(&data).is_err() {
                        break;
                    }
                }
                Ok(Message::Ping(_) | Message::Pong(_)) => {}
                // This answers a "close" from the other side.
                Ok(_) => {
                    into.flush().ok();
                    break;
                }
                Err(_) => break,
            }
        }
        to.shutdown(Shutdown::Write).ok();
        socket.shutdown(Shutdown::Read).ok();
    });
    if let Err(e) = reading {
        inside.shutdown(Shutdown::Both).ok();
        return Err(e);
    }
    Ok(ours)
}

/// Asks the web server on `stream` for a WebSocket. `host` is how the server is called. `stream`
/// is `socket`, or an encrypted line over it.
pub fn ask(stream: &mut (impl Read + Write), host: &str) -> io::Result<()> {
    // The server says nothing on the new line before it is spoken to, so nothing is lost here.
    tungstenite::client(format!("ws://{host}/"), stream)
        .map(drop)
        .map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(answer)) => {
                wrong(format!("the web server answered {}", answer.status()))
            }
            e => wrong(e),
        })
}

/// After [`ask`]: a plain connection to what the server has behind it.
pub fn carry_client<R, W>(socket: Arc<TcpStream>, reader: R, writer: W) -> io::Result<TcpStream>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    carry(Role::Client, socket, reader, writer)
}

/// Whether what comes on this fresh line is HTTP. The first packet of a plain line is short, and
/// begins with a 0.
pub fn is_web(stream: &TcpStream) -> io::Result<bool> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut first = [0];
    Ok(stream.peek(&mut first)? == 1 && first[0] != 0)
}

/// Answers one HTTP request. `None` when it was no WebSocket, and everything has been said.
///
/// `proxy` names the header in which the web host says who is calling. Without it the caller is
/// not known, and only the first half of the answer is.
pub fn answer(
    stream: TcpStream,
    proxy: Option<&str>,
) -> io::Result<Option<(TcpStream, Option<IpAddr>)>> {
    let mut limited = Until::patient(&stream);
    let mut head = Vec::new();
    // The client waits for the answer before it says more, so this never reads too far.
    while !head.ends_with(b"\r\n\r\n") {
        let mut some = [0; 1024];
        let n = limited.read(&mut some)?;
        if n == 0 || head.len() + n > HEAD {
            return Err(wrong("no whole request"));
        }
        head.extend_from_slice(&some[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.lines();
    let mut words = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (words.next(), words.next().unwrap_or_default());
    let header = |name: &str| {
        let mut all = head.lines().skip(1).filter_map(|l| l.split_once(':'));
        all.find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    let get = method == Some("GET");
    let mut say = |status: &str, body: &str| {
        let shown = if get { body } else { "" };
        let length = body.len();
        write!(
            limited,
            "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {length}\r\n\
             Connection: close\r\n\r\n{shown}"
        )
    };
    let upgrade = header("Upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
    let key = header("Sec-WebSocket-Key").filter(|_| get && upgrade);
    let Some(key) = key else {
        let known = matches!(path, "/" | "/health") && (get || method == Some("HEAD"));
        let (status, body) = if known {
            ("200 OK", "Bloodshare server is up.\n")
        } else {
            ("404 Not Found", "Nothing here.\n")
        };
        say(status, body)?;
        return Ok(None);
    };
    let caller = match proxy {
        None => None,
        Some(name) => {
            let Some(address) = header(name).and_then(|a| a.parse().ok()) else {
                // Without it all callers would count as one network, and be told each other's
                // inner addresses.
                eprintln!("the web host sends no address in {name}, so nobody can connect");
                say("500 Internal Server Error", "Caller unknown.\n")?;
                return Ok(None);
            };
            Some(address)
        }
    };
    write!(
        limited,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n\r\n",
        derive_accept_key(key.as_bytes())
    )?;
    let socket = Arc::new(stream);
    let (reader, writer) = (Shared(socket.clone()), Shared(socket.clone()));
    let inside = carry(Role::Server, socket, reader, writer)?;
    Ok(Some((inside, caller)))
}

/// A connection that several threads use.
pub struct Shared(pub Arc<TcpStream>);

impl Read for Shared {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(to)
    }
}

impl Write for Shared {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        (&*self.0).write(from)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn request(text: &str, proxy: Option<&'static str>) -> String {
        let (mut here, there) = pair().unwrap();
        here.write_all(text.as_bytes()).unwrap();
        assert!(is_web(&there).unwrap());
        assert!(answer(there, proxy).unwrap().is_none());
        let mut said = String::new();
        here.read_to_string(&mut said).unwrap();
        said
    }

    #[test]
    fn a_plain_request_is_answered_and_a_caller_without_an_address_refused() {
        let health = request("GET /health HTTP/1.1\r\nHost: a\r\n\r\n", Some("X-From"));
        assert!(health.starts_with("HTTP/1.1 200 ") && health.ends_with("is up.\n"));
        let head = request("HEAD /health HTTP/1.1\r\n\r\n", None);
        assert!(head.starts_with("HTTP/1.1 200 ") && head.ends_with("\r\n\r\n"));
        assert!(request("GET /ids.txt HTTP/1.1\r\n\r\n", None).starts_with("HTTP/1.1 404 "));
        let socket = "GET / HTTP/1.1\r\nUpgrade: websocket\r\nSec-WebSocket-Key: a\r\n\r\n";
        assert!(request(socket, Some("X-From")).starts_with("HTTP/1.1 500 "));
    }

    #[test]
    fn bytes_go_both_ways_at_once_and_the_end_comes_after_the_last_of_them() {
        let (here, there) = pair().unwrap();
        let server = thread::spawn(move || answer(there, None).unwrap().unwrap().0);
        ask(&mut &here, "test").unwrap();
        let mut server = server.join().unwrap();
        let here = Arc::new(here);
        let halves = (Shared(here.clone()), Shared(here.clone()));
        let mut client = carry_client(here, halves.0, halves.1).unwrap();

        let sent: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        for end in [&client, &server] {
            end.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        }
        thread::scope(|s| {
            for end in [&client, &server] {
                s.spawn(|| (&*end).write_all(&sent).unwrap());
                s.spawn(|| {
                    let mut got = vec![0; sent.len()];
                    (&*end).read_exact(&mut got).unwrap();
                    assert!(got == sent);
                });
            }
        });
        client.write_all(b"last words").unwrap();
        drop(client);
        let mut rest = String::new();
        server.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "last words");
    }
}
