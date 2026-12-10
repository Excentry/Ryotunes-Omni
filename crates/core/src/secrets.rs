//! Credential storage adapter. Session material (the YouTube cookie, the Last.fm session key) is
//! sealed before it reaches SQLite and opened when read back.
//!
//! - Windows: DPAPI in user scope (`CryptProtectData`), so only this Windows account on this
//!   machine can open it; a copied database or backup is useless elsewhere. Stored as
//!   `dpapi:v1:<base64>`.
//! - Other platforms: values are stored as-is, unchanged from before; the database file itself is
//!   created `0600` in a `0700` directory.
//!
//! Values without the prefix are legacy plaintext and are returned unchanged, so an existing
//! install keeps working and is re-sealed on the next open (see `Db::open`).

const PREFIX: &str = "dpapi:v1:";

/// Whether a stored value is already sealed.
pub fn is_sealed(stored: &str) -> bool {
    stored.starts_with(PREFIX)
}

/// Seal a secret for storage. Identity on platforms without an OS-level user-bound cipher.
pub fn seal(plain: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use base64::Engine as _;
        let sealed = dpapi::protect(plain.as_bytes())?;
        Ok(format!("{PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(sealed)))
    }
    #[cfg(not(windows))]
    Ok(plain.to_owned())
}

/// Open a stored secret. Legacy plaintext passes through; a sealed value that cannot be opened
/// (another user, another machine, a corrupted row) is an error so callers treat it as absent.
pub fn open(stored: &str) -> Result<String, String> {
    let Some(encoded) = stored.strip_prefix(PREFIX) else { return Ok(stored.to_owned()) };
    #[cfg(windows)]
    {
        use base64::Engine as _;
        let sealed = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| "stored secret is not valid base64".to_string())?;
        let plain = dpapi::unprotect(&sealed)?;
        String::from_utf8(plain).map_err(|_| "stored secret is not UTF-8".into())
    }
    #[cfg(not(windows))]
    {
        let _ = encoded;
        Err("this secret was sealed with Windows DPAPI and cannot be opened here".into())
    }
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    /// Binds sealed values to this application as well as to the user account.
    const ENTROPY: &[u8] = b"dev.excentry.ryotune-omni/secrets/v1";

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            data_out: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            data_out: *mut Blob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    fn blob(bytes: &[u8]) -> Blob {
        Blob { len: bytes.len() as u32, data: bytes.as_ptr() as *mut u8 }
    }

    /// Copy a DPAPI-allocated output blob into Rust memory and release the original.
    unsafe fn take(out: Blob) -> Vec<u8> {
        let bytes = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
        LocalFree(out.data as *mut c_void);
        bytes
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(plain);
        let entropy = blob(ENTROPY);
        let mut out = Blob { len: 0, data: std::ptr::null_mut() };
        // Safe: both input blobs borrow live slices for the call; `out` is DPAPI-allocated and
        // released by `take`.
        unsafe {
            if CryptProtectData(
                &input,
                std::ptr::null(),
                &entropy,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            ) == 0
            {
                return Err(format!(
                    "CryptProtectData failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(take(out))
        }
    }

    pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(sealed);
        let entropy = blob(ENTROPY);
        let mut out = Blob { len: 0, data: std::ptr::null_mut() };
        // Safe: as in `protect`; the description out-parameter is not requested.
        unsafe {
            if CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            ) == 0
            {
                return Err(format!(
                    "CryptUnprotectData failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(take(out))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_round_trip_and_legacy_plaintext_passes_through() {
        let secret = "SAPISID=abc123; __Secure-3PSID=def456";
        let sealed = seal(secret).unwrap();
        assert_eq!(open(&sealed).unwrap(), secret);
        assert_eq!(open("plain-legacy-value").unwrap(), "plain-legacy-value");
        assert!(!is_sealed("plain-legacy-value"));
        if cfg!(windows) {
            assert!(is_sealed(&sealed));
            assert!(!sealed.contains("abc123"), "sealed value must not contain the secret");
        } else {
            assert_eq!(sealed, secret, "other platforms keep the stored value unchanged");
        }
    }

    #[test]
    fn a_damaged_sealed_value_is_an_error_not_a_secret() {
        assert!(open("dpapi:v1:not base64!").is_err());
        assert!(open("dpapi:v1:AAAA").is_err());
    }
}
