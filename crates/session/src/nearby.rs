//! Finding other computers in the same network without a server. What they say of themselves is only
//! a claim: who a computer is shows when a session opens.

use crate::line::tidy;
use bloodshare_wire::PeerKey;
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const QUESTION: &[u8; 18] = b"bloodshare/where/1";
const ANSWER: &[u8; 18] = b"bloodshare/heres/1";
/// Both have this size, so that nobody can make many bytes out of few for someone else.
const SIZE: usize = 160;
const MAX_NAME: usize = 64;
const WAIT: Duration = Duration::from_millis(1200);
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nearby {
    pub key: PeerKey,
    pub name: String,
    pub address: SocketAddr,
}

/// Takes `part` off the front.
fn cut<const N: usize>(from: &mut &[u8]) -> Option<[u8; N]> {
    let (part, rest) = from.split_first_chunk()?;
    *from = rest;
    Some(*part)
}

impl Nearby {
    fn write(&self, number: [u8; 8]) -> Vec<u8> {
        let mut end = self.name.len().min(MAX_NAME);
        while !self.name.is_char_boundary(end) {
            end -= 1;
        }
        let name = &self.name.as_bytes()[..end];
        let port = self.address.port().to_be_bytes();
        let length = [name.len() as u8];
        let mut packet = [ANSWER, &number[..], &self.key.0, &port, &length, name].concat();
        packet.resize(SIZE, 0);
        packet
    }

    fn read(mut packet: &[u8], number: [u8; 8], from: SocketAddr) -> Option<Self> {
        let right = cut(&mut packet)? == *ANSWER && cut(&mut packet)? == number;
        let key = PeerKey(cut(&mut packet)?);
        let port = u16::from_be_bytes(cut(&mut packet)?);
        let [length] = cut(&mut packet)?;
        let name = packet.get(..usize::from(length).min(MAX_NAME))?;
        let name = tidy(&String::from_utf8_lossy(name)).replace('\n', " ");
        (right && port != 0).then_some(Self {
            key,
            name,
            address: SocketAddr::new(from.ip(), port),
        })
    }
}

/// Answers everyone who asks while `may` says yes, for as long as the program runs.
pub(crate) fn answer(socket: &UdpSocket, me: &Nearby, may: impl Fn() -> bool) {
    let mut packet = [0; SIZE + 1];
    loop {
        match socket.recv_from(&mut packet) {
            Ok((SIZE, from)) if packet.starts_with(QUESTION) && may() => {
                let mut rest = &packet[QUESTION.len()..];
                if let Some(number) = cut(&mut rest) {
                    socket.send_to(&me.write(number), from).ok();
                }
            }
            Ok(_) => {}
            // Windows also reports here that an earlier answer reached nobody.
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// Asks who is there, and waits a moment for the answers.
///
/// shortcut: asks only in the network that Windows prefers. Upgrade by asking through each network
/// card, when somebody has several networks.
pub fn look_around(port: u16, own: Option<PeerKey>) -> io::Result<Vec<Nearby>> {
    ask(SocketAddr::from((Ipv4Addr::BROADCAST, port)), own)
}

pub(crate) fn ask(to: SocketAddr, own: Option<PeerKey>) -> io::Result<Vec<Nearby>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    // Only who got the question can answer it.
    let mut number = [0; 8];
    getrandom::fill(&mut number).map_err(io::Error::other)?;
    let mut question = [&QUESTION[..], &number].concat();
    question.resize(SIZE, 0);
    socket.send_to(&question, to)?;
    let until = Instant::now() + WAIT;
    let mut found: Vec<Nearby> = Vec::new();
    let mut packet = [0; SIZE + 1];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || found.len() >= MOST {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        match socket.recv_from(&mut packet) {
            Ok((n, from)) => {
                let one = Nearby::read(&packet[..n], number, from);
                found.extend(one.filter(|o| {
                    Some(o.key) != own && found.iter().all(|f| f.address != o.address)
                }));
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            // Windows also reports here that nobody listens at the other end.
            Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
            Err(e) => return Err(e),
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_back_and_rubbish_is_not() {
        let from = SocketAddr::from(([10, 0, 0, 5], 999));
        let me = Nearby {
            key: PeerKey([3; 32]),
            name: "Büro".repeat(20),
            address: SocketAddr::from(([0, 0, 0, 0], 47820)),
        };
        let packet = me.write([1; 8]);
        let read = Nearby::read(&packet, [1; 8], from).unwrap();
        assert_eq!(read.address, "10.0.0.5:47820".parse().unwrap());
        assert!(me.name.starts_with(&read.name) && read.name.len() >= MAX_NAME - 1);
        assert_eq!(Nearby::read(&packet, [2; 8], from), None);
        for n in 0..62 {
            assert_eq!(Nearby::read(&packet[..n], [1; 8], from), None, "{n}");
        }
    }
}
