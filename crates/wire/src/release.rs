//! A new version of Bloodshare as one file, signed by whoever makes the releases. The server that
//! hands it out cannot change it.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Far more than a release has.
pub const MAX_RELEASE: usize = 256 * 1024 * 1024;
/// Signed along, so that a signature for something else never counts here.
const PURPOSE: &[u8] = b"bloodshare-release/1";
const SIGNATURE: usize = 64;

/// Compared from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version(pub u16, pub u16, pub u16);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('.').map(|p| p.parse().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Whose releases count. It is built into the program.
pub struct ReleaseKey(VerifyingKey);

impl ReleaseKey {
    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = crate::PeerKey::from_hex(text)?.0;
        VerifyingKey::from_bytes(&bytes).ok().map(Self)
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: Version,
    pub program: Vec<u8>,
    /// The library with the rules, which the program needs beside it.
    pub library: Vec<u8>,
}

fn signed(body: &[u8]) -> Vec<u8> {
    [PURPOSE, body].concat()
}

impl Release {
    /// The signature, and then everything else.
    pub fn sign(&self, secret: &[u8; 32]) -> Result<Vec<u8>, String> {
        let body = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        let signature = SigningKey::from_bytes(secret).sign(&signed(&body));
        Ok([&signature.to_bytes()[..], &body].concat())
    }

    /// The key that belongs to `secret`, for [`ReleaseKey::from_hex`].
    pub fn public_key(secret: &[u8; 32]) -> String {
        crate::PeerKey(SigningKey::from_bytes(secret).verifying_key().to_bytes()).hex()
    }

    /// Nothing in `file` is looked at before the signature is found right.
    pub fn open(file: &[u8], key: &ReleaseKey) -> Result<Self, String> {
        let wrong = "The new version was not made by the makers of this one, so it is not used.";
        let (signature, body) = file.split_first_chunk::<SIGNATURE>().ok_or(wrong)?;
        let signature = Signature::from_bytes(signature);
        key.0
            .verify_strict(&signed(body), &signature)
            .map_err(|_| wrong)?;
        postcard::from_bytes(body).map_err(|_| "The new version is damaged.".into())
    }

    /// The version that a file says it is. Only for telling people about it: it is not checked.
    pub fn claimed_version(file: &[u8]) -> Option<Version> {
        let body = file.get(SIGNATURE..)?;
        postcard::take_from_bytes(body).ok().map(|(v, _)| v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_with_the_right_signature_opens() {
        let secret = [7; 32];
        let key = |s| ReleaseKey::from_hex(&Release::public_key(s)).unwrap();
        let release = Release {
            version: Version(1, 2, 3),
            program: vec![1; 300],
            library: vec![2; 20],
        };
        let file = release.sign(&secret).unwrap();
        assert_eq!(Release::claimed_version(&file), Some(Version(1, 2, 3)));
        assert_eq!(Release::open(&file, &key(&secret)).unwrap(), release);
        assert!(Release::open(&file, &key(&[8; 32])).is_err());
        for at in [0, SIGNATURE, SIGNATURE + 50, file.len() - 1] {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(Release::open(&changed, &key(&secret)).is_err(), "{at}");
        }
        assert!(Release::open(&[], &key(&secret)).is_err());
    }

    #[test]
    fn versions_count_by_number_and_not_by_letter() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert_eq!(v("1.2.3").to_string(), "1.2.3");
        for wrong in ["", "1.2", "1.2.3.4", "1.2.x", "-1.0.0"] {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }
}
