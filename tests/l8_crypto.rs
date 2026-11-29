//! The `crypto` namespace (docs/l8-tls.md, "The `crypto` namespace"):
//! X25519, ChaCha20-Poly1305, AES-128-GCM, AES-CBC, Fernet, P-256
//! ECDSA and ECDH, and RS256 in the `crypto` runtime unit
//! (runtime/crypto.lsc), and `node:crypto` on node.
//! 1. the vector files against their recorded hashes;
//! 2. one LightScript program, tests/l8_crypto/vectors.lsc, built for
//!    native and for node (plain and under tests/golden_node.rs's poisoned
//!    prelude), on RFC 7748's, RFC 8439's, the GCM spec's, NIST SP
//!    800-38A's, FIPS 197's, the Fernet spec's, RFC 6979's, RFC 5903's, RFC 7515's,
//!    OpenSSL's and Wycheproof's vectors, P-256's key formats, and the
//!    namespace's refusals: the outputs match line for line, and each
//!    line is the vector's;
//! 3. the checker's refusals, a hidden module that warns about nothing,
//!    and a library build without `node:crypto`;
//! 4. on Linux, a released secret, read from outside the program, is
//!    nowhere in its memory, in lsc's build and in lsc2's
//!    (tests/l8_crypto/secrets.lsc).
//!
//! Each build is the lsc under test's `lsc build --dev`. The checks of the
//! Rust lsc's IR and of clang's code of the unit (no select or branch, the
//! drop that zeroes a secret result, its stack and its wipe, ctgrind), and
//! the freestanding build's refusal, went with the Rust lsc's sources.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

#[cfg(target_os = "linux")]
#[path = "support/lsc2.rs"]
mod shared_lsc2;

// A child held still while `found_in_memory` reads it.
#[cfg(target_os = "linux")]
#[path = "support/stopped.rs"]
mod stopped;
#[cfg(target_os = "linux")]
use stopped::Stopped;

#[path = "crdt/json.rs"]
#[allow(dead_code)]
mod json;

use std::path::{Path, PathBuf};
use std::process::Command;

/// Each vector file and its sha256, as `tests/l8_crypto/README.md` records
/// them.
const VECTOR_FILES: [(&str, &str); 8] = [
    (
        "wycheproof-ecdh_secp256r1_ecpoint_test.json",
        "648f16d077caf2400d02331ca51f44744c72c799830c8d0595d0b18b6dd9f886",
    ),
    (
        "wycheproof-chacha20_poly1305_test.json",
        "fe61d25f90e1bde4461d00eafe61049e5f29bd999f36b766df9cda90906ad53d",
    ),
    ("wycheproof-aes_gcm_test.json", "985e5ecc172e181eaf49e89508b9470dcf478002eb7e8559c707eb42dc97dfe7"),
    ("wycheproof-x25519_test.json", "35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d"),
    (
        "wycheproof-ecdsa_secp256r1_sha256_p1363_test.json",
        "c60de693930e386c3a5472d08081623ef8504decc54b38ac01ec6b2a2575c986",
    ),
    ("p256-openssl.txt", "084d4c84474e19e58827e73b880a0e019ddba12c900d73f6d69ec697bd1c56a3"),
    ("rsa-openssl.txt", "b51ff07264edd4aec124e79cc239736f009eabde5b068bc5a15201d103e92690"),
    ("wycheproof-LICENSE", "58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd"),
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn vectors() -> PathBuf {
    root().join("tests/l8_crypto")
}

fn sha256(bytes: &[u8]) -> String {
    sha256::hex(&sha256::digest(bytes))
}

/// The vector files are the ones tests/l8_crypto/README.md pins.
#[test]
fn vector_files_match_their_recorded_hashes() {
    let readme = std::fs::read_to_string(vectors().join("README.md")).unwrap();
    for (file, expected) in VECTOR_FILES {
        let bytes = std::fs::read(vectors().join(file)).unwrap();
        assert_eq!(sha256(&bytes), expected, "tests/l8_crypto/{file} changed");
        assert!(
            readme.contains(&format!("| `{file}` | `{expected}` |")),
            "tests/l8_crypto/README.md does not record {file} as {expected}"
        );
    }
}

// ---------------------------------------------------------------------
// The vectors.

/// One line of the vectors program's input, and the line it must print.
struct Case {
    input: String,
    expect: String,
}

const SMALL_ORDER: &str =
    "crypto.x25519: the result is all zero: the peer's public key has small order (RFC 7748, section 6.1)";
const NO_MATCH: &str = "crypto.chacha20Poly1305Open: the tag does not match";

/// `crypto.x25519(scalar, u)`: `shared` in hex, or the error for a result
/// of all zero.
fn x25519_case(name: &str, scalar: &str, u: &str, shared: &str) -> Case {
    let result =
        if shared.bytes().all(|b| b == b'0') { format!("error {SMALL_ORDER}") } else { shared.to_string() };
    Case { input: format!("x25519 {name} {scalar} {u}"), expect: format!("{name} {result}") }
}

fn public_case(name: &str, scalar: &str, public: &str) -> Case {
    Case { input: format!("public {name} {scalar}"), expect: format!("{name} {public}") }
}

/// A seal of `plaintext` must give `sealed`, and an open of `sealed` the
/// plaintext.
fn aead_cases(name: &str, key: &str, nonce: &str, aad: &str, plaintext: &str, sealed: &str) -> [Case; 2] {
    [
        Case {
            input: format!("seal {name}/seal {key} {nonce} {aad} {plaintext}"),
            expect: format!("{name}/seal {sealed}"),
        },
        open_case(&format!("{name}/open"), key, nonce, aad, sealed, plaintext),
    ]
}

/// An open of `sealed` that gives `result`: the plaintext in hex, or
/// `error` and a message.
fn open_case(name: &str, key: &str, nonce: &str, aad: &str, sealed: &str, result: &str) -> Case {
    Case { input: format!("open {name} {key} {nonce} {aad} {sealed}"), expect: format!("{name} {result}") }
}

/// `hex` with bit `bit` of byte `at` flipped.
fn flipped(hex: &str, at: usize, bit: u8) -> String {
    let mut bytes: Vec<u8> =
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    bytes[at] ^= 1 << bit;
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// RFC 7748, sections 5.2 and 6.1: the two vectors of X25519, and Alice's
/// and Bob's keys and shared secret.
fn rfc7748() -> Vec<Case> {
    let alice = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
    let alice_public = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
    let bob = "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb";
    let bob_public = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
    let shared = "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742";
    vec![
        x25519_case(
            "rfc7748/5.2-1",
            "a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4",
            "e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c",
            "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552",
        ),
        x25519_case(
            "rfc7748/5.2-2",
            "4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d",
            "e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493",
            "95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957",
        ),
        public_case("rfc7748/6.1-alice", alice, alice_public),
        public_case("rfc7748/6.1-bob", bob, bob_public),
        x25519_case("rfc7748/6.1-alice-shared", alice, bob_public, shared),
        x25519_case("rfc7748/6.1-bob-shared", bob, alice_public, shared),
    ]
}

/// RFC 8439's "Ladies and Gentlemen" plaintext (sections 2.4.2 and 2.8.2).
const SUNSCREEN: &str = "4c616469657320616e642047656e746c656d656e206f662074686520636c617373206f66202739393a204966204920636f756c64206f6666657220796f75206f6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73637265656e20776f756c642062652069742e";

/// RFC 8439, section 2.8.2: the AEAD's key, nonce, AAD, and the ciphertext
/// and its tag.
const RFC8439_KEY: &str = "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f";
const RFC8439_NONCE: &str = "070000004041424344454647";
const RFC8439_AAD: &str = "50515253c0c1c2c3c4c5c6c7";
const RFC8439_SEALED: &str = "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691";

/// RFC 8439: section 2.8.2's seal and open; appendix A.5's open; the open
/// of section 2.8.2's output with each of the 16 tag bytes flipped in
/// turn, so that the compare reads every byte, and with a bit of the
/// ciphertext or of the AAD flipped.
fn rfc8439() -> Vec<Case> {
    let mut cases = Vec::new();
    cases.extend(aead_cases(
        "rfc8439/2.8.2",
        RFC8439_KEY,
        RFC8439_NONCE,
        RFC8439_AAD,
        SUNSCREEN,
        RFC8439_SEALED,
    ));
    let a5_ciphertext = "64a0861575861af460f062c79be643bd5e805cfd345cf389f108670ac76c8cb24c6cfc18755d43eea09ee94e382d26b0bdb7b73c321b0100d4f03b7f355894cf332f830e710b97ce98c8a84abd0b948114ad176e008d33bd60f982b1ff37c8559797a06ef4f0ef61c186324e2b3506383606907b6a7c02b0f9f6157b53c867e4b9166c767b804d46a59b5216cde7a4e99040c5a40433225ee282a1b0a06c523eaf4534d7f83fa1155b0047718cbc546a0d072b04b3564eea1b422273f548271a0bb2316053fa76991955ebd63159434ecebb4e466dae5a1073a6727627097a1049e617d91d361094fa68f0ff77987130305beaba2eda04df997b714d6c6f2c29a6ad5cb4022b02709b";
    let a5_plaintext = "496e7465726e65742d4472616674732061726520647261667420646f63756d656e74732076616c696420666f722061206d6178696d756d206f6620736978206d6f6e74687320616e64206d617920626520757064617465642c207265706c616365642c206f72206f62736f6c65746564206279206f7468657220646f63756d656e747320617420616e792074696d652e20497420697320696e617070726f70726961746520746f2075736520496e7465726e65742d447261667473206173207265666572656e6365206d6174657269616c206f7220746f2063697465207468656d206f74686572207468616e206173202fe2809c776f726b20696e2070726f67726573732e2fe2809d";
    cases.push(open_case(
        "rfc8439/A.5",
        "1c9240a5eb55d38af333888604f6b5f0473917c1402b80099dca5cbc207075c0",
        "000000000102030405060708",
        "f33388860000000000004e91",
        &format!("{a5_ciphertext}eead9d67890cbb22392336fea1851f38"),
        a5_plaintext,
    ));
    let tag_at = SUNSCREEN.len() / 2;
    for i in 0..16 {
        let sealed = flipped(RFC8439_SEALED, tag_at + i, (i % 8) as u8);
        let name = format!("rfc8439/2.8.2/tag-byte-{i}");
        cases.push(open_case(
            &name,
            RFC8439_KEY,
            RFC8439_NONCE,
            RFC8439_AAD,
            &sealed,
            &format!("error {NO_MATCH}"),
        ));
    }
    let sealed = flipped(RFC8439_SEALED, 0, 0);
    let refused = format!("error {NO_MATCH}");
    cases.push(open_case(
        "rfc8439/2.8.2/ciphertext",
        RFC8439_KEY,
        RFC8439_NONCE,
        RFC8439_AAD,
        &sealed,
        &refused,
    ));
    let aad = flipped(RFC8439_AAD, 11, 7);
    cases.push(open_case("rfc8439/2.8.2/aad", RFC8439_KEY, RFC8439_NONCE, &aad, RFC8439_SEALED, &refused));
    cases
}

/// The namespace's own cases: an empty plaintext and an empty AAD, each
/// wrong length, and an input shorter than its tag.
fn refusals() -> Vec<Case> {
    let k = RFC8439_KEY;
    let n = RFC8439_NONCE;
    let scalar = "a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4";
    let error = |name: &str, message: &str| format!("{name} error {message}");
    let mut cases: Vec<Case> = Vec::new();
    cases.extend(aead_cases("empty", k, n, "", "", "a0784d7a4716f3feb4f64e7f4b39bf04"));
    cases.extend(aead_cases("empty-text", k, n, RFC8439_AAD, "", "e622e5647a38d967a7ecbcb46c7f675c"));
    for (name, input, message) in [
        (
            "x25519/short-scalar",
            format!("x25519 x25519/short-scalar 00 {scalar}"),
            "crypto.x25519: the scalar is 1 bytes, not 32",
        ),
        (
            "x25519/long-u",
            format!("x25519 x25519/long-u {scalar} {scalar}00"),
            "crypto.x25519: the public key is 33 bytes, not 32",
        ),
        (
            "public/empty",
            "public public/empty ".to_string(),
            "crypto.x25519PublicKey: the scalar is 0 bytes, not 32",
        ),
        (
            "seal/key",
            format!("seal seal/key {k}00 {n}  "),
            "crypto.chacha20Poly1305Seal: the key is 33 bytes, not 32",
        ),
        (
            "seal/nonce",
            format!("seal seal/nonce {k} 00{n}  "),
            "crypto.chacha20Poly1305Seal: the nonce is 13 bytes, not 12",
        ),
        (
            "open/key",
            format!("open open/key 00 {n}  {RFC8439_SEALED}"),
            "crypto.chacha20Poly1305Open: the key is 1 bytes, not 32",
        ),
        (
            "open/short",
            format!("open open/short {k} {n}  000102030405060708090a0b0c0d0e"),
            "crypto.chacha20Poly1305Open: the input is 15 bytes, shorter than its 16-byte tag",
        ),
    ] {
        cases.push(Case { input, expect: error(name, message) });
    }
    cases
}

// ---------------------------------------------------------------------
// AES-128-GCM (part 3b).

const GCM_NO_MATCH: &str = "crypto.aes128GcmOpen: the tag does not match";

/// `aead_cases` for AES-128-GCM: a seal of `plaintext` must give `sealed`,
/// and an open of `sealed` the plaintext.
fn gcm_cases(name: &str, key: &str, nonce: &str, aad: &str, plaintext: &str, sealed: &str) -> [Case; 2] {
    [
        Case {
            input: format!("gcm-seal {name}/seal {key} {nonce} {aad} {plaintext}"),
            expect: format!("{name}/seal {sealed}"),
        },
        gcm_open_case(&format!("{name}/open"), key, nonce, aad, sealed, plaintext),
    ]
}

/// An AES-128-GCM open of `sealed` that gives `result`.
fn gcm_open_case(name: &str, key: &str, nonce: &str, aad: &str, sealed: &str, result: &str) -> Case {
    Case {
        input: format!("gcm-open {name} {key} {nonce} {aad} {sealed}"),
        expect: format!("{name} {result}"),
    }
}

/// A seal and an open that both refuse the `what` ("key" or "nonce") of
/// `size` bytes, which must be `want`.
fn gcm_refused(name: &str, inputs: [&str; 5], what: &str, size: usize, want: usize) -> [Case; 2] {
    let [key, nonce, aad, plaintext, sealed] = inputs;
    let message =
        |call: &str| format!("error crypto.aes128Gcm{call}: the {what} is {size} bytes, not {want}");
    [
        Case {
            input: format!("gcm-seal {name}/seal {key} {nonce} {aad} {plaintext}"),
            expect: format!("{name}/seal {}", message("Seal")),
        },
        gcm_open_case(&format!("{name}/open"), key, nonce, aad, sealed, &message("Open")),
    ]
}

/// The GCM spec's key, IV, plaintext and AAD (McGrew and Viega, "The
/// Galois/Counter Mode of Operation (GCM)", revised 2005, appendix B, test
/// cases 3 to 6). Test case 4's plaintext is the first 60 bytes of 3's.
const GCM_KEY: &str = "feffe9928665731c6d6a8f9467308308";
const GCM_IV: &str = "cafebabefacedbaddecaf888";
const GCM_PLAINTEXT: &str = "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255";
const GCM_AAD: &str = "feedfacedeadbeeffeedfacedeadbeefabaddad2";
const GCM_SEALED_4: &str = "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e0915bc94fbc3221a5db94fae95ae7121a47";

/// The GCM spec's test cases with a 128-bit key, 1 to 6. Cases 1 to 4,
/// with a 96-bit IV, seal and open; 5 and 6, with an 8-byte and a 60-byte
/// IV, are refused, as is every nonce but 12 bytes. Then case 4's open
/// with each of the 16 tag bytes flipped in turn, so that the compare
/// reads every byte, and with a bit of the ciphertext or of the AAD
/// flipped. The values were checked against node 26.4.0's OpenSSL.
fn gcm_spec() -> Vec<Case> {
    let zero_key = "00000000000000000000000000000000";
    let zero_iv = "000000000000000000000000";
    let short = &GCM_PLAINTEXT[..120];
    let mut cases = Vec::new();
    cases.extend(gcm_cases("gcm/1", zero_key, zero_iv, "", "", "58e2fccefa7e3061367f1d57a4e7455a"));
    cases.extend(gcm_cases(
        "gcm/2",
        zero_key,
        zero_iv,
        "",
        "00000000000000000000000000000000",
        "0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf",
    ));
    cases.extend(gcm_cases(
        "gcm/3",
        GCM_KEY,
        GCM_IV,
        "",
        GCM_PLAINTEXT,
        "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091473f59854d5c2af327cd64a62cf35abd2ba6fab4",
    ));
    cases.extend(gcm_cases("gcm/4", GCM_KEY, GCM_IV, GCM_AAD, short, GCM_SEALED_4));
    let sealed_5 = "61353b4c2806934a777ff51fa22a4755699b2a714fcdc6f83766e5f97b6c742373806900e49f24b22b097544d4896b424989b5e1ebac0f07c23f45983612d2e79e3b0785561be14aaca2fccb";
    cases.extend(gcm_refused(
        "gcm/5",
        [GCM_KEY, "cafebabefacedbad", GCM_AAD, short, sealed_5],
        "nonce",
        8,
        12,
    ));
    let iv_6 = "9313225df88406e555909c5aff5269aa6a7a9538534f7da1e4c303d2a318a728c3c0c95156809539fcf0e2429a6b525416aedbf5a0de6a57a637b39b";
    let sealed_6 = "8ce24998625615b603a033aca13fb894be9112a5c3a211a8ba262a3cca7e2ca701e4a9a4fba43c90ccdcb281d48c7c6fd62875d2aca417034c34aee5619cc5aefffe0bfa462af43c1699d050";
    cases.extend(gcm_refused("gcm/6", [GCM_KEY, iv_6, GCM_AAD, short, sealed_6], "nonce", 60, 12));
    let refused = format!("error {GCM_NO_MATCH}");
    let tag_at = short.len() / 2;
    for i in 0..16 {
        let sealed = flipped(GCM_SEALED_4, tag_at + i, (i % 8) as u8);
        cases.push(gcm_open_case(
            &format!("gcm/4/tag-byte-{i}"),
            GCM_KEY,
            GCM_IV,
            GCM_AAD,
            &sealed,
            &refused,
        ));
    }
    let sealed = flipped(GCM_SEALED_4, 59, 7);
    cases.push(gcm_open_case("gcm/4/ciphertext", GCM_KEY, GCM_IV, GCM_AAD, &sealed, &refused));
    let aad = flipped(GCM_AAD, 0, 0);
    cases.push(gcm_open_case("gcm/4/aad", GCM_KEY, GCM_IV, &aad, GCM_SEALED_4, &refused));
    cases
}

/// AES-128-GCM's own refusals: a key of AES-256's 32 bytes and of 15, a
/// nonce of 13, an input shorter than its tag, and an empty plaintext under
/// an AAD (which the GCM spec's cases do not have).
fn gcm_refusals() -> Vec<Case> {
    let (k, n, sealed) = (GCM_KEY, GCM_IV, GCM_SEALED_4);
    let mut cases = Vec::new();
    cases.extend(gcm_refused("gcm-key-32", [&format!("{k}{k}"), n, "", "", sealed], "key", 32, 16));
    cases.extend(gcm_refused("gcm-key-15", [&k[2..], n, "", "", sealed], "key", 15, 16));
    cases.extend(gcm_refused("gcm-nonce-13", [k, &format!("{n}00"), "", "", sealed], "nonce", 13, 12));
    cases.push(gcm_open_case(
        "gcm-short",
        k,
        n,
        "",
        "000102030405060708090a0b0c0d0e",
        "error crypto.aes128GcmOpen: the input is 15 bytes, shorter than its 16-byte tag",
    ));
    cases.extend(gcm_cases("gcm-empty-text", k, n, GCM_AAD, "", "346434fd51d5cd0c5887ec63e39b907a"));
    cases
}

fn read(file: &str) -> String {
    std::fs::read_to_string(vectors().join(file)).unwrap()
}

/// Wycheproof's `x25519_test.json`: "valid" and "acceptable" give the
/// shared secret, or the error when it is all zero (its
/// `ZeroSharedSecret` cases), which RFC 8446 has a TLS client refuse.
fn wycheproof_x25519() -> Vec<Case> {
    let root = json::parse(&read("wycheproof-x25519_test.json")).unwrap();
    let mut cases = Vec::new();
    let mut zero = 0;
    for group in root.field("testGroups").list() {
        assert_eq!(group.field("curve").str(), "curve25519");
        for test in group.field("tests").list() {
            let name = format!("wycheproof-x25519/{}", test.field("tcId").uint());
            let result = test.field("result").str();
            assert!(matches!(result, "valid" | "acceptable"), "{name}: result {result}");
            let shared = test.field("shared").str();
            let flagged = test.field("flags").list().iter().any(|f| f.str() == "ZeroSharedSecret");
            assert_eq!(flagged, shared.bytes().all(|b| b == b'0'), "{name}: ZeroSharedSecret");
            zero += usize::from(flagged);
            cases.push(x25519_case(&name, test.field("private").str(), test.field("public").str(), shared));
        }
    }
    assert_eq!(cases.len(), root.field("numberOfTests").uint() as usize);
    assert_eq!((cases.len(), zero), (518, 31));
    cases
}

/// Wycheproof's `chacha20_poly1305_test.json`. A "valid" test seals to its
/// ciphertext and tag and opens back. An "invalid" test with a nonce that
/// is not 12 bytes is refused by both; any other "invalid" test opens to
/// the error.
fn wycheproof_chacha20_poly1305() -> Vec<Case> {
    let root = json::parse(&read("wycheproof-chacha20_poly1305_test.json")).unwrap();
    let mut cases = Vec::new();
    for group in root.field("testGroups").list() {
        for test in group.field("tests").list() {
            let name = format!("wycheproof-chacha20-poly1305/{}", test.field("tcId").uint());
            let field = |key: &str| test.field(key).str();
            let (key, nonce, aad, msg) = (field("key"), field("iv"), field("aad"), field("msg"));
            let sealed = format!("{}{}", field("ct"), field("tag"));
            let bad_nonce = test.field("flags").list().iter().any(|f| f.str() == "InvalidNonceSize");
            match field("result") {
                "valid" => cases.extend(aead_cases(&name, key, nonce, aad, msg, &sealed)),
                "invalid" if bad_nonce => {
                    let size = nonce.len() / 2;
                    let seal = format!("crypto.chacha20Poly1305Seal: the nonce is {size} bytes, not 12");
                    let open = format!("crypto.chacha20Poly1305Open: the nonce is {size} bytes, not 12");
                    cases.push(Case {
                        input: format!("seal {name}/seal {key} {nonce} {aad} {msg}"),
                        expect: format!("{name}/seal error {seal}"),
                    });
                    cases.push(open_case(
                        &format!("{name}/open"),
                        key,
                        nonce,
                        aad,
                        &sealed,
                        &format!("error {open}"),
                    ));
                }
                "invalid" => {
                    cases.push(open_case(&name, key, nonce, aad, &sealed, &format!("error {NO_MATCH}")))
                }
                other => panic!("{name}: result {other}"),
            }
        }
    }
    assert_eq!(root.field("numberOfTests").uint(), 325);
    cases
}

/// Wycheproof's `aes_gcm_test.json` (316 tests, every tag 128 bits). A
/// "valid" test with a 128-bit key and a 96-bit IV seals to its ciphertext
/// and tag and opens back, and an "invalid" one of those sizes (a modified
/// tag) opens to the error. The namespace takes AES-128 with a 12-byte
/// nonce only, so a test with a 192- or 256-bit key is refused for its key,
/// and one with a 128-bit key and an IV of another size for its nonce: the
/// key is checked first.
fn wycheproof_aes_gcm() -> Vec<Case> {
    let root = json::parse(&read("wycheproof-aes_gcm_test.json")).unwrap();
    let mut cases = Vec::new();
    let (mut run, mut refused) = (0, 0);
    for group in root.field("testGroups").list() {
        assert_eq!(group.field("tagSize").uint(), 128);
        let key_size = (group.field("keySize").uint() / 8) as usize;
        let iv_size = (group.field("ivSize").uint() / 8) as usize;
        for test in group.field("tests").list() {
            let name = format!("wycheproof-aes-gcm/{}", test.field("tcId").uint());
            let field = |key: &str| test.field(key).str();
            let (key, nonce, aad, msg) = (field("key"), field("iv"), field("aad"), field("msg"));
            assert_eq!((key.len() / 2, nonce.len() / 2), (key_size, iv_size), "{name}: sizes");
            let sealed = format!("{}{}", field("ct"), field("tag"));
            if (key_size, iv_size) != (16, 12) {
                let (what, size, want) =
                    if key_size != 16 { ("key", key_size, 16) } else { ("nonce", iv_size, 12) };
                cases.extend(gcm_refused(&name, [key, nonce, aad, msg, &sealed], what, size, want));
                refused += 1;
                continue;
            }
            match field("result") {
                "valid" => cases.extend(gcm_cases(&name, key, nonce, aad, msg, &sealed)),
                "invalid" => cases.push(gcm_open_case(
                    &name,
                    key,
                    nonce,
                    aad,
                    &sealed,
                    &format!("error {GCM_NO_MATCH}"),
                )),
                other => panic!("{name}: result {other}"),
            }
            run += 1;
        }
    }
    assert_eq!(root.field("numberOfTests").uint(), 316);
    assert_eq!((run, refused), (67, 249));
    cases
}

// ---------------------------------------------------------------------
// P-256 ECDSA (docs/l8-tls.md, "P-256 ECDSA").

const P256_N: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
const P256_P: &str = "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff";
/// The base point G, and -G, (Gx, p - Gy): the public keys of 1 and n - 1.
const P256_G: &str = "046b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c2964fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";
const P256_MINUS_G: &str = "046b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296b01cbd1c01e58065711814b583f061e9d431cca994cea1313449bf97c840ae0a";
/// RFC 6979, appendix A.2.5: the key x, its public key, and the
/// signatures of "sample" and "test" with SHA-256.
const RFC6979_X: &str = "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721";
const RFC6979_POINT: &str = "0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299";
const RFC6979_SAMPLE: &str = "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8";
const RFC6979_TEST: &str = "f1abb023518351cd71d881567b1ea663ed3efcf6c5132b354f28d3b0b7d38367019f4113742a2b14bd25926b49c649155f267e60d3814b4c0cc84250e46f0083";
const SAMPLE: &str = "73616d706c65";
const TEST: &str = "74657374";

/// A P-256 case: `kind` on the hex `fields`, which must print `result`.
fn p256_case(kind: &str, name: &str, fields: &[&str], result: &str) -> Case {
    Case { input: format!("{kind} {name} {}", fields.join(" ")), expect: format!("{name} {result}") }
}

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of `text` in hex: a JWK, as the vectors program takes it.
fn text_hex(text: &str) -> String {
    hex(text.as_bytes())
}

/// a - b for two 32-byte big-endian values in hex, a >= b.
fn minus(a: &str, b: &str) -> String {
    let (a, b) = (unhex(a), unhex(b));
    let mut out = vec![0u8; 32];
    let mut borrow = 0i16;
    for i in (0..32).rev() {
        let d = i16::from(a[i]) - i16::from(b[i]) - borrow;
        borrow = i16::from(d < 0);
        out[i] = (d + 256 * borrow) as u8;
    }
    hex(&out)
}

/// The DER Ecdsa-Sig-Value of r || s (RFC 3279, section 2.2.3).
fn der_of(raw: &str) -> String {
    let integer = |half: &str| {
        let mut digits = half.trim_start_matches("00").to_string();
        if digits.is_empty() {
            digits = "00".to_string();
        }
        if u8::from_str_radix(&digits[..2], 16).unwrap() >= 0x80 {
            digits = format!("00{digits}");
        }
        format!("02{:02x}{digits}", digits.len() / 2)
    };
    let body = format!("{}{}", integer(&raw[..64]), integer(&raw[64..]));
    format!("30{:02x}{body}", body.len() / 2)
}

/// r || s of a DER signature with short-form lengths.
fn raw_of(der: &str) -> String {
    let bytes = unhex(der);
    let r_len = bytes[3] as usize;
    let s_len = bytes[5 + r_len] as usize;
    let half = |value: &[u8]| {
        let value = if value.len() > 32 { &value[value.len() - 32..] } else { value };
        format!("{}{}", "00".repeat(32 - value.len()), hex(value))
    };
    format!("{}{}", half(&bytes[4..4 + r_len]), half(&bytes[6 + r_len..6 + r_len + s_len]))
}

/// RFC 6979, appendix A.2.5: the public key and both signatures, raw and
/// in DER, each of which verifies; the public keys of 1 and n - 1; the
/// high s, n - s, which verifies too (FIPS 186-5 has no low-s rule); and
/// the signatures and keys `p256Verify` refuses.
fn p256_rfc6979() -> Vec<Case> {
    let x = RFC6979_X;
    let point = RFC6979_POINT;
    let one = format!("{}01", "00".repeat(31));
    let n_less_1 = minus(P256_N, &one);
    let high_s = format!("{}{}", &RFC6979_SAMPLE[..64], minus(P256_N, &RFC6979_SAMPLE[64..]));
    let zero = "00".repeat(32);
    let mut cases = vec![
        p256_case("p256-public", "rfc6979/public", &[x], point),
        p256_case("p256-public", "p256/public-of-1", &[&one], P256_G),
        p256_case("p256-public", "p256/public-of-n-1", &[&n_less_1], P256_MINUS_G),
        p256_case("p256-sign", "rfc6979/sample", &[x, SAMPLE], RFC6979_SAMPLE),
        p256_case("p256-sign", "rfc6979/test", &[x, TEST], RFC6979_TEST),
        p256_case("p256-sign-der", "rfc6979/sample-der", &[x, SAMPLE], &der_of(RFC6979_SAMPLE)),
        p256_case("p256-sign-der", "rfc6979/test-der", &[x, TEST], &der_of(RFC6979_TEST)),
        p256_case("p256-verify", "rfc6979/verify-sample", &[point, SAMPLE, RFC6979_SAMPLE], "true"),
        p256_case("p256-verify", "rfc6979/verify-test", &[point, TEST, RFC6979_TEST], "true"),
        p256_case("p256-verify-der", "rfc6979/verify-der", &[point, SAMPLE, &der_of(RFC6979_SAMPLE)], "true"),
        p256_case("p256-verify", "p256/high-s", &[point, SAMPLE, &high_s], "true"),
        p256_case("p256-verify", "p256/other-message", &[point, TEST, RFC6979_SAMPLE], "false"),
        p256_case("p256-verify", "p256/empty-message", &[point, "", RFC6979_SAMPLE], "false"),
        p256_case(
            "p256-verify",
            "p256/r-flipped",
            &[point, SAMPLE, &flipped(RFC6979_SAMPLE, 31, 0)],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/s-flipped",
            &[point, SAMPLE, &flipped(RFC6979_SAMPLE, 63, 7)],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/r-zero",
            &[point, SAMPLE, &format!("{zero}{}", &RFC6979_SAMPLE[64..])],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/r-n",
            &[point, SAMPLE, &format!("{P256_N}{}", &RFC6979_SAMPLE[64..])],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/s-n",
            &[point, SAMPLE, &format!("{}{P256_N}", &RFC6979_SAMPLE[..64])],
            "false",
        ),
        p256_case("p256-verify", "p256/short-signature", &[point, SAMPLE, &RFC6979_SAMPLE[..126]], "false"),
        p256_case(
            "p256-verify",
            "p256/long-signature",
            &[point, SAMPLE, &format!("{RFC6979_SAMPLE}00")],
            "false",
        ),
        p256_case("p256-verify", "p256/der-to-raw", &[point, SAMPLE, &der_of(RFC6979_SAMPLE)], "false"),
        p256_case("p256-verify-der", "p256/raw-to-der", &[point, SAMPLE, RFC6979_SAMPLE], "false"),
        // The key: off the curve, a coordinate of p, the hybrid form 07
        // that OpenSSL takes, and the compressed form.
        p256_case(
            "p256-verify",
            "p256/key-off-curve",
            &[&flipped(point, 64, 0), SAMPLE, RFC6979_SAMPLE],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/key-x-p",
            &[&format!("04{P256_P}{}", &point[66..]), SAMPLE, RFC6979_SAMPLE],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/key-hybrid",
            &[&format!("07{}", &point[2..]), SAMPLE, RFC6979_SAMPLE],
            "false",
        ),
        p256_case(
            "p256-verify",
            "p256/key-compressed",
            &[&format!("03{}", &point[2..66]), SAMPLE, RFC6979_SAMPLE],
            "false",
        ),
        p256_case("p256-verify", "p256/key-empty", &["", SAMPLE, RFC6979_SAMPLE], "false"),
    ];
    // DER that is not strict: a long-form length, a trailing byte, and an
    // r with a 00 it does not need.
    let der = der_of(RFC6979_SAMPLE);
    let long_form = format!("3081{}", &der[2..]);
    let trailing = format!("30{:02x}{}00", der.len() / 2 - 1, &der[4..]);
    let padded_r = format!("3047022200{}", &der[8..]);
    for (name, signature) in [("long-form", long_form), ("trailing", trailing), ("padded-r", padded_r)] {
        cases.push(p256_case(
            "p256-verify-der",
            &format!("p256/der-{name}"),
            &[point, SAMPLE, &signature],
            "false",
        ));
    }
    cases
}

/// tests/l8_crypto/p256-openssl.txt: each key's public key, and each
/// signature, raw and in DER, is OpenSSL 4.0.3's, and verifies: 23 lines
/// from its command line, and 76 seeded ones, keys at P-256's edges among
/// them, through pyca/cryptography.
fn p256_openssl() -> Vec<Case> {
    let mut cases = Vec::new();
    for line in read("p256-openssl.txt").lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        let [name, d, message, point, der] = fields[..] else { panic!("p256-openssl.txt: {line}") };
        let message = if message == "-" { "" } else { message };
        let raw = raw_of(der);
        assert_eq!(der_of(&raw), der, "p256-openssl.txt: {name} is not DER");
        let name = format!("openssl/{name}");
        cases.push(p256_case("p256-public", &format!("{name}/public"), &[d], point));
        cases.push(p256_case("p256-sign", &format!("{name}/sign"), &[d, message], &raw));
        cases.push(p256_case("p256-sign-der", &format!("{name}/sign-der"), &[d, message], der));
        cases.push(p256_case("p256-verify", &format!("{name}/verify"), &[point, message, &raw], "true"));
        cases.push(p256_case(
            "p256-verify-der",
            &format!("{name}/verify-der"),
            &[point, message, der],
            "true",
        ));
    }
    assert_eq!(cases.len(), 99 * 5);
    cases
}

/// One key in the forms that tools write (README.md): PKCS#8 as Java
/// writes it (no `[0]`, no `[1]`), as `openssl genpkey` writes it (`[1]`),
/// as Apple's .p8 files have it (`[0]` and `[1]`); SEC 1 as `openssl ec`
/// writes it; and its SPKI.
const FORMS_D: &str = "b989757a9a2351e92ed0f4a45c229373af8daef5973b86551afe347b9c7e6adb";
const FORMS_JAVA: &str = "3041020100301306072a8648ce3d020106082a8648ce3d030107042730250201010420b989757a9a2351e92ed0f4a45c229373af8daef5973b86551afe347b9c7e6adb";
const FORMS_OPENSSL: &str = "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420b989757a9a2351e92ed0f4a45c229373af8daef5973b86551afe347b9c7e6adba14403420004168c97ff3a2db997b6035f486da34ab4009149c56c4b57f133efe602d73126d44b24325eefa57ca952b95fd603147cb8c6f35ea2972b65237f5d887d03d87061";
const FORMS_SEC1: &str = "30770201010420b989757a9a2351e92ed0f4a45c229373af8daef5973b86551afe347b9c7e6adba00a06082a8648ce3d030107a14403420004168c97ff3a2db997b6035f486da34ab4009149c56c4b57f133efe602d73126d44b24325eefa57ca952b95fd603147cb8c6f35ea2972b65237f5d887d03d87061";
const FORMS_APPLE: &str = "308193020100301306072a8648ce3d020106082a8648ce3d030107047930770201010420b989757a9a2351e92ed0f4a45c229373af8daef5973b86551afe347b9c7e6adba00a06082a8648ce3d030107a14403420004168c97ff3a2db997b6035f486da34ab4009149c56c4b57f133efe602d73126d44b24325eefa57ca952b95fd603147cb8c6f35ea2972b65237f5d887d03d87061";
const FORMS_SPKI: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004168c97ff3a2db997b6035f486da34ab4009149c56c4b57f133efe602d73126d44b24325eefa57ca952b95fd603147cb8c6f35ea2972b65237f5d887d03d87061";
/// A key that node 26.4.0's WebCrypto made (`subtle.generateKey`): its
/// PKCS#8, SPKI and JWK exports, and its signature of "webcrypto".
const WEBCRYPTO_D: &str = "a840d3e92bccbc8f3365ee29e4814e55c434955ad8bcd850466cff32dba3ef18";
const WEBCRYPTO_PKCS8: &str = "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420a840d3e92bccbc8f3365ee29e4814e55c434955ad8bcd850466cff32dba3ef18a1440342000486012c86ff1458e5b2d2ca063b7999b107f7ef799b6288641a9255982f6be22ceb451bf0a43855292bfc73dad0951c0d800d3a2641966349d8f3dfd9d4e81cb3";
const WEBCRYPTO_SPKI: &str = "3059301306072a8648ce3d020106082a8648ce3d0301070342000486012c86ff1458e5b2d2ca063b7999b107f7ef799b6288641a9255982f6be22ceb451bf0a43855292bfc73dad0951c0d800d3a2641966349d8f3dfd9d4e81cb3";
const WEBCRYPTO_POINT: &str = "0486012c86ff1458e5b2d2ca063b7999b107f7ef799b6288641a9255982f6be22ceb451bf0a43855292bfc73dad0951c0d800d3a2641966349d8f3dfd9d4e81cb3";
const WEBCRYPTO_X: &str = "hgEshv8UWOWy0soGO3mZsQf373mbYohkGpJVmC9r4iw";
const WEBCRYPTO_Y: &str = "60Ub8KQ4VSkr_HPa0JUcDYANOiZBlmNJ2PPf2dToHLM";
const WEBCRYPTO_JWK_D: &str = "qEDT6SvMvI8zZe4p5IFOVcQ0lVrYvNhQRmz_Mtuj7xg";
const WEBCRYPTO_SIGNATURE: &str = "cb4bffc1804d287f884d0deca9002809ac779a1fdb14e678eead4d3d9ec18d541630652f770278ef54d11787965afeb9d2abd1be13c5a1026f51bddb28509c8c";
/// RFC 7515, appendix A.3: the JWK as the RFC prints it, its key in hex,
/// the JWS Signing Input, and the signature, which a random nonce made.
const RFC7515_JWK: &str = "{\"kty\":\"EC\",\n \"crv\":\"P-256\",\n \"x\":\"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU\",\n \"y\":\"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0\",\n \"d\":\"jpsQnnGQmL-YBIffH1136cspYG6-0iY7X1fCE9-E9LI\"\n}";
const RFC7515_D: &str = "8e9b109e719098bf980487df1f5d77e9cb29606ebed2263b5f57c213df84f4b2";
const RFC7515_POINT: &str = "047fcdce2770f6c45d4183cbee6fdb4b7b580733357be9ef13bacf6e3c7bd15445c7f144cd1bbd9b7e872cdfedb9eeb9f4b3695d6ea90b24ad8a4623288588e5ad";
const RFC7515_INPUT: &str = "eyJhbGciOiJFUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ";
const RFC7515_SIGNATURE: &str = "0ed1215379636c483c2f7f155807d402a3b228033af97c7e17819ac3169ea665c50a07d38c3c70e5d8f12daf084a5480a66590c5f293509a8f3f7f8a83a354d5";

/// A JWK of WebCrypto's key with `members` in place of its own, as JSON
/// text: each of kty, crv, x, y and d that `members` does not name is
/// added.
fn webcrypto_jwk(members: &str) -> String {
    let mut out = members.to_string();
    for (name, value) in
        [("kty", "EC"), ("crv", "P-256"), ("x", WEBCRYPTO_X), ("y", WEBCRYPTO_Y), ("d", WEBCRYPTO_JWK_D)]
    {
        if !members.contains(&format!("\"{name}\"")) {
            if !out.is_empty() {
                out.push(',');
            }
            out.push_str(&format!("\"{name}\":\"{value}\""));
        }
    }
    format!("{{{out}}}")
}

/// The key formats: every form of the two keys above, the RFC 7515 JWK
/// and its JWS, WebCrypto's JWKs, and a JWK with members of every JSON
/// kind to skip.
fn p256_key_formats() -> Vec<Case> {
    let forms_point = &FORMS_SPKI[52..];
    let skipped = webcrypto_jwk(&format!(
        "\"kid\":\"a\\\"b\\u00e9\\/\",\"n\":-1.5e+3,\"m\":0,\"t\":true,\"f\":false,\"z\":null,\"a\":[1,{{\"b\":[]}},\
         \"c\"],\"o\":{{}},\"deep\":{}{} ",
        "[".repeat(15),
        "]".repeat(15)
    ));
    vec![
        p256_case("p256-pkcs8", "forms/java", &[FORMS_JAVA], FORMS_D),
        p256_case("p256-pkcs8", "forms/openssl", &[FORMS_OPENSSL], FORMS_D),
        p256_case("p256-pkcs8", "forms/apple", &[FORMS_APPLE], FORMS_D),
        p256_case("p256-pkcs8", "forms/webcrypto", &[WEBCRYPTO_PKCS8], WEBCRYPTO_D),
        p256_case("p256-sec1", "forms/sec1", &[FORMS_SEC1], FORMS_D),
        p256_case(
            "p256-sec1",
            "forms/sec1-no-public",
            &[&format!("30310201010420{FORMS_D}a00a06082a8648ce3d030107")],
            FORMS_D,
        ),
        p256_case("p256-spki", "forms/spki", &[FORMS_SPKI], forms_point),
        p256_case("p256-spki", "forms/webcrypto-spki", &[WEBCRYPTO_SPKI], WEBCRYPTO_POINT),
        p256_case("p256-public", "forms/public", &[FORMS_D], forms_point),
        p256_case("p256-jwk", "rfc7515/jwk", &[&text_hex(RFC7515_JWK)], RFC7515_D),
        p256_case("p256-jwk-public", "rfc7515/jwk-public", &[&text_hex(RFC7515_JWK)], RFC7515_POINT),
        p256_case("p256-public", "rfc7515/public", &[RFC7515_D], RFC7515_POINT),
        p256_case(
            "p256-verify",
            "rfc7515/jws",
            &[RFC7515_POINT, &text_hex(RFC7515_INPUT), RFC7515_SIGNATURE],
            "true",
        ),
        p256_case(
            "p256-jwk",
            "webcrypto/jwk",
            &[&text_hex(&webcrypto_jwk("\"key_ops\":[\"sign\"],\"ext\":true"))],
            WEBCRYPTO_D,
        ),
        p256_case(
            "p256-jwk-public",
            "webcrypto/jwk-public",
            &[&text_hex(&format!(
                "{{\"key_ops\":[\"verify\"],\"ext\":true,\"kty\":\"EC\",\"x\":\"{WEBCRYPTO_X}\",\"y\":\"{WEBCRYPTO_Y}\",\
                 \"crv\":\"P-256\"}}"
            ))],
            WEBCRYPTO_POINT,
        ),
        p256_case(
            "p256-verify",
            "webcrypto/signature",
            &[WEBCRYPTO_POINT, &text_hex("webcrypto"), WEBCRYPTO_SIGNATURE],
            "true",
        ),
        p256_case(
            "p256-jwk",
            "jwk/alg-es256",
            &[&text_hex(&webcrypto_jwk("\"alg\":\"ES256\""))],
            WEBCRYPTO_D,
        ),
        p256_case(
            "p256-jwk",
            "jwk/skipped-members",
            &[&text_hex(&format!("\n\t {skipped}\r\n"))],
            WEBCRYPTO_D,
        ),
        p256_case("p256-generate", "p256/generate", &[], "true"),
    ]
}

/// Each refusal of the P-256 functions, with its message.
fn p256_refusals() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut refuse = |kind: &str, name: &str, input: &str, message: &str| {
        cases.push(p256_case(kind, &format!("refused/{name}"), &[input], &format!("error {message}")));
    };
    let zero = "00".repeat(32);
    let public = "crypto.p256PublicKey: the private key";
    refuse("p256-public", "public-31", &FORMS_D[2..], &format!("{public} is 31 bytes, not 32"));
    refuse("p256-public", "public-0", &zero, &format!("{public} is not in [1, n - 1]"));
    refuse("p256-public", "public-n", P256_N, &format!("{public} is not in [1, n - 1]"));
    // PKCS#8 (crypto.p256PrivateKeyFromPkcs8).
    let pkcs8 = |name: &str, input: &str, message: &str| {
        (name.to_string(), input.to_string(), format!("crypto.p256PrivateKeyFromPkcs8: {message}"))
    };
    let java_with = |d: &str| format!("{}{d}", &FORMS_JAVA[..FORMS_JAVA.len() - 64]);
    let short_key =
        format!("3040020100301306072a8648ce3d020106082a8648ce3d0301070426302402010104 1f{}", &FORMS_D[2..])
            .replace(' ', "");
    let long_key =
        format!("3042020100301306072a8648ce3d020106082a8648ce3d030107042830260201010421 00{FORMS_D}")
            .replace(' ', "");
    let pkcs8_cases = [
        pkcs8("pkcs8-empty", "", "the DER has no PrivateKeyInfo SEQUENCE where one belongs"),
        pkcs8(
            "pkcs8-truncated",
            &FORMS_JAVA[..FORMS_JAVA.len() - 2],
            "the PrivateKeyInfo SEQUENCE runs past the end of what holds it",
        ),
        pkcs8("pkcs8-trailing", &format!("{FORMS_JAVA}00"), "the DER has bytes after the PrivateKeyInfo"),
        pkcs8(
            "pkcs8-not-minimal",
            &format!("308141{}", &FORMS_JAVA[4..]),
            "the DER length of the PrivateKeyInfo SEQUENCE is not minimal",
        ),
        pkcs8(
            "pkcs8-version",
            &FORMS_JAVA.replacen("3041020100", "3041020101", 1),
            "the PrivateKeyInfo's version is not 0",
        ),
        pkcs8(
            "pkcs8-curve",
            &FORMS_JAVA.replacen("06082a8648ce3d030107", "06082a8648ce3d030108", 1),
            "the key's algorithm is not id-ecPublicKey with the named curve prime256v1 (P-256)",
        ),
        pkcs8(
            "pkcs8-attributes",
            &format!("3043{}a000", &FORMS_JAVA[4..]),
            "the PrivateKeyInfo has attributes or bytes after its key, which this reader does not take",
        ),
        pkcs8(
            "pkcs8-31-bytes",
            &short_key,
            "the private key is 31 bytes, not 32: RFC 5915 keeps its leading zero bytes, which OpenSSL before \
             1.1.0 left out; re-export the key",
        ),
        pkcs8("pkcs8-33-bytes", &long_key, "the private key is 33 bytes, not 32"),
        pkcs8("pkcs8-key-0", &java_with(&zero), "the private key is not in [1, n - 1]"),
        pkcs8("pkcs8-key-n", &java_with(P256_N), "the private key is not in [1, n - 1]"),
        pkcs8(
            "pkcs8-parameters",
            &FORMS_APPLE.replacen("a00a06082a8648ce3d030107", "a00a06082a8648ce3d030108", 1),
            "the key's parameters are not the named curve prime256v1 (P-256)",
        ),
        pkcs8(
            "pkcs8-public",
            &flipped(FORMS_OPENSSL, FORMS_OPENSSL.len() / 2 - 1, 0),
            "the [1] publicKey is not the private key's",
        ),
        pkcs8("pkcs8-sec1", FORMS_SEC1, "the PrivateKeyInfo's version is not 0"),
    ];
    for (name, input, message) in pkcs8_cases {
        refuse("p256-pkcs8", &name, &input, &message);
    }
    // SEC 1 (crypto.p256PrivateKeyFromSec1).
    let sec1 = "crypto.p256PrivateKeyFromSec1:";
    refuse(
        "p256-sec1",
        "sec1-no-parameters",
        &format!("30250201010420{FORMS_D}"),
        &format!("{sec1} the ECPrivateKey has no [0] parameters to name its curve"),
    );
    refuse("p256-sec1", "sec1-pkcs8", FORMS_JAVA, &format!("{sec1} the ECPrivateKey's version is not 1"));
    refuse(
        "p256-sec1",
        "sec1-extra",
        &format!("3079{}0400", &FORMS_SEC1[4..]),
        &format!("{sec1} the ECPrivateKey has something after its key that is not [0] or [1]"),
    );
    // SPKI (crypto.p256PublicKeyFromSpki).
    let spki = "crypto.p256PublicKeyFromSpki:";
    let not_spki = format!(
        "{spki} the DER is not the 91 bytes of a P-256 key: id-ecPublicKey, prime256v1 and an uncompressed point"
    );
    let prefix = &FORMS_SPKI[..52];
    let point = &FORMS_SPKI[52..];
    refuse(
        "p256-spki",
        "spki-compressed",
        &format!("3039301306072a8648ce3d020106082a8648ce3d03010703220003{}", &point[2..66]),
        &not_spki,
    );
    refuse("p256-spki", "spki-curve", &FORMS_SPKI.replacen("030107", "030108", 1), &not_spki);
    refuse(
        "p256-spki",
        "spki-off-curve",
        &flipped(FORMS_SPKI, 90, 0),
        &format!("{spki} the point is not a point of P-256"),
    );
    refuse(
        "p256-spki",
        "spki-x-p",
        &format!("{prefix}04{P256_P}{}", &point[66..]),
        &format!("{spki} the point has a coordinate that is not below p"),
    );
    refuse(
        "p256-spki",
        "spki-hybrid",
        &format!("{prefix}07{}", &point[2..]),
        &format!("{spki} the point does not start with 04, an uncompressed point"),
    );
    // JWKs (crypto.p256PrivateKeyFromJwk and crypto.p256PublicKeyFromJwk).
    let jwk = "crypto.p256PrivateKeyFromJwk: the JWK";
    let n_text = "_____wAAAAD__________7zm-q2nF56E87nKwvxjJVE";
    let jwk_cases: Vec<(&str, String, String)> = vec![
        ("jwk-empty", "{}".to_string(), "has no kty".to_string()),
        ("jwk-array", "[]".to_string(), "is not a JSON object".to_string()),
        ("jwk-kty", webcrypto_jwk("\"kty\":\"RSA\""), "kty is not EC".to_string()),
        ("jwk-crv", webcrypto_jwk("\"crv\":\"P-384\""), "crv is not P-256".to_string()),
        ("jwk-alg", webcrypto_jwk("\"alg\":\"ES384\""), "alg is not ES256".to_string()),
        (
            "jwk-no-d",
            format!("{{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"{WEBCRYPTO_X}\",\"y\":\"{WEBCRYPTO_Y}\"}}"),
            "has no d: it is a public key".to_string(),
        ),
        (
            "jwk-d-42",
            webcrypto_jwk(&format!("\"d\":\"{}\"", &WEBCRYPTO_JWK_D[..42])),
            "d is 42 characters, not 43 (32 bytes of unpadded base64url)".to_string(),
        ),
        (
            "jwk-d-padded",
            webcrypto_jwk(&format!("\"d\":\"{WEBCRYPTO_JWK_D}=\"")),
            "d is 44 characters, not 43 (32 bytes of unpadded base64url)".to_string(),
        ),
        (
            "jwk-d-plus",
            webcrypto_jwk(&format!("\"d\":\"+{}\"", &WEBCRYPTO_JWK_D[1..])),
            "d is not unpadded base64url of a key in [1, n - 1]".to_string(),
        ),
        (
            "jwk-d-tail",
            webcrypto_jwk(&format!("\"d\":\"{}h\"", &WEBCRYPTO_JWK_D[..42])),
            "d is not unpadded base64url of a key in [1, n - 1]".to_string(),
        ),
        (
            "jwk-d-n",
            webcrypto_jwk(&format!("\"d\":\"{n_text}\"")),
            "d is not unpadded base64url of a key in [1, n - 1]".to_string(),
        ),
        (
            "jwk-d-0",
            webcrypto_jwk(&format!("\"d\":\"{}\"", "A".repeat(43))),
            "d is not unpadded base64url of a key in [1, n - 1]".to_string(),
        ),
        (
            "jwk-other-key",
            webcrypto_jwk("\"d\":\"jpsQnnGQmL-YBIffH1136cspYG6-0iY7X1fCE9-E9LI\""),
            "x and y are not d's public key".to_string(),
        ),
        ("jwk-twice", webcrypto_jwk("\"kty\":\"EC\",\"kty\":\"EC\""), "has a member name twice".to_string()),
        (
            "jwk-escaped-name",
            webcrypto_jwk("\"k\\u0074y\":\"EC\",\"kty\":\"EC\""),
            "has an escape in a member name or in a P-256 member's value".to_string(),
        ),
        (
            "jwk-escaped-d",
            webcrypto_jwk(&format!("\"d\":\"\\u0071{}\"", &WEBCRYPTO_JWK_D[1..])),
            "has an escape in a member name or in a P-256 member's value".to_string(),
        ),
        (
            "jwk-deep",
            webcrypto_jwk(&format!("\"deep\":{}{}", "[".repeat(16), "]".repeat(16))),
            "nests more than 16 levels deep".to_string(),
        ),
        ("jwk-after", format!("{} x", webcrypto_jwk("")), "has text after its object".to_string()),
        (
            "jwk-x-31",
            webcrypto_jwk(&format!("\"x\":\"{}\"", "A".repeat(42))),
            "x is not 32 bytes of unpadded base64url".to_string(),
        ),
        (
            "jwk-off-curve",
            webcrypto_jwk(&format!("\"x\":\"{}A\"", &WEBCRYPTO_X[..42])),
            "'s point (x, y) is not a point of P-256".to_string(),
        ),
        ("jwk-kty-number", webcrypto_jwk("\"kty\":1"), "member kty is not a string".to_string()),
        ("jwk-control", webcrypto_jwk("\"kid\":\"a\tb\""), "has a control character in a string".to_string()),
        (
            "jwk-long",
            webcrypto_jwk(&format!("\"pad\":\"{}\"", "a".repeat(65536))),
            "is longer than 64 KiB".to_string(),
        ),
        ("jwk-unclosed", "{\"kty\":\"EC".to_string(), "has a string with no closing quote".to_string()),
        ("jwk-bad-escape", webcrypto_jwk("\"kid\":\"\\q\""), "has a bad escape".to_string()),
        (
            "jwk-bad-unicode",
            webcrypto_jwk("\"kid\":\"\\u12\""),
            "has a unicode escape without four hex digits".to_string(),
        ),
        ("jwk-leading-zero", webcrypto_jwk("\"n\":01"), "is not JSON".to_string()),
        ("jwk-bare-point", webcrypto_jwk("\"n\":1."), "has a bad number".to_string()),
        ("jwk-bare-minus", webcrypto_jwk("\"n\":-"), "has a bad number".to_string()),
        ("jwk-word", webcrypto_jwk("\"n\":tru"), "is not JSON".to_string()),
        ("jwk-no-colon", "{\"kty\" \"EC\"}".to_string(), "has no colon after a member name".to_string()),
        (
            "jwk-trailing-comma",
            format!("{},}}", &webcrypto_jwk("")[..webcrypto_jwk("").len() - 1]),
            "has a member name that is not a string".to_string(),
        ),
        ("jwk-nested-bad", webcrypto_jwk("\"a\":[1,]"), "is not JSON".to_string()),
    ];
    for (name, text, message) in jwk_cases {
        let message = match name {
            "jwk-off-curve" => format!("{jwk}{message}"),
            _ => format!("{jwk} {message}"),
        };
        refuse("p256-jwk", name, &text_hex(&text), &message);
    }
    refuse(
        "p256-jwk-public",
        "jwk-public-no-y",
        &text_hex(&format!("{{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"{WEBCRYPTO_X}\"}}")),
        "crypto.p256PublicKeyFromJwk: the JWK has no y",
    );
    // Signing (crypto.p256Sign and crypto.p256SignDer).
    let no_nonce = "is not in [1, n - 1], or RFC 6979 gave no usable nonce (odds of about 2^-128)";
    for (kind, call) in [("p256-sign", "crypto.p256Sign"), ("p256-sign-der", "crypto.p256SignDer")] {
        for (name, key, message) in [
            ("33", format!("{FORMS_D}00"), "is 33 bytes, not 32".to_string()),
            ("0", zero.clone(), no_nonce.to_string()),
            ("n", P256_N.to_string(), no_nonce.to_string()),
        ] {
            cases.push(p256_case(
                kind,
                &format!("refused/{kind}-{name}"),
                &[&key, SAMPLE],
                &format!("error {call}: the private key {message}"),
            ));
        }
    }
    cases
}

/// Wycheproof's ecdsa_secp256r1_sha256 vectors: the DER file that
/// tests/l8_tls pins (484 tests) through `p256VerifyDer`, and the P1363
/// file here (262 tests) through `p256Verify`. "valid" verifies and
/// "invalid" does not; neither file has an "acceptable" test. Each
/// group's SPKI imports to its point, and each P1363 group's JWK too,
/// where it has one: 103 of the 112 groups; the 9 from David Benjamin's
/// r and s edge cases have none.
fn wycheproof_p256() -> Vec<Case> {
    let mut cases = Vec::new();
    let der_file =
        std::fs::read_to_string(root().join("tests/l8_tls/wycheproof-ecdsa_secp256r1_sha256_test.json"))
            .unwrap();
    let p1363_file = read("wycheproof-ecdsa_secp256r1_sha256_p1363_test.json");
    for (text, kind, base, count) in [
        (der_file, "p256-verify-der", "wycheproof-p256-der", 484),
        (p1363_file, "p256-verify", "wycheproof-p256-p1363", 262),
    ] {
        let root = json::parse(&text).unwrap();
        assert_eq!(root.field("numberOfTests").uint(), count, "{base}");
        let mut seen = 0;
        for (index, group) in root.field("testGroups").list().iter().enumerate() {
            assert_eq!(group.field("sha").str(), "SHA-256", "{base}");
            let point = group.field("publicKey").field("uncompressed").str();
            cases.push(p256_case(
                "p256-spki",
                &format!("{base}/group-{index}/spki"),
                &[group.field("publicKeyDer").str()],
                point,
            ));
            if let (true, Some(jwk)) = (kind == "p256-verify", group.get("publicKeyJwk")) {
                let text = format!(
                    "{{\"kty\":\"{}\",\"crv\":\"{}\",\"x\":\"{}\",\"y\":\"{}\"}}",
                    jwk.field("kty").str(),
                    jwk.field("crv").str(),
                    jwk.field("x").str(),
                    jwk.field("y").str()
                );
                cases.push(p256_case(
                    "p256-jwk-public",
                    &format!("{base}/group-{index}/jwk"),
                    &[&text_hex(&text)],
                    point,
                ));
            }
            for test in group.field("tests").list() {
                let name = format!("{base}/{}", test.field("tcId").uint());
                let valid = match test.field("result").str() {
                    "valid" => "true",
                    "invalid" => "false",
                    other => panic!("{name}: result {other}"),
                };
                cases.push(p256_case(
                    kind,
                    &name,
                    &[point, test.field("msg").str(), test.field("sig").str()],
                    valid,
                ));
                seen += 1;
            }
        }
        assert_eq!(seen, count, "{base}");
    }
    cases
}

// ---------------------------------------------------------------------
// Building and running the vectors program.

const PROGRAM: &str = include_str!("l8_crypto/vectors.lsc");
const PLACEHOLDER: &str = "\"@CASES@\"";

/// The vectors program with `cases` in its `caseText`. Each line ends with
/// nothing more when its inputs are as they were.
fn vectors_program(cases: &[Case]) -> String {
    assert_eq!(PROGRAM.matches(PLACEHOLDER).count(), 1);
    let lines: Vec<&str> = cases.iter().map(|case| case.input.as_str()).collect();
    PROGRAM.replace(PLACEHOLDER, &format!("\"{}\"", lines.join("\\n")))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8_crypto")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn stdout_of(what: &str, out: std::process::Output) -> String {
    assert!(
        out.status.success(),
        "{what} failed ({:?})\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// `source` as `main.lsc` in `name`'s scratch folder, built there by the
/// lsc under test with `lsc build --dev`, `args` and `-o out`: the file it
/// wrote.
fn build(name: &str, source: &str, args: &[&str], out: &str) -> PathBuf {
    let dir = scratch(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--dev"])
        .args(args)
        .args(["main.lsc", "-o", out])
        .output()
        .unwrap();
    stdout_of(&format!("{name}: lsc build {}", args.join(" ")), built);
    dir.join(out)
}

fn run_native(name: &str, source: &str) -> String {
    let exe = build(name, source, &[], "native");
    stdout_of(&format!("{name} on native"), Command::new(&exe).output().unwrap())
}

/// The node build, run plain and then under tests/golden_node.rs's
/// poisoned prelude; both runs must print the same.
fn run_node(name: &str, source: &str) -> String {
    let script = build(name, source, &["--target", "node", "--main"], "program.mjs");
    let plain = stdout_of(&format!("{name} on node"), Command::new("node").arg(&script).output().unwrap());
    let poisoned = poisoned(&script);
    let under_poison = stdout_of(
        &format!("{name} on node, poisoned"),
        Command::new("node").arg(&poisoned).output().unwrap(),
    );
    assert!(plain == under_poison, "{name}: node prints otherwise under the poisoned prelude");
    plain
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as `tests/ed25519.rs` does, with `CIPHER_POISON` and
/// `CRYPTO_POISON`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(
        &out,
        format!("{before}{MARKER}\n{CIPHER_POISON}\n{prelude}\n{NODE_KEY_GATE}\n{CRYPTO_POISON}\n{after}"),
    )
    .unwrap();
    out
}

/// More probes, for these runs only: a host that patches the prototypes
/// after the runtime loads. `CIPHER_POISON`, put before the prelude, which
/// replaces `Uint8Array`, patches the cipher methods, which the runtime
/// took at load. `CRYPTO_POISON`, after it: node reads `authTagLength` and
/// `plaintextLength` from the options of `createCipheriv` and `setAAD`,
/// and `format`, `type` and `encoding` from a key's, and the runtime
/// passes null-prototype options. `NODE_KEY_GATE`, after the prelude,
/// gates its `Array.prototype[3]` setter for node's own code, which node
/// 26's `diffieHellman` needs (tests/l8_crypto/node-key-gate.js).
const NODE_KEY_GATE: &str = include_str!("l8_crypto/node-key-gate.js");
const CIPHER_POISON: &str = r#"
{
  const node = process.getBuiltinModule("node:crypto");
  const key = new Uint8Array(32);
  const nonce = new Uint8Array(12);
  const options = { __proto__: null, authTagLength: 16 };
  const protos = [
    Object.getPrototypeOf(node.createCipheriv("chacha20-poly1305", key, nonce, options)),
    Object.getPrototypeOf(node.createDecipheriv("chacha20-poly1305", key, nonce, options)),
  ];
  const names = ["update", "final", "setAAD", "getAuthTag", "setAuthTag"];
  for (let p = 0; p < 2; p++) {
    for (let n = 0; n < names.length; n++) {
      const name = names[n];
      Object.defineProperty(protos[p], name, {
        __proto__: null,
        value: function () { throw new Error("poisoned: Cipher.prototype." + name); },
        configurable: true,
      });
    }
  }
}
"#;
const CRYPTO_POISON: &str = r#"
Object.prototype.authTagLength = 4;
Object.prototype.plaintextLength = 1;
Object.prototype.format = "jwk";
Object.prototype.type = "sec1";
Object.prototype.encoding = "base64";
"#;

/// Builds the vectors program with `cases` for native and node, and checks
/// that each prints exactly each case's expected line.
fn run_vectors(name: &str, cases: &[Case]) {
    let source = vectors_program(cases);
    let native = run_native(name, &source);
    let node = run_node(name, &source);
    let (native, node): (Vec<&str>, Vec<&str>) = (native.lines().collect(), node.lines().collect());
    let mut failures = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let (n, j) = (native.get(i).copied().unwrap_or("(none)"), node.get(i).copied().unwrap_or("(none)"));
        if n != case.expect || j != case.expect {
            failures.push(format!("expected {}\n  native  {n}\n  node    {j}", case.expect));
        }
    }
    assert!(
        failures.is_empty(),
        "{name}: {} of {} lines differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    assert_eq!((native.len(), node.len()), (cases.len(), cases.len()), "{name}: line counts");
    eprintln!("{name}: {} lines, native and node agree with every vector", cases.len());
}

#[test]
fn rfc_7748_rfc_8439_and_the_refusals_agree_on_native_and_node() {
    let mut cases = rfc7748();
    cases.extend(rfc8439());
    cases.extend(refusals());
    run_vectors("rfc", &cases);
}

#[test]
fn wycheproof_vectors_agree_on_native_and_node() {
    let mut cases = wycheproof_x25519();
    cases.extend(wycheproof_chacha20_poly1305());
    run_vectors("wycheproof", &cases);
}

#[test]
fn the_gcm_spec_cases_wycheproof_and_the_refusals_agree_on_native_and_node() {
    let mut cases = gcm_spec();
    cases.extend(gcm_refusals());
    cases.extend(wycheproof_aes_gcm());
    run_vectors("gcm", &cases);
}

#[test]
fn cbc_nist_fips_197_and_the_refusals_agree_on_native_and_node() {
    run_vectors("cbc", &cbc_vectors());
}

#[test]
fn the_fernet_spec_vectors_and_the_refusals_agree_on_native_and_node() {
    run_vectors("fernet", &fernet_vectors());
}

/// AES-128-CBC and AES-256-CBC against OpenSSL, through node, at every
/// plaintext length from 0 to 160 bytes, which takes each length modulo
/// the 16-byte block and the 64 bytes of a bitsliced batch of four, and at
/// 16,385; then Fernet's tokens at 0 to 80 bytes. Each case encrypts,
/// then decrypts what that gave: native's bytes must be node's, and each
/// decryption must give the plaintext back.
#[test]
fn aes_cbc_and_fernet_agree_with_openssl_at_every_length() {
    let lengths: Vec<usize> = (0..=160).chain([16385]).collect();
    let mut cases: Vec<String> = Vec::new();
    for &n in &lengths {
        let (iv, plaintext) = (pattern(16, n + 3), pattern(n, n + 11));
        cases.push(format!("cbc128-round cbc128-{n} {} {iv} {plaintext}", pattern(16, n)));
        cases.push(format!("cbc256-round cbc256-{n} {} {iv} {plaintext}", pattern(32, n)));
    }
    let fernet: Vec<usize> = (0..=80).collect();
    for &n in &fernet {
        let key = text_hex(FERNET_SECRET);
        cases.push(format!(
            "fernet-round fernet-{n} {key} {} {:016x} {}",
            pattern(16, n),
            1763090000 + n,
            pattern(n, n)
        ));
    }
    let source = vectors_program(
        &cases.iter().map(|input| Case { input: input.clone(), expect: String::new() }).collect::<Vec<_>>(),
    );
    let native = run_native("cbc-lengths", &source);
    let node = run_node("cbc-lengths", &source);
    assert_eq!(native.lines().count(), cases.len(), "native's lines");
    assert_eq!(node.lines().count(), cases.len(), "node's lines");
    for ((input, native), node) in cases.iter().zip(native.lines()).zip(node.lines()) {
        assert_eq!(native, node, "{input}: native and node differ");
        assert!(native.ends_with(" opened true"), "{native}");
    }
    for (i, &n) in lengths.iter().enumerate() {
        for line in native.lines().skip(2 * i).take(2) {
            let sealed = line.split(' ').nth(1).unwrap();
            assert_eq!(sealed.len(), 2 * (n - n % 16 + 16), "{line}: the ciphertext's length");
        }
    }
    eprintln!("cbc-lengths: {} lines, native and node agree", cases.len());
}

#[test]
fn p256_rfc_6979_openssl_key_formats_and_refusals_agree_on_native_and_node() {
    let mut cases = p256_rfc6979();
    cases.extend(p256_openssl());
    cases.extend(p256_key_formats());
    cases.extend(p256_refusals());
    run_vectors("p256", &cases);
}

#[test]
fn wycheproof_p256_der_and_p1363_vectors_agree_on_native_and_node() {
    run_vectors("wycheproof-p256", &wycheproof_p256());
}

// ---------------------------------------------------------------------
// ECDH on P-256 (`crypto.p256Ecdh`), for TLS 1.3's secp256r1 key share.

const ECDH_POINT: &str = "crypto.p256Ecdh: the public key";

/// `crypto.p256Ecdh(private_key, public_key)`, which must print `result`.
fn ecdh_case(name: &str, private_key: &str, public_key: &str, result: &str) -> Case {
    p256_case("p256-ecdh", name, &[private_key, public_key], result)
}

/// The error `crypto.p256Ecdh` gives for the public key `point`, which
/// `pointForm` and `checkPoint` (compiler/lsc2/carried/crypto.lsc) refuse,
/// in their order: its length, its first byte, a coordinate of p or
/// more, then a point off the curve.
fn ecdh_point_error(point: &str) -> String {
    let bytes = point.len() / 2;
    if bytes != 65 {
        return format!("error {ECDH_POINT} is {bytes} bytes, not 65 (04, x and y)");
    }
    if &point[..2] != "04" {
        return format!("error {ECDH_POINT} does not start with 04, an uncompressed point");
    }
    let (x, y) = (point[2..66].to_lowercase(), point[66..].to_lowercase());
    if x.as_str() >= P256_P || y.as_str() >= P256_P {
        return format!("error {ECDH_POINT} has a coordinate that is not below p");
    }
    format!("error {ECDH_POINT} is not a point of P-256")
}

/// RFC 5903, section 8.1 (the 256-bit random ECP group, P-256): the
/// initiator's key i and the responder's key r, each one's public key,
/// and the x of the common value g^(ir), from both sides. Then the
/// refusals: a private key out of [1, n - 1] or of the wrong length, and
/// public keys that are not 65 bytes, do not start with 04, have a
/// coordinate of p or more, are off the curve (one coordinate changed),
/// or are the all-zero encoding, which some code takes for the point at
/// infinity: (0, 0) is not on the curve, since b is not 0.
fn p256_ecdh_rfc5903() -> Vec<Case> {
    let i = "c88f01f510d9ac3f70a292daa2316de544e9aab8afe84049c62a9c57862d1433";
    let gi = "04dad0b65394221cf9b051e1feca5787d098dfe637fc90b9ef945d0c37725811805271a0461cdb8252d61f1c456fa3e59ab1f45b33accf5f58389e0577b8990bb3";
    let r = "c6ef9c5d78ae012a011164acb397ce2088685d8f06bf9be0b283ab46476bee53";
    let gr = "04d12dfb5289c8d4f81208b70270398c342296970a0bccb74c736fc7554494bf6356fbf3ca366cc23e8157854c13c58d6aac23f046ada30f8353e74f33039872ab";
    let girx = "d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de";
    let mut cases = vec![
        p256_case("p256-public", "rfc5903/g^i", &[i], gi),
        p256_case("p256-public", "rfc5903/g^r", &[r], gr),
        ecdh_case("rfc5903/initiator", i, gr, girx),
        ecdh_case("rfc5903/responder", r, gi, girx),
    ];
    let key = "crypto.p256Ecdh: the private key";
    let zero = "00".repeat(32);
    // The engine refuses these, and its verdict does not say whether the
    // key or the point failed.
    let range = format!("error {key} is not in [1, n - 1], or the engine refused the public key or d * Q");
    cases.push(ecdh_case("ecdh-refused/key-0", &zero, gr, &range));
    cases.push(ecdh_case("ecdh-refused/key-n", P256_N, gr, &range));
    cases.push(ecdh_case("ecdh-refused/key-31", &i[2..], gr, &format!("error {key} is 31 bytes, not 32")));
    // y + 1: x stays on the curve's x-range, so only the curve check
    // refuses it.
    let off = format!("{}{}", &gr[..128], "ac");
    let no_y = &gr[..66];
    let infinity = format!("04{}", "00".repeat(64));
    let x_is_p = format!("04{P256_P}{}", &gr[66..]);
    let hybrid = format!("06{}", &gr[2..]);
    for (name, point) in [
        ("empty", ""),
        ("x-only", no_y),
        ("compressed", &format!("02{}", &gr[2..66])[..]),
        ("long", &format!("{gr}00")[..]),
        ("hybrid-06", &hybrid[..]),
        ("x-is-p", &x_is_p[..]),
        ("off-curve", &off[..]),
        ("infinity-zero", &infinity[..]),
    ] {
        cases.push(ecdh_case(&format!("ecdh-refused/{name}"), i, point, &ecdh_point_error(point)));
    }
    cases
}

/// Wycheproof's `ecdh_secp256r1_ecpoint_test.json` (355 tests), whose
/// public keys are bare points, as TLS 1.3's key share carries them.
/// "valid" gives its shared secret (330, with the edge cases of doubling,
/// of the ephemeral key, of the shared secret and of addition chains, and
/// CVE-2017-8932's); "invalid" is refused, by the length for a compressed
/// or empty point, and the 16 of the invalid-curve attack by the check of
/// the coordinates against p (7) or by the curve check (9); the one "acceptable" test, a compressed point, is refused too,
/// as RFC 8446, section 4.2.8.2, allows only the uncompressed form. Each
/// private key is an ASN.1 INTEGER's bytes, so it is set to 32 bytes.
fn wycheproof_p256_ecdh() -> Vec<Case> {
    let root = json::parse(&read("wycheproof-ecdh_secp256r1_ecpoint_test.json")).unwrap();
    let mut cases = Vec::new();
    let (mut valid, mut refused, mut curve) = (0, 0, 0);
    for group in root.field("testGroups").list() {
        assert_eq!(group.field("curve").str(), "secp256r1");
        assert_eq!(group.field("encoding").str(), "ecpoint");
        for test in group.field("tests").list() {
            let name = format!("wycheproof-ecdh/{}", test.field("tcId").uint());
            let digits = test.field("private").str().trim_start_matches('0');
            assert!(digits.len() <= 64, "{name}: a private key over 32 bytes");
            let private_key = format!("{digits:0>64}");
            let public_key = test.field("public").str();
            let result = match test.field("result").str() {
                "valid" => {
                    valid += 1;
                    test.field("shared").str().to_string()
                }
                "invalid" | "acceptable" => {
                    refused += 1;
                    let error = ecdh_point_error(public_key);
                    curve += usize::from(error.ends_with("is not a point of P-256"));
                    error
                }
                other => panic!("{name}: result {other}"),
            };
            cases.push(ecdh_case(&name, &private_key, public_key, &result));
        }
    }
    assert_eq!(cases.len(), root.field("numberOfTests").uint() as usize);
    assert_eq!((valid, refused, curve), (330, 25, 9));
    cases
}

#[test]
fn p256_ecdh_rfc_5903_wycheproof_and_refusals_agree_on_native_and_node() {
    let mut cases = p256_ecdh_rfc5903();
    cases.extend(wycheproof_p256_ecdh());
    run_vectors("p256-ecdh", &cases);
}

// ---------------------------------------------------------------------
// AES-CBC and Fernet.

// ---------------------------------------------------------------------
// RS256: RSASSA-PKCS1-v1_5 with SHA-256 (runtime/crypto-rsa.lsc).

/// RFC 7515 appendix A.2's key, from its JWK, in PKCS #1, PKCS #8, SPKI
/// and PKCS #1 public DER (made with Python's cryptography 41.0.7), and
/// the RS256 signature the RFC gives of its JWS Signing Input.
const RFC7515_RSA_PKCS1: &str = "308204a30201000282010100a1f8160ae2e3c9b465ce8d2d656263362b927dbe29e1f02477fc1625cc90a136e38bd93497c5b6ea63dd7711e67c7429f956b0fb8a8f089adc4b69893cc1333f53edd019b87784252fec914fe4857769594bea4280d32c0f55bf62944f130396bc6e9bdf6ebdd2bda3678eeca0c668f701b38dbffb38c8342ce2fe6d27fade4a5a4874979dd4b9cf9adec4c75b05852c2c0f5ef8a5c1750392f944e8ed64c110c6b647609aa4783aeb9c6c9ad755313050638b83665c6f6f7a82a396702a1f641b82d3ebf2392219491fb686872c5716f50af8358d9a8b9d17c340728f7f87d89a18d8fcab67ad84590c2ecf759339363c07034d6f606f9e21e05456cae5e9a102030100010282010012ae71a469cd0a2bc37e526c4500571f1d61751d64e949707b62590f9d0ba57c963c401e3fcf2f2cd3bdec88e503bfc6439b0b28c82f7d3797671f5213eed8c15a25d8d5cea0025ee3ab2e8b7f79216fc63bea562753b40644c6a15127d9b2954540a0bbe1a30556982d4e9fde5f6425f14d4b713441b55dc73b9b4aedcc92ace3927e37f57d0cfd5e7581fa512c8f4961a9eb0b80f8a80746728a55ff46471f3425063b9d53642f5ede1e84d613081afa5c22d051285bd63b943b565d898a05685413e53c3c6c6525ff1fe34e3ddc70f0d56450fda48ba12e104e9deb9fb81881e1c4bdf25d9247f450c865927968e77334f4414f75a750e139546e3a8a739d02818100e01cc410eb48a6655d54464d0aa4bb6da0b872b774a6a9d11ffe480778f0ddb7311a7e902ef9c4b5f75476262ba8176cb35979f014372a1a2829e4136bd001d07c3f3f2e4f25d4c934f63c7109fba2e67628a0dc9a73c6058e6def22dcd50950e711ddc16d5586f2a7fa75ea8494c18083e0b65742f8a0d5e73fb2d970f0194702818100b903c47e0995b632f4532cb1f3c199145d5f3ae9c7dfeedc7a92a6b47e29c61b42a07aa95a64fc600999c5a7b01e01c08cb62ca756527bbcc56078fb0baba5ed38de2d07990ff6300faeadeb6c039a97bf1e507e4e7040fa78db8257c8b112ed5e59c3cd092fe5d4e5b51275d41281072a5e785ebaf3dae3709203133f5159d702818007029f577024ab9fcc1590c56429d6fb0ce5f820a8f375a866f9cb430093783bfcbb396e4529e6ef52374022dd86ba84d9ef58931beec5d05fa53fcf23b633f8538a9eed51e87b097830a39f5d92937be6024b55db36f7e0c09dcbb72975387f615afbb6cb36bbabe7793c2b03ceab66dbb931baf50b55ec9af9311d001d628d0281810087ff7afa62b547fee0961b2e9bcd5d6718d39d8ca73db6691f38998de78771762c5da68cc243a5383b166bb23dc570e84706ca801ef5f6bae6236a0aafa3770e8f54d1a8da1c5f8d2899f082331ddb0f5c8f3dfffa4c8d97102bdafe082a118da6633988880e4b55599ce67af26ebfa5b2c14a9de7b2c4dd96abddd2d2224c7502818021877b0c73a1ad6bf19303d0b11336b4e82b8db72b7efb50262a5df8395cc7256eb8cf6c40b7608d5936a32dba174126a527062ead8ca305fb7e177f409437c9dcb9718ed82018bcef0f7720a2c475f9db26da0e3cb516d084eb25178e828d5cabd49bb3161ac0181fa7f821e80e7ad37936f9943054ad092921ee2c592e4375";
const RFC7515_RSA_PKCS8: &str = "308204bd020100300d06092a864886f70d0101010500048204a7308204a30201000282010100a1f8160ae2e3c9b465ce8d2d656263362b927dbe29e1f02477fc1625cc90a136e38bd93497c5b6ea63dd7711e67c7429f956b0fb8a8f089adc4b69893cc1333f53edd019b87784252fec914fe4857769594bea4280d32c0f55bf62944f130396bc6e9bdf6ebdd2bda3678eeca0c668f701b38dbffb38c8342ce2fe6d27fade4a5a4874979dd4b9cf9adec4c75b05852c2c0f5ef8a5c1750392f944e8ed64c110c6b647609aa4783aeb9c6c9ad755313050638b83665c6f6f7a82a396702a1f641b82d3ebf2392219491fb686872c5716f50af8358d9a8b9d17c340728f7f87d89a18d8fcab67ad84590c2ecf759339363c07034d6f606f9e21e05456cae5e9a102030100010282010012ae71a469cd0a2bc37e526c4500571f1d61751d64e949707b62590f9d0ba57c963c401e3fcf2f2cd3bdec88e503bfc6439b0b28c82f7d3797671f5213eed8c15a25d8d5cea0025ee3ab2e8b7f79216fc63bea562753b40644c6a15127d9b2954540a0bbe1a30556982d4e9fde5f6425f14d4b713441b55dc73b9b4aedcc92ace3927e37f57d0cfd5e7581fa512c8f4961a9eb0b80f8a80746728a55ff46471f3425063b9d53642f5ede1e84d613081afa5c22d051285bd63b943b565d898a05685413e53c3c6c6525ff1fe34e3ddc70f0d56450fda48ba12e104e9deb9fb81881e1c4bdf25d9247f450c865927968e77334f4414f75a750e139546e3a8a739d02818100e01cc410eb48a6655d54464d0aa4bb6da0b872b774a6a9d11ffe480778f0ddb7311a7e902ef9c4b5f75476262ba8176cb35979f014372a1a2829e4136bd001d07c3f3f2e4f25d4c934f63c7109fba2e67628a0dc9a73c6058e6def22dcd50950e711ddc16d5586f2a7fa75ea8494c18083e0b65742f8a0d5e73fb2d970f0194702818100b903c47e0995b632f4532cb1f3c199145d5f3ae9c7dfeedc7a92a6b47e29c61b42a07aa95a64fc600999c5a7b01e01c08cb62ca756527bbcc56078fb0baba5ed38de2d07990ff6300faeadeb6c039a97bf1e507e4e7040fa78db8257c8b112ed5e59c3cd092fe5d4e5b51275d41281072a5e785ebaf3dae3709203133f5159d702818007029f577024ab9fcc1590c56429d6fb0ce5f820a8f375a866f9cb430093783bfcbb396e4529e6ef52374022dd86ba84d9ef58931beec5d05fa53fcf23b633f8538a9eed51e87b097830a39f5d92937be6024b55db36f7e0c09dcbb72975387f615afbb6cb36bbabe7793c2b03ceab66dbb931baf50b55ec9af9311d001d628d0281810087ff7afa62b547fee0961b2e9bcd5d6718d39d8ca73db6691f38998de78771762c5da68cc243a5383b166bb23dc570e84706ca801ef5f6bae6236a0aafa3770e8f54d1a8da1c5f8d2899f082331ddb0f5c8f3dfffa4c8d97102bdafe082a118da6633988880e4b55599ce67af26ebfa5b2c14a9de7b2c4dd96abddd2d2224c7502818021877b0c73a1ad6bf19303d0b11336b4e82b8db72b7efb50262a5df8395cc7256eb8cf6c40b7608d5936a32dba174126a527062ead8ca305fb7e177f409437c9dcb9718ed82018bcef0f7720a2c475f9db26da0e3cb516d084eb25178e828d5cabd49bb3161ac0181fa7f821e80e7ad37936f9943054ad092921ee2c592e4375";
const RFC7515_RSA_SPKI: &str = "30820122300d06092a864886f70d01010105000382010f003082010a0282010100a1f8160ae2e3c9b465ce8d2d656263362b927dbe29e1f02477fc1625cc90a136e38bd93497c5b6ea63dd7711e67c7429f956b0fb8a8f089adc4b69893cc1333f53edd019b87784252fec914fe4857769594bea4280d32c0f55bf62944f130396bc6e9bdf6ebdd2bda3678eeca0c668f701b38dbffb38c8342ce2fe6d27fade4a5a4874979dd4b9cf9adec4c75b05852c2c0f5ef8a5c1750392f944e8ed64c110c6b647609aa4783aeb9c6c9ad755313050638b83665c6f6f7a82a396702a1f641b82d3ebf2392219491fb686872c5716f50af8358d9a8b9d17c340728f7f87d89a18d8fcab67ad84590c2ecf759339363c07034d6f606f9e21e05456cae5e9a10203010001";
const RFC7515_RSA_PUBLIC: &str = "3082010a0282010100a1f8160ae2e3c9b465ce8d2d656263362b927dbe29e1f02477fc1625cc90a136e38bd93497c5b6ea63dd7711e67c7429f956b0fb8a8f089adc4b69893cc1333f53edd019b87784252fec914fe4857769594bea4280d32c0f55bf62944f130396bc6e9bdf6ebdd2bda3678eeca0c668f701b38dbffb38c8342ce2fe6d27fade4a5a4874979dd4b9cf9adec4c75b05852c2c0f5ef8a5c1750392f944e8ed64c110c6b647609aa4783aeb9c6c9ad755313050638b83665c6f6f7a82a396702a1f641b82d3ebf2392219491fb686872c5716f50af8358d9a8b9d17c340728f7f87d89a18d8fcab67ad84590c2ecf759339363c07034d6f606f9e21e05456cae5e9a10203010001";
const RFC7515_RS256_INPUT: &str = "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ";
const RFC7515_RS256_SIGNATURE: &str = "702e218943e88fd11eb5d82dbf7845f34106ae1b81fff7731116add1717d83656d420afd3c96eedd73a2663e5166687b000b87226e0187ed1073f945e582adfcef16d85a798ee8c66ddb3db8975b17d09402beedd5d9d97007108db28160d5f8040ca7445762b81fbe7ff9d92e0ae76f24f25b33bbe6f44ae61eb1040acb20044d3ef9128ed40130795bd4bd3b41eecad066ab651981fde48df77f372dc38b9fafdd3befb18b5da3cc3c2eb02f9e3a41d612caad15911273a05f23b9e838faaf849d698429ef5a1e88798236c3d40e604522a544c8f27a7a2db80663d16cf7caea56de405cb2215a45b2c25566b55ac1a748a070dfc8a32a469543d019eefb47";

const RSA_PARTS: &str = "the RSA operation was refused: a secret INTEGER failed its encoding or supported-width checks, the modulus and CRT parts do not agree, or the signature failed its public-key check";
const RSA_SIZES: &str = "RS256 here takes keys of 2048, 3072 or 4096 bits";

fn rsa_case(kind: &str, name: &str, fields: &[&str], result: &str) -> Case {
    Case { input: format!("{kind} {name} {}", fields.join(" ")), expect: format!("{name} {result}") }
}

/// Standard base64 with padding, for PEM.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `der`, in hex, as PEM text under `label`, 64 characters a line, in hex
/// for the vectors program, with `before` ahead of its BEGIN line.
fn pem_hex(label: &str, der: &str, before: &str) -> String {
    let body = base64(&unhex(der));
    let mut text = format!("{before}-----BEGIN {label}-----\n");
    for line in body.as_bytes().chunks(64) {
        text.push_str(std::str::from_utf8(line).unwrap());
        text.push('\n');
    }
    text.push_str(&format!("-----END {label}-----\n"));
    text_hex(&text)
}

/// `hex` with byte `at` xored with 1.
fn rsa_flipped(hex: &str, at: usize) -> String {
    flipped(hex, at, 0)
}

/// The cases of one key of tests/l8_crypto/rsa-openssl.txt: each form
/// loads, each loader gives the PKCS #1 forms, and PEM in each label.
fn rsa_key_cases(name: &str, pkcs8: &str, pkcs1: &str, spki: &str, public: &str) -> Vec<Case> {
    vec![
        rsa_case("rsa-pkcs8", &format!("{name}/pkcs8"), &[pkcs8], pkcs1),
        rsa_case("rsa-pkcs1", &format!("{name}/pkcs1"), &[pkcs1], pkcs1),
        rsa_case("rsa-pem", &format!("{name}/pem-pkcs8"), &[&pem_hex("PRIVATE KEY", pkcs8, "")], pkcs1),
        rsa_case("rsa-pem", &format!("{name}/pem-pkcs1"), &[&pem_hex("RSA PRIVATE KEY", pkcs1, "")], pkcs1),
        rsa_case("rsa-spki", &format!("{name}/spki"), &[spki], public),
        rsa_case("rsa-public-pkcs1", &format!("{name}/public-pkcs1"), &[public], public),
        rsa_case("rsa-public-pem", &format!("{name}/pem-spki"), &[&pem_hex("PUBLIC KEY", spki, "")], public),
        rsa_case(
            "rsa-public-pem",
            &format!("{name}/pem-public-pkcs1"),
            &[&pem_hex("RSA PUBLIC KEY", public, "")],
            public,
        ),
        rsa_case("rsa-public", &format!("{name}/public"), &[pkcs1], public),
    ]
}

/// The cases of one signature: it is made again byte for byte, it
/// verifies, and it does not once a bit of it or of the message is
/// flipped, or a byte is cut.
fn rsa_signature_cases(name: &str, pkcs1: &str, public: &str, message: &str, signature: &str) -> Vec<Case> {
    let other = if message.is_empty() { "00".to_string() } else { rsa_flipped(message, 0) };
    vec![
        rsa_case("rs256-sign", &format!("{name}/sign"), &[pkcs1, message], signature),
        rsa_case("rs256-verify", &format!("{name}/verify"), &[public, message, signature], "true"),
        rsa_case(
            "rs256-verify",
            &format!("{name}/signature-flipped"),
            &[public, message, &rsa_flipped(signature, signature.len() / 4)],
            "false",
        ),
        rsa_case("rs256-verify", &format!("{name}/message-flipped"), &[public, &other, signature], "false"),
        rsa_case(
            "rs256-verify",
            &format!("{name}/signature-cut"),
            &[public, message, &signature[2..]],
            "false",
        ),
    ]
}

fn rsa_openssl() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut keys: Vec<(String, String, String)> = Vec::new();
    let mut signatures = 0;
    for line in read("rsa-openssl.txt").lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split(' ').collect();
        match fields[..] {
            ["key", name, pkcs8, pkcs1, spki, public] => {
                cases.extend(rsa_key_cases(&format!("openssl/{name}"), pkcs8, pkcs1, spki, public));
                keys.push((name.to_string(), pkcs1.to_string(), public.to_string()));
            }
            ["sig", name, message, signature] => {
                let (_, pkcs1, public) = keys.iter().find(|key| key.0 == name).expect("sig after its key");
                cases.extend(rsa_signature_cases(
                    &format!("openssl/{name}/{signatures}"),
                    pkcs1,
                    public,
                    message,
                    signature,
                ));
                signatures += 1;
            }
            ["der", ..] => {}
            _ => panic!("rsa-openssl.txt: {line}"),
        }
    }
    assert_eq!((keys.len(), signatures), (5, 25));
    cases
}

/// rsa-openssl.txt's DER that the loaders refuse, by name.
fn rsa_der(name: &str) -> String {
    for line in read("rsa-openssl.txt").lines() {
        if let ["der", found, der] = line.split(' ').collect::<Vec<_>>()[..]
            && found == name
        {
            return der.to_string();
        }
    }
    panic!("rsa-openssl.txt has no der {name}");
}

/// RFC 7515 A.2, its key in each form and its signature, and the
/// refusals: signatures of the wrong value or length, keys whose parts
/// disagree, and keys and PEM the loaders do not take.
fn rsa_rfc7515_and_refusals() -> Vec<Case> {
    let mut cases =
        rsa_key_cases("rfc7515", RFC7515_RSA_PKCS8, RFC7515_RSA_PKCS1, RFC7515_RSA_SPKI, RFC7515_RSA_PUBLIC);
    let input = text_hex(RFC7515_RS256_INPUT);
    cases.extend(rsa_signature_cases(
        "rfc7515/a.2",
        RFC7515_RSA_PKCS1,
        RFC7515_RSA_PUBLIC,
        &input,
        RFC7515_RS256_SIGNATURE,
    ));
    let pkcs1 = RFC7515_RSA_PKCS1;
    let public = RFC7515_RSA_PUBLIC;
    let signature = RFC7515_RS256_SIGNATURE;
    // n itself, the modulus's 256 bytes after the public key's 9-byte head.
    let n = &public[18..18 + 512];
    let e1 = "error crypto.rsaPrivateKeyFromPkcs1";
    let e8 = "error crypto.rsaPrivateKeyFromPkcs8";
    let ep = "error crypto.rsaPrivateKeyFromPem";
    let es = "error crypto.rsaPublicKeyFromSpki";
    let epp = "error crypto.rsaPublicKeyFromPem";
    cases.extend([
        rsa_case("rs256-verify", "rsa/signature-n", &[public, &input, n], "false"),
        rsa_case("rs256-verify", "rsa/signature-zero", &[public, &input, &"00".repeat(256)], "false"),
        rsa_case("rs256-verify", "rsa/signature-long", &[public, &input, &format!("00{signature}")], "false"),
        rsa_case("rs256-verify", "rsa/private-for-public", &[pkcs1, &input, signature], "false"),
        rsa_case("rs256-verify", "rsa/empty-key", &["", &input, signature], "false"),
        // Changing d's value leaves the signature unchanged; changing p or
        // qInv is refused.
        rsa_case("rs256-sign", "rsa/d-flipped", &[&rsa_flipped(pkcs1, 300), &input], signature),
        rsa_case("rsa-pkcs1", "rsa/p-flipped", &[&rsa_flipped(pkcs1, 600)], &format!("{e1}: {RSA_PARTS}")),
        rsa_case(
            "rsa-pkcs1",
            "rsa/qinv-flipped",
            &[&rsa_flipped(pkcs1, pkcs1.len() / 2 - 1)],
            &format!("{e1}: {RSA_PARTS}"),
        ),
        rsa_case(
            "rs256-sign",
            "rsa/sign-qinv-flipped",
            &[&rsa_flipped(pkcs1, pkcs1.len() / 2 - 1), &input],
            &format!("error crypto.rs256Sign: {RSA_PARTS}"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/empty",
            &[""],
            &format!("{e1}: the DER has no RSAPrivateKey SEQUENCE where one belongs"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/cut",
            &[&pkcs1[..pkcs1.len() - 2]],
            &format!("{e1}: the RSAPrivateKey SEQUENCE runs past the end of what holds it"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/trailing",
            &[&format!("{pkcs1}00")],
            &format!("{e1}: the DER has bytes after the RSAPrivateKey"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/pkcs8-for-pkcs1",
            &[RFC7515_RSA_PKCS8],
            &format!("{e1}: the DER has no modulus where one belongs"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/1024",
            &[&rsa_der("rsa-1024-pkcs1")],
            &format!("{e1}: the modulus is 1024 bits; {RSA_SIZES}"),
        ),
        rsa_case(
            "rsa-spki",
            "rsa/1024-spki",
            &[&rsa_der("rsa-1024-spki")],
            &format!("{es}: the modulus is 1024 bits; {RSA_SIZES}"),
        ),
        rsa_case(
            "rsa-pkcs1",
            "rsa/three-primes",
            &[&rsa_der("three-primes-pkcs1")],
            &format!(
                "{e1}: the key has more than two primes (version 1, multi-prime), which RS256 here does not take"
            ),
        ),
        rsa_case(
            "rsa-pkcs8",
            "rsa/pss",
            &[&rsa_der("pss-pkcs8")],
            &format!(
                "{e8}: the key is an RSASSA-PSS key (id-RSASSA-PSS), which RS256 does not use; it takes rsaEncryption keys"
            ),
        ),
        rsa_case(
            "rsa-pkcs8",
            "rsa/ec-pkcs8",
            &[FORMS_OPENSSL],
            &format!("{e8}: the key is an EC key (id-ecPublicKey), not RSA: P-256's loaders take it"),
        ),
        rsa_case(
            "rsa-spki",
            "rsa/ec-spki",
            &[FORMS_SPKI],
            &format!("{es}: the key is an EC key (id-ecPublicKey), not RSA: P-256's loaders take it"),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-before",
            &[&pem_hex("PRIVATE KEY", RFC7515_RSA_PKCS8, "Bag Attributes\n    localKeyID: 01\n")],
            pkcs1,
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-encrypted",
            &[&pem_hex("ENCRYPTED PRIVATE KEY", RFC7515_RSA_PKCS8, "")],
            &format!(
                "{ep}: the key is encrypted; decrypt it first with `openssl pkey -in key.pem -out key-decrypted.pem`"
            ),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-ec",
            &[&pem_hex("EC PRIVATE KEY", FORMS_SEC1, "")],
            &format!("{ep}: the PEM block is \"EC PRIVATE KEY\", not \"PRIVATE KEY\" or \"RSA PRIVATE KEY\""),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-public",
            &[&pem_hex("PUBLIC KEY", RFC7515_RSA_SPKI, "")],
            &format!("{ep}: the PEM block is \"PUBLIC KEY\", not \"PRIVATE KEY\" or \"RSA PRIVATE KEY\""),
        ),
        rsa_case("rsa-pem", "rsa/pem-none", &[&text_hex("no key here\n")], &format!("{ep}: the text has no -----BEGIN line")),
        rsa_case(
            "rsa-pem",
            "rsa/pem-headers",
            &[&pem_hex("RSA PRIVATE KEY", RFC7515_RSA_PKCS1, "").replacen(
                &text_hex("-----\n"),
                &text_hex("-----\nProc-Type: 4,ENCRYPTED\n"),
                1,
            )],
            &format!(
                "{ep}: the PEM block has headers, as a key encrypted the old way has; decrypt it first, as `openssl rsa -in key.pem` does"
            ),
        ),
        rsa_case(
            "rsa-public-pem",
            "rsa/public-pem-private",
            &[&pem_hex("PRIVATE KEY", RFC7515_RSA_PKCS8, "")],
            &format!("{epp}: the PEM block is \"PRIVATE KEY\", not \"PUBLIC KEY\" or \"RSA PUBLIC KEY\""),
        ),
    ]);
    // Each of rsa-openssl.txt's broken DERs, refused for the one thing
    // wrong with it.
    let refusals: [(&str, &str, &str); 39] = [
        ("rsa-pkcs1", "even-modulus", "the modulus is even, so not an RSA modulus"),
        ("rsa-pkcs1", "e-even", "the public exponent is 65538; it must be odd and at least 3"),
        ("rsa-pkcs1", "e-one", "the public exponent is 1; it must be odd and at least 3"),
        ("rsa-pkcs1", "e-long", "the public exponent is 5 bytes; this reader takes e below 2^32"),
        ("rsa-pkcs1", "n-negative", "the modulus is not a positive INTEGER"),
        ("rsa-pkcs1", "n-not-minimal", "the modulus's DER is not minimal"),
        ("rsa-pkcs1", "version-81", "the DER length of the RSAPrivateKey version is not minimal"),
        (
            "rsa-pkcs1",
            "length-83",
            "the DER length of the RSAPrivateKey SEQUENCE is not one an RSA key of up to 4096 bits needs",
        ),
        (
            "rsa-pkcs1",
            "length-indefinite",
            "the DER length of the RSAPrivateKey SEQUENCE is not one an RSA key of up to 4096 bits needs",
        ),
        ("rsa-pkcs1", "length-82-short", "the DER length of the RSAPrivateKey SEQUENCE is not minimal"),
        ("rsa-pkcs1", "d-empty", "the private exponent is an empty INTEGER"),
        ("rsa-pkcs1", "p-long", "the prime p is longer than this implementation supports for that field"),
        ("rsa-pkcs1", "after-coefficient", "the RSAPrivateKey has something after its coefficient"),
        ("rsa-pkcs1", "dp-flipped", RSA_PARTS),
        ("rsa-pkcs1", "dq-flipped", RSA_PARTS),
        // dp less (p - 1) / 2 is right for about half the messages and
        // blinds, so the load's signature alone would let about half such
        // keys through: only `rsaCongruent` refuses every one, and the
        // test was run with that check taken out, where this key loaded.
        ("rsa-pkcs1", "dp-half-group", RSA_PARTS),
        // dq's likewise, its check taken out in a run where this key
        // loaded.
        ("rsa-pkcs1", "dq-half-group", RSA_PARTS),
        // One-byte secrets make a DER of 291 bytes, ten times which is
        // short of a signature's 8,200-byte workspace: the output's 16,400
        // more bytes hold it, and the key is refused for its parts.
        ("rsa-pkcs1", "short-secrets", RSA_PARTS),
        // Each secret field's value in an encoding that is not DER's:
        // negative without its 00, or with a 00 it does not need. Read as
        // a magnitude each signs as the key does; the unit refuses it
        // (`rsaFieldWellFormed`), as node does.
        ("rsa-pkcs1", "d-extra-zero", RSA_PARTS),
        ("rsa-pkcs1", "p-unpadded", RSA_PARTS),
        ("rsa-pkcs1", "q-unpadded", RSA_PARTS),
        ("rsa-pkcs1", "dp-extra-zero", RSA_PARTS),
        ("rsa-pkcs1", "dq-unpadded", RSA_PARTS),
        ("rsa-pkcs1", "qinv-extra-zero", RSA_PARTS),
        // A field a byte past its width led by 01, not 00: the unit's last
        // rule, a leading 0 where the field is a byte past its width,
        // refuses it, and for d on node only it does.
        ("rsa-pkcs1", "p-leading-01", RSA_PARTS),
        ("rsa-pkcs1", "d-leading-01", RSA_PARTS),
        // d the INTEGER 0, minimal but not positive: refused, though d's
        // value is not used.
        ("rsa-pkcs1", "d-zero", RSA_PARTS),
        // The public key of a private key is given only once the key
        // passes the unit's checks, as a loader's is.
        ("rsa-public", "p-leading-01", RSA_PARTS),
        ("rsa-public", "d-leading-01", RSA_PARTS),
        ("rsa-public", "d-zero", RSA_PARTS),
        ("rsa-public-pkcs1", "public-after-exponent", "the RSAPublicKey has something after its exponent"),
        ("rsa-pkcs8", "pkcs8-version-1", "the PrivateKeyInfo's version is not 0"),
        (
            "rsa-pkcs8",
            "pkcs8-attributes",
            "the PrivateKeyInfo has attributes or bytes after its key, which this reader does not take",
        ),
        ("rsa-pkcs8", "pkcs8-no-null", "the rsaEncryption algorithm's parameters are not NULL"),
        ("rsa-pkcs8", "pkcs8-other-algorithm", "the key's algorithm is not rsaEncryption"),
        ("rsa-spki", "spki-trailing", "the DER has bytes after the SubjectPublicKeyInfo"),
        ("rsa-spki", "spki-inner-trailing", "the SubjectPublicKeyInfo has bytes after its key"),
        ("rsa-spki", "spki-unused-bits", "the BIT STRING has unused bits, as no RSAPublicKey does"),
        ("rsa-pem", "pem-of-dp-half-group", RSA_PARTS),
    ];
    for (kind, name, error) in refusals {
        let call = match kind {
            "rsa-pkcs1" => "crypto.rsaPrivateKeyFromPkcs1",
            "rsa-pkcs8" => "crypto.rsaPrivateKeyFromPkcs8",
            "rsa-public-pkcs1" => "crypto.rsaPublicKeyFromPkcs1",
            "rsa-spki" => "crypto.rsaPublicKeyFromSpki",
            "rsa-public" => "crypto.rsaPublicKey",
            _ => "crypto.rsaPrivateKeyFromPem",
        };
        let der = if kind == "rsa-pem" {
            pem_hex("RSA PRIVATE KEY", &rsa_der("dp-half-group"), "")
        } else {
            rsa_der(name)
        };
        let label =
            if kind == "rsa-public" { format!("rsa/public-of-{name}") } else { format!("rsa/{name}") };
        cases.push(rsa_case(kind, &label, &[&der], &format!("error {call}: {error}")));
    }
    cases.push(rsa_case(
        "rs256-sign",
        "rsa/sign-short-secrets",
        &[&rsa_der("short-secrets"), "00"],
        &format!("error crypto.rs256Sign: {RSA_PARTS}"),
    ));
    // s + n, still 256 bytes, is not a second signature of the message.
    let message = rsa_der("sig-plus-n-message");
    cases.extend([
        rsa_case(
            "rs256-verify",
            "rsa/sig-plus-n-control",
            &[public, &message, &rsa_der("sig-plus-n-signature")],
            "true",
        ),
        rsa_case("rs256-verify", "rsa/sig-plus-n", &[public, &message, &rsa_der("sig-plus-n")], "false"),
    ]);
    // PEM that is broken: no END line; a BEGIN line whose dashes are cut,
    // which must not echo the key's text as a label; a body that is not
    // base64; padding inside the body.
    let pem = pem_hex("PRIVATE KEY", RFC7515_RSA_PKCS8, "");
    let text = String::from_utf8(unhex(&pem)).unwrap();
    let cut_end = &text[..text.find("-----END").unwrap()];
    let damaged = text.replacen("-----BEGIN PRIVATE KEY-----\n", "-----BEGIN PRIVATE KEY----\n", 1);
    let not_base64 = text.replacen("MII", "MI!", 1);
    let padded = text.replacen("\n", "==\n", 2).replacen("==\n", "\n", 1);
    let not_b64 = format!("{ep}: the PEM block's body is not base64");
    // One line with the BEGIN line's dashes cut: the label would run past
    // 40 characters, with no line break to stop it.
    let one_line = text.replace('\n', "").replacen("KEY-----", "KEY----", 1);
    let empty = "-----BEGIN PRIVATE KEY-----\n-----END PRIVATE KEY-----\n".to_string();
    // RFC 7515's PKCS #1 key is 1,191 bytes, whole groups: no padding.
    let pkcs1_text = String::from_utf8(unhex(&pem_hex("RSA PRIVATE KEY", RFC7515_RSA_PKCS1, ""))).unwrap();
    let extra_char = pkcs1_text.replacen("-----END", "A\n-----END", 1);
    let three_pads = pkcs1_text.replacen("-----END", "===\n-----END", 1);
    // Four pads after whole groups pass the count check: only the limit of
    // two refuses them.
    let four_pads = pkcs1_text.replacen("-----END", "====\n-----END", 1);
    // A BEGIN line with no dashes, the END line's below it: a short label
    // that runs over a line break.
    let split = "-----BEGIN PRIVATE KEY\n-----END PRIVATE KEY-----\n".to_string();
    // The PKCS #8 key is 1,217 bytes, so its text ends in one `=`: two is
    // wrong, and so is a last character with its two unused bits set.
    let two_pads = text.replacen("=\n-----END", "==\n-----END", 1);
    let at = text.find("=\n-----END").unwrap() - 1;
    let last = text.as_bytes()[at];
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = alphabet.iter().position(|&c| c == last).unwrap();
    let mut unused = text.clone().into_bytes();
    unused[at] = alphabet[value | 1];
    assert_ne!(value | 1, value, "the last character already has its low bit set");
    let unused = String::from_utf8(unused).unwrap();
    cases.extend([
        rsa_case(
            "rsa-pem",
            "rsa/pem-one-line",
            &[&text_hex(&one_line)],
            &format!("{ep}: the -----BEGIN line does not end in -----"),
        ),
        rsa_case("rsa-pem", "rsa/pem-empty", &[&text_hex(&empty)], &not_b64),
        rsa_case("rsa-pem", "rsa/pem-extra-char", &[&text_hex(&extra_char)], &not_b64),
        rsa_case("rsa-pem", "rsa/pem-three-pads", &[&text_hex(&three_pads)], &not_b64),
        rsa_case("rsa-pem", "rsa/pem-four-pads", &[&text_hex(&four_pads)], &not_b64),
        rsa_case(
            "rsa-pem",
            "rsa/pem-split-begin",
            &[&text_hex(&split)],
            &format!("{ep}: the -----BEGIN line does not end in -----"),
        ),
        rsa_case("rsa-pem", "rsa/pem-two-pads", &[&text_hex(&two_pads)], &not_b64),
        rsa_case("rsa-pem", "rsa/pem-unused-bits", &[&text_hex(&unused)], &not_b64),
    ]);
    cases.extend([
        rsa_case(
            "rsa-pem",
            "rsa/pem-no-end",
            &[&text_hex(cut_end)],
            &format!("{ep}: the PEM block has no -----END PRIVATE KEY----- line"),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-damaged-begin",
            &[&text_hex(&damaged)],
            &format!("{ep}: the -----BEGIN line does not end in -----"),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-not-base64",
            &[&text_hex(&not_base64)],
            &format!("{ep}: the PEM block's body is not base64"),
        ),
        rsa_case(
            "rsa-pem",
            "rsa/pem-padding-inside",
            &[&text_hex(&padded)],
            &format!("{ep}: the PEM block's body is not base64"),
        ),
    ]);
    cases
}

#[test]
fn rs256_rfc_7515_openssl_key_formats_and_refusals_agree_on_native_and_node() {
    let mut cases = rsa_rfc7515_and_refusals();
    cases.extend(rsa_openssl());
    run_vectors("rs256", &cases);
}

const CBC_DECRYPT_128: &str = "error crypto.aes128CbcDecrypt: the ciphertext or its padding is not valid";
const CBC_DECRYPT_256: &str = "error crypto.aes256CbcDecrypt: the ciphertext or its padding is not valid";

/// An AES-CBC encryption of `plaintext` under a key of `bits`, 128 or
/// 256, must give `sealed`, and a decryption of `sealed` the plaintext.
fn cbc_cases(bits: u32, name: &str, key: &str, iv: &str, plaintext: &str, sealed: &str) -> [Case; 2] {
    [
        Case {
            input: format!("cbc{bits}-encrypt {name}/encrypt {key} {iv} {plaintext}"),
            expect: format!("{name}/encrypt {sealed}"),
        },
        cbc_decrypt_case(bits, &format!("{name}/decrypt"), key, iv, sealed, plaintext),
    ]
}

/// An AES-CBC decryption of `sealed` that gives `result`.
fn cbc_decrypt_case(bits: u32, name: &str, key: &str, iv: &str, sealed: &str, result: &str) -> Case {
    Case {
        input: format!("cbc{bits}-decrypt {name} {key} {iv} {sealed}"),
        expect: format!("{name} {result}"),
    }
}

/// NIST SP 800-38A's CBC keys, IV and plaintext (appendix F.2.1, F.2.2,
/// F.2.5 and F.2.6, AES-128's and AES-256's; F.2.3 and F.2.4 are
/// AES-192's, which is not offered), and the four ciphertext blocks of
/// each key. This API pads, so
/// each encryption gives a fifth block, of the padding: 16 bytes of 0x10
/// under the chain, as OpenSSL's AES-CBC with PKCS #7 gives it.
const NIST_IV: &str = "000102030405060708090a0b0c0d0e0f";
const NIST_PLAINTEXT: &str = "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710";
const NIST_KEY_128: &str = "2b7e151628aed2a6abf7158809cf4f3c";
const NIST_KEY_256: &str = "603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4";
const NIST_CIPHERTEXT_128: &str = "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b273bed6b8e3c1743b7116e69e222295163ff1caa1681fac09120eca307586e1a7";
const NIST_CIPHERTEXT_256: &str = "f58c4c04d6e5f1ba779eabfb5f7bfbd69cfc4e967edb808d679f777bc6702c7d39f23369a9d9bacfa530e26304231461b2eb05e2c39be9fcda6c19078c6a9d1b";

/// The CBC cases:
/// 1. NIST SP 800-38A's vectors, F.2.1, F.2.2, F.2.5 and F.2.6: each
///    encryption's first four blocks are NIST's, and the decryption of
///    them and the padding's block gives NIST's plaintext back.
/// 2. FIPS 197's block vectors, the cipher and the inverse cipher on one
///    block: appendix B, and C.1 and C.3 (AES-128 and AES-256), as CBC
///    with an IV of zeros, whose first block is AES itself.
/// 3. Padding: a whole block of it, one byte and three bytes decrypt; a
///    last byte of 0, of 17 and of 255, padding bytes that differ, and 15
///    bytes of 16 after a 15 are each the one error.
/// 4. A wrong key, a ciphertext cut by a byte, by its padding's block, to
///    15 bytes and to none: the one error.
/// 5. A key or an IV of the wrong length: their own errors.
///
/// The ciphertexts past NIST's and FIPS 197's blocks are the ones Python's
/// `cryptography` 41.0.7 (OpenSSL) gives.
fn cbc_vectors() -> Vec<Case> {
    let zero_iv = "00000000000000000000000000000000";
    let pad_128 = "8cb82807230e1321d3fae00d18cc2012";
    let pad_256 = "3f461796d6b0d6b2e0c2a72b4d80e644";
    let sealed_128 = format!("{NIST_CIPHERTEXT_128}{pad_128}");
    let sealed_256 = format!("{NIST_CIPHERTEXT_256}{pad_256}");
    let mut cases = Vec::new();
    cases.extend(cbc_cases(128, "nist-f.2.1", NIST_KEY_128, NIST_IV, NIST_PLAINTEXT, &sealed_128));
    cases.extend(cbc_cases(256, "nist-f.2.5", NIST_KEY_256, NIST_IV, NIST_PLAINTEXT, &sealed_256));
    cases.extend(cbc_cases(
        128,
        "fips-197-b",
        NIST_KEY_128,
        zero_iv,
        "3243f6a8885a308d313198a2e0370734",
        "3925841d02dc09fbdc118597196a0b3207872c5d35f16f21951b7c27d2e8456b",
    ));
    cases.extend(cbc_cases(
        128,
        "fips-197-c.1",
        "000102030405060708090a0b0c0d0e0f",
        zero_iv,
        "00112233445566778899aabbccddeeff",
        "69c4e0d86a7b0430d8cdb78070b4c55a9e978e6d16b086570ef794ef97984232",
    ));
    cases.extend(cbc_cases(
        256,
        "fips-197-c.3",
        "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        zero_iv,
        "00112233445566778899aabbccddeeff",
        "8ea2b7ca516745bfeafc49904b49608956423350859cf424d4459534a8f5aaf2",
    ));
    cases.extend(cbc_cases(128, "empty-128", NIST_KEY_128, NIST_IV, "", "c84af0b613435d5d9182801a9bd9320b"));
    cases.extend(cbc_cases(256, "empty-256", NIST_KEY_256, NIST_IV, "", "7e9248e5d829ca7593f0c549db2f5b8c"));
    // Two blocks, NIST's first block of plaintext then the one named,
    // encrypted with no padding of their own.
    let first = &NIST_CIPHERTEXT_128[..32];
    let block = &NIST_PLAINTEXT[..32];
    for (name, last, result) in [
        ("pad-16", "8964e0b149c10b7b682e6e39aaeb731c", block.to_string()),
        ("pad-1", "c7c03c2a0be046eeccf5f522c7a25ba2", format!("{block}{}", "00".repeat(15))),
        ("pad-3", "e8538a34338edccb8e454e23382744bd", format!("{block}{}", "00".repeat(13))),
        ("pad-00", "f6f577cad4e5bf29752d73b9f19aad2c", CBC_DECRYPT_128.to_string()),
        ("pad-11", "1dc3ed350dacdd4eb493953817e7fbfe", CBC_DECRYPT_128.to_string()),
        ("pad-ff", "e5ab920ef54b4a9e4b9a627012dea8b6", CBC_DECRYPT_128.to_string()),
        ("pad-mixed", "2b177781ba7a66252822ed59a1c7431b", CBC_DECRYPT_128.to_string()),
        ("pad-15-then-16s", "ebec19bb6038a2962c2571e74a37e9d4", CBC_DECRYPT_128.to_string()),
    ] {
        cases.push(cbc_decrypt_case(128, name, NIST_KEY_128, NIST_IV, &format!("{first}{last}"), &result));
    }
    let wrong_128 = "2b7e151628aed2a6abf7158809cf4f3d";
    let wrong_256 = format!("{}00", &NIST_KEY_256[..62]);
    cases.push(cbc_decrypt_case(128, "wrong-key-128", wrong_128, NIST_IV, &sealed_128, CBC_DECRYPT_128));
    cases.push(cbc_decrypt_case(256, "wrong-key-256", &wrong_256, NIST_IV, &sealed_256, CBC_DECRYPT_256));
    let cut = &sealed_128[..sealed_128.len() - 2];
    cases.push(cbc_decrypt_case(128, "cut-a-byte", NIST_KEY_128, NIST_IV, cut, CBC_DECRYPT_128));
    cases.push(cbc_decrypt_case(
        128,
        "cut-a-block",
        NIST_KEY_128,
        NIST_IV,
        NIST_CIPHERTEXT_128,
        CBC_DECRYPT_128,
    ));
    cases.push(cbc_decrypt_case(256, "cut-to-15", NIST_KEY_256, NIST_IV, &sealed_256[..30], CBC_DECRYPT_256));
    cases.push(cbc_decrypt_case(256, "cut-to-none", NIST_KEY_256, NIST_IV, "", CBC_DECRYPT_256));
    for (bits, call, key, what, size, want) in [
        (128, "aes128CbcEncrypt", &NIST_KEY_128[2..], "key", 15, 16),
        (256, "aes256CbcEncrypt", NIST_KEY_128, "key", 16, 32),
        (128, "aes128CbcEncrypt", NIST_KEY_256, "key", 32, 16),
    ] {
        cases.push(Case {
            input: format!("cbc{bits}-encrypt key-{call}-{size} {key} {NIST_IV} {NIST_PLAINTEXT}"),
            expect: format!("key-{call}-{size} error crypto.{call}: the {what} is {size} bytes, not {want}"),
        });
    }
    cases.push(cbc_decrypt_case(
        128,
        "iv-12",
        NIST_KEY_128,
        &NIST_IV[..24],
        &sealed_128,
        "error crypto.aes128CbcDecrypt: the IV is 12 bytes, not 16",
    ));
    cases
}

/// The Fernet spec's key and its one token
/// (https://github.com/fernet/spec, generate.json and verify.json, read
/// Nov 14 2026): "hello" at 1985-10-26T01:20:00-07:00, 499162800, with
/// the IV 0 to 15.
const FERNET_SECRET: &str = "cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e4=";
const FERNET_TOKEN: &str =
    "gAAAAAAdwJ6wAAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLLF_5CV9dOPmrhuVUPgJobwOz7JcbmrR64jVmpU4IwqDA==";
const FERNET_TIME: u64 = 499162800;
const FERNET_INVALID: &str = "the token is not valid";

/// The spec's invalid.json, each read at 499162801, one second after the
/// spec's token was made, with a time to live of 60 seconds (the second
/// to last at 499162891, past it): its description, its token, and
/// whether it decrypts, to nothing, with no time to live, as Python's
/// `Fernet(key).decrypt(token)` gives it.
const FERNET_INVALID_CASES: [(&str, &str, u64, bool); 8] = [
    (
        "incorrect-mac",
        "gAAAAAAdwJ6xAAECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPAl1-szkFVzXTuGb4hR8AKtwcaX1YdykQUFBQUFBQUFBQQ==",
        499162801,
        false,
    ),
    ("too-short", "gAAAAAAdwJ6xAAECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPA==", 499162801, false),
    (
        "invalid-base64",
        "%%%%%%%%%%%%%AECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPAl1-szkFVzXTuGb4hR8AKtwcaX1YdykRtfsH-p1YsUD2Q==",
        499162801,
        false,
    ),
    (
        "payload-not-whole-blocks",
        "gAAAAAAdwJ6xAAECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPOm73QeoCk9uGib28Xe5vz6oxq5nmxbx_v7mrfyudzUm",
        499162801,
        false,
    ),
    (
        "payload-padding-error",
        "gAAAAAAdwJ6xAAECAwQFBgcICQoLDA0ODz4LEpdELGQAad7aNEHbf-JkLPIpuiYRLQ3RtXatOYREu2FWke6CnJNYIbkuKNqOhw==",
        499162801,
        false,
    ),
    (
        "far-future-time",
        "gAAAAAAdwStRAAECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPAnja1xKYyhd-Y6mSkTOyTGJmw2Xc2a6kBd-iX9b_qXQcw==",
        499162801,
        true,
    ),
    (
        "expired-ttl",
        "gAAAAAAdwJ6xAAECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPAl1-szkFVzXTuGb4hR8AKtwcaX1YdykRtfsH-p1YsUD2Q==",
        499162891,
        true,
    ),
    (
        "incorrect-iv",
        "gAAAAAAdwJ6xBQECAwQFBgcICQoLDA0OD3HkMATM5lFqGaerZ-fWPAkLhFLHpGtDBRLRTZeUfWgHSv49TF2AUEZ1TIvcZjK1zQ==",
        499162801,
        false,
    ),
];

/// RFC 4648's base64url alphabet.
const BASE64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` in base64url with its padding, as Python's
/// `urlsafe_b64encode` writes a Fernet token.
fn base64url(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64URL[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of a padded base64url token.
fn unbase64url(text: &str) -> Vec<u8> {
    let mut bits = 0u32;
    let mut held = 0;
    let mut out = Vec::new();
    for c in text.bytes().filter(|&c| c != b'=') {
        bits = (bits << 6) | BASE64URL.iter().position(|&a| a == c).unwrap() as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    out
}

/// The spec's token with bit `bit` of byte `at` flipped.
fn fernet_flipped(at: usize, bit: u8) -> String {
    let mut bytes = unbase64url(FERNET_TOKEN);
    bytes[at] ^= 1 << bit;
    base64url(&bytes)
}

fn fernet_decrypt_case(name: &str, key: &str, token: &str, result: &str) -> Case {
    Case {
        input: format!("fernet-decrypt {name} {} {}", text_hex(key), text_hex(token)),
        expect: format!("{name} {result}"),
    }
}

/// The Fernet cases:
/// 1. The spec's generate.json: the key, the IV and the time make its
///    token. Its verify.json: the token decrypts to "hello", with and
///    without its time to live.
/// 2. Its invalid.json, each the one error with the time to live, and
///    with none, the one error for each but the two that only the time
///    refuses, as Python's `cryptography` 41.0.7 has it.
/// 3. The spec's token with each of its 32 tag bytes flipped in turn, so
///    that the compare reads every byte; with a bit of the version, the
///    time, the IV and the ciphertext flipped; cut by 3 bytes; under
///    another key: the one error. White space in the token is skipped;
///    a token with no `=` padding, or in the standard alphabet, is the
///    one error. The time to live's edges, a second each side. Token
///    times of 2^63 and more, unsigned: tokens Python made at 2^64 - 1,
///    2^63 and 2^63 + 1, each opened without a time to live, and with one
///    at the signed boundary, `int`'s largest time, and the times and
///    times to live where a signed reading would open what Python refuses.
/// 4. Tokens that Python's `cryptography` 41.0.7 made of 0, 1, 15, 16,
///    17, 32 and 100 bytes under another key, made again and decrypted.
/// 5. A key that is short, of the standard alphabet, with no "=", or with
///    its unused bits set; an IV of 15 bytes; a time before 1970.
fn fernet_vectors() -> Vec<Case> {
    let key = text_hex(FERNET_SECRET);
    let hello = text_hex("hello");
    let mut cases = vec![
        Case {
            input: format!("fernet-encrypt spec-generate {key} {NIST_IV} {FERNET_TIME:016x} {hello}"),
            expect: format!("spec-generate {FERNET_TOKEN}"),
        },
        fernet_decrypt_case("spec-verify", FERNET_SECRET, FERNET_TOKEN, &hello),
        Case {
            input: format!(
                "fernet-within spec-verify-ttl {key} {} {:016x} {:016x}",
                text_hex(FERNET_TOKEN),
                60,
                FERNET_TIME + 1
            ),
            expect: format!("spec-verify-ttl {hello}"),
        },
    ];
    for (name, token, time, decrypts) in FERNET_INVALID_CASES {
        cases.push(Case {
            input: format!(
                "fernet-within spec-invalid/{name}/ttl {key} {} {:016x} {time:016x}",
                text_hex(token),
                60
            ),
            expect: format!("spec-invalid/{name}/ttl error crypto.fernetDecryptWithin: {FERNET_INVALID}"),
        });
        let result =
            if decrypts { String::new() } else { format!("error crypto.fernetDecrypt: {FERNET_INVALID}") };
        cases.push(fernet_decrypt_case(&format!("spec-invalid/{name}"), FERNET_SECRET, token, &result));
    }
    let refused = format!("error crypto.fernetDecrypt: {FERNET_INVALID}");
    let tag_at = unbase64url(FERNET_TOKEN).len() - 32;
    for i in 0..32 {
        let token = fernet_flipped(tag_at + i, (i % 8) as u8);
        cases.push(fernet_decrypt_case(&format!("tag-byte-{i}"), FERNET_SECRET, &token, &refused));
    }
    for (name, at) in [("version", 0), ("time", 8), ("iv", 9), ("ciphertext", 25)] {
        let token = fernet_flipped(at, 0);
        cases.push(fernet_decrypt_case(&format!("flipped-{name}"), FERNET_SECRET, &token, &refused));
    }
    let cut = base64url(&unbase64url(FERNET_TOKEN)[..unbase64url(FERNET_TOKEN).len() - 3]);
    cases.push(fernet_decrypt_case("cut", FERNET_SECRET, &cut, &refused));
    let other = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
    cases.push(fernet_decrypt_case("other-key", other, FERNET_TOKEN, &refused));
    // The decoder: a trailing line break and white space inside are
    // skipped, as Python's decoder skips them; a token without its `=`
    // padding is refused, as Python refuses it; `+` and `/` for `-` and
    // `_`, which Python takes, are refused (docs/reference.md, item 24).
    let (head, tail) = FERNET_TOKEN.split_at(40);
    cases.push(fernet_decrypt_case("line-break", FERNET_SECRET, &format!("{FERNET_TOKEN}\n"), &hello));
    cases.push(fernet_decrypt_case("white-space", FERNET_SECRET, &format!("{head} \r\n\t{tail}"), &hello));
    cases.push(fernet_decrypt_case("unpadded", FERNET_SECRET, FERNET_TOKEN.trim_end_matches('='), &refused));
    let standard = FERNET_TOKEN.replace('-', "+").replace('_', "/");
    cases.push(fernet_decrypt_case("standard-alphabet", FERNET_SECRET, &standard, &refused));
    // A token time is unsigned, 0 to 2^64 - 1, and the time to live's
    // compares are Python's, exact over every `int` time and time to live.
    // Python's `cryptography` 41.0.7 made the
    // three tokens ("hello" under the spec's key and IV, at 2^64 - 1, 2^63
    // and 2^63 + 1) and gives each verdict below. Without a time to live
    // each opens. With one: a token at 2^63 is within the 60 seconds of
    // skew from 2^63 - 60 and refused from 2^63 - 61; a signed reading of
    // its time (-2^63) would open it at -1 under a time to live of
    // 2^63 - 1, and of 2^63 + 1 at 0, where Python refuses both.
    let max = (1u64 << 63) - 1;
    let tokens = [
        (
            "time-2^64-1",
            "gP__________AAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLKzZbl-yQSBnTVqvaMmzCAMSONBGqIRpqe8qU2JUFw0iw==",
        ),
        (
            "time-2^63",
            "gIAAAAAAAAAAAAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLIGabEXf0smp5XApSChq9F-OoewnzhRUnOgvg1mGlShSQ==",
        ),
        (
            "time-2^63+1",
            "gIAAAAAAAAABAAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLLb2H0XN6_FSmpSxaZmkDVxYn_epv-StcDdT2n5KpluLg==",
        ),
    ];
    for (name, token) in tokens {
        cases.push(fernet_decrypt_case(name, FERNET_SECRET, token, &hello));
    }
    // (token, case, time to live, time as its 64 bits, opens).
    for (at, case, ttl, time, opens) in [
        (0, "ttl-60-at-0", 60, 0, false),
        (0, "ttl-60-at-2^62", 60, 1u64 << 62, false),
        (0, "ttl-60-at-max", 60, max, false),
        (1, "ttl-60-at-0", 60, 0, false),
        (1, "ttl-60-at-2^63-61", 60, max - 60, false),
        (1, "ttl-60-at-2^63-60", 60, max - 59, true),
        (1, "ttl-60-at-max", 60, max, true),
        (1, "ttl-max-at-minus-1", max, u64::MAX, false),
        (2, "ttl-max-at-0", max, 0, false),
    ] {
        let (token_name, token) = tokens[at];
        let name = format!("{token_name}/{case}");
        let result =
            if opens { hello.clone() } else { format!("error crypto.fernetDecryptWithin: {FERNET_INVALID}") };
        cases.push(Case {
            input: format!("fernet-within {name} {key} {} {ttl:016x} {time:016x}", text_hex(token)),
            expect: format!("{name} {result}"),
        });
    }
    // The time to live's edges, as Python's `decrypt_at_time` has them: a
    // token exactly `ttl` old opens and one a second older does not; one
    // exactly 60 seconds ahead opens and one 61 ahead does not.
    for (name, time, opens) in [
        ("ttl-edge", FERNET_TIME + 60, true),
        ("ttl-past", FERNET_TIME + 61, false),
        ("skew-edge", FERNET_TIME - 60, true),
        ("skew-past", FERNET_TIME - 61, false),
    ] {
        let result =
            if opens { hello.clone() } else { format!("error crypto.fernetDecryptWithin: {FERNET_INVALID}") };
        cases.push(Case {
            input: format!("fernet-within {name} {key} {} {:016x} {time:016x}", text_hex(FERNET_TOKEN), 60),
            expect: format!("{name} {result}"),
        });
    }
    for (n, token) in [
        (
            0,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH5xU1XFwLPoPA_NiFWdrq3iDEgMo0bQRlK1n4bW5iKpu7Uzwv6iAw5004NXZNpt9jw==",
        ),
        (
            1,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH5Dlcd5j_EKJGbY92NBdLJ326fG1yGuN6BS7O82XWQVBS5j5Vt2nh1rc3gjqqH6CQA==",
        ),
        (
            15,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH1Knjj1VtwXEyMfhSqjgtLbkMkivP-UBkrYTOlq2ykib_A3aKBkgyS5lH3t8FC1myQ==",
        ),
        (
            16,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH2H-dNa-JWogcXeFOIFlFtXfwVR3X5liyDImo5X9ABDFsYAxgc7fhcqZz_21Gy2WBR7vp7a_2EgGQTPR-QTVvPY=",
        ),
        (
            17,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH2H-dNa-JWogcXeFOIFlFtXFU4bb4UK-9UzAyGWhN9TJ2PXcUg0TYVco6CP4itXtC7q5bFgobo8tVeBxHV56qKg=",
        ),
        (
            32,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH2H-dNa-JWogcXeFOIFlFtVFomKWgCzI4hUGLfj-Hw5etB7hSOMujrPju_LGKet8xw2dRmshrCTybbLNGjTV84OtWS_q9ZGi4ERU6V-vaGI-",
        ),
        (
            100,
            "gAAAAABpFp5QEBESExQVFhcYGRobHB0eH2H-dNa-JWogcXeFOIFlFtVFomKWgCzI4hUGLfj-Hw5eFW0aUc5AOt2F_S2sl0V0Z1QKnDc9DpZCCSzIsmyNfC5WfUPtRNSkX0_FVs-Rm_eAGPq1VXkP70c5U6dRY1ghBQkGLn-dg6wfLxCAhQ7Da6K_j-hT87su6bSTle2Y4NG0PVNDYY5uarOZTEwguQIoig==",
        ),
    ] {
        let plaintext: String = (0..n).map(|i| format!("{:02x}", (7 * i + 3) % 251)).collect();
        let iv: String = (16..32).map(|i| format!("{i:02x}")).collect();
        cases.push(Case {
            input: format!(
                "fernet-encrypt python-{n} {} {iv} {:016x} {plaintext}",
                text_hex(other),
                1763090000
            ),
            expect: format!("python-{n} {token}"),
        });
        cases.push(fernet_decrypt_case(&format!("python-{n}/decrypt"), other, token, &plaintext));
    }
    let key_error = "the key is not 32 bytes of base64url with its padding";
    for (name, bad) in [
        ("short", "cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e4"),
        ("standard-alphabet", "cw/0x689RpI+jtRR7oE8h/eQsKImvJapLeSbXpwF4e4="),
        ("no-padding-sign", "cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e4A"),
        ("unused-bits", "cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e5="),
    ] {
        cases.push(fernet_decrypt_case(
            &format!("key-{name}"),
            bad,
            FERNET_TOKEN,
            &format!("error crypto.fernetDecrypt: {key_error}"),
        ));
    }
    cases.push(Case {
        input: format!("fernet-encrypt iv-15 {key} {} {FERNET_TIME:016x} {hello}", &NIST_IV[2..]),
        expect: "iv-15 error crypto.fernetEncrypt: the IV is 15 bytes, not 16".to_string(),
    });
    cases.push(Case {
        input: format!("fernet-encrypt time-negative {key} {NIST_IV} ffffffffffffffff {hello}"),
        expect: "time-negative error crypto.fernetEncrypt: the time is -1, before 1970".to_string(),
    });
    cases
}

/// The bytes `seed`, `seed + 7`, ... of `n` bytes, in hex.
fn pattern(n: usize, seed: usize) -> String {
    (0..n).map(|i| format!("{:02x}", (seed + 7 * i) % 251)).collect()
}

/// AES-128-GCM against OpenSSL, through node, at every plaintext length
/// from 0 to 272 bytes, which takes each length modulo the 64 bytes of a
/// bitsliced batch and modulo GHASH's 16-byte block over several batches,
/// and at 16,385 bytes, a full TLS record and one byte more; each with an
/// AAD of its own length modulo 37. Each case seals, then opens what the
/// seal gave: native's bytes must be node's, and each open must give the
/// plaintext back.
#[test]
fn aes_gcm_agrees_with_openssl_at_every_length() {
    let lengths: Vec<usize> = (0..=272).chain([16385]).collect();
    let cases: Vec<String> = lengths
        .iter()
        .map(|&n| {
            let key = pattern(16, n);
            let nonce = pattern(12, n + 3);
            format!("gcm-round length-{n} {key} {nonce} {} {}", pattern(n % 37, n + 5), pattern(n, n + 11))
        })
        .collect();
    let source = vectors_program(
        &cases.iter().map(|input| Case { input: input.clone(), expect: String::new() }).collect::<Vec<_>>(),
    );
    let native = run_native("lengths", &source);
    let node = run_node("lengths", &source);
    assert_eq!(native.lines().count(), lengths.len(), "native's lines");
    for ((n, native), node) in lengths.iter().zip(native.lines()).zip(node.lines()) {
        assert_eq!(native, node, "length {n}: native and node differ");
        assert!(native.starts_with(&format!("length-{n} ")) && native.ends_with(" opened true"), "{native}");
        assert_eq!(native.split(' ').nth(1).unwrap().len(), 2 * (n + 16), "length {n}: the sealed length");
    }
    eprintln!("lengths: {} lines, native and node agree", lengths.len());
}

/// ChaCha20-Poly1305 against OpenSSL, through node, as
/// `aes_gcm_agrees_with_openssl_at_every_length` takes AES-128-GCM: every
/// plaintext length from 0 to 272 bytes, which takes each length modulo
/// ChaCha20's 64-byte block and Poly1305's 16-byte one over several
/// blocks, and 16,383 to 16,385 bytes, the largest records; each with an
/// AAD of its own length modulo 37. Wycheproof's file stops at 513 bytes.
#[test]
fn chacha20_poly1305_agrees_with_openssl_at_every_length() {
    let lengths: Vec<usize> = (0..=272).chain(16383..=16385).collect();
    let cases: Vec<String> = lengths
        .iter()
        .map(|&n| {
            let key = pattern(32, n);
            let nonce = pattern(12, n + 3);
            format!("round length-{n} {key} {nonce} {} {}", pattern(n % 37, n + 5), pattern(n, n + 11))
        })
        .collect();
    let source = vectors_program(
        &cases.iter().map(|input| Case { input: input.clone(), expect: String::new() }).collect::<Vec<_>>(),
    );
    let native = run_native("chacha-lengths", &source);
    let node = run_node("chacha-lengths", &source);
    assert_eq!(native.lines().count(), lengths.len(), "native's lines");
    assert_eq!(node.lines().count(), lengths.len(), "node's lines");
    for ((n, native), node) in lengths.iter().zip(native.lines()).zip(node.lines()) {
        assert_eq!(native, node, "length {n}: native and node differ");
        assert!(native.starts_with(&format!("length-{n} ")) && native.ends_with(" opened true"), "{native}");
        assert_eq!(native.split(' ').nth(1).unwrap().len(), 2 * (n + 16), "length {n}: the sealed length");
    }
    eprintln!("chacha20-poly1305 lengths: {} lines, native and node agree", lengths.len());
}

// ---------------------------------------------------------------------
// The checker, the linker, the freestanding build and library builds.

/// A program that uses every part of the namespace checks with no warning:
/// the hidden module's positions are its own lines, so a warning there
/// would point at no line of the user's (compiler/lsc2/carried/crypto.lsc).
#[test]
fn the_hidden_module_checks_with_no_warning() {
    let source = "fn main[log]():\n  k = Bytes.withCapacity(32)\n  shared = crypto.x25519(k, \
                  k)\n  if shared is crypto.CryptoError: _ <= log.out(shared.message)\n  public = \
                  crypto.x25519PublicKey(k)\n  sealed = crypto.chacha20Poly1305Seal(k, k, k, k)\n  opened = \
                  crypto.chacha20Poly1305Open(k, k, k, k)\n  _ <= log.out((public is crypto.CryptoError).text())\n  \
                  _ <= log.out((sealed is crypto.CryptoError).text())\n  _ <= log.out((opened is \
                  crypto.CryptoError).text())\n  gcm = crypto.aes128GcmSeal(k, k, k, k)\n  _ <= log.out((gcm is \
                  crypto.CryptoError).text())\n  plain = crypto.aes128GcmOpen(k, k, k, k)\n  _ <= log.out((plain is \
                  crypto.CryptoError).text())\n  signed = crypto.p256SignDer(k, k)\n  _ <= log.out((signed is \
                  crypto.CryptoError).text())\n  _ <= log.out(crypto.p256VerifyDer(k, k, k).text())\n  key = \
                  crypto.p256PrivateKeyFromJwk(\"{}\")\n  _ <= log.out((key is crypto.CryptoError).text())\n  \
                  cbc = crypto.aes256CbcEncrypt(k, k, k)\n  _ <= log.out((cbc is crypto.CryptoError).text())\n  \
                  back = crypto.aes128CbcDecrypt(k, k, k)\n  _ <= log.out((back is crypto.CryptoError).text())\n  \
                  made = crypto.fernetEncrypt(\"k\", k, 0, k)\n  _ <= log.out((made is \
                  crypto.CryptoError).text())\n  fresh = crypto.fernetDecryptWithin(\"k\", \"t\", 60, \
                  0)\n  _ <= log.out((fresh is crypto.CryptoError).text())\n";
    let file = scratch("warnings").join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let out = Command::new(lsc_test_compiler::path()).args(["check"]).arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "", "lsc check warned");
}

/// `lsc check --dev` of `source` in a scratch folder named `name`: its
/// standard error, which must say that it refused the program.
fn refused(name: &str, source: &str) -> String {
    let dir = scratch(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["check", "--dev", "main.lsc"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "accepted:\n{source}");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The checker refuses the engines outside the hidden module, and an
/// unknown member of the namespace.
#[test]
fn the_checker_refuses_the_engines_and_unknown_members() {
    for (i, (source, wanted)) in [
        (
            "fn main[log]():\n  k = Bytes.withCapacity(32)\n  _ <= log.out(crypto.engineX25519(k, k) is null)\n",
            "`crypto.engineX25519` is not defined: `crypto` has `x25519`",
        ),
        // The engine behind `crypto.p256Ecdh` (op 5), which takes a
        // private key and an unchecked point, and its verifier, as a user
        // would call them.
        (
            "fn main[log]():\n  k = Bytes.withCapacity(32)\n  _ <= log.out(crypto.engineP256(5, k, k) is null)\n",
            "`crypto.engineP256` is not defined",
        ),
        (
            "fn main[log]():\n  k = Bytes.withCapacity(32)\n  _ <= log.out(crypto.engineP256Verify(k, k, k).text())\n",
            "`crypto.engineP256Verify` is not defined",
        ),
        (
            "fn main[log]():\n  k = Bytes.withCapacity(32)\n  _ <= log.out(crypto.sha256(k).hex())\n",
            "`crypto.sha256` is not defined: `crypto` has `x25519`",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let message = refused(&format!("engines-{i}"), source);
        assert!(message.contains(wanted), "{message}");
    }
}

/// A `Bytes` method by another library's name for AES, or for encryption,
/// is "not a method", with help that names `crypto.aes128GcmSeal`
/// (src/check/menus.rs).
#[test]
#[ignore = "lsc2 gap"]
fn an_aes_method_on_bytes_points_at_the_namespace() {
    for method in ["aes", "aesGcm", "encrypt"] {
        let source =
            format!("fn main[log]():\n  b = Bytes.withCapacity(16)\n  _ <= log.out(b.{method}().hex())\n");
        let error = refused(&format!("aes-{method}"), &source);
        assert!(error.contains("crypto.aes128GcmSeal"), "{method}: {error}");
    }
}

/// A library that gives RFC 7748's Alice's public key.
const LIBRARY: &str = "pub fn alice() -> str:
  scalar = Bytes.fromHex(\"77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a\") ?: Bytes.withCapacity(0)
  made = crypto.x25519PublicKey(scalar)
  if made:
    | is crypto.CryptoError: return made.message
    | else: return made.hex()
";

/// A library build has no `node:` import, so that it loads in a browser.
/// On node it takes `node:crypto` from `process.getBuiltinModule` at load;
/// on a host with no `process`, as in a browser, or one whose
/// `getBuiltinModule` throws for `node:crypto`, it still loads, and
/// a call throws with a message.
#[test]
fn a_library_build_takes_node_crypto_at_load_and_throws_without_it() {
    let library = build("library", LIBRARY, &["--target", "node"], "lib.mjs");
    let js = std::fs::read_to_string(&library).unwrap();
    assert!(!js.contains("from \"node:crypto\""), "a library build imports node:crypto");
    assert!(js.contains("getBuiltinModule"), "a library build does not take node:crypto at load");
    let dir = scratch("library");
    let call = "let line;\ntry {\n  line = m.alice();\n} catch (e) {\n  line = \"threw: \" + e.message;\n}\n\
                write(line + \"\\n\");\n";
    let node = format!(
        "const write = (s) => process.stdout.write(s);\nconst m = await import(\"./lib.mjs\");\n{call}"
    );
    let browser = format!(
        "const out = process.stdout;\nconst write = (s) => out.write(s);\nglobalThis.process = undefined;\nconst m = \
         await import(\"./lib.mjs\");\n{call}"
    );
    let throwing = format!(
        "const write = (s) => process.stdout.write(s);\nconst get = process.getBuiltinModule;\n\
         process.getBuiltinModule = (name) => {{\n  if (name === \"node:crypto\") throw new Error(\"refused\");\n  \
         return get(name);\n}};\nconst m = await import(\"./lib.mjs\");\n{call}"
    );
    let mut lines = Vec::new();
    for (name, host) in [("node", node), ("browser", browser), ("throwing", throwing)] {
        let file = dir.join(format!("{name}.mjs"));
        std::fs::write(&file, host).unwrap();
        lines.push(stdout_of(&format!("the {name} host"), Command::new("node").arg(&file).output().unwrap()));
    }
    assert_eq!(lines[0], "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a\n");
    for line in &lines[1..] {
        assert!(line.starts_with("threw: ") && line.contains("no node:crypto"), "{line}");
    }
}

/// A library whose only engine name is in a string literal carries no
/// `crypto` runtime: the runtime is added for an engine's call in code, as
/// the `ed25519` runtime is, never for a string that holds its name.
#[test]
fn a_string_that_names_an_engine_carries_no_crypto_runtime() {
    let source = "pub fn named() -> str:\n  \"$cryptoSeal(1) $cryptoX25519(2)\"\n";
    let library = build("string-library", source, &["--target", "node"], "lib.mjs");
    let js = std::fs::read_to_string(&library).unwrap();
    assert!(js.contains("cryptoSeal"), "the string is not in the module:\n{js}");
    assert!(!js.contains("chacha20-poly1305"), "a string carried the `crypto` runtime:\n{js}");
    assert!(!js.contains("function $cryptoSeal("), "a string carried the `crypto` runtime:\n{js}");
    // A program build too, whose opener's `import { createCipheriv as
    // $cryptoCreateCipherivImport, ... } from "node:crypto"` the shake keeps
    // whenever the runtime is added: a string once added it. (Other parts
    // of the runtime may import `node:crypto` for themselves.)
    let program =
        "fn named() -> str:\n  \"$cryptoSeal(1) $cryptoX25519(2)\"\n\nfn main():\n  print(named())\n";
    let script = build("string-program", program, &["--target", "node", "--main"], "program.mjs");
    let js = std::fs::read_to_string(&script).unwrap();
    assert!(js.contains("cryptoSeal"), "the string is not in the program:\n{js}");
    assert!(
        !js.contains("$cryptoCreateCipherivImport"),
        "a string carried the `crypto` runtime's `node:crypto` import:\n{js}"
    );
}

/// A library that seals and uses X25519 loads on a host whose
/// `node:crypto` makes no ChaCha20-Poly1305 cipher (FIPS mode, or a
/// BoringSSL build such as Electron's): the runtime reads the cipher
/// methods at load from an AES-128-GCM pair there, so X25519 gives its key,
/// an AES-128-GCM seal gives the GCM spec's test case 1 tag, and a
/// ChaCha20-Poly1305 seal throws with a message. A library that
/// never seals does not carry that read at all (the shake drops it).
#[test]
fn a_sealing_library_loads_where_node_crypto_has_no_chacha20_poly1305() {
    let source = format!(
        "{LIBRARY}\npub fn sealed() -> str:\n  key = Bytes.fromHex(\"{zeros32}\") ?: Bytes.withCapacity(0)\n  \
         nonce = Bytes.fromHex(\"{zeros12}\") ?: Bytes.withCapacity(0)\n  \
         made = crypto.chacha20Poly1305Seal(key, nonce, Bytes.withCapacity(0), Bytes.withCapacity(0))\n  \
         if made:\n    | is crypto.CryptoError: return made.message\n    | else: return made.hex()\n\n\
         pub fn gcmSealed() -> str:\n  key = Bytes.fromHex(\"{zeros16}\") ?: Bytes.withCapacity(0)\n  \
         nonce = Bytes.fromHex(\"{zeros12}\") ?: Bytes.withCapacity(0)\n  \
         made = crypto.aes128GcmSeal(key, nonce, Bytes.withCapacity(0), Bytes.withCapacity(0))\n  \
         if made:\n    | is crypto.CryptoError: return made.message\n    | else: return made.hex()\n",
        zeros16 = "00".repeat(16),
        zeros32 = "00".repeat(32),
        zeros12 = "00".repeat(12)
    );
    let library = build("no-chacha-library", &source, &["--target", "node"], "lib.mjs");
    let js = std::fs::read_to_string(&library).unwrap();
    assert!(js.contains("chacha20-poly1305"), "the library does not read the cipher methods at load");
    let dir = library.parent().unwrap();
    let host = "const write = (s) => process.stdout.write(s);\n\
                const get = process.getBuiltinModule;\n\
                process.getBuiltinModule = (name) => {\n\
                \x20 const module = get(name);\n\
                \x20 if (name !== \"node:crypto\") return module;\n\
                \x20 const refuse = (make) => (cipher, ...rest) => {\n\
                \x20   if (cipher === \"chacha20-poly1305\") throw new Error(\"Unknown cipher\");\n\
                \x20   return make(cipher, ...rest);\n\
                \x20 };\n\
                \x20 return { ...module, createCipheriv: refuse(module.createCipheriv), \
                createDecipheriv: refuse(module.createDecipheriv) };\n\
                };\n\
                const m = await import(\"./lib.mjs\");\n\
                for (const call of [() => m.alice(), () => m.gcmSealed(), () => m.sealed()]) {\n\
                \x20 let line;\n\
                \x20 try {\n\
                \x20   line = call();\n\
                \x20 } catch (e) {\n\
                \x20   line = \"threw: \" + e.message;\n\
                \x20 }\n\
                \x20 write(line + \"\\n\");\n\
                }\n";
    let file = dir.join("no-chacha.mjs");
    std::fs::write(&file, host).unwrap();
    let out =
        stdout_of("the host without chacha20-poly1305", Command::new("node").arg(&file).output().unwrap());
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert_eq!(lines[0], "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a");
    assert_eq!(lines[1], "58e2fccefa7e3061367f1d57a4e7455a", "{out}");
    assert!(lines[2].starts_with("threw: ") && lines[2].contains("no chacha20-poly1305 cipher"), "{out}");
}

/// A seal whose result would not fit a `Bytes` (2^31 - 1 bytes) is a
/// `CryptoError` on both targets, before any engine runs (native used to end
/// the program at the next edit of the result, and node to throw). One byte
/// less is sealed. It needs about 6 GiB of memory on each target, so it is
/// ignored by default: `cargo test --test l8_crypto -- --ignored a_seal_past`.
#[test]
#[ignore = "needs about 6 GiB of memory"]
fn a_seal_past_the_bytes_limit_is_a_crypto_error() {
    let source = r#"fn filledBytes(n: int, b: uint8) -> Bytes:
  mut out = Bytes.withCapacity(n)
  while out.length() < n:
    now out.push(b)
  out

fn sealed(n: int) -> str:
  block = filledBytes(1048576, uint8(7))
  mut plaintext = Bytes.withCapacity(n)
  while plaintext.length().add(1048576, saturate) <= n:
    now plaintext.append(block)
  while plaintext.length() < n:
    now plaintext.push(uint8(7))
  nonce = filledBytes(12, uint8(2))
  aad = Bytes.withCapacity(0)
  a = crypto.chacha20Poly1305Seal(filledBytes(32, uint8(1)), nonce, aad, plaintext)
  b = crypto.aes128GcmSeal(filledBytes(16, uint8(1)), nonce, aad, plaintext)
  let out = ""
  if a is crypto.CryptoError:
    now out = out + a.message + "\n"
  else:
    now out = out + "chacha20 sealed " + a.length().text() + "\n"
  if b is crypto.CryptoError:
    now out = out + b.message + "\n"
  else:
    now out = out + "aes sealed " + b.length().text() + "\n"
  out

fn main[log]():
  _ <= log.out(sealed(2147483632))
  _ <= log.out(sealed(2147483631))
"#;
    let want = "crypto.chacha20Poly1305Seal: the plaintext is longer than 2^31 - 17 bytes, so the sealed result would not fit a Bytes
crypto.aes128GcmSeal: the plaintext is longer than 2^31 - 17 bytes, so the sealed result would not fit a Bytes

chacha20 sealed 2147483647
aes sealed 2147483647

";
    assert_eq!(run_native("seal-limit", source), want);
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        assert_eq!(run_node("seal-limit", source), want);
    }
}

// ---------------------------------------------------------------------
// A released secret, in lsc's build and in lsc2's.

/// A library that loads RFC 7515 A.2's RSA key from its PEM and signs
/// "x" with it: the signature in hex, or the error's message.
const RSA_LIBRARY: &str = "pub fn signed() -> str:
  key = crypto.rsaPrivateKeyFromPem(\"-----BEGIN PRIVATE KEY-----\\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCh+BYK4uPJtGXO\\njS1lYmM2K5J9vinh8CR3/BYlzJChNuOL2TSXxbbqY913EeZ8dCn5VrD7io8ImtxL\\naYk8wTM/U+3QGbh3hCUv7JFP5IV3aVlL6kKA0ywPVb9ilE8TA5a8bpvfbr3SvaNn\\njuygxmj3AbONv/s4yDQs4v5tJ/reSlpIdJed1LnPmt7Ex1sFhSwsD174pcF1A5L5\\nROjtZMEQxrZHYJqkeDrrnGya11UxMFBji4NmXG9veoKjlnAqH2QbgtPr8jkiGUkf\\ntoaHLFcW9Qr4NY2ai50Xw0Byj3+H2JoY2PyrZ62EWQwuz3WTOTY8BwNNb2BvniHg\\nVFbK5emhAgMBAAECggEAEq5xpGnNCivDflJsRQBXHx1hdR1k6Ulwe2JZD50LpXyW\\nPEAeP88vLNO97IjlA7/GQ5sLKMgvfTeXZx9SE+7YwVol2NXOoAJe46sui395IW/G\\nO+pWJ1O0BkTGoVEn2bKVRUCgu+GjBVaYLU6f3l9kJfFNS3E0QbVdxzubSu3Mkqzj\\nkn439X0M/V51gfpRLI9JYanrC4D4qAdGcopV/0ZHHzQlBjudU2QvXt4ehNYTCBr6\\nXCLQUShb1juUO1ZdiYoFaFQT5Tw8bGUl/x/jTj3ccPDVZFD9pIuhLhBOneufuBiB\\n4cS98l2SR/RQyGWSeWjnczT0QU91p1DhOVRuOopznQKBgQDgHMQQ60imZV1URk0K\\npLttoLhyt3SmqdEf/kgHePDdtzEafpAu+cS191R2JiuoF2yzWXnwFDcqGigp5BNr\\n0AHQfD8/Lk8l1Mk09jxxCfui5nYooNyac8YFjm3vItzVCVDnEd3BbVWG8qf6deqE\\nlMGAg+C2V0L4oNXnP7LZcPAZRwKBgQC5A8R+CZW2MvRTLLHzwZkUXV866cff7tx6\\nkqa0finGG0KgeqlaZPxgCZnFp7AeAcCMtiynVlJ7vMVgePsLq6XtON4tB5kP9jAP\\nrq3rbAOal78eUH5OcED6eNuCV8ixEu1eWcPNCS/l1OW1EnXUEoEHKl54Xrrz2uNw\\nkgMTP1FZ1wKBgAcCn1dwJKufzBWQxWQp1vsM5fggqPN1qGb5y0MAk3g7/Ls5bkUp\\n5u9SN0Ai3Ya6hNnvWJMb7sXQX6U/zyO2M/hTip7tUeh7CXgwo59dkpN75gJLVds2\\n9+DAncu3KXU4f2Fa+7bLNrur53k8KwPOq2bbuTG69QtV7Jr5MR0AHWKNAoGBAIf/\\nevpitUf+4JYbLpvNXWcY052Mpz22aR84mY3nh3F2LF2mjMJDpTg7FmuyPcVw6EcG\\nyoAe9fa65iNqCq+jdw6PVNGo2hxfjSiZ8IIzHdsPXI89//pMjZcQK9r+CCoRjaZj\\nOYiIDktVWZzmevJuv6WywUqd57LE3Zar3dLSIkx1AoGAIYd7DHOhrWvxkwPQsRM2\\ntOgrjbcrfvtQJipd+DlcxyVuuM9sQLdgjVk2oy26F0EmpScGLq2MowX7fhd/QJQ3\\nydy5cY7YIBi87w93IKLEdfnbJtoOPLUW0ITrJReOgo1cq9SbsxYawBgfp/gh6A56\\n03k2+ZQwVK0JKSHuLFkuQ3U=\\n-----END PRIVATE KEY-----\\n\")
  if key is crypto.CryptoError: return key.message
  made = crypto.rs256Sign(key, \"x\".bytes())
  if made:
    | is crypto.CryptoError: return made.message
    | else: return made.hex()
";

/// On node, OpenSSL's RSA signature is checked with e before it is given,
/// as native's unit checks its own: on a host whose `node:crypto` `sign`
/// gives a signature with one bit flipped, the key's loader, which signs
/// once, refuses the key, where an honest host signs.
#[test]
fn a_node_rsa_signature_that_does_not_check_out_is_refused() {
    let library = build("rsa-library", RSA_LIBRARY, &["--target", "node"], "lib.mjs");
    assert!(std::fs::read_to_string(&library).unwrap().contains("getBuiltinModule"));
    let dir = scratch("rsa-library");
    let call = "const m = await import(\"./lib.mjs\");\nprocess.stdout.write(m.signed() + \"\\n\");\n";
    let honest = call.to_string();
    let faulty = format!(
        "const get = process.getBuiltinModule;\nprocess.getBuiltinModule = (name) => {{\n  const real = get(name);\n  \
         if (name !== \"node:crypto\") return real;\n  return {{ ...real, sign: (...args) => {{\n    \
         const sig = real.sign(...args);\n    sig[0] ^= 1;\n    return sig;\n  }} }};\n}};\n{call}"
    );
    let mut lines = Vec::new();
    for (name, host) in [("honest", honest), ("faulty", faulty)] {
        let file = dir.join(format!("{name}.mjs"));
        std::fs::write(&file, host).unwrap();
        lines.push(stdout_of(&format!("the {name} host"), Command::new("node").arg(&file).output().unwrap()));
    }
    assert!(lines[0].len() == 513 && !lines[0].starts_with("crypto."), "the honest host: {}", lines[0]);
    assert_eq!(lines[1], format!("crypto.rsaPrivateKeyFromPem: {RSA_PARTS}\n"), "the faulty host");
}

/// What tests/l8_crypto/secrets.lsc prints: the lengths of the released
/// secrets and of what they gave, before `ready`, and the held ones' after.
#[cfg(target_os = "linux")]
const SECRETS_OUT: &str = "32\n114\n32\n1191\n32\n64\n114\n114\n96\n64\n32\n32\n64\n114\n114\n32\n32\n32\n128\n256\nready\nscanned\n32\n114\n32\n1191\n32\n";

/// The secrets of tests/l8_crypto/secrets.lsc: RFC 7748's first X25519
/// result, RFC 8439's plaintext, RFC 6979's P-256 private key, which the
/// program loads from a JWK's base64url d, RFC 7515 A.2's RSA key, which
/// it loads from a PEM, and RFC 5903 section 8.1's P-256 ECDH shared
/// secret, so that only the engine ever writes their bytes.
#[cfg(target_os = "linux")]
fn secrets() -> [(&'static str, Vec<u8>); 5] {
    [
        ("the X25519 result", unhex("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552")),
        (
            "the opened plaintext",
            b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.".to_vec(),
        ),
        ("the loaded private key", unhex("c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721")),
        // The first 32 bytes of RFC 7515 A.2's RSA p, as its DER holds
        // them: in the held key once; in the released key, the decoded
        // PEM of each load and the signature's buffer of each load's
        // check, zeroed.
        ("the loaded RSA private key's p", unhex("e01cc410eb48a6655d54464d0aa4bb6da0b872b774a6a9d11ffe480778f0ddb7")),
        // Op 5's result, whose buffer is a secret one (compiler/lsc2/
        // lower_crypto.lsc, `Select`), so its release zeroes it.
        ("the P-256 ECDH shared secret", unhex("d6840f6b42f6edafd13116e0e12565202fef8e9ece7dce03812464d04b9442de")),
    ]
}

/// How many times each of `needles` is in the anonymous writable memory of
/// process `pid`, a child of this one that is stopped (`Stopped`), read
/// through /proc: its heap, its stacks and its other anonymous mappings. A
/// mapping past 1 GiB, which no secret's buffer needs, is not read. A range
/// of a mapping it should read that it cannot read fails the test, with
/// every such range listed, since a copy of a secret there would go
/// uncounted.
#[cfg(target_os = "linux")]
fn found_in_memory(pid: u32, needles: &[Vec<u8>]) -> Vec<usize> {
    use std::io::{Read, Seek, SeekFrom};
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap();
    let mut memory = std::fs::File::open(format!("/proc/{pid}/mem"))
        .unwrap_or_else(|e| panic!("cannot open /proc/{pid}/mem (ptrace scope?): {e}"));
    let overlap = needles.iter().map(Vec::len).max().unwrap_or(1) - 1;
    let mut counts = vec![0; needles.len()];
    let mut unread: Vec<String> = Vec::new();
    for line in maps.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let path = fields.get(5).copied().unwrap_or("");
        if !fields[1].starts_with("rw") || !(path.is_empty() || path.starts_with('[')) {
            continue;
        }
        let (start, end) = fields[0].split_once('-').unwrap();
        let (start, end) = (u64::from_str_radix(start, 16).unwrap(), u64::from_str_radix(end, 16).unwrap());
        if end - start > 1 << 30 || path == "[vvar]" || path == "[vsyscall]" {
            continue;
        }
        let mut at = start;
        while at < end {
            let length = (end - at).min(1 << 20);
            let mut chunk = vec![0; (length + overlap as u64).min(end - at) as usize];
            let read = memory.seek(SeekFrom::Start(at)).and_then(|_| memory.read_exact(&mut chunk));
            if let Err(e) = read {
                unread.push(format!("{at:x}-{:x} of `{line}`: {e}", at + chunk.len() as u64));
                at += length;
                continue;
            }
            for (needle, count) in needles.iter().zip(counts.iter_mut()) {
                *count += chunk
                    .windows(needle.len())
                    .enumerate()
                    .filter(|(offset, window)| (*offset as u64) < length && window == needle)
                    .count();
            }
            at += length;
        }
    }
    assert!(
        unread.is_empty(),
        "{} range(s) of process {pid}'s anonymous writable memory could not be read, so a secret there would go uncounted:\n{}",
        unread.len(),
        unread.join("\n")
    );
    counts
}

/// Runs `exe`, a build of tests/l8_crypto/secrets.lsc by `compiler`, and,
/// while it waits on stdin, counts each secret in its memory: once, the
/// copy it holds. A released copy that its drop did not zero, or a copy
/// that an engine left on its stack, makes two.
#[cfg(target_os = "linux")]
fn each_secret_is_held_once(compiler: &str, exe: &Path) {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::Stdio;
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{compiler}'s build: cannot run {}: {e}", exe.display()));
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut printed = String::new();
    while !printed.ends_with("ready\n") {
        if stdout.read_line(&mut printed).unwrap() == 0 {
            break;
        }
    }
    let needles: Vec<Vec<u8>> = secrets().into_iter().map(|(_, bytes)| bytes).collect();
    let counts = if printed.ends_with("ready\n") {
        let _stopped = Stopped::new(child.id());
        Some(found_in_memory(child.id(), &needles))
    } else {
        None
    };
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(b"\n");
    drop(stdin);
    stdout.read_to_string(&mut printed).unwrap();
    let status = child.wait().unwrap();
    let mut stderr = String::new();
    child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    assert!(status.success() && printed == SECRETS_OUT, "{compiler}'s build: {status}\n{printed}\n{stderr}");
    for ((name, _), count) in secrets().iter().zip(counts.unwrap()) {
        assert_eq!(
            count, 1,
            "{compiler}'s build: {name} is in memory {count} times, not once (the held copy)"
        );
    }
}

/// An X25519 result, an opened plaintext, a P-256 private key loaded
/// inside the engine, an RSA private key loaded from a PEM and a P-256 ECDH
/// shared secret are zeroed when their last reference goes, in lsc's
/// build (`@lsc.crypto.secret.drop`) and in lsc2's (its drops function,
/// compiler/lsc2/lower_crypto.lsc), and no engine leaves one on its stack:
/// read from outside the program, each is in its memory once, the copy
/// that it still holds. That includes a secret released as the receiver
/// of `hex()`, `text()` or `textLossy()`, one grown by a push, a `?.`
/// call's new or counted receiver, also as `?.text()` and `?.textLossy()`
/// share it, a `?.f`'s new base and a generator's binding,
/// read to the end, ended by a `return` and dropped at a `yield`,
/// a new interface value that holds one, passed to a `?.` call,
/// and one appended to itself or copied over itself with `setBytes`, whose
/// old buffer the call's own copy holds last
/// (tests/l8_crypto/secrets.lsc). Four X25519 results and four ECDH shared
/// secrets are also released together just before the scan
/// (`releasedTogether`), so a freed block the heap has not yet reused shows
/// one its drop left whole. lsc2's programs run on x86_64 Linux.
#[test]
#[cfg(target_os = "linux")]
fn a_released_secret_is_nowhere_in_memory() {
    let source = root().join("tests/l8_crypto/secrets.lsc");
    let dir = scratch("secrets");
    let mut builds = vec![("lsc", PathBuf::from(lsc_test_compiler::path()), dir.join("lsc"))];
    if cfg!(target_arch = "x86_64") {
        builds.push(("lsc2", shared_lsc2::lsc2().to_path_buf(), dir.join("lsc2")));
    }
    for (compiler, binary, exe) in builds {
        let built = Command::new(&binary)
            .current_dir(root())
            .args(["build", "--dev"])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        stdout_of(&format!("{compiler}'s build of tests/l8_crypto/secrets.lsc"), built);
        each_secret_is_held_once(compiler, &exe);
    }
}

/// What tests/l8_crypto/taken.lsc prints.
#[cfg(target_os = "linux")]
const TAKEN_OUT: &str = "ready\nscanned\nzeroed: true true true\n";

/// The secrets of tests/l8_crypto/taken.lsc, which it decodes from hex, so
/// that no copy of their bytes is in its executable.
#[cfg(target_os = "linux")]
fn taken_secrets() -> [(&'static str, Vec<u8>); 3] {
    [
        ("a binding's field", unhex("e1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8f9eadbccbdae9f80")),
        (
            "a `mut` parameter's field",
            unhex("9a8b7c6d5e4f30211203f4e5d6c7b8a99887766554433221100ffeeddccbbaa9"),
        ),
        ("a field of a field", unhex("c0ffee0ddba11a5ed00dfacadebeefcafef00dbaadcabba9e5e5c1a55e5feed1")),
    ]
}

/// A field taken out for a change, `mut key = x.key`, `wipe(mut key)`,
/// `now x.key = key`, is zeroed in place, in lsc's build and in lsc2's:
/// the take moves the field's reference into `key`, so the change finds
/// the buffer unique (src/codegen/moves.rs, item 3; compiler/lsc2/
/// lower_moves.lsc, item 3). lib/tls_client zeroes every key so, and a
/// change that copied the buffer zeroed the copy and left the key whole,
/// as lsc2's builds did until that was fixed. tests/l8_crypto/taken.lsc stops after
/// three such changes, of a binding's field, a `mut` parameter's and a
/// field of a field taken out of a `mut` parameter, and before the
/// binding's store-back, where a copy would leave its field holding its
/// secret and the parameters' freed buffers holding theirs: read from
/// outside the program, none of the three is in its memory.
/// lsc2's programs run on x86_64 Linux.
#[test]
#[cfg(target_os = "linux")]
fn a_field_taken_out_for_a_change_is_zeroed_in_place() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::Stdio;
    let source = root().join("tests/l8_crypto/taken.lsc");
    let dir = scratch("taken");
    let mut builds = vec![("lsc", PathBuf::from(lsc_test_compiler::path()), dir.join("lsc"))];
    if cfg!(target_arch = "x86_64") {
        builds.push(("lsc2", shared_lsc2::lsc2().to_path_buf(), dir.join("lsc2")));
    }
    let needles: Vec<Vec<u8>> = taken_secrets().into_iter().map(|(_, bytes)| bytes).collect();
    for (compiler, binary, exe) in builds {
        let built = Command::new(&binary)
            .current_dir(root())
            .args(["build", "--dev"])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        stdout_of(&format!("{compiler}'s build of tests/l8_crypto/taken.lsc"), built);
        let mut child = Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("{compiler}'s build: cannot run {}: {e}", exe.display()));
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut printed = String::new();
        while !printed.ends_with("ready\n") {
            if stdout.read_line(&mut printed).unwrap() == 0 {
                break;
            }
        }
        let counts = if printed.ends_with("ready\n") {
            let _stopped = Stopped::new(child.id());
            Some(found_in_memory(child.id(), &needles))
        } else {
            None
        };
        let mut stdin = child.stdin.take().unwrap();
        let _ = stdin.write_all(b"\n");
        drop(stdin);
        stdout.read_to_string(&mut printed).unwrap();
        let status = child.wait().unwrap();
        let mut stderr = String::new();
        child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
        assert!(
            status.success() && printed == TAKEN_OUT,
            "{compiler}'s build: {status}\n{printed}\n{stderr}"
        );
        let counts = counts.unwrap();
        let named: Vec<String> = taken_secrets()
            .iter()
            .zip(&counts)
            .map(|((name, _), count)| format!("{name}: {count}"))
            .collect();
        assert!(
            counts.iter().all(|&count| count == 0),
            "{compiler}'s build: secrets are in memory after their zeroing, so a change copied them: {}",
            named.join(", ")
        );
    }
}

/// tests/l8_crypto/wiped.lsc's secret, which it decodes from hex, so that
/// no copy of its bytes is in its executable or its JavaScript.
#[cfg(target_os = "linux")]
const WIPED_SECRET: &str = "ef50c05ee3aa16c833b11268193a811c802a9e8ba68e6ca9049a7bafa2c5011f52cc6a9f72b814a70fd70c1a040682128de3d7d8a74c2c1e87f4ed7d4ea7aa0535a0565d56086fac25effcbd74dce76fce4c5b956895f27ca18807a7ab1ee7e3";

/// Runs `command`, a build of tests/l8_crypto/wiped.lsc, and counts its
/// secret in its memory at each of its two stops, `filled` and `wiped`
/// (`found_in_memory`, the process stopped while it reads).
#[cfg(target_os = "linux")]
fn wiped_counts(what: &str, mut command: Command) -> (usize, usize) {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::Stdio;
    let needle = vec![unhex(WIPED_SECRET)];
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{what}: cannot run it: {e}"));
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut stdin = child.stdin.take().unwrap();
    let mut printed = String::new();
    let mut counts = Vec::new();
    for stop in ["filled\n", "wiped\n"] {
        while !printed.ends_with(stop) {
            if stdout.read_line(&mut printed).unwrap() == 0 {
                break;
            }
        }
        if !printed.ends_with(stop) {
            break;
        }
        let _stopped = Stopped::new(child.id());
        counts.push(found_in_memory(child.id(), &needle)[0]);
        drop(_stopped);
        let _ = stdin.write_all(b"\n");
    }
    drop(stdin);
    stdout.read_to_string(&mut printed).unwrap();
    let status = child.wait().unwrap();
    let mut stderr = String::new();
    child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    assert!(
        status.success() && printed == "filled\nwiped\n" && counts.len() == 2,
        "{what}: {status}\n{printed}\n{stderr}"
    );
    (counts[0], counts[1])
}

/// `now b.wipe()` is not optimised away when nothing reads `b` after it.
/// tests/l8_crypto/wiped.lsc fills a `Bytes` with a
/// 96-byte secret, stops (`filled`), wipes it and never reads it again,
/// and stops again (`wiped`); this test reads its memory from outside at
/// each stop, as `a_field_taken_out_for_a_change_is_zeroed_in_place`
/// does. At `filled` the secret must be there, which shows the read finds
/// it (the control); at `wiped` it must be nowhere. Built as lsc ships it
/// (`lsc build`, no `--dev`); by lsc2 with its register allocator and its
/// leaf inlining each on and off, as tests/compiler_lsc2_secrets.rs
/// builds its probes (x86_64 only); and for node, where the read is of
/// the node process: the secret's 96 bytes are past V8's 64 for a typed
/// array in its heap, so they sit in one backing store that no collection
/// moves, and `$bytesWipe`'s loop must have zeroed it there. On node this
/// shows the wipe of the runtime's array happens; it shows nothing of
/// copies the engine might make elsewhere, which docs/reference.md
/// ("Bytes", item 8.5) claims nothing for.
#[test]
#[cfg(target_os = "linux")]
fn a_wiped_value_that_nothing_reads_again_is_zeros_in_memory() {
    let source = root().join("tests/l8_crypto/wiped.lsc");
    let dir = scratch("wiped");
    let mut runs: Vec<(String, Command)> = Vec::new();
    let shipped = dir.join("lsc");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&shipped)
        .output()
        .unwrap();
    stdout_of("lsc build of tests/l8_crypto/wiped.lsc", built);
    runs.push(("lsc build".into(), Command::new(&shipped)));
    if cfg!(target_arch = "x86_64") {
        for (allocator, inline) in [(true, true), (false, true), (true, false), (false, false)] {
            let exe = dir.join(format!("lsc2-{allocator}-{inline}"));
            let mut command = Command::new(shared_lsc2::lsc2());
            command.current_dir(root());
            if !inline {
                command.args(["--inline", "off"]);
            }
            command.args(["--target", "x86_64-linux"]);
            if !allocator {
                command.args(["--regalloc", "off"]);
            }
            let what = format!("lsc2 (allocator on: {allocator}, inlining on: {inline})");
            let built = command.arg("tests/l8_crypto/wiped.lsc").arg("-o").arg(&exe).output().unwrap();
            stdout_of(&format!("{what}'s build of tests/l8_crypto/wiped.lsc"), built);
            runs.push((what, Command::new(&exe)));
        }
    }
    let script = dir.join("wiped.mjs");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .args(["build", "--target", "node", "--main"])
        .arg(&source)
        .arg("-o")
        .arg(&script)
        .output()
        .unwrap();
    stdout_of("lsc build --target node of tests/l8_crypto/wiped.lsc", built);
    let mut node = Command::new("node");
    node.arg(&script);
    runs.push(("node".into(), node));
    let mut failures = Vec::new();
    for (what, command) in runs {
        let (filled, wiped) = wiped_counts(&what, command);
        eprintln!("{what}: the secret {filled} time(s) in memory filled, {wiped} wiped");
        if filled == 0 {
            failures.push(format!("{what}: the read did not find the secret before its wipe"));
        }
        if wiped != 0 {
            failures.push(format!("{what}: the secret is in memory {wiped} time(s) after its wipe"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
