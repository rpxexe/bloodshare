//! For whoever makes the releases: makes the key, and packs and signs a new version.
//! Keep the key off the server. Whoever has it can put a program on every computer.

use bloodshare_wire::{PeerKey, Release, Version};
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;

const USAGE: &str = "usage: bloodshare-release new-key KEY-FILE
       bloodshare-release sign KEY-FILE VERSION PROGRAM LIBRARY RELEASE-FILE";

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["new-key", path] => {
            let mut secret = [0; 32];
            getrandom::fill(&mut secret)?;
            // Never over another key: programs out there may already trust it.
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(path).map_err(|e| format!("{path}: {e}"))?;
            writeln!(file, "{}", PeerKey(secret).hex())?;
            file.sync_all()?;
            println!("Build Bloodshare with this in the environment:");
            println!("BLOODSHARE_RELEASE_KEY={}", Release::public_key(&secret));
        }
        ["sign", key, version, program, library, out] => {
            let read = |path: &str| fs::read(path).map_err(|e| format!("{path}: {e}"));
            let text = String::from_utf8(read(key)?)?;
            let secret = PeerKey::from_hex(text.trim()).ok_or(format!("{key} holds no key"))?;
            let version = Version::parse(version).ok_or("a version looks like 1.2.3")?;
            let release = Release {
                version,
                program: read(program)?,
                library: read(library)?,
            };
            fs::write(out, release.sign(&secret.0)?)?;
            println!(
                "{out} is version {version}. Put it into the server's data folder as release."
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
