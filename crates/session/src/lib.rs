//! A session between two computers: the side that is seen and the side that looks.

mod access;
mod host;
mod link;
mod rules;
mod viewer;

pub use access::{Access, Listed, MIN_PASSWORD, TwoFactor, Unattended};
pub use host::{Host, HostEvent, Request};
pub use link::Online;
pub use viewer::{Target, Viewer, ViewerEvent};

#[cfg(test)]
mod tests;
