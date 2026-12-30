//! RFC 4648 base64 and base64url encoding for the tests, with no crate
//! dependency. A test file loads it with
//! `#[path = "support/base64.rs"] mod base64;` and calls `base64::encode`
//! (standard, padded), `base64::encode_unpadded` (standard, no `=`),
//! `base64::encode_url` (base64url, padded), or `base64::encode_url_unpadded`
//! (base64url, no `=`). It has no `#[test]` functions of its own so each test
//! binary that loads it does not run duplicate tests; `tests/random_secret.rs`
//! verifies all four functions against RFC 4648 section 10.

#![allow(dead_code)]

/// RFC 4648 section 4's standard alphabet (`+/`).
pub const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// RFC 4648 section 5's URL-safe alphabet (`-_`).
pub const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode_with(bytes: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(alphabet[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

/// Standard base64 with `=` padding (RFC 4648 section 4).
pub fn encode(bytes: &[u8]) -> String {
    encode_with(bytes, STANDARD, true)
}

/// Standard base64 without `=` padding.
pub fn encode_unpadded(bytes: &[u8]) -> String {
    encode_with(bytes, STANDARD, false)
}

/// URL-safe base64url with `=` padding (RFC 4648 section 5, as Fernet uses).
pub fn encode_url(bytes: &[u8]) -> String {
    encode_with(bytes, URL_SAFE, true)
}

/// URL-safe base64url without `=` padding (RFC 4648 section 5).
pub fn encode_url_unpadded(bytes: &[u8]) -> String {
    encode_with(bytes, URL_SAFE, false)
}
