//! Store secrets (the WebDAV password) so that only this Windows user on this
//! machine can read them back: DPAPI, with a `v1:` prefix so plain values
//! written by older versions still load.

use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const PREFIX: &str = "v1:";

/// Encrypt `plain` for storage. If that fails the value is stored as is, with
/// no prefix, rather than being lost.
pub fn protect(plain: &str) -> String {
    // Nothing typed stays nothing, so "a key is saved" keeps meaning one.
    if plain.is_empty() {
        return String::new();
    }
    let bytes = plain.as_bytes();
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let Some(encrypted) = crypt(input, true) else {
        return plain.to_string();
    };
    format!("{PREFIX}{}", base64_encode(&encrypted))
}

/// Recover a value written by [`protect`]. A value without the prefix is
/// returned unchanged; one that cannot be decrypted becomes empty.
pub fn unprotect(stored: &str) -> String {
    let Some(encoded) = stored.strip_prefix(PREFIX) else {
        return stored.to_string();
    };
    let Ok(encrypted) = base64_decode(encoded) else {
        return String::new();
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_ptr() as *mut u8,
    };
    String::from_utf8(crypt(input, false).unwrap_or_default()).unwrap_or_default()
}

fn crypt(input: CRYPT_INTEGER_BLOB, protect: bool) -> Option<Vec<u8>> {
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let result = unsafe {
        if protect {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if result.is_err() || output.pbData.is_null() {
        return None;
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
    }
    Some(bytes)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn base64_decode(input: &str) -> Result<Vec<u8>, ()> {
    let value_of = |c: u8| -> Result<u32, ()> {
        match c {
            b'A'..=b'Z' => Ok(u32::from(c - b'A')),
            b'a'..=b'z' => Ok(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(c - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(()),
        }
    };
    let trimmed = input.trim_end_matches('=');
    if trimmed.as_bytes().iter().any(|c| value_of(*c).is_err()) {
        return Err(());
    }
    let mut out = Vec::with_capacity(trimmed.len() * 3 / 4);
    for chunk in trimmed.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (index, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            match chunk.get(index) {
                Some(c) => n |= value_of(*c)? << shift,
                None => break,
            }
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_round_trip_for_this_user() {
        let stored = protect("应用密码-p@ss");
        assert!(stored.starts_with("v1:"));
        assert_ne!(stored, "应用密码-p@ss");
        assert_eq!(unprotect(&stored), "应用密码-p@ss");
    }

    #[test]
    fn an_empty_secret_stays_empty() {
        assert_eq!(protect(""), "");
        assert_eq!(unprotect(""), "");
    }

    #[test]
    fn plain_and_broken_values() {
        assert_eq!(unprotect("plain"), "plain", "no prefix: unchanged");
        assert_eq!(unprotect("v1:!!!"), "", "undecodable");
        assert_eq!(
            unprotect("v1:AAAA"),
            "",
            "valid base64 but not a DPAPI blob"
        );
    }

    #[test]
    fn base64() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"a"), "YQ==");
        assert_eq!(base64_encode("应用密码".as_bytes()), "5bqU55So5a+G56CB");
        assert_eq!(
            base64_decode("5bqU55So5a+G56CB").unwrap(),
            "应用密码".as_bytes()
        );
        assert_eq!(base64_decode("YQ==").unwrap(), b"a");
        assert_eq!(base64_decode("YWJj").unwrap(), b"abc");
        assert!(base64_decode("a*b").is_err());
    }
}
