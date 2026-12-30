//! S1-09: `random.int` with bounds known only at run time, `random.bytes(n)`,
//! `random.token(bytes: n)`, `random.hex(bytes: n)`, and the constant-time
//! `a.equalSecret(b)`, natively (docs/reference.md, "Random numbers and
//! secrets"). tests/node_random_secret.rs runs the same programs on node
//! and checks that both encode the same bytes the same way. The checks that
//! patched the Rust lsc's IR or asked its library for diagnostics went with
//! its sources.

mod random_secret_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use random_secret_common::*;
use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-random-secret-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds `source` natively with `lsc build --dev`, runs it, and gives its
/// standard output.
fn run_native(name: &str, source: &str) -> String {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let exe = dir.join("main");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    let out = Command::new(&exe).output().unwrap();
    assert!(out.status.success(), "native run of {name}: {}", text(&out.stderr));
    text(&out.stdout)
}

#[test]
fn the_tests_base64url_is_rfc_4648() {
    // RFC 4648, section 10, for all four support/base64.rs encoders.
    for (input, padded, unpadded) in [
        ("", "", ""),
        ("f", "Zg==", "Zg"),
        ("fo", "Zm8=", "Zm8"),
        ("foo", "Zm9v", "Zm9v"),
        ("foob", "Zm9vYg==", "Zm9vYg"),
        ("fooba", "Zm9vYmE=", "Zm9vYmE"),
        ("foobar", "Zm9vYmFy", "Zm9vYmFy"),
    ] {
        assert_eq!(base64::encode(input.as_bytes()), padded);
        assert_eq!(base64::encode_unpadded(input.as_bytes()), unpadded);
        assert_eq!(base64::encode_url(input.as_bytes()), padded);
        assert_eq!(base64url(input.as_bytes()), unpadded);
        assert_eq!(decode_token(unpadded).as_deref(), Some(input.as_bytes()));
    }
    assert_eq!(base64::encode(&[0xfb, 0xff]), "+/8=");
    assert_eq!(base64::encode_unpadded(&[0xfb, 0xff]), "+/8");
    assert_eq!(base64::encode_url(&[0xfb, 0xff]), "-_8=");
    assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    assert_eq!(decode_token("Zh"), None, "unused bits set");
    assert_eq!(decode_token("Z"), None, "no byte count gives one character");
    assert_eq!(decode_token("Zm+v"), None, "`+` is not base64url");
}

#[test]
fn bytes_hex_and_tokens_have_their_lengths_and_alphabets_natively() {
    let stdout = run_native("sizes", &sizes_program());
    check_sizes(&stdout);
    // The last size is 65,536 bytes: random.bytes, then random.hex, which
    // is drawn separately, then the token's bytes.
    let lines: Vec<&str> = stdout.lines().collect();
    let last = 3 * (SIZES.len() - 1);
    check_spread(lines[last]);
    check_spread(lines[last + 1]);
    check_spread(&hex_of(&decode_token(lines[last + 2]).unwrap()));
}

#[test]
fn random_int_takes_bounds_known_only_at_run_time_natively() {
    check_bounds(&run_native("bounds", BOUNDS_PROGRAM));
}

#[test]
fn equal_secret_compares_every_byte_natively() {
    assert_eq!(run_native("equal", EQUAL_PROGRAM), EQUAL_EXPECTED);
}

/// The forms the reference shows check, and each result has the range its
/// bounds give.
#[test]
fn the_documented_forms_check() {
    let dir = fresh("documented");
    for (index, source) in [
        "fn main[random, log]() -> null | IoError:\n  key <= random.bytes(32)!\n  print(key.length())\n  null\n",
        "fn main[random, log]() -> null | IoError:\n  token <= random.token(bytes: 32)!\n  print(token)\n  hex <= random.hex(bytes: 16)!\n  print(hex)\n  null\n",
        "fn f[random](xs: List<str>) -> str | null | IoError:\n  n = xs.length()\n  if n > 0:\n    i <= random.int(0, n - 1)!\n    return xs.get(i)\n  null\nfn main(): pass\n",
        "fn f[random](n: int in 1..52) -> int in 0..51 | IoError:\n  random.int(0, n - 1).await\nfn main(): pass\n",
        "fn f[random](n: int) -> int | IoError:\n  if n > 0:\n    return random.int(0, n - 1).await\n  0\nfn main(): pass\n",
        "fn f[random](lo: int in -10..0, hi: int in 0..10) -> int in -10..10 | IoError:\n  random.int(lo, hi).await\nfn main(): pass\n",
        // The proof error's second help line, as written.
        "fn f[random](lo: int in 0..9, hi: int in 10..99) -> int in 0..99 | IoError:\n  random.int(lo, hi).await\nfn main(): pass\n",
        "fn f[random](n: int) -> Bytes | IoError:\n  if n >= 0 and n <= 65536:\n    return random.bytes(n).await\n  Bytes.withCapacity(0)\nfn main(): pass\n",
        "fn f(a: Bytes, b: Bytes) -> bool:\n  a.equalSecret(b)\nfn main(): pass\n",
        "fn f(a: str, b: str) -> bool:\n  a.bytes().equalSecret(b.bytes())\nfn main(): pass\n",
        // The proof error's third help line, as written, and its kin.
        "fn f[random](lo: int, hi: int) -> int | IoError:\n  if lo <= hi:\n    return random.int(lo, hi).await\n  lo\nfn main(): pass\n",
        "fn f[random](lo: int, hi: int) -> int | IoError:\n  if hi < lo: return lo\n  random.int(lo, hi).await\nfn main(): pass\n",
        "fn f[random](lo: int, hi: int) -> int | IoError:\n  if lo == hi or lo < hi:\n    return random.int(lo, hi).await\n  lo\nfn main(): pass\n",
    ]
    .into_iter()
    .enumerate()
    {
        let src = dir.join(format!("form-{index}.lsc"));
        std::fs::write(&src, source).unwrap();
        let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
        assert!(out.status.success(), "{source}\n{}", text(&out.stderr));
    }
}
