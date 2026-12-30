//! What stays on this computer between runs: its own key, the keys of computers it knows, the
//! server, and who may come in.

use bloodshare_session::Access;
use bloodshare_wire::{Identity, PeerKey, ServerAddress};
use std::error::Error;
use std::path::PathBuf;
use std::{env, fs, io};

pub(crate) struct Store {
    folder: PathBuf,
}

impl Store {
    pub(crate) fn open() -> Result<Self, Box<dyn Error>> {
        let base = env::var_os("LOCALAPPDATA").ok_or("Windows gave no folder for app data")?;
        Ok(Self::at(PathBuf::from(base).join("Bloodshare"))?)
    }

    pub(crate) fn at(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        Ok(Self { folder })
    }

    /// Made on the first run. A key that is there but cannot be read is an error, never a reason
    /// for a new one: every computer that knows this one would then see a stranger.
    pub(crate) fn identity(&self) -> Result<Identity, Box<dyn Error>> {
        let file = self.folder.join("identity");
        match fs::read(&file) {
            Ok(hidden) => {
                let both = bloodshare_host::unprotect(&hidden)?;
                let (private, public) =
                    both.split_at_checked(32).ok_or("the key file is damaged")?;
                Ok(Identity::from_parts(private, public)?)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let me = Identity::generate()?;
                let both = [*me.private(), me.public().0].concat();
                self.write("identity", &bloodshare_host::protect(&both)?)?;
                Ok(me)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Whole or not at all, so that a crash leaves the old file.
    fn write(&self, name: &str, data: &[u8]) -> io::Result<()> {
        let new = self.folder.join(format!("{name}.new"));
        fs::write(&new, data)?;
        fs::rename(new, self.folder.join(name))
    }

    fn write_pairs(&self, name: &str, pairs: &[(String, String)]) -> io::Result<()> {
        let text: String = pairs.iter().map(|(a, k)| format!("{a} {k}\n")).collect();
        self.write(name, text.as_bytes())
    }

    /// Lines of a computer and what is known of it.
    fn pairs(&self, name: &str) -> io::Result<Vec<(String, String)>> {
        match fs::read_to_string(self.folder.join(name)) {
            Ok(text) => Ok(text
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(a, k)| (a.to_owned(), k.to_owned()))
                .collect()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The key that `computer` had before, as [`PeerKey::hex`] writes it. The name of a computer has
    /// no spaces.
    pub(crate) fn known_key(&self, computer: &str) -> io::Result<Option<String>> {
        Ok(self
            .pairs("known.txt")?
            .into_iter()
            .find(|(a, _)| a == computer)
            .map(|(_, k)| k))
    }

    /// Replaces what was known of `computer`; `None` forgets it.
    pub(crate) fn remember(&self, computer: &str, key: Option<PeerKey>) -> io::Result<()> {
        let mut known = self.pairs("known.txt")?;
        known.retain(|(a, _)| a != computer);
        known.extend(key.map(|k| (computer.to_owned(), k.hex())));
        self.write_pairs("known.txt", &known)
    }

    /// The network cards of `computer`, by which it can be woken.
    pub(crate) fn adapters(&self, computer: &str) -> io::Result<Vec<[u8; 6]>> {
        let hex = |t: &str| {
            let n = u64::from_str_radix(t, 16).ok().filter(|_| t.len() == 12)?;
            n.to_be_bytes()[2..].try_into().ok()
        };
        let all = self.pairs("adapters.txt")?;
        let of = all.iter().find(|(c, _)| c == computer);
        Ok(of
            .map(|(_, macs)| macs.split(' ').filter_map(hex).collect())
            .unwrap_or_default())
    }

    pub(crate) fn set_adapters(&self, computer: &str, macs: &[[u8; 6]]) -> io::Result<()> {
        let mut all = self.pairs("adapters.txt")?;
        all.retain(|(c, _)| c != computer);
        // Another computer sent them. Nobody has more cards than that.
        let macs = macs.iter().take(8);
        let hex = macs.map(|m| m.iter().map(|b| format!("{b:02x}")).collect::<String>());
        all.push((computer.to_owned(), hex.collect::<Vec<_>>().join(" ")));
        self.write_pairs("adapters.txt", &all)
    }

    /// Where [`Self::access`] is read from, to tell a person.
    pub(crate) fn access_file(&self) -> PathBuf {
        self.folder.join("access")
    }

    pub(crate) fn access(&self) -> Result<Access, Box<dyn Error>> {
        match fs::read(self.access_file()) {
            Ok(hidden) => Ok(Access::from_bytes(&bloodshare_host::unprotect(&hidden)?)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Access::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub(crate) fn set_access(&self, access: &Access) -> Result<(), Box<dyn Error>> {
        let hidden = bloodshare_host::protect(&access.to_bytes()?)?;
        Ok(self.write("access", &hidden)?)
    }

    /// `None` when there is none, or the file holds no server.
    pub(crate) fn server(&self) -> io::Result<Option<ServerAddress>> {
        match fs::read_to_string(self.folder.join("server.txt")) {
            Ok(text) => Ok(ServerAddress::parse(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(crate) fn set_server(&self, server: Option<&ServerAddress>) -> io::Result<()> {
        let text = server.map(ToString::to_string).unwrap_or_default();
        self.write("server.txt", text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_last_and_a_damaged_own_key_is_not_replaced() {
        let folder = env::temp_dir().join(format!("bloodshare-test-{}", std::process::id()));
        let store = Store::at(folder.clone()).unwrap();
        let key = store.identity().unwrap().public();
        assert_eq!(store.identity().unwrap().public(), key);

        let (a, b) = ("10.0.0.1:1", "123456789@desk:1");
        store.remember(a, Some(PeerKey([1; 32]))).unwrap();
        store.remember(b, Some(key)).unwrap();
        store.remember(a, Some(PeerKey([2; 32]))).unwrap();
        assert_eq!(store.known_key(a).unwrap(), Some("02".repeat(32)));
        store.remember(a, None).unwrap();
        assert_eq!(store.known_key(a).unwrap(), None);
        assert_eq!(store.known_key(b).unwrap(), Some(key.hex()));

        let macs = [[0, 1, 2, 3, 4, 255], [9; 6]];
        store.set_adapters(a, &macs).unwrap();
        store.set_adapters(b, &[]).unwrap();
        assert_eq!(store.adapters(a).unwrap(), macs);
        assert_eq!(store.adapters(b).unwrap(), [[0; 6]; 0]);

        assert_eq!(store.server().unwrap(), None);
        let server = ServerAddress::parse(&format!("desk#{}", key.hex())).unwrap();
        store.set_server(Some(&server)).unwrap();
        assert_eq!(store.server().unwrap(), Some(server));
        store.set_server(None).unwrap();
        assert_eq!(store.server().unwrap(), None);

        let mut access = store.access().unwrap();
        access.put(key, "Desk".into(), true);
        store.set_access(&access).unwrap();
        assert!(store.access().unwrap().list[0].blocked);
        fs::write(store.access_file(), b"damaged").unwrap();
        assert!(store.access().is_err(), "a lost block list must be noticed");

        fs::write(folder.join("identity"), b"damaged").unwrap();
        assert!(store.identity().is_err());
        assert_eq!(fs::read(folder.join("identity")).unwrap(), b"damaged");
        fs::remove_dir_all(folder).unwrap();
    }
}
