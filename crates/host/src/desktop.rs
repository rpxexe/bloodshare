//! Following the screen when Windows changes to a desktop of its own: the sign-in page, the lock
//! screen, and prompts for an administrator. Only a program that runs as the system may do so.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

static AGENT: AtomicBool = AtomicBool::new(false);

thread_local!(static HELD: Cell<Option<HDESK>> = const { Cell::new(None) });

/// To be called once at the start of the program that the service runs.
pub fn become_agent() {
    // SAFETY: a plain call. Without it, places on a scaled screen would be off.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.ok();
    AGENT.store(true, Ordering::Relaxed);
}

/// Whether this program is the one that the service runs.
pub(crate) fn is_agent() -> bool {
    AGENT.load(Ordering::Relaxed)
}

/// Puts this thread on the desktop that is on the screen now. The thread must have no windows.
pub(crate) fn follow() {
    if !is_agent() {
        return;
    }
    let all = DESKTOP_ACCESS_FLAGS(0x1000_0000); // GENERIC_ALL
    // SAFETY: a desktop is closed only when this thread is on another one.
    unsafe {
        let Ok(new) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, all) else {
            return;
        };
        let unused = match SetThreadDesktop(new) {
            Ok(()) => HELD.replace(Some(new)),
            Err(_) => Some(new),
        };
        if let Some(d) = unused {
            CloseDesktop(d).ok();
        }
    }
}
