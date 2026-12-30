use std::path::Path;
use windows::Win32::Storage::FileSystem::{GetLogicalDrives, MOVE_FILE_FLAGS, MoveFileExW};
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR};

/// The drives of this computer, such as `C:\\`.
pub fn drives() -> Vec<String> {
    // SAFETY: a plain call. Bit 0 is drive A.
    let bits = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|d| bits >> (d - b'A') & 1 != 0)
        .map(|d| format!("{}:\\", char::from(d)))
        .collect()
}

/// Gives a file or folder another name on the same drive. Never takes the place of another.
pub fn move_new(from: &Path, to: &Path) -> Result<(), String> {
    let (from, to) = (HSTRING::from(from), HSTRING::from(to));
    // SAFETY: both texts live for the call. Without a flag it does not replace anything.
    unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }
        .map_err(|e| format!("It cannot be renamed: {}", e.message()))
}

/// Puts a file or folder in the recycle bin. Where a drive has none, it is gone.
pub fn recycle(path: &Path) -> Result<(), String> {
    // A list of paths, which ends with an empty one.
    let mut from: Vec<u16> = HSTRING::from(path).to_vec();
    from.extend([0, 0]);
    let mut what = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` lives for the call and ends as Windows wants it.
    let code = unsafe { SHFileOperationW(&mut what) };
    if code != 0 || what.fAnyOperationsAborted.as_bool() {
        return Err(format!("It cannot be deleted. Windows says {code}."));
    }
    Ok(())
}
