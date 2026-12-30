//! The rules on who gets in and what a guest may do. They are written in Blood, in `core/`.
#![allow(unsafe_code)]

use bloodshare_wire::Permissions;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// The same as `Guest` in `core/exports.blood`. All zeros lets nobody in.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Guest {
    since_ms: u64,
    phase: u32,
    granted: u32,
}

/// The same as `Tries` in `core/exports.blood`: wrong tries of the unattended password.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Tries {
    last_ms: u64,
    wrong: u32,
    unused: u32,
}

#[link(name = "bloodshare_core")]
unsafe extern "C" {
    fn bloodshare_ask(now_ms: u64) -> Guest;
    fn bloodshare_accept(guest: *mut Guest, granted: u32, now_ms: u64) -> bool;
    fn bloodshare_change(guest: *mut Guest, granted: u32) -> bool;
    fn bloodshare_refuse(guest: *mut Guest);
    fn bloodshare_end(guest: *mut Guest);
    fn bloodshare_tick(guest: *mut Guest, now_ms: u64);
    fn bloodshare_allows(guest: *const Guest, action: u32) -> bool;
    fn bloodshare_try_start(tries: *mut Tries, now_ms: u64) -> bool;
    fn bloodshare_try_wait_ms(tries: *const Tries, now_ms: u64) -> u64;
    fn bloodshare_try_succeed(tries: *mut Tries);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    View = 0,
    Input = 1,
    Clipboard = 2,
    Hear = 3,
    Files = 4,
    Tunnel = 5,
    Restart = 6,
    Privacy = 7,
}

fn now_ms() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

// SAFETY, for every call: the functions take a pointer to one `Guest`, which a reference is, and
// keep nothing of it. One that fails inside returns zeros, which here means "no".
impl Guest {
    pub(crate) fn ask() -> Self {
        unsafe { bloodshare_ask(now_ms()) }
    }

    /// `false` when the request is no longer waiting.
    pub(crate) fn accept(&mut self, granted: Permissions) -> bool {
        unsafe { bloodshare_accept(self, granted.bits(), now_ms()) }
    }

    /// `false` when no session is open.
    pub(crate) fn change(&mut self, granted: Permissions) -> bool {
        unsafe { bloodshare_change(self, granted.bits()) }
    }

    pub(crate) fn refuse(&mut self) {
        unsafe { bloodshare_refuse(self) }
    }

    pub(crate) fn end(&mut self) {
        unsafe { bloodshare_end(self) }
    }

    /// `false` once the request was refused, also by nobody answering in time.
    pub(crate) fn still_asking(&mut self) -> bool {
        unsafe { bloodshare_tick(self, now_ms()) };
        self.phase == 1
    }

    pub(crate) fn allows(&self, action: Action) -> bool {
        unsafe { bloodshare_allows(self, action as u32) }
    }
}

// SAFETY, for every call: as for `Guest`.
impl Tries {
    /// `false` when it is too early. Otherwise this counts as a wrong try until [`Self::succeed`].
    pub(crate) fn start(&mut self) -> bool {
        unsafe { bloodshare_try_start(self, now_ms()) }
    }

    pub(crate) fn wait(&self) -> Duration {
        Duration::from_millis(unsafe { bloodshare_try_wait_ms(self, now_ms()) })
    }

    pub(crate) fn succeed(&mut self) {
        unsafe { bloodshare_try_succeed(self) }
    }
}
