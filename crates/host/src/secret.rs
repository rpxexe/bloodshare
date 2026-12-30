use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::Result;

/// Encrypts `data` so that only this Windows user on this computer can read it.
pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    convert(data, |from, to| {
        // SAFETY: both point to live values; Windows only reads `from`.
        unsafe { CryptProtectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) }
    })
}

/// Undoes [`protect`].
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
    convert(data, |from, to| {
        // SAFETY: both point to live values; Windows only reads `from`.
        unsafe { CryptUnprotectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) }
    })
}

fn convert(
    data: &[u8],
    f: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> Result<()>,
) -> Result<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut to = CRYPT_INTEGER_BLOB::default();
    f(&from, &mut to)?;
    // SAFETY: on success Windows gives `cbData` bytes that are ours to free with `LocalFree`.
    unsafe {
        let result = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData.cast())));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_comes_back_and_a_changed_one_does_not() {
        let mut hidden = protect(b"a private key").unwrap();
        assert!(!hidden.windows(7).any(|w| w == b"private"));
        assert_eq!(unprotect(&hidden).unwrap(), b"a private key");
        *hidden.last_mut().unwrap() ^= 1;
        assert!(unprotect(&hidden).is_err());
    }
}
