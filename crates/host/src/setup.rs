//! Putting Bloodshare on this computer for good, and taking it off again. All of it needs the rights
//! of an administrator.

use crate::pipe::Rights;
use crate::service::{NAME, is_installed};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{DACL_SECURITY_INFORMATION, SetFileSecurityW};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Services::*;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, HSTRING, Interface, Owned, PCWSTR, PWSTR, w};

const UNINSTALL: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Bloodshare");
const RULE: &str = "name=Bloodshare";

/// A folder of Windows, or of the person whose token `person` is.
pub(crate) fn known(folder: &GUID, person: Option<HANDLE>) -> Result<PathBuf, String> {
    // Asked of Windows and not of the environment, which any program of this person can change.
    // SAFETY: Windows gives a text that ends with zero, to be freed as below.
    unsafe {
        let path =
            SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, person).map_err(|e| e.message())?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from).map_err(|e| e.to_string())
    }
}

/// Where Bloodshare is once it is installed. Only administrators can change what is in there.
pub fn program_folder() -> Result<PathBuf, String> {
    Ok(known(&FOLDERID_ProgramFiles, None)?.join("Bloodshare"))
}

/// Makes a folder that only the system and administrators can look into.
pub fn make_private_folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rights = Rights::new("D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)").map_err(|e| e.message())?;
    let name = HSTRING::from(path);
    // SAFETY: both live for the call.
    let set = unsafe { SetFileSecurityW(&name, DACL_SECURITY_INFORMATION, rights.descriptor()) };
    set.ok().map_err(|e| e.message())
}

/// Puts files into a folder, all of them or none. A program that runs can be given another name but
/// not be overwritten, so the old ones step aside until [`sweep`] can delete them.
pub fn replace_files(folder: &Path, files: &[(&str, &[u8])]) -> Result<(), String> {
    let words = |e: io::Error| format!("The files cannot be put in {}: {e}", folder.display());
    std::fs::create_dir_all(folder).map_err(words)?;
    sweep(folder);
    let number = std::process::id();
    for (name, data) in files {
        std::fs::write(folder.join(format!("{name}.new")), data).map_err(words)?;
    }
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut swap = |name: &str| -> io::Result<()> {
        let (place, old) = (
            folder.join(name),
            folder.join(format!("{name}.{number}.old")),
        );
        let had = place.exists();
        if had {
            std::fs::rename(&place, &old)?;
        }
        done.push((place.clone(), had.then_some(old)));
        std::fs::rename(folder.join(format!("{name}.new")), place)
    };
    if let Err(e) = files.iter().try_for_each(|(name, _)| swap(name)) {
        for (place, old) in done.iter().rev() {
            if let Some(old) = old {
                std::fs::rename(old, place).ok();
            }
        }
        return Err(words(e));
    }
    sweep(folder);
    Ok(())
}

/// Deletes the files that stepped aside, now or at the next start of Windows.
pub fn sweep(folder: &Path) {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for file in files.map(|f| f.path()) {
        if stepped_aside(&file) && std::fs::remove_file(&file).is_err() {
            delete_later(&file);
        }
    }
}

/// Whether a file is one of ours with the name that [`replace_files`] gives. A copy that is not
/// installed can lie among other files of the person.
fn stepped_aside(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut parts = name.rsplit('.');
    parts.next() == Some("old")
        && parts.next().is_some_and(|n| n.parse::<u32>().is_ok())
        && name.starts_with("bloodshare")
}

fn delete_later(path: &Path) {
    // SAFETY: the text lives for the call. Without a new name it means deleting.
    unsafe {
        MoveFileExW(&HSTRING::from(path), None, MOVEFILE_DELAY_UNTIL_REBOOT).ok();
    }
}

fn service(rights: u32) -> windows::core::Result<Owned<SC_HANDLE>> {
    // SAFETY: the handles are closed when dropped.
    unsafe {
        let manager = Owned::new(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        Ok(Owned::new(OpenServiceW(*manager, NAME, rights)?))
    }
}

/// Ends the service, if there is one that runs, and waits for it.
pub fn stop_service() -> Result<(), String> {
    if !is_installed() {
        return Ok(());
    }
    let words = |e: windows::core::Error| format!("The service cannot be ended: {}", e.message());
    let service = service(SERVICE_STOP | SERVICE_QUERY_STATUS).map_err(words)?;
    let mut status = SERVICE_STATUS::default();
    // SAFETY: the handle is open. Ending one that does not run fails, and that is fine.
    unsafe { ControlService(*service, SERVICE_CONTROL_STOP, &mut status) }.ok();
    let since = Instant::now();
    loop {
        // SAFETY: the handle is open.
        unsafe { QueryServiceStatus(*service, &mut status) }.map_err(words)?;
        if status.dwCurrentState == SERVICE_STOPPED {
            return Ok(());
        }
        if since.elapsed() > Duration::from_secs(20) {
            return Err("The service does not end.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn start_service() -> Result<(), String> {
    let words = |e: windows::core::Error| format!("The service cannot start: {}", e.message());
    let service = service(SERVICE_START).map_err(words)?;
    // SAFETY: the handle is open.
    unsafe { StartServiceW(*service, None) }.map_err(words)
}

/// Makes the service, the rule for the firewall, the entry in the start menu and the one in the list
/// of programs. `program` must already be in its place.
pub fn register(program: &Path, version: &str) -> Result<(), String> {
    if !is_installed() {
        make_service(program).map_err(|e| format!("No service can be made: {}", e.message()))?;
    }
    let path = format!("program={}", program.display());
    netsh(&["delete", "rule", RULE]).ok();
    // Not in public networks, such as those of a hotel.
    netsh(&[
        "add",
        "rule",
        RULE,
        "dir=in",
        "action=allow",
        "profile=private,domain",
        &path,
    ])?;
    shortcut(program).map_err(|e| format!("No entry in the start menu: {}", e.message()))?;
    let program = program.display();
    for (name, value) in [
        (w!("DisplayName"), "Bloodshare".to_owned()),
        (w!("DisplayVersion"), version.to_owned()),
        (w!("DisplayIcon"), program.to_string()),
        (w!("UninstallString"), format!("\"{program}\" --uninstall")),
    ] {
        let words: Vec<u16> = value.encode_utf16().chain([0]).collect();
        // SAFETY: `words` lives for the call and its size is right.
        unsafe {
            RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                UNINSTALL,
                name,
                REG_SZ.0,
                Some(words.as_ptr().cast()),
                size_of_val(&words[..]) as u32,
            )
        }
        .ok()
        .map_err(|e| e.message())?;
    }
    Ok(())
}

fn make_service(program: &Path) -> windows::core::Result<()> {
    // In quotes, or Windows would first try `C:\Program.exe`.
    let command = HSTRING::from(format!("\"{}\" --service", program.display()));
    // SAFETY: all texts and structs live for the calls, and the handles are closed when dropped.
    unsafe {
        let rights = SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE;
        let manager = Owned::new(OpenSCManagerW(None, None, rights)?);
        let service = Owned::new(CreateServiceW(
            *manager,
            NAME,
            NAME,
            SERVICE_CHANGE_CONFIG | SERVICE_START,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_AUTO_START,
            SERVICE_ERROR_NORMAL,
            &command,
            None,
            None,
            None,
            None,
            None,
        )?);
        let mut words: Vec<u16> =
            "Lets people you allow use this computer from elsewhere, also before anybody signs in.\0"
                .encode_utf16()
                .collect();
        let description = SERVICE_DESCRIPTIONW {
            lpDescription: PWSTR(words.as_mut_ptr()),
        };
        let about = (&raw const description).cast();
        ChangeServiceConfig2W(*service, SERVICE_CONFIG_DESCRIPTION, Some(about))?;
        let mut again = SC_ACTION {
            Type: SC_ACTION_RESTART,
            Delay: 5000,
        };
        let actions = SERVICE_FAILURE_ACTIONSW {
            dwResetPeriod: 24 * 3600,
            cActions: 1,
            lpsaActions: &mut again,
            ..Default::default()
        };
        let about = (&raw const actions).cast();
        ChangeServiceConfig2W(*service, SERVICE_CONFIG_FAILURE_ACTIONS, Some(about))
    }
}

/// Undoes [`register`], and takes the program away. What Bloodshare knows about this computer stays
/// in `keep`, so that it has the same ID when it is installed again.
pub fn unregister(folder: &Path, keep: &str) -> Result<(), String> {
    stop_service()?;
    if is_installed() {
        const DELETE: u32 = 0x0001_0000;
        let words = |e: windows::core::Error| format!("The service stays: {}", e.message());
        let service = service(DELETE).map_err(words)?;
        // SAFETY: the handle is open.
        unsafe { DeleteService(*service) }.map_err(words)?;
    }
    netsh(&["delete", "rule", RULE]).ok();
    if let Ok(link) = link() {
        std::fs::remove_file(link).ok();
    }
    // SAFETY: a plain call.
    let _ = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, UNINSTALL) };
    let files = std::fs::read_dir(folder).map_err(|e| e.to_string())?;
    for path in files.flatten().map(|f| f.path()) {
        if path.file_name().is_some_and(|n| n == keep) || path.is_dir() {
            continue;
        }
        if std::fs::remove_file(&path).is_err() {
            // This program itself. It gets a name that a new installation does not use, or that one
            // would be gone at the next start of Windows.
            let number = std::process::id();
            let old = path.with_extension(format!("{number}.old"));
            match std::fs::rename(&path, &old) {
                Ok(()) => delete_later(&old),
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
    }
    Ok(())
}

fn netsh(words: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut path = [0_u16; 260];
    // SAFETY: the slice says how much room there is.
    let n = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    let system = path.get(..n).filter(|p| !p.is_empty());
    let system = system.ok_or("Windows gave no folder of its own")?;
    let done = Command::new(PathBuf::from(String::from_utf16_lossy(system)).join("netsh.exe"))
        .args(["advfirewall", "firewall"])
        .args(words)
        .creation_flags(NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("The firewall does not take the rule for Bloodshare.".into());
    }
    Ok(())
}

fn link() -> Result<PathBuf, String> {
    Ok(known(&FOLDERID_CommonPrograms, None)?.join("Bloodshare.lnk"))
}

fn shortcut(program: &Path) -> windows::core::Result<()> {
    let link =
        link().map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e))?;
    // SAFETY: plain calls on live objects.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(program))?;
        shell
            .cast::<IPersistFile>()?
            .Save(&HSTRING::from(link.as_path()), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_replaced_together_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("bloodshare-files-{}", std::process::id()));
        let read = |n: &str| std::fs::read(folder.join(n)).unwrap();
        let [one, two] = ["bloodshare.exe", "bloodshare_core.dll"];
        std::fs::create_dir_all(&folder).unwrap();
        for not_ours in ["letter.old", "letter.12.old", "bloodshare.old"] {
            std::fs::write(folder.join(not_ours), b"").unwrap();
        }
        replace_files(&folder, &[(one, b"1"), (two, b"1")]).unwrap();
        replace_files(&folder, &[(one, b"2"), (two, b"2")]).unwrap();
        assert_eq!((read(one), read(two)), (b"2".to_vec(), b"2".to_vec()));
        assert_eq!(
            std::fs::read_dir(&folder).unwrap().count(),
            5,
            "only what is not ours is left over"
        );

        // Nobody can move a file that is held open without sharing.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(folder.join(two))
            .unwrap();
        assert!(replace_files(&folder, &[(one, b"3"), (two, b"3")]).is_err());
        drop(held);
        assert_eq!((read(one), read(two)), (b"2".to_vec(), b"2".to_vec()));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
