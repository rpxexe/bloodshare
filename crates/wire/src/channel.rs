use serde::{Deserialize, Serialize, de::DeserializeOwned};
use snow::{Builder, StatelessTransportState};
use std::fmt;
use std::io::{self, Read, Write};
use std::sync::Arc;

/// Both sides prove that they hold their long-term key, and every connection gets fresh keys.
const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// Mixed into the handshake, so that different versions of the protocol fail at once.
/// A line to the server can never be taken for one to a computer, or the other way round.
#[derive(Clone, Copy)]
pub enum Purpose {
    Session,
    Server,
}

impl Purpose {
    fn prologue(self) -> &'static [u8] {
        match self {
            Self::Session => b"bloodshare/3",
            Self::Server => b"bloodshare-server/1",
        }
    }
}

/// The most that Noise allows in one packet, tag included.
const MAX_PACKET: usize = 65535;
const TAG: usize = 16;
/// One byte of each packet says whether the message goes on in the next.
const MAX_PART: usize = MAX_PACKET - TAG - 1;
/// The longest message, sent or received. A whole 1080p key frame fits many times over.
pub const MAX_MESSAGE: usize = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The other side sent something that does not decrypt, or not as this protocol has it.
    Crypto(snow::Error),
    /// It cannot even begin to talk to this one.
    Version,
    /// Also something that only a later version knows. The channel can still be used after it.
    Malformed,
    TooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "connection failed: {e}"),
            Self::Crypto(e) => write!(f, "encryption failed: {e}"),
            Self::Version => f.write_str(
                "the other side has a version of Bloodshare that does not fit this one, \
                 so update both",
            ),
            Self::Malformed => f.write_str("the other computer sent a malformed message"),
            Self::TooLong => f.write_str("message is too long"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<snow::Error> for Error {
    fn from(e: snow::Error) -> Self {
        Self::Crypto(e)
    }
}

/// The public key of a computer. It is what identifies it: callers compare it with the one they
/// saw before, and show it to a person when it is new or has changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PeerKey(pub [u8; 32]);

impl fmt::Display for PeerKey {
    /// 128 bits, enough that nobody can make a second key that reads the same.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, pair) in self.0[..16].chunks(2).enumerate() {
            let gap = if i == 0 { "" } else { " " };
            write!(f, "{gap}{:02X}{:02X}", pair[0], pair[1])?;
        }
        Ok(())
    }
}

impl PeerKey {
    /// The whole key, for files and settings.
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut key = [0; 32];
        for (i, b) in key.iter_mut().enumerate() {
            *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
        }
        Some(Self(key))
    }
}

impl fmt::Debug for PeerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerKey({self})")
    }
}

/// This computer's long-term key pair. It has no `Debug`, so the private half stays out of logs.
pub struct Identity {
    private: [u8; 32],
    public: PeerKey,
}

impl Identity {
    pub fn generate() -> Result<Self, Error> {
        let pair = Builder::new(PATTERN.parse()?).generate_keypair()?;
        Self::from_parts(&pair.private, &pair.public)
    }

    /// From the two halves as [`Self::private`] and [`Self::public`] gave them.
    pub fn from_parts(private: &[u8], public: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            private: private.try_into().map_err(|_| Error::Malformed)?,
            public: PeerKey(public.try_into().map_err(|_| Error::Malformed)?),
        })
    }

    /// Secret: only for the protected store of this computer.
    pub fn private(&self) -> &[u8; 32] {
        &self.private
    }

    pub fn public(&self) -> PeerKey {
        self.public
    }
}

/// Opens the channel from the side that connected. Returns the key that the other side proved.
///
/// The caller sets time limits on the stream: this waits as long as the stream does.
pub fn connect<S: Read + Write>(
    stream: &mut S,
    me: &Identity,
    purpose: Purpose,
) -> Result<Opened, Error> {
    handshake(stream, me, purpose, true)
}

/// Opens the channel from the side that was connected to. See [`connect`].
pub fn accept<S: Read + Write>(
    stream: &mut S,
    me: &Identity,
    purpose: Purpose,
) -> Result<Opened, Error> {
    handshake(stream, me, purpose, false)
}

pub type Opened = (PeerKey, Sender, Receiver);

fn handshake<S: Read + Write>(
    stream: &mut S,
    me: &Identity,
    purpose: Purpose,
    first: bool,
) -> Result<Opened, Error> {
    let builder = Builder::new(PATTERN.parse()?)
        .prologue(purpose.prologue())?
        .local_private_key(&me.private)?;
    let mut noise = if first {
        builder.build_initiator()?
    } else {
        builder.build_responder()?
    };
    let mut buffer = vec![0; MAX_PACKET];
    while !noise.is_handshake_finished() {
        if noise.is_my_turn() {
            let n = noise.write_message(&[], &mut buffer)?;
            write_packet(stream, &buffer[..n])?;
            stream.flush()?;
        } else {
            let packet = read_packet(stream)?;
            let read = noise.read_message(&packet, &mut buffer);
            read.map_err(|_| Error::Version)?;
        }
    }
    let peer = noise.get_remote_static().ok_or(Error::Malformed)?;
    let peer = PeerKey(peer.try_into().map_err(|_| Error::Malformed)?);
    let noise = Arc::new(noise.into_stateless_transport_mode()?);
    Ok((
        peer,
        Sender {
            noise: noise.clone(),
            nonce: 0,
        },
        Receiver { noise, nonce: 0 },
    ))
}

fn write_packet(to: &mut impl Write, packet: &[u8]) -> Result<(), Error> {
    let length = u16::try_from(packet.len()).map_err(|_| Error::TooLong)?;
    to.write_all(&length.to_be_bytes())?;
    Ok(to.write_all(packet)?)
}

fn read_packet(from: &mut impl Read) -> Result<Vec<u8>, Error> {
    let mut length = [0; 2];
    from.read_exact(&mut length)?;
    let mut packet = vec![0; u16::from_be_bytes(length).into()];
    from.read_exact(&mut packet)?;
    Ok(packet)
}

/// The sending half. After an error the channel is of no more use.
pub struct Sender {
    noise: Arc<StatelessTransportState>,
    nonce: u64,
}

impl Sender {
    pub fn send<M: Serialize>(&mut self, to: &mut impl Write, message: &M) -> Result<(), Error> {
        let plain = postcard::to_stdvec(message).map_err(|_| Error::Malformed)?;
        if plain.len() > MAX_MESSAGE {
            return Err(Error::TooLong);
        }
        let mut sealed = vec![0; MAX_PACKET];
        let mut parts = plain.chunks(MAX_PART).peekable();
        while let Some(part) = parts.next() {
            let mut open = Vec::with_capacity(part.len() + 1);
            open.push(u8::from(parts.peek().is_some()));
            open.extend_from_slice(part);
            let n = self.noise.write_message(self.nonce, &open, &mut sealed)?;
            self.nonce += 1;
            write_packet(to, &sealed[..n])?;
        }
        Ok(to.flush()?)
    }
}

/// The receiving half. After an error other than [`Error::Malformed`] the channel is of no more use.
pub struct Receiver {
    noise: Arc<StatelessTransportState>,
    /// Counted here and never sent, so a repeated, dropped or moved packet does not decrypt.
    nonce: u64,
}

impl Receiver {
    pub fn receive<M: DeserializeOwned>(&mut self, from: &mut impl Read) -> Result<M, Error> {
        self.receive_up_to(MAX_MESSAGE, from)
    }

    /// Refuses a message of more than `limit` bytes before it is all in memory.
    pub fn receive_up_to<M: DeserializeOwned>(
        &mut self,
        limit: usize,
        from: &mut impl Read,
    ) -> Result<M, Error> {
        let mut plain = Vec::new();
        let mut open = vec![0; MAX_PACKET];
        loop {
            let packet = read_packet(from)?;
            let n = self.noise.read_message(self.nonce, &packet, &mut open)?;
            self.nonce += 1;
            let (more, part) = match open[..n].split_first() {
                Some((0, part)) => (false, part),
                // An empty part that promises more would let a sender keep us here for nothing.
                Some((1, part)) if !part.is_empty() => (true, part),
                _ => return Err(Error::Malformed),
            };
            if plain.len() + part.len() > limit {
                return Err(Error::TooLong);
            }
            plain.extend_from_slice(part);
            if !more {
                break;
            }
        }
        match postcard::take_from_bytes(&plain) {
            Ok((message, [])) => Ok(message),
            _ => Err(Error::Malformed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;
    use std::net::{TcpListener, TcpStream};

    struct Pair {
        viewer: (PeerKey, Sender, Receiver),
        host: (PeerKey, Sender, Receiver),
        keys: (PeerKey, PeerKey),
    }

    fn pair() -> Pair {
        let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let keys = (a.public(), b.public());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let host = std::thread::spawn(move || {
            accept(&mut listener.accept().unwrap().0, &b, Purpose::Session)
        });
        let viewer = connect(
            &mut TcpStream::connect(address).unwrap(),
            &a,
            Purpose::Session,
        )
        .unwrap();
        Pair {
            viewer,
            host: host.join().unwrap().unwrap(),
            keys,
        }
    }

    fn ask() -> Message {
        Message::Ask {
            name: "Desk".into(),
        }
    }

    #[test]
    fn each_side_learns_the_key_of_the_other_and_both_directions_work() {
        let mut p = pair();
        assert_eq!((p.host.0, p.viewer.0), p.keys);
        let mut line = Vec::new();
        p.viewer.1.send(&mut line, &ask()).unwrap();
        assert!(
            !line.windows(4).any(|w| w == b"Desk"),
            "the name must not be readable"
        );
        assert_eq!(p.host.2.receive::<Message>(&mut &line[..]).unwrap(), ask());
        line.clear();
        p.host.1.send(&mut line, &Message::Refused).unwrap();
        assert_eq!(
            p.viewer.2.receive::<Message>(&mut &line[..]).unwrap(),
            Message::Refused
        );
    }

    #[test]
    fn a_picture_of_many_packets_arrives_whole_and_a_longer_one_is_refused() {
        let mut p = pair();
        let video = |n| Message::Video {
            width: 1920,
            height: 1080,
            key_frame: true,
            data: (0..n).map(|i| i as u8).collect(),
        };
        let mut line = Vec::new();
        p.viewer.1.send(&mut line, &video(300_000)).unwrap();
        assert_eq!(
            p.host.2.receive::<Message>(&mut &line[..]).unwrap(),
            video(300_000)
        );
        let long = p.viewer.1.send(&mut line, &video(MAX_MESSAGE));
        assert!(matches!(long, Err(Error::TooLong)));
    }

    #[test]
    fn a_sender_that_never_ends_its_message_is_cut_off() {
        let mut p = pair();
        let (mut line, mut sealed) = (Vec::new(), vec![0; MAX_PACKET]);
        for nonce in 0..=(MAX_MESSAGE / MAX_PART) as u64 {
            let n = p
                .viewer
                .1
                .noise
                .write_message(nonce, &[1; MAX_PART + 1], &mut sealed)
                .unwrap();
            write_packet(&mut line, &sealed[..n]).unwrap();
        }
        assert!(matches!(
            p.host.2.receive::<Message>(&mut &line[..]),
            Err(Error::TooLong)
        ));
    }

    #[test]
    fn changed_and_repeated_packets_are_refused() {
        let mut p = pair();
        let mut line = Vec::new();
        p.viewer.1.send(&mut line, &ask()).unwrap();
        let mut changed = line.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(matches!(
            p.host.2.receive::<Message>(&mut &changed[..]),
            Err(Error::Crypto(_))
        ));
        assert_eq!(p.host.2.receive::<Message>(&mut &line[..]).unwrap(), ask());
        assert!(matches!(
            p.host.2.receive::<Message>(&mut &line[..]),
            Err(Error::Crypto(_))
        ));
    }

    #[test]
    fn a_line_for_one_purpose_does_not_open_for_the_other() {
        let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            accept(&mut listener.accept().unwrap().0, &b, Purpose::Server).is_err()
        });
        let mut stream = TcpStream::connect(address).unwrap();
        assert!(connect(&mut stream, &a, Purpose::Session).is_err());
        drop(stream);
        assert!(server.join().unwrap());
    }
}
