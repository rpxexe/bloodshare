//! What Bloodshare computers say to each other and to the server, and the encrypted channel they
//! say it over.

mod channel;
mod message;
mod server;
mod until;

pub use channel::{
    Error, Identity, MAX_MESSAGE, Opened, PeerKey, Purpose, Receiver, Sender, accept, connect,
};
pub use message::{Button, Entry, Message, Permissions, Quality, Secret};
pub use server::{DeviceId, FromServer, SERVER_PORT, ServerAddress, Ticket, ToServer};
pub use until::{PATIENCE, Until};
