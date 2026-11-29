//! S1-09's programs and checks, shared by tests/random_secret.rs (native)
//! and tests/node_random_secret.rs (node), so both targets run the same
//! programs and meet the same expectations.
#![allow(dead_code)]

/// RFC 4648's base64url alphabet, section 5.
pub const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` in base64url with no padding: what `random.token` must write.
pub fn base64url(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(URL_SAFE[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// The bytes of an unpadded base64url token, or None for a character
/// outside the alphabet, a length no byte count gives, or unused low bits
/// that are not zero: a token must be the one canonical encoding.
pub fn decode_token(token: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut bits, mut held) = (0u32, 0u32);
    for c in token.bytes() {
        bits = (bits << 6) | URL_SAFE.iter().position(|&d| d == c)? as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    (held < 6 && bits == 0 && base64url(&bytes) == token).then_some(bytes)
}

/// The sizes the programs below draw: each length around a group of three,
/// a key's 32 bytes, past the 256 bytes one getrandom(2) call always fills,
/// and the most one call takes.
pub const SIZES: &[usize] = &[0, 1, 2, 3, 4, 5, 16, 31, 32, 33, 64, 255, 256, 257, 1000, 65536];

/// A program that prints, for each of `SIZES`, the hex of `random.bytes(n)`,
/// then `random.hex(bytes: n)`, then `random.token(bytes: n)`, one per line.
pub fn sizes_program() -> String {
    let mut body = String::new();
    for n in SIZES {
        body.push_str(&format!(
            "  b{n} <= random.bytes({n})!\n  print(b{n}.hex())\n  h{n} <= random.hex(bytes: {n})!\n  print(h{n})\n  t{n} <= random.token(bytes: {n})!\n  print(t{n})\n"
        ));
    }
    format!("fn main[random, log]() -> null | IoError:\n{body}  null\n")
}

/// Checks the output of `sizes_program`: each value has its length and its
/// alphabet, and each token is the canonical encoding of `n` bytes. The
/// draws of one size differ from each other once `n` is 16 or more.
pub fn check_sizes(stdout: &str) {
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3 * SIZES.len(), "{stdout}");
    for (i, n) in SIZES.iter().copied().enumerate() {
        let (bytes, hex, token) = (lines[3 * i], lines[3 * i + 1], lines[3 * i + 2]);
        for (what, value) in [("random.bytes", bytes), ("random.hex", hex)] {
            assert_eq!(value.len(), 2 * n, "{what}({n}): {value}");
            assert!(
                value.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
                "{what}({n}): {value}"
            );
        }
        assert_eq!(token.len(), (4 * n).div_ceil(3), "random.token(bytes: {n}): {token}");
        let decoded = decode_token(token)
            .unwrap_or_else(|| panic!("random.token(bytes: {n}) is not base64url: {token}"));
        assert_eq!(decoded.len(), n);
        if n >= 16 {
            assert!(
                bytes != hex && hex.as_bytes() != hex_of(&decoded).as_bytes(),
                "{n}: two draws are the same"
            );
        }
    }
}

pub fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks that `hex` holds every byte value about as often as the others:
/// 65,536 bytes give each value 256 times on average, with a standard
/// deviation of 16, and the band is 8 deviations wide each way. A generator
/// that drops a value, or that prefers some, fails.
pub fn check_spread(hex: &str) {
    let bytes: Vec<u8> =
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    assert_eq!(bytes.len(), 65536);
    let mut counts = [0u32; 256];
    for b in bytes {
        counts[usize::from(b)] += 1;
    }
    for (value, count) in counts.iter().enumerate() {
        assert!((128..=384).contains(count), "byte {value} drawn {count} times of 65536");
    }
}

/// A program of `random.int` calls whose bounds are values, not literals:
/// a count from a parameter, two negative bounds, and bounds whose ranges
/// span the whole 64-bit range. It prints, for 30,000 draws from 0..2, how
/// often each value came, then whether every draw stayed in its bounds and
/// both values of -1..0 came.
pub const BOUNDS_PROGRAM: &str = "fn pick[random](n: int in 1..1000) -> int in 0..999 | IoError:
  random.int(0, n - 1).await

fn shifted[random](lo: int in -100..-60, hi: int in -60..-45) -> int in -100..-45 | IoError:
  random.int(lo, hi).await

fn wide[random](lo: int in -9223372036854775808..0, hi: int in 0..9223372036854775807) -> int | IoError:
  random.int(lo, hi).await

fn chosen[random](xs: List<str>) -> str | IoError:
  n = xs.length()
  if n > 0:
    i <= random.int(0, n - 1)!
    return xs.get(i) ?: \"\"
  \"none\"

fn main[random, log]() -> null | IoError:
  let zero = 0
  let one = 0
  let two = 0
  let minus = 0
  let ok = true
  let i = 0
  while i < 30000:
    k <= pick(3)!
    if k == 0:
      now zero = zero.add(1, wrap)
    elif k == 1:
      now one = one.add(1, wrap)
    elif k == 2:
      now two = two.add(1, wrap)
    else:
      now ok = false
    s <= shifted(-60, -55)!
    if s < -60 or s > -55: now ok = false
    w <= wide(-1, 0)!
    if w == -1:
      now minus = minus.add(1, wrap)
    elif w != 0:
      now ok = false
    t <= wide(0, 0)!
    if t != 0: now ok = false
    now i = i + 1
  if minus == 0 or minus == 30000: now ok = false
  full <= wide(-9223372036854775808, 9223372036854775807)!
  if full < -9223372036854775808: now ok = false
  print(zero)
  print(one)
  print(two)
  print(ok)
  p <= pick(1)!
  print(p)
  only <= chosen([\"only\"])!
  print(only)
  empty <= chosen([])!
  print(empty)
  null
";

/// Checks `BOUNDS_PROGRAM`'s output: each of 0, 1 and 2 came about 10,000
/// times of 30,000 (a deviation of 82, so the band is 12 deviations each
/// way), and every draw was in bounds.
pub fn check_bounds(stdout: &str) {
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 7, "{stdout}");
    for (value, line) in lines[..3].iter().enumerate() {
        let count: u32 = line.parse().unwrap();
        assert!((9000..=11000).contains(&count), "{value} drawn {count} times of 30000: {stdout}");
    }
    assert_eq!(&lines[3..], ["true", "0", "only", "none"], "{stdout}");
}

/// `equalSecret` on equal values, on values that differ in the first, a
/// middle or the last byte, on lengths that differ, on empty values, on a
/// slice, on an edited buffer with spare capacity, and on 64 KiB values
/// that differ only in their last byte.
pub const EQUAL_PROGRAM: &str = "fn hex(s: str) -> Bytes:
  Bytes.fromHex(s) ?: Bytes.withCapacity(0)

fn main[log]():
  a = hex(\"000102030405060708090a0b0c0d0e0f\")
  print(a.equalSecret(hex(\"000102030405060708090a0b0c0d0e0f\")))
  print(a.equalSecret(a))
  print(a.equalSecret(hex(\"ff0102030405060708090a0b0c0d0e0f\")))
  print(a.equalSecret(hex(\"000102030405060780090a0b0c0d0e0f\")))
  print(a.equalSecret(hex(\"000102030405060708090a0b0c0d0e0e\")))
  print(a.equalSecret(hex(\"000102030405060708090a0b0c0d0e\")))
  print(a.equalSecret(hex(\"000102030405060708090a0b0c0d0e0f00\")))
  empty = Bytes.withCapacity(0)
  print(empty.equalSecret(Bytes.withCapacity(64)))
  print(a.equalSecret(empty))
  print(empty.equalSecret(a))
  print((a.slice(4, 8) ?: empty).equalSecret(hex(\"04050607\")))
  mut grown = Bytes.withCapacity(64)
  now grown.append(a)
  print(grown.equalSecret(a))
  print(\"key\".bytes().equalSecret(\"key\".bytes()))
  print(\"key\".bytes().equalSecret(\"kez\".bytes()))
  mut big = Bytes.withCapacity(65536)
  let i = 0
  while i < 65536:
    now big.push(uint8(7))
    now i = i + 1
  mut other = big
  now other.set(65535, uint8(8))
  print(big.equalSecret(other))
  now other.set(65535, uint8(7))
  print(big.equalSecret(other))
";

pub const EQUAL_EXPECTED: &str = "true\ntrue\nfalse\nfalse\nfalse\nfalse\nfalse\ntrue\nfalse\nfalse\ntrue\ntrue\ntrue\nfalse\nfalse\ntrue\n";

/// The sizes the counting program draws.
pub const COUNTED: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 31, 32, 33, 64, 255, 256, 257, 300];

pub fn counting_program() -> String {
    let mut body = String::new();
    for n in COUNTED {
        body.push_str(&format!(
            "  b{n} <= random.bytes({n})!\n  print(b{n}.hex())\n  h{n} <= random.hex(bytes: {n})!\n  print(h{n})\n  t{n} <= random.token(bytes: {n})!\n  print(t{n})\n"
        ));
    }
    format!("fn main[random, log]() -> null | IoError:\n{body}  null\n")
}

pub fn counting_expected() -> String {
    let mut out = String::new();
    for &n in COUNTED {
        let bytes: Vec<u8> = (0..n).map(|i| i as u8).collect();
        out += &format!("{}\n{}\n{}\n", hex_of(&bytes), hex_of(&bytes), base64url(&bytes));
    }
    out
}
