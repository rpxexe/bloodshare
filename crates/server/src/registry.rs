//! Which ID belongs to which key. An ID is never given away again.

use bloodshare_wire::{DeviceId, Identity, PeerKey};
use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub(crate) struct Registry {
    file: File,
    by_key: HashMap<PeerKey, DeviceId>,
    by_id: HashMap<DeviceId, PeerKey>,
}

impl Registry {
    pub(crate) fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display()).into()),
        };
        // A crash can leave half a last line. Nobody was told that ID yet.
        let whole = text.rfind('\n').map_or(0, |end| end + 1);
        let (mut by_key, mut by_id) = (HashMap::new(), HashMap::new());
        for (i, line) in text[..whole].lines().enumerate() {
            let entry = line
                .split_once(' ')
                .and_then(|(id, key)| Some((DeviceId::parse(id)?, PeerKey::from_hex(key)?)));
            let Some((id, key)) = entry else {
                return Err(format!("{}: line {} is damaged", path.display(), i + 1).into());
            };
            if by_key.insert(key, id).is_some() || by_id.insert(id, key).is_some() {
                return Err(format!("{}: line {} is there twice", path.display(), i + 1).into());
            }
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        if whole < text.len() {
            // Append-only handles may not cut a file on Windows.
            OpenOptions::new()
                .write(true)
                .open(path)?
                .set_len(whole as u64)?;
        }
        Ok(Self {
            file,
            by_key,
            by_id,
        })
    }

    pub(crate) fn id(&self, key: PeerKey) -> Option<DeviceId> {
        self.by_key.get(&key).copied()
    }

    /// A new ID for a key that has none. It is on the disk before anyone hears of it.
    pub(crate) fn add(&mut self, key: PeerKey) -> io::Result<DeviceId> {
        let id = loop {
            let number = getrandom::u32().map_err(io::Error::other)?;
            // `%` would favour some IDs, so numbers outside the range are drawn again.
            match DeviceId::new(number >> 2) {
                Some(id) if !self.by_id.contains_key(&id) => break id,
                _ => {}
            }
        };
        let line = format!("{} {}\n", id.number(), key.hex());
        let before = self.file.metadata()?.len();
        let written = self
            .file
            .write_all(line.as_bytes())
            .and_then(|()| self.file.sync_data());
        if let Err(e) = written {
            // Half a line in the middle would stop the next start.
            self.file.set_len(before).ok();
            return Err(e);
        }
        self.by_key.insert(key, id);
        self.by_id.insert(id, key);
        Ok(id)
    }
}

/// The server's own key. Every app is given it, so it is made once and never replaced.
pub(crate) fn identity(path: &Path) -> Result<Identity, Box<dyn Error>> {
    match fs::read(path) {
        Ok(both) => {
            let halves = both.split_at_checked(32);
            let (private, public) = halves.ok_or(format!("{} is damaged", path.display()))?;
            Ok(Identity::from_parts(private, public)?)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let me = Identity::generate()?;
            let new = path.with_extension("new");
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(&new)?;
            file.write_all(&[*me.private(), me.public().0].concat())?;
            file.sync_all()?;
            drop(file);
            fs::rename(new, path)?;
            Ok(me)
        }
        Err(e) => Err(format!("{}: {e}", path.display()).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_the_server_key_last_and_damage_is_not_passed_over() {
        let folder =
            std::env::temp_dir().join(format!("bloodshare-registry-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (path, secret) = (folder.join("ids.txt"), folder.join("server.key"));
        let (a, b) = (PeerKey([1; 32]), PeerKey([2; 32]));

        let mut r = Registry::open(&path).unwrap();
        let id = r.add(a).unwrap();
        drop(r);
        let whole = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{whole}1234")).unwrap();
        let mut r = Registry::open(&path).unwrap();
        assert_eq!((r.id(a), r.id(b)), (Some(id), None));
        let second = r.add(b).unwrap();
        assert_ne!(second, id);
        drop(r);
        let r = Registry::open(&path).unwrap();
        assert_eq!((r.id(a), r.id(b)), (Some(id), Some(second)));
        drop(r);
        fs::write(&path, format!("nonsense\n{whole}")).unwrap();
        assert!(Registry::open(&path).is_err());

        let key = identity(&secret).unwrap().public();
        assert_eq!(identity(&secret).unwrap().public(), key);
        fs::write(&secret, b"short").unwrap();
        assert!(identity(&secret).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
