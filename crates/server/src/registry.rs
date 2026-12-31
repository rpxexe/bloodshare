//! Which ID belongs to which key. An ID is never given away again.
//!
//! IDs are worked out from the key of the computer, so that they come out the same when a web host
//! has thrown the list away. The key of the server goes in too: otherwise anybody could try out
//! keys at home until one has the ID of somebody else.

use bloodshare_wire::{Alias, DeviceId, Identity, PeerKey};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub(crate) struct Registry {
    file: File,
    secret: [u8; 32],
    by_key: HashMap<PeerKey, DeviceId>,
    by_id: HashMap<DeviceId, PeerKey>,
}

/// The ID of `key`, or the next one to try when that is taken.
fn worked_out(secret: &[u8; 32], key: PeerKey, tries: u32) -> Option<DeviceId> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).ok()?;
    mac.update(b"bloodshare-id/1");
    mac.update(&key.0);
    mac.update(&tries.to_be_bytes());
    let bytes = mac.finalize().into_bytes();
    let number = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    // `%` would favour some IDs, so numbers outside the range are passed over.
    DeviceId::new(number >> 2)
}

impl Registry {
    pub(crate) fn open(path: &Path, secret: &[u8; 32]) -> Result<Self, Box<dyn Error>> {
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
            secret: *secret,
            by_key,
            by_id,
        })
    }

    pub(crate) fn id(&self, key: PeerKey) -> Option<DeviceId> {
        self.by_key.get(&key).copied()
    }

    /// A new ID for a key that has none. It is on the disk before anyone hears of it.
    pub(crate) fn add(&mut self, key: PeerKey) -> io::Result<DeviceId> {
        let id = (0..=u32::MAX)
            .filter_map(|tries| worked_out(&self.secret, key, tries))
            .find(|id| !self.by_id.contains_key(id))
            .ok_or_else(|| io::Error::other("there is no free ID"))?;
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

/// Which name belongs to which ID. A name that was given back is free for anyone.
pub(crate) struct Aliases {
    path: PathBuf,
    by_name: HashMap<Alias, DeviceId>,
}

impl Aliases {
    pub(crate) fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display()).into()),
        };
        let mut by_name = HashMap::new();
        for (i, line) in text.lines().enumerate() {
            let entry = line
                .split_once(' ')
                .and_then(|(id, name)| Some((Alias::parse(name)?, DeviceId::parse(id)?)));
            let (name, id) =
                entry.ok_or_else(|| format!("{}: line {} is damaged", path.display(), i + 1))?;
            by_name.insert(name, id);
        }
        Ok(Self {
            path: path.to_owned(),
            by_name,
        })
    }

    pub(crate) fn id(&self, name: &Alias) -> Option<DeviceId> {
        self.by_name.get(name).copied()
    }

    /// Gives `id` this name instead of the one it had. `false` when another computer has it.
    ///
    /// shortcut: writes the whole list each time. Upgrade when a server has many thousand names.
    pub(crate) fn set(&mut self, id: DeviceId, name: Option<Alias>) -> io::Result<bool> {
        let now = name.as_ref().and_then(|n| self.id(n));
        if now.is_some_and(|other| other != id) {
            return Ok(false);
        }
        let mut new = self.by_name.clone();
        new.retain(|_, of| *of != id);
        new.extend(name.map(|n| (n, id)));
        if new != self.by_name {
            let line = |(n, i): (&Alias, &DeviceId)| format!("{} {n}\n", i.number());
            let text: String = new.iter().map(line).collect();
            let half = self.path.with_extension("new");
            let mut file = File::create(&half)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(half, &self.path)?;
            self.by_name = new;
        }
        Ok(true)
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
    fn a_name_has_one_computer_and_a_computer_one_name() {
        let path = std::env::temp_dir().join(format!("bloodshare-names-{}", std::process::id()));
        let [a, b] = [123_456_789, 987_654_321].map(|n| DeviceId::new(n).unwrap());
        let [desk, door] = ["desk", "door"].map(|n| Alias::parse(n).unwrap());
        let mut all = Aliases::open(&path).unwrap();
        assert!(all.set(a, Some(desk.clone())).unwrap());
        assert!(!all.set(b, Some(desk.clone())).unwrap());
        assert!(all.set(a, Some(door.clone())).unwrap());
        assert!(all.set(b, Some(desk.clone())).unwrap());
        let mut all = Aliases::open(&path).unwrap();
        assert_eq!((all.id(&door), all.id(&desk)), (Some(a), Some(b)));
        assert!(all.set(a, None).unwrap());
        assert_eq!(Aliases::open(&path).unwrap().id(&door), None);
        fs::write(&path, "nonsense\n").unwrap();
        assert!(Aliases::open(&path).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn ids_and_the_server_key_last_and_damage_is_not_passed_over() {
        let folder =
            std::env::temp_dir().join(format!("bloodshare-registry-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (path, secret) = (folder.join("ids.txt"), folder.join("server.key"));
        let (a, b) = (PeerKey([1; 32]), PeerKey([2; 32]));

        let mut r = Registry::open(&path, &[7; 32]).unwrap();
        let id = r.add(a).unwrap();
        drop(r);
        let whole = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{whole}1234")).unwrap();
        let mut r = Registry::open(&path, &[7; 32]).unwrap();
        assert_eq!((r.id(a), r.id(b)), (Some(id), None));
        let second = r.add(b).unwrap();
        assert_ne!(second, id);
        drop(r);
        let r = Registry::open(&path, &[7; 32]).unwrap();
        assert_eq!((r.id(a), r.id(b)), (Some(id), Some(second)));
        drop(r);
        fs::remove_file(&path).unwrap();
        let mut r = Registry::open(&path, &[7; 32]).unwrap();
        assert_eq!((r.add(b).unwrap(), r.add(a).unwrap()), (second, id));
        drop(r);
        fs::remove_file(&path).unwrap();
        assert_ne!(Registry::open(&path, &[8; 32]).unwrap().add(a).unwrap(), id);
        fs::write(&path, format!("nonsense\n{whole}")).unwrap();
        assert!(Registry::open(&path, &[7; 32]).is_err());

        let key = identity(&secret).unwrap().public();
        assert_eq!(identity(&secret).unwrap().public(), key);
        fs::write(&secret, b"short").unwrap();
        assert!(identity(&secret).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
