//! A session between two computers: the side that is seen and the side that looks.

mod access;
mod files;
mod host;
mod line;
mod link;
mod rules;
mod tunnel;
mod viewer;

pub use access::{Access, Listed, MIN_PASSWORD, TwoFactor, Unattended};
pub use files::{State as TransferState, Transfer};
pub use host::{Host, HostEvent, Request};
pub use link::Online;
pub use tunnel::Tunnel;
pub use viewer::{Target, Viewer, ViewerEvent};

#[cfg(test)]
mod tests;
