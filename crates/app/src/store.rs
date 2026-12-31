//! What stays on this computer between runs: its own key, the keys of computers it knows, the
//! server, and who may come in. An installed Bloodshare has a second store, for the computer.

use bloodshare_session::Access;
use bloodshare_wire::{Alias, DeviceId, Identity, PeerKey, ServerAddress};
use std::error::Error;
use std::path::PathBuf;
use std::{env, fs, io};

/// The server for all who set no other. The part behind `#` is its public key. Copies of the program
/// that are out there know no other one, so neither may change.
pub(crate) const SERVER: &str = "wss://bloodshare-zxgy.onrender.com\
    #b74c5c2a1f9b8867b67b0676c173ca5cf06664f8c8947efca7c58a3f1d04e92d";

#[derive(Clone)]
pub(crate) struct Store {
    folder: PathBuf,
    /// Belongs to the computer and not to a person. Its folder is closed to them.
    of_computer: bool,
}

/// Another computer that was looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Contact {
    /// As in the list of known keys.
    pub(crate) computer: String,
    /// When the last session opened, in seconds since 1970.
    pub(crate) last: u64,
    /// What the person here calls it. It may be empty.
    pub(crate) name: String,
}

/// How large the window can be drawn, in percent.
pub(crate) const SIZES: [u16; 8] = [75, 90, 100, 110, 125, 150, 175, 200];

/// How the window looks to this person, in the words of `bloodlust_art`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Looks {
    pub(crate) theme: String,
    pub(crate) motion: String,
    /// One of [`SIZES`].
    pub(crate) size: u16,
    /// "Connect" in place of "The Gate", and so on.
    pub(crate) plain: bool,
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            theme: "sanguine".into(),
            motion: "full".into(),
            size: 100,
            plain: false,
        }
    }
}

impl Store {
    pub(crate) fn open() -> Result<Self, Box<dyn Error>> {
        let base = env::var_os("LOCALAPPDATA").ok_or("Windows gave no folder for app data")?;
        Ok(Self::at(PathBuf::from(base).join("Bloodshare"))?)
    }

    pub(crate) fn at(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        let of_computer = false;
        Ok(Self {
            folder,
            of_computer,
        })
    }

    /// The name of the folder of [`Self::of_computer`], beside the installed program.
    pub(crate) const OF_COMPUTER: &str = "data";

    /// The installation makes its folder.
    pub(crate) fn of_computer() -> Result<Self, String> {
        Ok(Self {
            folder: bloodshare_host::program_folder()?.join(Self::OF_COMPUTER),
            of_computer: true,
        })
    }

    /// Takes the key and the settings of `other`, unless there is a key here already.
    pub(crate) fn take_over(&self, other: &Self) -> Result<(), Box<dyn Error>> {
        if self.has_key() {
            return Ok(());
        }
        // The key comes last, so that a try that broke off is made again.
        self.set_access(&other.access()?)?;
        self.set_server(other.server()?.as_ref())?;
        self.set_alias(other.alias().as_ref())?;
        self.set_identity(&other.identity()?)
    }

    pub(crate) fn has_key(&self) -> bool {
        self.folder.join("identity").exists()
    }

    fn protect(&self, data: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        Ok(if self.of_computer {
            bloodshare_host::protect_for_computer(data)?
        } else {
            bloodshare_host::protect(data)?
        })
    }

    fn set_identity(&self, me: &Identity) -> Result<(), Box<dyn Error>> {
        let both = [*me.private(), me.public().0].concat();
        Ok(self.write("identity", &self.protect(&both)?)?)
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
                self.set_identity(&me)?;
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
        let hidden = self.protect(&access.to_bytes()?)?;
        Ok(self.write("access", &hidden)?)
    }

    /// [`SERVER`] until somebody chose another one or none. `None` when the file holds no server.
    pub(crate) fn server(&self) -> io::Result<Option<ServerAddress>> {
        match fs::read_to_string(self.folder.join("server.txt")) {
            Ok(text) => Ok(ServerAddress::parse(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(ServerAddress::parse(SERVER)),
            Err(e) => Err(e),
        }
    }

    pub(crate) fn set_server(&self, server: Option<&ServerAddress>) -> io::Result<()> {
        let text = server.map(ToString::to_string).unwrap_or_default();
        self.write("server.txt", text.as_bytes())
    }

    /// The name that this computer has at its server, as far as it is known here.
    pub(crate) fn alias(&self) -> Option<Alias> {
        Alias::parse(&fs::read_to_string(self.folder.join("alias.txt")).ok()?)
    }

    pub(crate) fn set_alias(&self, alias: Option<&Alias>) -> io::Result<()> {
        let text = alias.map(ToString::to_string).unwrap_or_default();
        self.write("alias.txt", text.as_bytes())
    }

    /// The last ID that the server gave, for the command line.
    pub(crate) fn id(&self) -> Option<String> {
        let text = fs::read_to_string(self.folder.join("id.txt")).ok()?;
        (!text.is_empty()).then_some(text)
    }

    pub(crate) fn set_id(&self, id: Option<DeviceId>) -> io::Result<()> {
        let text = id.map(|i| i.to_string()).unwrap_or_default();
        self.write("id.txt", text.as_bytes())
    }

    /// The usual ones where nothing, or nothing that is known, is written.
    pub(crate) fn looks(&self) -> Looks {
        let mut looks = Looks::default();
        for (name, value) in self.pairs("looks.txt").unwrap_or_default() {
            match name.as_str() {
                "theme" => looks.theme = value,
                "motion" => looks.motion = value,
                "size" => {
                    let size = value.parse().ok().filter(|z| SIZES.contains(z));
                    looks.size = size.unwrap_or(looks.size);
                }
                "plain" => looks.plain = value == "true",
                _ => {}
            }
        }
        looks
    }

    pub(crate) fn set_looks(&self, looks: &Looks) -> io::Result<()> {
        let pairs = [
            ("theme", looks.theme.clone()),
            ("motion", looks.motion.clone()),
            ("size", looks.size.to_string()),
            ("plain", looks.plain.to_string()),
        ];
        self.write_pairs("looks.txt", &pairs.map(|(n, v)| (n.to_owned(), v)))
    }

    pub(crate) fn contacts(&self) -> io::Result<Vec<Contact>> {
        let read = |(computer, rest): (String, String)| {
            let (last, name) = rest.split_once(' ')?;
            Some(Contact {
                computer,
                last: last.parse().ok()?,
                name: name.to_owned(),
            })
        };
        Ok(self
            .pairs("computers.txt")?
            .into_iter()
            .filter_map(read)
            .collect())
    }

    pub(crate) fn set_contacts(&self, list: &[Contact]) -> io::Result<()> {
        let pair = |c: &Contact| (c.computer.clone(), format!("{} {}", c.last, c.name));
        let pairs: Vec<_> = list.iter().map(pair).collect();
        self.write_pairs("computers.txt", &pairs)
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

        assert_eq!(store.server().unwrap().unwrap().to_string(), SERVER);
        let server = ServerAddress::parse(&format!("desk#{}", key.hex())).unwrap();
        store.set_server(Some(&server)).unwrap();
        assert_eq!(store.server().unwrap(), Some(server));
        store.set_server(None).unwrap();
        assert_eq!(store.server().unwrap(), None);

        let contact = |computer: &str, name: &str| Contact {
            computer: computer.into(),
            last: 7,
            name: name.into(),
        };
        let list = [contact(a, "Mother's desk"), contact(b, "")];
        store.set_contacts(&list).unwrap();
        assert_eq!(store.contacts().unwrap(), list);

        assert_eq!(store.looks(), Looks::default());
        let looks = Looks {
            theme: "carmilla".into(),
            motion: "calm".into(),
            size: 125,
            plain: true,
        };
        store.set_looks(&looks).unwrap();
        assert_eq!(store.looks(), looks);
        fs::write(folder.join("looks.txt"), "size 9000\nother thing\n").unwrap();
        assert_eq!(store.looks(), Looks::default());

        let mut access = store.access().unwrap();
        access.put(key, "Desk".into(), true);
        store.set_access(&access).unwrap();
        assert!(store.access().unwrap().list[0].blocked);

        let alias = Alias::parse("front-desk");
        store.set_alias(alias.as_ref()).unwrap();
        let computer = Store {
            folder: folder.join("data"),
            of_computer: true,
        };
        fs::create_dir_all(&computer.folder).unwrap();
        computer.take_over(&store).unwrap();
        assert_eq!(computer.identity().unwrap().public(), key);
        assert_eq!(computer.alias(), alias);
        assert!(computer.access().unwrap().list[0].blocked);
        store.set_alias(None).unwrap();
        computer.take_over(&store).unwrap();
        assert_eq!(computer.alias(), alias, "it has its own settings by now");

        fs::write(store.access_file(), b"damaged").unwrap();
        assert!(store.access().is_err(), "a lost block list must be noticed");

        fs::write(folder.join("identity"), b"damaged").unwrap();
        assert!(store.identity().is_err());
        assert_eq!(fs::read(folder.join("identity")).unwrap(), b"damaged");
        fs::remove_dir_all(folder).unwrap();
    }
}
