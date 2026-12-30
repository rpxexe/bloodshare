//! Who may ask to come in, and the password that opens when nobody is there.

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use bloodshare_wire::{PeerKey, Permissions};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

/// The shortest password, in characters.
pub const MIN_PASSWORD: usize = 10;
const MAX_PASSWORD: usize = 256;

/// The settings of this computer. The default asks a person every time, and lets anyone ask.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Access {
    /// Off when `None`.
    #[serde(default)]
    pub unattended: Option<Unattended>,
    /// Refuse computers that are not on the list, without asking anyone.
    #[serde(default)]
    pub only_listed: bool,
    #[serde(default)]
    pub list: Vec<Listed>,
    /// Others who look around in this network do not find this computer.
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Listed {
    pub key: PeerKey,
    /// What it called itself when it was put on the list.
    pub name: String,
    /// It is refused without asking anyone.
    pub blocked: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Unattended {
    /// Salted Argon2id, with its settings.
    hash: String,
    #[serde(flatten)]
    pub permissions: Permissions,
    #[serde(default)]
    pub two_factor: Option<TwoFactor>,
}

impl Unattended {
    /// Takes a moment: the hash is slow on purpose.
    pub fn new(password: &str, permissions: Permissions) -> Result<Self, String> {
        let length = password.chars().count();
        if length < MIN_PASSWORD {
            return Err(format!(
                "Use at least {MIN_PASSWORD} characters: whoever guesses it is in."
            ));
        }
        if password.len() > MAX_PASSWORD {
            return Err("This password is too long.".into());
        }
        let hash = Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(|e| format!("The password cannot be stored: {e}"))?;
        Ok(Self {
            hash: hash.to_string(),
            permissions,
            two_factor: None,
        })
    }
}

impl Access {
    /// For when the settings cannot be read: nobody gets in, rather than someone who was blocked.
    pub fn closed() -> Self {
        Self {
            only_listed: true,
            ..Self::default()
        }
    }

    /// The same without the hash of the password and the secret for codes, for people who may see the
    /// settings and not change them.
    pub fn without_secrets(&self) -> Self {
        let mut shown = self.clone();
        if let Some(u) = &mut shown.unattended {
            u.hash.clear();
            u.two_factor = u.two_factor.as_ref().map(|_| TwoFactor([0; 20]));
        }
        shown
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| e.to_string())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    fn find(&self, key: PeerKey) -> Option<&Listed> {
        self.list.iter().find(|l| l.key == key)
    }

    pub fn is_listed(&self, key: PeerKey) -> bool {
        self.find(key).is_some_and(|l| !l.blocked)
    }

    pub(crate) fn may_ask(&self, key: PeerKey) -> bool {
        self.find(key).map_or(!self.only_listed, |l| !l.blocked)
    }

    /// Puts a computer on the list, or changes it there.
    pub fn put(&mut self, key: PeerKey, name: String, blocked: bool) {
        self.list.retain(|l| l.key != key);
        self.list.push(Listed { key, name, blocked });
    }

    /// What the password allows and the time step of the code, when both are right.
    pub(crate) fn unlock(
        &self,
        password: &str,
        code: &str,
        last_code: u64,
    ) -> Option<(Permissions, u64)> {
        let u = self.unattended.as_ref()?;
        let hash = PasswordHash::new(&u.hash).ok()?;
        let right = password.len() <= MAX_PASSWORD
            && Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok();
        let step = match &u.two_factor {
            None => Some(last_code),
            Some(t) => t.check(code, last_code),
        };
        step.filter(|_| right).map(|step| (u.permissions, step))
    }
}

/// The secret shared with an authenticator app, for codes after RFC 6238.
#[derive(Clone, Serialize, Deserialize)]
pub struct TwoFactor([u8; 20]);

const STEP: u64 = 30;

impl TwoFactor {
    pub fn new() -> Result<Self, String> {
        let mut secret = [0; 20];
        getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
        Ok(Self(secret))
    }

    /// As authenticator apps take it: base32, in groups of four.
    pub fn text(&self) -> String {
        let mut text = String::new();
        // 5 bytes make exactly 8 letters, and 20 bytes are four of those.
        for five in self.0.chunks(5) {
            let bits = five.iter().fold(0_u64, |all, b| all << 8 | u64::from(*b));
            for i in (0..8).rev() {
                let letter = (bits >> (5 * i) & 31) as u8;
                text.push(char::from(match letter {
                    0..26 => b'A' + letter,
                    _ => b'2' + letter - 26,
                }));
            }
        }
        let groups: Vec<_> = text
            .as_bytes()
            .chunks(4)
            .map(String::from_utf8_lossy)
            .collect();
        groups.join(" ")
    }

    /// Whether the app that got the secret gives the right codes.
    pub fn confirm(&self, code: &str) -> bool {
        self.check(code, 0).is_some()
    }

    fn check(&self, code: &str, last: u64) -> Option<u64> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() / STEP;
        self.check_at(code, last, now)
    }

    /// The step of the code, if it is later than `last`. Clocks may differ by half a minute.
    fn check_at(&self, code: &str, last: u64, now: u64) -> Option<u64> {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        (now.saturating_sub(1)..=now + 1)
            .filter(|step| *step > last)
            .find(|step| self.code(*step).as_bytes().ct_eq(code.as_bytes()).into())
    }

    fn code(&self, step: u64) -> String {
        let mut mac = Hmac::<Sha1>::new_from_slice(&self.0).expect("any length is a key");
        mac.update(&step.to_be_bytes());
        let sum = mac.finalize().into_bytes();
        let at = usize::from(sum[19] & 15);
        let four = [sum[at] & 127, sum[at + 1], sum[at + 2], sum[at + 3]];
        format!("{:06}", u32::from_be_bytes(four) % 1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_standard_and_count_once() {
        // Secret, times and codes of RFC 6238, appendix B; its codes have two digits more.
        let t = TwoFactor(*b"12345678901234567890");
        assert_eq!(t.text(), "GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ");
        for (time, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(t.code(time / STEP), code);
        }
        let now = 59 / STEP;
        assert_eq!(t.check_at("287 082", 0, now), Some(now));
        assert_eq!(t.check_at("287082", now, now), None, "used before");
        assert_eq!(t.check_at("287082", 0, now + 2), None, "too old");
        assert_eq!(t.check_at("", 0, now), None);
    }

    #[test]
    fn both_the_password_and_the_code_must_be_right() {
        assert!(Unattended::new("too short", Permissions::ALL).is_err());
        let mut access = Access {
            unattended: Some(Unattended::new("a long password", Permissions::ALL).unwrap()),
            ..Access::default()
        };
        let open = |a: &Access, p: &str, c: &str| a.unlock(p, c, 0).map(|o| o.0.files);
        assert_eq!(open(&access, "a long password", ""), Some(true));
        assert_eq!(open(&access, "a long passwore", ""), None);
        assert_eq!(open(&Access::default(), "", ""), None);

        let t = TwoFactor::new().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let code = t.code(now.as_secs() / STEP);
        access.unattended.as_mut().unwrap().two_factor = Some(t);
        assert_eq!(open(&access, "a long password", ""), None);
        assert_eq!(open(&access, "a long passwore", &code), None);
        let saved = access.to_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&saved).contains("a long password"));
        let access = Access::from_bytes(&saved).unwrap();
        assert_eq!(open(&access, "a long password", &code), Some(true));
        let shown = access.without_secrets();
        assert_eq!(open(&shown, "a long password", &code), None);
        assert!(shown.unattended.is_some_and(|u| u.two_factor.is_some()));
    }

    #[test]
    fn the_list_says_who_may_ask() {
        let [friend, foe, stranger] = [1, 2, 3].map(|n| PeerKey([n; 32]));
        let mut access = Access::default();
        access.put(friend, "Friend".into(), true);
        access.put(friend, "Friend".into(), false);
        access.put(foe, "Foe".into(), true);
        let ask = |a: &Access| [friend, foe, stranger].map(|k| a.may_ask(k));
        assert_eq!(ask(&access), [true, false, true]);
        access.only_listed = true;
        assert_eq!(ask(&access), [true, false, false]);
        assert_eq!(ask(&Access::closed()), [false; 3]);
        assert_eq!([friend, foe].map(|k| access.is_listed(k)), [true, false]);
    }
}
