//! Putting Bloodshare on this computer for good, taking it off again, and newer versions.

use crate::store::Store;
use bloodshare_host::{
    is_admin, is_installed, is_other_account, make_private_folder, program_folder, register,
    replace_files, start_service, stop_service, tell, unregister,
};
use bloodshare_wire::{Release, ReleaseKey, Version};
use std::path::{Path, PathBuf};

const PROGRAM: &str = "bloodshare.exe";
const LIBRARY: &str = "bloodshare_core.dll";
/// Whose new versions this program takes. Set when it is built; without it, it takes none.
const RELEASE_KEY: Option<&str> = option_env!("BLOODSHARE_RELEASE_KEY");
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn release_key() -> Option<ReleaseKey> {
    ReleaseKey::from_hex(RELEASE_KEY?)
}

/// Whether `other` is newer than this program.
pub(crate) fn is_newer(other: Version) -> bool {
    Version::parse(VERSION).is_some_and(|own| other > own)
}

/// Where the installed program is.
pub(crate) fn program() -> Result<PathBuf, String> {
    Ok(program_folder()?.join(PROGRAM))
}

fn own_folder() -> Result<PathBuf, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(own.parent().ok_or("This program is nowhere.")?.to_owned())
}

/// Clears away what a new version left of the one before.
pub(crate) fn sweep() {
    if let Ok(folder) = own_folder() {
        bloodshare_host::sweep(&folder);
    }
}

pub(crate) fn install() -> Result<(), String> {
    if !is_admin() {
        return Err("Only an administrator can install Bloodshare.".into());
    }
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let read = |p: PathBuf| std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
    let library = read(own_folder()?.join(LIBRARY))?;
    let program = read(own)?;
    let folder = program_folder()?;
    stop_service()?;
    let done = put(&folder, &library, &program);
    if done.is_err() && is_installed() {
        // The one that was there goes on.
        start_service().ok();
    }
    done
}

fn put(folder: &Path, library: &[u8], program: &[u8]) -> Result<(), String> {
    replace_files(folder, &[(LIBRARY, library), (PROGRAM, program)])?;
    make_private_folder(&folder.join(Store::OF_COMPUTER))?;
    // So the computer keeps the ID and the settings that it had before.
    let first = !Store::of_computer()?.has_key();
    let other = is_other_account();
    if !other && let Ok(before) = Store::open() {
        let moved = Store::of_computer()?.take_over(&before);
        moved.map_err(|e| format!("The settings cannot be taken along: {e}"))?;
    }
    register(&folder.join(PROGRAM), VERSION)?;
    start_service()?;
    if first && other {
        tell(
            "Bloodshare is installed. It was installed with another account than the one that is \
             signed in, so it could not take the settings along. This computer has a new ID and a \
             new key, and no password. Set them under \"Who may come in\".",
        );
    }
    Ok(())
}

pub(crate) fn uninstall() -> Result<(), String> {
    if !is_admin() {
        return Err("Only an administrator can remove Bloodshare.".into());
    }
    unregister(&program_folder()?, Store::OF_COMPUTER)
}

/// Puts a new version in the place of this one, if it is from the makers and newer. An older one is
/// refused too: it could bring back a hole that was closed.
pub(crate) fn update(file: &[u8]) -> Result<(), String> {
    let key = release_key().ok_or("This Bloodshare was built without a key for new versions.")?;
    let release = Release::open(file, &key)?;
    if !is_newer(release.version) {
        return Err(format!(
            "Version {} is not newer than this one.",
            release.version
        ));
    }
    let files = [
        (LIBRARY, &release.library[..]),
        (PROGRAM, &release.program[..]),
    ];
    if !is_installed() {
        return replace_files(&own_folder()?, &files);
    }
    let folder = program_folder()?;
    stop_service()?;
    let done = replace_files(&folder, &files)
        .and_then(|()| register(&folder.join(PROGRAM), &release.version.to_string()));
    // Also when it failed: then the old one goes on.
    start_service()?;
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_later_versions_are_newer() {
        let Version(a, b, c) = Version::parse(VERSION).unwrap();
        assert!(is_newer(Version(a, b, c + 1)));
        assert!(!is_newer(Version(a, b, c)));
        assert!(!is_newer(Version(0, 0, 9)));
    }
}
