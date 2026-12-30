//! A line between two programs on this computer: the window of a person, and the agent that runs
//! as the system. Each side can check who the other is.

use crate::person::own_session;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::core::{BOOL, HSTRING, PCWSTR};

/// Reading and writing, but not making another end of the same name, which `GENERIC_WRITE` holds.
const USE: u32 = 0x0012_019B;
const ROOM: u32 = 64 * 1024;

/// Reads and writes at once from two threads.
pub struct Pipe(OwnedHandle);

/// Waits for programs that want to talk.
pub struct PipeListener {
    name: HSTRING,
    system: bool,
    next: Pipe,
}

fn full_name(name: &str) -> String {
    format!("\\\\.\\pipe\\{name}-{}", own_session())
}

/// What the text says about who may use a thing. Freed when dropped.
pub(crate) struct Rights(PSECURITY_DESCRIPTOR);

impl Rights {
    pub(crate) fn new(text: &str) -> windows::core::Result<Self> {
        let mut rights = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the out-pointer is valid for the call.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(text),
                SDDL_REVISION_1,
                &mut rights,
                None,
            )
        }?;
        Ok(Self(rights))
    }

    /// Valid as long as `self` is.
    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }

    pub(crate) fn descriptor(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }
}

impl Drop for Rights {
    fn drop(&mut self) {
        // SAFETY: Windows gave it to be freed like this.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

impl PipeListener {
    /// Fails when another program has the name. People who are signed in at this session may
    /// connect. With `system`, the pipe shows that it belongs to the system, which only the
    /// system can do.
    pub fn new(name: &str, system: bool) -> io::Result<Self> {
        let name = HSTRING::from(full_name(name));
        let next = make(&name, system, true)?;
        Ok(Self { name, system, next })
    }

    pub fn accept(&mut self) -> io::Result<Pipe> {
        loop {
            let connected = self.next.wait(|o| {
                // SAFETY: `wait` keeps `o` until Windows is done with it.
                unsafe { ConnectNamedPipe(self.next.handle(), Some(o)) }
            });
            // The next one can connect only once there is another end.
            let next = make(&self.name, self.system, false)?;
            let pipe = std::mem::replace(&mut self.next, next);
            let mut session = 0;
            // SAFETY: the pipe is open.
            let known = unsafe { GetNamedPipeClientSessionId(pipe.handle(), &mut session) };
            if connected.is_ok() && known.is_ok() && session == own_session() {
                return Ok(pipe);
            }
        }
    }
}

fn make(name: &HSTRING, system: bool, first: bool) -> io::Result<Pipe> {
    // Whoever made the pipe can make more ends of it.
    let owner = if system {
        "O:SYD:P(A;;GA;;;SY)"
    } else {
        "D:P(A;;GA;;;OW)"
    };
    let rights = Rights::new(&format!("{owner}(A;;GA;;;BA)(A;;{USE:#x};;;IU)"))?;
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: `rights` lives for the call, and the handle is ours.
    unsafe {
        let handle = CreateNamedPipeW(
            name,
            mode,
            kind,
            PIPE_UNLIMITED_INSTANCES,
            ROOM,
            ROOM,
            0,
            Some(&rights.attributes()),
        );
        if handle.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe(OwnedHandle::from_raw_handle(handle.0)))
    }
}

impl Pipe {
    /// With `system`, only a pipe that belongs to the system will do: any program can take a name
    /// that is free.
    pub fn connect(name: &str, system: bool) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(USE)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            // The other side may see who we are, and not act as us.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(full_name(name))?;
        let pipe = Self(file.into());
        if system && !pipe.belongs_to_system() {
            return Err(io::Error::other(
                "another program took the place of the service",
            ));
        }
        Ok(pipe)
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    fn belongs_to_system(&self) -> bool {
        let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        // SAFETY: `owner` points into `all`, which is freed after the last use.
        unsafe {
            let read = GetSecurityInfo(
                self.handle(),
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                Some(&mut owner),
                None,
                None,
                None,
                Some(&mut all),
            );
            let right = read.is_ok() && IsWellKnownSid(owner, WinLocalSystemSid).as_bool();
            LocalFree(Some(HLOCAL(all.0)));
            right
        }
    }

    /// Whether the program at the other end runs with the rights of an administrator. Only the side
    /// that listened can ask, and only after it has read something.
    pub fn is_admin(&self) -> bool {
        self.is_in(WinBuiltinAdministratorsSid)
    }

    fn is_in(&self, group: WELL_KNOWN_SID_TYPE) -> bool {
        // SAFETY: this thread is itself again before the function returns, or the program ends.
        unsafe {
            if ImpersonateNamedPipeClient(self.handle()).is_err() {
                return false;
            }
            let is = belongs_to(group);
            if RevertToSelf().is_err() {
                std::process::abort();
            }
            is
        }
    }

    /// Ends the line for the other side too. Only for the side that listened.
    pub fn close(&self) {
        // SAFETY: the pipe is open.
        unsafe { DisconnectNamedPipe(self.handle()) }.ok();
    }

    /// Begins something that Windows does by itself, and waits until it is done.
    fn wait(
        &self,
        begin: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        // SAFETY: `o`, the event, and what `begin` borrowed all outlive the wait.
        unsafe {
            let event = CreateEventW(None, true, false, PCWSTR::null())?;
            let _event = OwnedHandle::from_raw_handle(event.0);
            let mut o = OVERLAPPED {
                hEvent: event,
                ..Default::default()
            };
            match begin(&mut o) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => return Ok(0),
                Err(e) => return Err(e.into()),
            }
            let mut n = 0;
            GetOverlappedResult(self.handle(), &o, &mut n, true)?;
            Ok(n as usize)
        }
    }
}

/// Whether this thread has the rights of a group.
pub(crate) fn belongs_to(group: WELL_KNOWN_SID_TYPE) -> bool {
    let mut sid = [0_u64; 9];
    let mut size = size_of_val(&sid) as u32;
    let at = PSID(sid.as_mut_ptr().cast());
    let mut is = BOOL(0);
    // SAFETY: `size` says how much room there is, and `sid` lives for both calls.
    unsafe {
        CreateWellKnownSid(group, None, Some(at), &mut size).is_ok()
            && CheckTokenMembership(None, at, &mut is).is_ok()
            && is.as_bool()
    }
}

/// Whether this program runs with the rights of an administrator.
pub fn is_admin() -> bool {
    belongs_to(WinBuiltinAdministratorsSid)
}

impl Read for &Pipe {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let read = self.wait(|o| {
            // SAFETY: `wait` does not return before Windows is done with `to`.
            unsafe { ReadFile(self.handle(), Some(to), None, Some(o)) }
        });
        let ends = [ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED].map(|e| Some(e.0 as i32));
        match read {
            Err(e) if ends.contains(&e.raw_os_error()) => Ok(0),
            r => r,
        }
    }
}

impl Write for &Pipe {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.wait(|o| {
            // SAFETY: `wait` does not return before Windows is done with `from`.
            unsafe { WriteFile(self.handle(), Some(from), None, Some(o)) }
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn both_sides_talk_at_once_and_know_who_the_other_is() {
        let name = format!("bloodshare-test-{}", std::process::id());
        assert!(Pipe::connect(&name, false).is_err());
        let mut listener = PipeListener::new(&name, false).unwrap();
        let (came, comes) = std::sync::mpsc::channel();
        assert!(
            PipeListener::new(&name, false).is_err(),
            "the name is taken"
        );
        std::thread::spawn(move || while came.send(listener.accept().unwrap()).is_ok() {});
        let false_one = Pipe::connect(&name, true).err().unwrap();
        assert!(false_one.to_string().contains("took the place"));

        // There is no free end for a moment after somebody connected.
        let here = std::iter::repeat_with(|| Pipe::connect(&name, false))
            .inspect(|p| std::thread::sleep(Duration::from_millis(if p.is_ok() { 0 } else { 20 })))
            .take(100)
            .find_map(Result::ok);
        let here = Arc::new(here.unwrap());
        // The false one may have come and gone before.
        std::thread::sleep(Duration::from_millis(100));
        let there = comes.try_iter().last().unwrap();
        // A read that waits must not hold up a write on the same side.
        let reading = here.clone();
        let read = std::thread::spawn(move || {
            let mut words = [0; 5];
            (&*reading).read_exact(&mut words).unwrap();
            assert_eq!((&*reading).read(&mut words).unwrap(), 0, "the end");
            words
        });
        std::thread::sleep(Duration::from_millis(50));
        (&*here).write_all(b"hello").unwrap();
        let mut words = [0; 5];
        (&there).read_exact(&mut words).unwrap();
        assert_eq!(&words, b"hello");
        assert!(there.is_in(WinWorldSid) && !there.is_in(WinLocalSystemSid));
        assert_eq!(there.is_admin(), is_admin());
        (&there).write_all(b"there").unwrap();
        // Closing throws away what was not read yet.
        std::thread::sleep(Duration::from_millis(100));
        there.close();
        assert_eq!(&read.join().unwrap(), b"there");
    }
}
