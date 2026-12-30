use crate::link::{Place, find};
use bloodshare_host::{Decoder, Picture};
use bloodshare_wire::{
    DeviceId, Error, Identity, Message, PATIENCE, PeerKey, Permissions, Purpose, Sender,
    ServerAddress, Until, connect,
};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Longer than the host gives a person to answer.
const ANSWER: Duration = Duration::from_secs(70);

/// The computer to look at.
#[derive(Clone)]
pub enum Target {
    /// In this network.
    Address(SocketAddr),
    /// Anywhere, found by the server.
    Id(ServerAddress, DeviceId),
}

pub enum ViewerEvent {
    /// Connected. A person at the other computer now decides.
    Asking,
    /// The unattended password opens too, with a code from the authenticator app when `code`.
    /// Answer with [`Message::Unlock`].
    PasswordOpens {
        code: bool,
    },
    /// The password or the code was wrong, or it was too early. Seconds until the next try.
    Wrong {
        wait_s: u32,
    },
    Opened(Permissions),
    Refused,
    Picture(Picture),
    /// The other side ended the session.
    Ended,
    /// In words for the person at this computer.
    Failed(String),
}

/// One session, looked at from here. Dropping it ends the session.
pub struct Viewer {
    messages: Option<mpsc::Sender<Message>>,
    /// The connection until the session opens; from then on the writer closes it.
    place: Place,
}

impl Viewer {
    /// Returns at once; `events` hears the rest, from another thread. `trust` gets the key that
    /// the other computer proved, before that computer learns anything. An `Err` stops with that
    /// message.
    pub fn connect(
        target: Target,
        me: Arc<Identity>,
        name: String,
        trust: impl FnOnce(PeerKey) -> Result<(), String> + Send + 'static,
        events: impl Fn(ViewerEvent) + Send + 'static,
    ) -> Self {
        let (send, messages) = mpsc::channel();
        let place = Place::default();
        let shared = place.clone();
        std::thread::spawn(move || {
            if let Err(e) = look(&target, &me, name, trust, &events, &shared, messages) {
                events(ViewerEvent::Failed(e));
            }
        });
        Self {
            messages: Some(send),
            place,
        }
    }

    /// Mouse and keyboard once the session is open, and before that only [`Message::Unlock`]: the
    /// other computer ends the connection for anything else.
    pub fn send(&self, message: Message) {
        if let Some(m) = &self.messages {
            m.send(message).ok();
        }
    }

    /// For other threads that send, such as the one that takes the keys.
    pub fn sender(&self) -> Option<mpsc::Sender<Message>> {
        self.messages.clone()
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.send(Message::End);
        self.place.close();
    }
}

#[allow(clippy::too_many_arguments, reason = "called once")]
fn look(
    target: &Target,
    me: &Identity,
    name: String,
    trust: impl FnOnce(PeerKey) -> Result<(), String>,
    events: &impl Fn(ViewerEvent),
    place: &Place,
    messages: mpsc::Receiver<Message>,
) -> Result<(), String> {
    let words = |e: Error| e.to_string();
    let io = |e: std::io::Error| e.to_string();
    let (stream, (key, mut sender, mut receiver)) = match target {
        Target::Address(address) => {
            let stream = TcpStream::connect_timeout(address, PATIENCE)
                .map_err(|e| format!("No Bloodshare answers at {address}: {e}"))?;
            let stream = Arc::new(stream);
            stream.set_nodelay(true).map_err(io)?;
            if !place.hold(&stream) {
                return Ok(());
            }
            let opened = connect(&mut Until::patient(&stream), me, Purpose::Session);
            (stream, opened.map_err(words)?)
        }
        Target::Id(server, id) => match find(server, me, *id, place)? {
            Some(found) => found,
            None => return Ok(()),
        },
    };
    trust(key)?;
    sender
        .send(&mut Until::patient(&stream), &Message::Ask { name })
        .map_err(words)?;
    events(ViewerEvent::Asking);

    stream.set_write_timeout(Some(PATIENCE)).map_err(io)?;
    let to = stream.clone();
    std::thread::spawn(move || write(&to, sender, &messages));
    let _close = Close(&stream);
    let mut limited = Until(&stream, Instant::now() + ANSWER);
    let permissions = loop {
        match receiver.receive(&mut limited).map_err(words)? {
            Message::Accepted { permissions } => break permissions,
            Message::Refused => {
                events(ViewerEvent::Refused);
                return Ok(());
            }
            Message::PasswordOpens { code } => events(ViewerEvent::PasswordOpens { code }),
            Message::Wrong { wait_s } => events(ViewerEvent::Wrong { wait_s }),
            _ => return Err(Error::Malformed.to_string()),
        }
    };
    stream.set_read_timeout(Some(PATIENCE)).map_err(io)?;
    if !place.release() {
        return Ok(());
    }
    events(ViewerEvent::Opened(permissions));

    let mut decoder = Decoder::new().map_err(|e| e.to_string())?;
    loop {
        match receiver.receive(&mut &*stream).map_err(words)? {
            Message::Video {
                width,
                height,
                data,
                ..
            } => {
                let pictures = decoder.decode(&data, width.into(), height.into());
                for p in pictures.map_err(|e| format!("The picture cannot be shown: {e}"))? {
                    events(ViewerEvent::Picture(p));
                }
            }
            Message::End => {
                events(ViewerEvent::Ended);
                return Ok(());
            }
            _ => return Err(Error::Malformed.to_string()),
        }
    }
}

struct Close<'a>(&'a TcpStream);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        self.0.shutdown(Shutdown::Both).ok();
    }
}

fn write(mut stream: &TcpStream, mut sender: Sender, messages: &mpsc::Receiver<Message>) {
    let mut next = messages.recv().ok();
    while let Some(message) = next.take() {
        let following = messages.try_recv().ok();
        // Only the last of several places in a row matters.
        let stale = matches!(
            (&message, &following),
            (Message::PointerTo { .. }, Some(Message::PointerTo { .. }))
        );
        if !stale && sender.send(&mut stream, &message).is_err() || message == Message::End {
            break;
        }
        next = following.or_else(|| messages.recv().ok());
    }
    stream.shutdown(Shutdown::Both).ok();
}
