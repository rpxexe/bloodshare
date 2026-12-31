//! A session between two computers: the side that is seen and the side that looks.

mod access;
mod clipboard;
mod files;
mod host;
mod line;
mod link;
mod nearby;
mod rules;
mod tls;
mod tunnel;
mod viewer;

pub use access::{Access, Listed, MIN_PASSWORD, TwoFactor, Unattended};
pub use clipboard::SharedClipboard;
pub use files::{PASTE, State as TransferState, Transfer};
pub use host::{Grant, Host, HostEvent, Request};
pub use link::{Online, Who, fetch_release, newest};
pub use nearby::{Nearby, look_around};
pub use tunnel::Tunnel;
pub use viewer::{Target, Viewer, ViewerEvent};

#[cfg(test)]
mod tests;
