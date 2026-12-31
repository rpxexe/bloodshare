//! Programs and work for the person who is signed in, for a program that runs as the system.

use crate::desktop::is_agent;
use crate::setup::known;
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::*;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// The argument by which this program is asked to put something in a person's recycle bin.
pub const RECYCLE: &str = "--recycle";

/// Windows gives each person who is signed in a session of their own.
pub(crate) fn own_session() -> u32 {
    let mut session = 0;
    // SAFETY: plain calls.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.ok();
    session
}

/// Whether this program's session is the one at the screen and keyboard of this computer.
pub fn is_at_screen() -> bool {
    // SAFETY: a plain call.
    unsafe { WTSGetActiveConsoleSessionId() == own_session() }
}

/// `None` when nobody is signed in in this session, and for programs that are not the system.
fn person() -> Option<OwnedHandle> {
    let mut token = HANDLE::default();
    // SAFETY: the handle is ours when the call succeeds.
    unsafe {
        WTSQueryUserToken(own_session(), &mut token).ok()?;
        Some(OwnedHandle::from_raw_handle(token.0))
    }
}

pub fn is_signed_in() -> bool {
    person().is_some()
}

/// From now on this thread has the rights of the person who is signed in, and no more. `false`
/// when nobody is; then it has the rights of nobody, so that even tidying up cannot be turned
/// against the system.
pub fn act_as_person() -> bool {
    // SAFETY: plain calls. Only the system itself can ask who is signed in.
    unsafe {
        let is = RevertToSelf().is_ok()
            && person().is_some_and(|p| ImpersonateLoggedOnUser(HANDLE(p.as_raw_handle())).is_ok());
        if !is && ImpersonateAnonymousToken(GetCurrentThread()).is_err() {
            std::process::abort();
        }
        is
    }
}

/// Where the person who is signed in has files that need not stay.
pub fn temp_folder() -> Result<PathBuf, String> {
    // A thread of its own, as this one may have lent rights that are too few to ask.
    let folder = std::thread::spawn(|| match person() {
        Some(p) => {
            let person = Some(HANDLE(p.as_raw_handle()));
            Ok(known(&FOLDERID_LocalAppData, person)?.join("Temp"))
        }
        None => Ok(std::env::temp_dir()),
    });
    let none = || Err("There is no folder for this.".into());
    folder.join().unwrap_or_else(|_| none())
}

/// Whether this program runs for another account than the one that is signed in here, as when
/// somebody typed the name of an administrator.
pub fn is_other_account() -> bool {
    let own = std::env::var("USERNAME").unwrap_or_default();
    person_name().is_some_and(|p| !p.eq_ignore_ascii_case(&own))
}

/// The name of the person who is signed in here.
pub(crate) fn person_name() -> Option<String> {
    let (mut name, mut size) = (PWSTR::null(), 0);
    // SAFETY: Windows gives a text that ends with zero, to be freed as below.
    unsafe {
        WTSQuerySessionInformationW(None, own_session(), WTSUserName, &mut name, &mut size).ok()?;
        let text = name.to_string().ok();
        WTSFreeMemory(name.0.cast());
        text.filter(|t| !t.is_empty())
    }
}

/// The words as one line, which programs take apart again as they were.
fn command_line(words: &[&OsStr]) -> Vec<u16> {
    let mut line = Vec::new();
    for word in words {
        if !line.is_empty() {
            line.push(b' '.into());
        }
        line.push(b'"'.into());
        let mut slashes = 0;
        for c in word.encode_wide() {
            if c == u16::from(b'"') {
                // The slashes before a quote count double, and the quote needs one more.
                line.extend(std::iter::repeat_n(u16::from(b'\\'), slashes + 1));
            }
            slashes = if c == u16::from(b'\\') {
                slashes + 1
            } else {
                0
            };
            line.push(c);
        }
        line.extend(std::iter::repeat_n(u16::from(b'\\'), slashes));
        line.push(b'"'.into());
    }
    line
}

/// A program that was started. Dropping this does not end it.
pub struct Started(OwnedHandle);

impl Started {
    pub(crate) fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    pub(crate) fn end(&self) {
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(self.handle(), 1) }.ok();
    }

    /// Its exit code.
    pub fn wait(&self) -> io::Result<u32> {
        let mut code = 0;
        // SAFETY: the handle is open.
        unsafe {
            WaitForSingleObject(self.handle(), INFINITE);
            GetExitCodeProcess(self.handle(), &mut code)?;
        }
        Ok(code)
    }
}

/// Starts this same program with `token`.
fn start_with(token: HANDLE, args: &[&OsStr]) -> io::Result<Started> {
    let program = std::env::current_exe()?;
    let words: Vec<&OsStr> = [program.as_os_str()]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let mut line = command_line(&words);
    line.push(0);
    let mut desktop: Vec<u16> = "winsta0\\default\0".encode_utf16().collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        ..Default::default()
    };
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: every text ends with zero and lives for the call; the handles are ours after it.
    unsafe {
        let mut environment = std::ptr::null_mut();
        CreateEnvironmentBlock(&mut environment, Some(token), false)?;
        let done = CreateProcessAsUserW(
            Some(token),
            &HSTRING::from(program.as_path()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT,
            Some(environment),
            PCWSTR::null(),
            &startup,
            &mut started,
        );
        DestroyEnvironmentBlock(environment).ok();
        done?;
        CloseHandle(started.hThread).ok();
        Ok(Started(OwnedHandle::from_raw_handle(started.hProcess.0)))
    }
}

/// Starts this same program for the person who is signed in. Only the system can.
pub fn start_for_person(args: &[&OsStr]) -> io::Result<Started> {
    let person = person().ok_or_else(|| io::Error::other("nobody is signed in"))?;
    start_with(HANDLE(person.as_raw_handle()), args)
}

/// Starts this same program as the system in another session.
pub(crate) fn start_in_session(session: u32, args: &[&OsStr]) -> io::Result<Started> {
    let (mut own, mut new) = (HANDLE::default(), HANDLE::default());
    // SAFETY: the handles are ours after the calls, and `session` is a number as Windows wants it.
    unsafe {
        let rights = TOKEN_DUPLICATE | TOKEN_QUERY;
        OpenProcessToken(GetCurrentProcess(), rights, &mut own)?;
        let own = OwnedHandle::from_raw_handle(own.0);
        DuplicateTokenEx(
            HANDLE(own.as_raw_handle()),
            TOKEN_ALL_ACCESS,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut new,
        )?;
        let new = OwnedHandle::from_raw_handle(new.0);
        let new = HANDLE(new.as_raw_handle());
        let size = size_of::<u32>() as u32;
        SetTokenInformation(new, TokenSessionId, (&raw const session).cast(), size)?;
        start_with(new, args)
    }
}

/// Puts something in the recycle bin of the person who is signed in. It needs a program of theirs:
/// as the system, Windows would take the bin of the system.
pub fn recycle_for_person(path: &Path) -> Result<(), String> {
    let path = path.to_owned();
    // A thread of its own, as this one may have lent rights that are too few to start programs.
    let done =
        std::thread::spawn(move || start_for_person(&[RECYCLE.as_ref(), path.as_os_str()])?.wait());
    match done.join() {
        Ok(Ok(0)) => Ok(()),
        Ok(Ok(_)) => Err("It cannot be deleted.".into()),
        Ok(Err(e)) => Err(format!("It cannot be deleted: {e}")),
        Err(_) => Err("It cannot be deleted.".into()),
    }
}

/// Starts this same program with the rights of an administrator, after Windows has asked for them.
pub fn start_as_admin(args: &[&OsStr]) -> Result<Started, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let program = HSTRING::from(program.as_path());
    let words = HSTRING::from_wide(&command_line(args));
    let mut what = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(words.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the texts live for the call, and the handle is ours after it.
    unsafe {
        ShellExecuteExW(&mut what).map_err(|e| e.message())?;
        if what.hProcess.is_invalid() {
            return Err("Windows did not say what became of it.".into());
        }
        Ok(Started(OwnedHandle::from_raw_handle(what.hProcess.0)))
    }
}

/// Waits until the program with this number has ended. At once when there is none.
pub fn wait_for_end_of(process: u32) {
    // SAFETY: the handle is closed after the wait.
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(p, INFINITE);
            CloseHandle(p).ok();
        }
    }
}

/// Lets words that this program prints show up in the console it was started from.
pub fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: a plain call. It fails when there is no console, and then nobody reads.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.ok();
}

/// Tells a person something when this program has no window of its own.
pub fn tell(words: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_OK, MB_SETFOREGROUND, MessageBoxW};
    let words = HSTRING::from(words);
    // SAFETY: the text lives for the call.
    unsafe { MessageBoxW(None, &words, w!("Bloodshare"), MB_OK | MB_SETFOREGROUND) };
}

/// Asks for Ctrl+Alt+Del. Windows lets only a service press it.
pub fn attention() -> Result<(), String> {
    if !is_agent() {
        return Err("Bloodshare must be installed on that computer for this.".into());
    }
    crate::service::ask_attention().map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn words_come_out_of_the_line_as_they_went_in() {
        let words = ["C:\\a b\\", "", "say \"hi\"", "\\\\pc\\x", "end\\\""];
        let all: Vec<OsString> = words.iter().map(OsString::from).collect();
        let all: Vec<&OsStr> = all.iter().map(OsString::as_os_str).collect();
        // The first word, the program, follows other rules.
        let line = [&[b'p'.into(), b' '.into()], &command_line(&all)[..]].concat();
        let line = HSTRING::from_wide(&line);
        let mut count = 0;
        // SAFETY: Windows gives `count` texts. They are few, and stay for this test.
        let read: Vec<String> = unsafe {
            let first = CommandLineToArgvW(&line, &mut count);
            let all = std::slice::from_raw_parts(first, count as usize);
            all.iter().map(|t| t.to_string().unwrap()).collect()
        };
        assert_eq!(read[1..], words);
    }

    #[test]
    fn only_the_system_can_take_the_part_of_a_person() {
        assert!(!is_signed_in());
        assert!(!act_as_person());
        // SAFETY: a plain call.
        unsafe { RevertToSelf() }.unwrap();
        assert!(!is_other_account());
        assert!(attention().is_err());
        assert!(person_name().is_some());
    }
}
