use crate::{PeerKey, Version};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::SocketAddr;

/// Where the server listens unless its owner says otherwise.
pub const SERVER_PORT: u16 = 47821;

/// The number that people read out to each other. The server gives one to each key, for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(u32);

impl DeviceId {
    /// Nine digits, and the first is not 0.
    pub fn new(number: u32) -> Option<Self> {
        (100_000_000..=999_999_999)
            .contains(&number)
            .then_some(Self(number))
    }

    /// With or without spaces between the digits.
    pub fn parse(text: &str) -> Option<Self> {
        let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        // `u32::from_str` would also take a plus sign.
        if digits.len() != 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Self::new(digits.parse().ok()?)
    }

    pub fn number(self) -> u32 {
        self.0
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0;
        write!(
            f,
            "{:03} {:03} {:03}",
            n / 1_000_000,
            n / 1000 % 1000,
            n % 1000
        )
    }
}

/// Where the server is and the key it must prove, written `name:port#key`. The server prints this
/// line, and its owner pastes it into the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    /// Name or address with a port, or `wss://name` for a server at a web host.
    pub host: String,
    pub key: PeerKey,
}

impl ServerAddress {
    pub fn parse(text: &str) -> Option<Self> {
        let (host, key) = text.trim().split_once('#')?;
        let key = PeerKey::from_hex(key)?;
        if host.is_empty() || host.contains(char::is_whitespace) {
            return None;
        }
        // `ws://` is for a web server in one's own network. The key is checked in any case.
        if let Some((scheme, name)) = host.split_once("://") {
            let name = name.trim_end_matches('/');
            let fits = matches!(scheme, "ws" | "wss") && !name.is_empty() && !name.contains('/');
            let host = format!("{scheme}://{name}");
            return fits.then_some(Self { host, key });
        }
        let has_port = host
            .rsplit_once(':')
            .is_some_and(|(name, port)| !name.is_empty() && port.parse::<u16>().is_ok());
        let host = if has_port {
            host.to_owned()
        } else {
            format!("{host}:{SERVER_PORT}")
        };
        Some(Self { host, key })
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.host, self.key.hex())
    }
}

/// A name that a computer has at its server instead of its ID, such as `front-desk`. It starts with
/// a letter, so it is never taken for an ID or an address.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Alias(String);

impl Alias {
    /// Capitals count as small letters.
    pub fn parse(text: &str) -> Option<Self> {
        let name = text.trim().to_ascii_lowercase();
        let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        let whole = (3..=32).contains(&name.len())
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && !name.ends_with('-')
            && name.bytes().all(fits);
        whole.then_some(Self(name))
    }
}

impl TryFrom<String> for Alias {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or("not an alias")
    }
}

impl From<Alias> for String {
    fn from(alias: Alias) -> Self {
        alias.0
    }
}

impl fmt::Display for Alias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Lets a computer pick up one call. Only the server and that computer ever see it.
pub type Ticket = [u8; 16];

#[derive(Debug, Serialize, Deserialize)]
pub enum ToServer {
    /// First on a line that stays open: this computer can be called. `near` is where it listens in
    /// its own network.
    Online { near: Option<SocketAddr> },
    /// Keeps an [`Self::Online`] line alive.
    Ping,
    /// First on a line: where is this computer?
    Call { id: DeviceId },
    /// After [`FromServer::Found`]: there is no direct way, so pass everything on.
    Relay,
    /// First on a line: this computer picks up a call.
    Take { ticket: Ticket },
    /// On an [`Self::Online`] line: this computer wants to be found by this name too, instead of
    /// the one it had. `None` gives the name back.
    SetAlias { alias: Option<Alias> },
    /// As [`Self::Call`], by name.
    CallAlias { alias: Alias },
    /// First on a line: is there a newer Bloodshare?
    AskRelease,
    /// After [`FromServer::Release`]: send it.
    GetRelease,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FromServer {
    /// Answers `Online`.
    Id(DeviceId),
    Pong,
    /// On an `Online` line: someone calls. Pick up with a new line and `Take`.
    Incoming {
        ticket: Ticket,
    },
    /// Not known, not online, or it did not pick up. Which one is nobody's business.
    Unavailable,
    /// Too many tries from this network.
    TooMany,
    /// `near` is only given to a caller in the same network.
    Found {
        key: [u8; 32],
        near: Option<SocketAddr>,
    },
    /// The last word of the server on this line. What follows is the other computer, and the
    /// server cannot read it.
    Joined,
    /// Answers `SetAlias`. `false` when another computer has that name.
    AliasSet(bool),
    /// Answers `AskRelease`. Who made it is seen from its signature, not from this server.
    Release {
        version: Version,
        size: u32,
    },
    ReleasePart {
        data: Vec<u8>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_server_lines_are_read_back_and_wrong_ones_refused() {
        let id = DeviceId::new(120_034_005).unwrap();
        assert_eq!(id.to_string(), "120 034 005");
        assert_eq!(DeviceId::parse(" 120 034005 "), Some(id));
        for wrong in ["", "012345678", "+12345678", "1234567890", "192.168.1.20"] {
            assert_eq!(DeviceId::parse(wrong), None, "{wrong}");
        }

        let key = "0f".repeat(32);
        for (typed, host) in [
            ("desk.example", "desk.example:47821"),
            ("10.0.0.1:99", "10.0.0.1:99"),
            ("[::1]", "[::1]:47821"),
            ("wss://desk.example/", "wss://desk.example"),
            ("ws://10.0.0.1:80", "ws://10.0.0.1:80"),
        ] {
            let server = ServerAddress::parse(&format!(" {typed}#{key}\n")).unwrap();
            assert_eq!(
                (server.host.as_str(), server.key),
                (host, PeerKey([15; 32]))
            );
            assert_eq!(ServerAddress::parse(&server.to_string()), Some(server));
        }
        for wrong in [
            "desk.example",
            "#0f",
            &format!("wss://#{key}"),
            &format!("https://desk.example#{key}"),
            &format!("wss://desk.example/path#{key}"),
            &format!("#{key}"),
            "a#zz",
            &format!("a b#{key}"),
        ] {
            assert_eq!(ServerAddress::parse(wrong), None, "{wrong}");
        }
        assert_eq!(PeerKey::from_hex(&"é".repeat(32)), None);
    }

    #[test]
    fn an_alias_is_never_an_id_or_an_address() {
        assert_eq!(Alias::parse(" Front-Desk2 ").unwrap().0, "front-desk2");
        for wrong in [
            "",
            "ab",
            "123456789",
            "1st",
            "a.b.c",
            "a b c",
            "abc-",
            "é12",
        ] {
            assert_eq!(Alias::parse(wrong), None, "{wrong}");
        }
        let sent = postcard::to_stdvec("No Alias!").unwrap();
        assert!(postcard::from_bytes::<Alias>(&sent).is_err());
    }
}
