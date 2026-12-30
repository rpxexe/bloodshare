//! The service. It starts with Windows, before anybody signs in, and keeps one program running in
//! the session that is at the screen: the agent, which does all the work.

use crate::person::{Started, start_in_session};
use crate::pipe::Rights;
use std::ffi::OsStr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authentication::Identity::SendSAS;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::*;
use windows::core::{Owned, PCWSTR, PWSTR, Result, w};

pub(crate) const NAME: PCWSTR = w!("Bloodshare");
/// Set by the agent when a guest wants Ctrl+Alt+Del.
const ATTENTION: PCWSTR = w!("Global\\BloodshareAttention");
/// The argument that makes this program the agent. The number of the service's process follows.
pub const AGENT: &str = "--agent";
/// An agent that is in the wrong session has so long to leave.
const LEAVE: Duration = Duration::from_secs(5);

/// The event that ends the service. Windows calls the handler with no word about where it is.
static STOP: AtomicIsize = AtomicIsize::new(0);

/// Whether the service is there and running.
pub fn is_running() -> bool {
    status().is_ok_and(|s| s == SERVICE_RUNNING)
}

pub fn is_installed() -> bool {
    status().is_ok()
}

fn status() -> Result<SERVICE_STATUS_CURRENT_STATE> {
    // SAFETY: the handles are closed when dropped.
    unsafe {
        let manager = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        let service = Owned::new(OpenServiceW(*manager, NAME, SERVICE_QUERY_STATUS)?);
        let mut status = SERVICE_STATUS::default();
        QueryServiceStatus(*service, &mut status)?;
        Ok(status.dwCurrentState)
    }
}

/// Runs as the service until Windows ends it. Fails when Windows did not start this program as one.
pub fn run() -> Result<()> {
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: PWSTR(NAME.0.cast_mut()),
            lpServiceProc: Some(main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: the table ends with an empty entry, and Windows only reads the name.
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }
}

extern "system" fn main(_: u32, _: *mut PWSTR) {
    // SAFETY: the event stays open for as long as the handler can be called.
    unsafe {
        let Ok(stop) = CreateEventW(None, true, false, None) else {
            return;
        };
        STOP.store(stop.0 as isize, Ordering::SeqCst);
        let Ok(handle) = RegisterServiceCtrlHandlerExW(NAME, Some(control), None) else {
            return;
        };
        let say = |state| {
            let status = SERVICE_STATUS {
                dwServiceType: SERVICE_WIN32_OWN_PROCESS,
                dwCurrentState: state,
                dwControlsAccepted: SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
                ..Default::default()
            };
            SetServiceStatus(handle, &status).ok();
        };
        say(SERVICE_RUNNING);
        watch(stop);
        // The agent sees this program end, and then ends too.
        say(SERVICE_STOPPED);
    }
}

extern "system" fn control(
    control: u32,
    _: u32,
    _: *mut core::ffi::c_void,
    _: *mut core::ffi::c_void,
) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            let stop = HANDLE(STOP.load(Ordering::SeqCst) as *mut _);
            // SAFETY: `main` made the event before it registered this function.
            unsafe { SetEvent(stop) }.ok();
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => ERROR_CALL_NOT_IMPLEMENTED.0,
    }
}

/// Keeps an agent in the session at the screen until `stop`.
fn watch(stop: HANDLE) {
    let attention = Rights::new("D:P(A;;GA;;;SY)").and_then(|rights| {
        // SAFETY: `rights` lives for the call.
        unsafe { CreateEventW(Some(&rights.attributes()), false, false, ATTENTION) }
    });
    let mut events = vec![stop];
    events.extend(attention);
    let own = std::process::id().to_string();
    let mut agent: Option<(Started, u32, Instant)> = None;
    loop {
        // SAFETY: both events stay open as long as this program runs.
        let woken = unsafe { WaitForMultipleObjects(&events, false, 1000) };
        if woken == WAIT_OBJECT_0 {
            return;
        }
        if woken.0 == WAIT_OBJECT_0.0 + 1 {
            press_attention();
        }
        // SAFETY: a plain call.
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        if let Some((a, at, right)) = &mut agent {
            // SAFETY: the handle is open.
            let ended = unsafe { WaitForSingleObject(a.handle(), 0) } == WAIT_OBJECT_0;
            if *at == session {
                *right = Instant::now();
            } else if right.elapsed() > LEAVE {
                a.end();
            }
            if ended {
                agent = None;
            }
        }
        // There is none for a moment while Windows goes from one person to the next.
        if agent.is_none() && session != u32::MAX {
            let args = [OsStr::new(AGENT), OsStr::new(&own)];
            // When it cannot start, it is tried again in a second.
            agent = start_in_session(session, &args)
                .ok()
                .map(|a| (a, session, Instant::now()));
        }
    }
}

const POLICIES: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System");
const POLICY: PCWSTR = w!("SoftwareSASGeneration");

/// Presses Ctrl+Alt+Del. Windows has a policy on it, which is off by default. It is on for this one
/// call, and then as it was.
fn press_attention() {
    let mut before = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `size` says how much room there is, and the values live for the calls.
    unsafe {
        let read = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            POLICIES,
            POLICY,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut before).cast()),
            Some(&mut size),
        );
        // Bit 0 allows services.
        let allowed = read.is_ok() && before & 1 != 0;
        if !allowed {
            set_policy(before | 1);
        }
        SendSAS(false);
        if !allowed {
            if read.is_ok() {
                set_policy(before);
            } else {
                let _ = RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, POLICIES, POLICY);
            }
        }
    }
}

fn set_policy(value: u32) {
    // SAFETY: `value` lives for the call and its size is right.
    let _ = unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            POLICIES,
            POLICY,
            REG_DWORD.0,
            Some((&raw const value).cast()),
            size_of::<u32>() as u32,
        )
    };
}

/// Tells the service to press Ctrl+Alt+Del.
pub(crate) fn ask_attention() -> Result<()> {
    // SAFETY: the handle is closed when dropped.
    unsafe {
        let event = Owned::new(OpenEventW(EVENT_MODIFY_STATE, false, ATTENTION)?);
        SetEvent(*event)
    }
}
