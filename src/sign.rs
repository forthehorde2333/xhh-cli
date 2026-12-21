//! hkey signature for xiaoheihe (xhh) anonymous API.
//!
//! Ported from the public Python reference (`generate_code`), verified against
//! golden vectors in `tests/sign_test.rs`.

use md5::{Digest, Md5};

const CHAR_POOL: &[u8] = b"JKMNPQRTX1234OABCDFG56789H";

pub fn md5_hex(s: &str) -> String {
    let mut h = Md5::new();
    h.update(s.as_bytes());
    let bytes = h.finalize();
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// `'/' + non-empty segments joined by '/' + '/'`
pub fn normalize_endpoint(endpoint: &str) -> String {
    let joined: Vec<&str> = endpoint.split('/').filter(|s| !s.is_empty()).collect();
    format!("/{}/", joined.join("/"))
}

fn byte_shift(e: i64) -> i64 {
    if 128 & e != 0 {
        255 & ((e << 1) ^ 27)
    } else {
        e << 1
    }
}

fn byte_xor(e: i64) -> i64 {
    byte_shift(e) ^ e
}

fn byte_expand(e: i64) -> i64 {
    byte_xor(byte_shift(e))
}

fn byte_expand_more(e: i64) -> i64 {
    byte_expand(byte_xor(byte_shift(e)))
}

fn final_byte_transform(e: i64) -> i64 {
    byte_expand_more(e) ^ byte_expand(e) ^ byte_xor(e)
}

fn convert_to_int(input: &str) -> i64 {
    let bytes: Vec<i64> = input.chars().rev().take(4).map(|c| c as i64).collect::<Vec<_>>().into_iter().rev().collect();
    let b = &bytes;
    let t0 = final_byte_transform(b[0]) ^ byte_expand_more(b[1]) ^ byte_expand(b[2]) ^ byte_xor(b[3]);
    let t1 = byte_xor(b[0]) ^ final_byte_transform(b[1]) ^ byte_expand_more(b[2]) ^ byte_expand(b[3]);
    let t2 = byte_expand(b[0]) ^ byte_xor(b[1]) ^ final_byte_transform(b[2]) ^ byte_expand_more(b[3]);
    let t3 = byte_expand_more(b[0]) ^ byte_expand(b[1]) ^ byte_xor(b[2]) ^ final_byte_transform(b[3]);
    t0 + t1 + t2 + t3
}

/// Generate the 7-char hkey: 5 chars from `CHAR_POOL` + 2-digit checksum.
/// `timestamp` is the caller-supplied `_time` (already `ts + 1` as required).
pub fn generate_code(endpoint: &str, timestamp: u64, nonce: &str) -> String {
    let norm = normalize_endpoint(endpoint);
    let digits_nonce: String = nonce
        .chars()
        .chain(CHAR_POOL.iter().map(|&c| c as char))
        .filter(|c| c.is_ascii_digit())
        .collect();
    let hash_nonce = md5_hex(&digits_nonce);
    let hashed = md5_hex(&format!("{}{}{}", timestamp, norm, hash_nonce));
    let digits: String = hashed.chars().filter(|c| c.is_ascii_digit()).take(9).collect();
    let padded = format!("{:0<9}", digits);
    let mut n: u64 = padded.parse().unwrap_or(0);
    let mut code = String::with_capacity(5);
    for _ in 0..5 {
        let idx = (n % CHAR_POOL.len() as u64) as usize;
        n /= CHAR_POOL.len() as u64;
        code.push(CHAR_POOL[idx] as char);
    }
    let checksum = convert_to_int(&code) % 100;
    format!("{}{:02}", code, checksum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_hex_lowercase() {
        assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
    }
}
