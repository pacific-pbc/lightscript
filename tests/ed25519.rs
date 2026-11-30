//! The `ed25519` namespace (docs/ed25519.md):
//! 1. the vector files against their recorded hashes;
//! 2. one LightScript program, tests/ed25519/vectors.lsc, built for native
//!    and for node (plain and under tests/golden_node.rs's poisoned
//!    prelude), on RFC 8032's, Wycheproof's, speccheck's and the private
//!    implementation's vectors: the outputs match line for line, and each
//!    line is the vector's verdict;
//! 3. a generated differential test of mixed-order keys and signatures;
//! 4. 1,000 random cases, tests/ed25519/random.lsc, on native and node,
//!    against what Monocypher printed for them;
//! 5. the checker's refusals, and a hidden module that warns about nothing;
//! 6. a library build's `node:crypto`, taken at load.
//!
//! tests/ed25519/reference.rs, a third Ed25519 written from RFC 8032,
//! builds the generated cases and checks each expected verdict. Each build
//! is the lsc under test's `lsc build --dev`. The checks that read the Rust
//! lsc's IR (which programs link the unit, and the key's zeroing drop), the
//! probes of the unit as the Rust lsc compiled it (its stack, its wipe and
//! ctgrind), and the refusals of a node export and of the freestanding
//! build went with the Rust lsc's sources.
#[path = "crdt/json.rs"]
#[allow(dead_code)]
mod json;
#[path = "ed25519/reference.rs"]
mod reference;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

use reference::{from_hex, to_hex};

/// Each vector file and its sha256, as `tests/ed25519/README.md` records
/// them.
const VECTOR_FILES: [(&str, &str); 6] = [
    ("rfc8032-section-7.1.txt", "0717d570f83753773c492e9157bb1407754bf16e3cf9b8be317b2f7c71b42d67"),
    ("wycheproof-ed25519_test.json", "ea80ffebac085e21cb9d3e903e7fa2b448d96702da5b31f061d0b83b430b74b3"),
    ("wycheproof-LICENSE", "58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd"),
    ("speccheck-cases.json", "08e47a36d9aead288664930505584f353fff113ab854f2800db1e4f5b3540450"),
    ("speccheck-LICENSE", "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4"),
    ("foundry-sig-vectors.json", "0dc5a377ff758f53e363a6af9ae0030b73cd0a7f49db055bea18b53fefbfc138"),
];

/// speccheck's README row for ed25519-dalek's `verify_strict`, which
/// `ed25519.verify` gives (docs/ed25519.md, "Verification", item 3): only
/// case 3 passes. Cases 4 and 5 pass a cofactored equation, so upstream
/// Monocypher would accept them.
const SPECCHECK_ROW: [bool; 12] =
    [false, false, false, true, false, false, false, false, false, false, false, false];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn vectors() -> PathBuf {
    root().join("tests/ed25519")
}

fn sha256(bytes: &[u8]) -> String {
    sha256::hex(&sha256::digest(bytes))
}

/// The vector files are the ones tests/ed25519/README.md pins.
#[test]
fn vector_files_match_their_recorded_hashes() {
    let readme = std::fs::read_to_string(vectors().join("README.md")).unwrap();
    for (file, expected) in VECTOR_FILES {
        let bytes = std::fs::read(vectors().join(file)).unwrap();
        assert_eq!(sha256(&bytes), expected, "tests/ed25519/{file} changed");
        assert!(
            readme.contains(&format!("| `{file}` | `{expected}` |")),
            "tests/ed25519/README.md does not record {file} as {expected}"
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

fn verify_case(name: &str, public: &str, message: &str, signature: &str, verdict: bool) -> Case {
    Case {
        input: format!("verify {name} {public} {message} {signature}"),
        expect: format!("{name} verify {verdict}"),
    }
}

/// A key from `seed` must give `public`, sign `message` as `signature`,
/// verify it, agree with `ed25519.publicKey(seed)`, and leave the seed as
/// it was (tests/ed25519/vectors.lsc).
fn sign_case(name: &str, seed: &str, message: &str, public: &str, signature: &str) -> Case {
    Case {
        input: format!("sign {name} {seed} {message}"),
        expect: format!("{name} sign {public} {signature} true {public} true"),
    }
}

fn read(file: &str) -> String {
    std::fs::read_to_string(vectors().join(file)).unwrap()
}

/// RFC 8032, section 7.1, read from the RFC's own text: each block's hex
/// lines under SECRET KEY, PUBLIC KEY, MESSAGE and SIGNATURE.
fn rfc8032() -> Vec<Case> {
    let text = read("rfc8032-section-7.1.txt");
    let mut cases = Vec::new();
    for block in text.split("-----TEST ").skip(1) {
        let name = format!("rfc8032/TEST-{}", block.lines().next().unwrap().trim());
        let mut fields: Vec<(String, String)> = Vec::new();
        for line in block.lines().skip(1) {
            let line = line.trim();
            if let Some(label) = line.strip_suffix(':') {
                fields.push((label.to_string(), String::new()));
            } else if !line.is_empty()
                && line.chars().all(|c| c.is_ascii_hexdigit())
                && let Some((label, hex)) = fields.last_mut()
                && label.as_str() != "ALGORITHM"
            {
                hex.push_str(line);
            }
        }
        let field = |prefix: &str| {
            let (label, hex) = fields.iter().find(|(label, _)| label.starts_with(prefix)).unwrap();
            (label.clone(), hex.clone())
        };
        let (_, seed) = field("SECRET KEY");
        let (_, public) = field("PUBLIC KEY");
        let (label, message) = field("MESSAGE");
        let (_, signature) = field("SIGNATURE");
        let length: usize = label.split(['(', ' ']).nth(3).unwrap().parse().unwrap();
        assert_eq!((seed.len(), public.len(), signature.len()), (64, 64, 128), "{name}");
        assert_eq!(message.len(), 2 * length, "{name}: {label}");
        let seed_bytes: [u8; 32] = from_hex(&seed).try_into().unwrap();
        assert_eq!(to_hex(&reference::public_key(&seed_bytes)), public, "reference.rs, {name}");
        assert_eq!(
            to_hex(&reference::sign(&seed_bytes, &from_hex(&message))),
            signature,
            "reference.rs, {name}"
        );
        cases.push(sign_case(&name, &seed, &message, &public, &signature));
        cases.push(verify_case(&format!("{name}/verify"), &public, &message, &signature, true));
    }
    assert_eq!(cases.len(), 10, "RFC 8032, section 7.1, has 5 vectors");
    cases
}

/// Wycheproof's `ed25519_test.json`: "valid" is true, "invalid" false.
/// An "acceptable" case is one either verdict is right for, and the test
/// holds `ed25519.verify` to the one docs/ed25519.md gives: a key of small
/// order is refused (8 cases), and a key of mixed order is taken when the
/// cofactorless equation holds (21).
fn wycheproof() -> Vec<Case> {
    let root = json::parse(&read("wycheproof-ed25519_test.json")).unwrap();
    let mut cases = Vec::new();
    for group in root.field("testGroups").list() {
        let public = group.field("publicKey").field("pk").str();
        for test in group.field("tests").list() {
            let name = format!("wycheproof/{}", test.field("tcId").uint());
            let flags: Vec<&str> = test.field("flags").list().iter().map(|flag| flag.str()).collect();
            let verdict = match (test.field("result").str(), flags.as_slice()) {
                ("valid", _) => true,
                ("invalid", _) => false,
                ("acceptable", ["SmallOrderPublicKey"]) => false,
                ("acceptable", ["MixedOrderPublicKey"]) => true,
                (other, _) => panic!("{name}: result {other}, flags {flags:?}"),
            };
            cases.push(verify_case(&name, public, test.field("msg").str(), test.field("sig").str(), verdict));
        }
    }
    assert_eq!(cases.len(), root.field("numberOfTests").uint() as usize);
    assert_eq!(cases.len(), 210);
    cases
}

/// speccheck's `cases.json`, with `SPECCHECK_ROW`'s verdicts.
fn speccheck() -> Vec<Case> {
    let root = json::parse(&read("speccheck-cases.json")).unwrap();
    let cases: Vec<Case> = root
        .list()
        .iter()
        .zip(SPECCHECK_ROW)
        .enumerate()
        .map(|(i, (case, verdict))| {
            verify_case(
                &format!("speccheck/{i}"),
                case.field("pub_key").str(),
                case.field("message").str(),
                case.field("signature").str(),
                verdict,
            )
        })
        .collect();
    assert_eq!((root.list().len(), cases.len()), (12, 12));
    cases
}

/// The private implementation's `sig-vectors.json`: each positive case signed and verified,
/// each negative case refused.
fn foundry() -> Vec<Case> {
    let root = json::parse(&read("foundry-sig-vectors.json")).unwrap();
    let mut cases = Vec::new();
    let positive = root.field("positive").list();
    for case in positive {
        let name = format!("foundry/positive/{}", case.field("name").str());
        let (seed, message) = (case.field("seed_hex").str(), case.field("message_hex").str());
        let (public, signature) = (case.field("public_key_hex").str(), case.field("signature_hex").str());
        cases.push(sign_case(&name, seed, message, public, signature));
        cases.push(verify_case(&format!("{name}/verify"), public, message, signature, true));
    }
    let negative = root.field("negative").list();
    for case in negative {
        cases.push(verify_case(
            &format!("foundry/negative/{}", case.field("name").str()),
            case.field("public_key_hex").str(),
            case.field("message_hex").str(),
            case.field("signature_hex").str(),
            false,
        ));
    }
    assert_eq!((positive.len(), negative.len()), (7, 14));
    cases
}

/// Every verify case's expected verdict is also reference.rs's.
fn agree_with_reference(cases: &[Case]) {
    for case in cases {
        let fields: Vec<&str> = case.input.split(' ').collect();
        if fields[0] != "verify" {
            continue;
        }
        let verdict =
            reference::verify_strict(&from_hex(fields[2]), &from_hex(fields[3]), &from_hex(fields[4]));
        assert_eq!(
            case.expect,
            format!("{} verify {verdict}", fields[1]),
            "reference.rs disagrees with the vector's verdict"
        );
    }
}

// ---------------------------------------------------------------------
// Building and running the vectors program.

const PROGRAM: &str = include_str!("ed25519/vectors.lsc");
const PLACEHOLDER: &str = "\"@CASES@\"";

/// The vectors program with `cases` in its `caseText`.
fn vectors_program(cases: &[Case]) -> String {
    assert_eq!(PROGRAM.matches(PLACEHOLDER).count(), 1);
    let lines: Vec<&str> = cases.iter().map(|case| case.input.as_str()).collect();
    PROGRAM.replace(PLACEHOLDER, &format!("\"{}\"", lines.join("\\n")))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("ed25519")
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

/// The node build of `source`, a program whose `main` runs.
fn node_script(name: &str, source: &str) -> PathBuf {
    build(name, source, &["--target", "node", "--main"], "program.mjs")
}

/// The node build, run plain and then under tests/golden_node.rs's
/// poisoned prelude; both runs must print the same.
fn run_node(name: &str, source: &str) -> String {
    let script = node_script(name, source);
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
/// marker, as `tests/clock_mono.rs` does.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{ED25519_POISON}\n{after}")).unwrap();
    out
}

/// More probes, for the Ed25519 runs only: a host that patches
/// `Object.prototype` after the runtime loads. Items 1 and 2 come
/// from a code review.
/// 1. `format`: node 22 and 24 read a missing `format` from an ordinary
///    object, so `createPublicKey(privateKeyObject)` took the key for a
///    JWK and exported the private key.
/// 2. `d` and `x`: their JWK export sets each member with `[[Set]]`, so a
///    setter here receives it. The `d` setter throws, since its value is
///    the seed; the `x` accessor keeps nothing and reads as the all-zero
///    public key, which would swap `key.publicKey()`.
/// 3. `padding`, `saltLength`, `dsaEncoding` and node 26's `context`: node
///    reads them from `sign`'s and `verify`'s key argument, and a
///    `KeyObject`'s chain ends at `Object.prototype`. The
///    first three, not of their types, made both throw; a `context` gave
///    node 26 another signature. The runtime now passes the key in a
///    null-prototype `{ key }`.
const ED25519_POISON: &str = r#"
Object.prototype.format = "jwk";
Object.defineProperty(Object.prototype, "d", {
  __proto__: null,
  set: function (value) {
    throw new Error("poisoned: Object.prototype.d setter: node:crypto exported the private key as a JWK");
  },
  configurable: true,
});
Object.defineProperty(Object.prototype, "x", {
  __proto__: null,
  get: function () {
    return "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
  },
  set: function (value) {},
  configurable: true,
});
Object.prototype.padding = "poisoned";
Object.prototype.saltLength = "poisoned";
Object.prototype.dsaEncoding = "poisoned";
Object.prototype.context = process.getBuiltinModule("node:buffer").Buffer.from([1, 2, 3]);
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
    eprintln!("{name}: {} lines, native and node agree with every verdict", cases.len());
}

#[test]
fn rfc8032_wycheproof_speccheck_and_foundry_vectors_agree_on_native_and_node() {
    let mut cases = rfc8032();
    cases.extend(wycheproof());
    cases.extend(speccheck());
    cases.extend(foundry());
    agree_with_reference(&cases);
    run_vectors("vectors", &cases);
}

// ---------------------------------------------------------------------
// The differential test.

/// splitmix64, so that a failure names a case that reproduces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.next() as u8)
    }
}

/// Random messages, signed by a key A = [a]B + T and with R = [r]B + T',
/// for torsion points T and T' (reference.rs `torsion`), as the review
/// asked: S = r + k a, so [S]B - [k]A = R - T' - [k]T. The cofactored
/// equation always holds; the cofactorless one, `ed25519.verify`'s, only
/// when T' = -[k]T. Of each eight cases, by `i % 8`:
/// 1. 0: T = T' = 0, an ordinary signature;
/// 2. 1 and 5: T is not 0, and R is drawn again until T' = -[k]T, so both
///    equations hold for a mixed-order A and R;
/// 3. 3 and 7: S + 1, which fails both;
/// 4. 2, 4 and 6: T and T' at random, which mostly pass only the cofactored
///    equation.
#[test]
fn mixed_order_keys_and_signatures_agree_on_native_and_node() {
    let torsion = reference::torsion();
    let mut eight = [0u8; 32];
    eight[0] = 8;
    assert!(torsion[1].times(&eight).equals(reference::Point::identity()));
    let mut four = [0u8; 32];
    four[0] = 4;
    assert!(!torsion[1].times(&four).equals(reference::Point::identity()), "T has order 8");
    let mut one = [0u8; 32];
    one[0] = 1;
    let mut rng = Rng(0xed25519);
    let (mut cases, mut plain, mut mixed_accepted, mut only_cofactored, mut neither) =
        (Vec::new(), 0, 0, 0, 0);
    for i in 0..64 {
        let (a, _) = reference::expand(&rng.bytes::<32>());
        let t = match i % 8 {
            0 => 0,
            1 | 5 => 1 + (rng.next() % 7) as usize,
            _ => (rng.next() % 8) as usize,
        };
        let public = reference::base().times(&a).add(torsion[t]).encode();
        let message: Vec<u8> = (0..rng.next() % 80).map(|_| rng.next() as u8).collect();
        let (t_r, signature) = loop {
            let r = reference::reduce(&rng.bytes::<64>());
            let t_r = if i % 8 == 0 { 0 } else { (rng.next() % 8) as usize };
            let big_r = reference::base().times(&r).add(torsion[t_r]).encode();
            let k = reference::challenge(&big_r, &public, &message);
            let mut s = reference::mul_add(&k, &a, &r);
            if i % 4 == 3 {
                s = reference::mul_add(&one, &one, &s);
            }
            let signature = [&big_r[..], &s[..]].concat();
            if !matches!(i % 8, 1 | 5) || reference::verify_strict(&public, &message, &signature) {
                break (t_r, signature);
            }
        };
        let strict = reference::verify_strict(&public, &message, &signature);
        let cofactored = reference::verify_cofactored(&public, &message, &signature);
        assert_eq!(cofactored, i % 4 != 3, "case {i}: the cofactored equation");
        match (strict, cofactored) {
            (true, _) if t == 0 && t_r == 0 => plain += 1,
            (true, _) => mixed_accepted += 1,
            (false, true) => only_cofactored += 1,
            (false, false) => neither += 1,
        }
        let name = format!("differential/{i}/T{t}/R{t_r}");
        cases.push(verify_case(&name, &to_hex(&public), &to_hex(&message), &to_hex(&signature), strict));
    }
    eprintln!(
        "differential: {} cases; {plain} ordinary, {mixed_accepted} with a torsion part pass both equations, \
         {only_cofactored} pass only the cofactored one, {neither} pass neither",
        cases.len()
    );
    assert!(plain >= 8 && mixed_accepted >= 16 && only_cofactored > 0 && neither == 16);
    run_vectors("differential", &cases);
}

// ---------------------------------------------------------------------
// The random cases.

/// The sha256 of what tests/ed25519/random.lsc printed with Monocypher
/// 4.0.3 on native, before runtime/ed25519.lsc replaced it: `lsc run` at
/// main 381656a6, on a build host (x86_64 Linux), Oct 12 2026.
const MONOCYPHER_RANDOM: &str = "9c4d4eae33a0a8c5d2f9da6c08680059d9f1e30d7a068c07c3044fc28eeefb07";

/// tests/ed25519/random.lsc's 1,000 cases print the same on native, on node
/// (`node:crypto`), and as Monocypher printed them; each signature
/// verifies, and each of its four changes is refused.
#[test]
fn random_cases_print_as_monocypher_and_node_print_them() {
    let source = read("random.lsc");
    let native = run_native("random", &source);
    let node = run_node("random", &source);
    assert_eq!(native.lines().count(), 1000, "random: native prints a line a case");
    assert!(native == node, "random: native and node differ");
    assert!(native.lines().all(|line| line.ends_with(" 10000")), "random: a verdict differs");
    assert_eq!(sha256(native.as_bytes()), MONOCYPHER_RANDOM, "random: native differs from Monocypher");
}

// ---------------------------------------------------------------------
// The checker.

/// `lsc check --dev` of `source` in a scratch folder named for `what`: its
/// standard error where it refuses the program, else null.
fn check_refusal(what: &str, source: &str) -> Option<String> {
    let dir = scratch(&what.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["check", "--dev", "main.lsc"])
        .output()
        .unwrap();
    (!out.status.success()).then(|| String::from_utf8_lossy(&out.stderr).into_owned())
}

fn refused(what: &str, source: &str) -> String {
    check_refusal(what, source).unwrap_or_else(|| panic!("{what} was accepted:\n{source}"))
}

/// `body`, indented under a key `k` that the program makes first.
fn with_key(body: &str) -> String {
    format!(
        "fn main[log]():\n  made = ed25519.key(Bytes.withCapacity(0))\n  if made:\n    | is Ed25519Error: \
         print(made.message)\n    | else:\n      k = made\n      {body}\n"
    )
}

/// An `Ed25519Key` is a handle: no `==`, no hash or map key, no text form,
/// no fields, no struct literal and no method but `publicKey` and `sign`.
/// The engines and any other `ed25519.x` are refused outside the hidden
/// module, and a program cannot take the name.
#[test]
fn the_checker_refuses_every_other_use_of_a_key() {
    let cases: Vec<(&str, String, &str)> = vec![
        ("`==` on keys", with_key("print(k == k)"), "cannot compare values of type `Ed25519Key`"),
        ("printing a key", with_key("print(k)"), "cannot print a value of type `Ed25519Key`"),
        ("a key in a string", with_key("print(\"key \" + k)"), "expected `str`, found `Ed25519Key`"),
        ("a key's text", with_key("print(k.text())"), "`text` is not a method of an `Ed25519Key`"),
        ("a key's export", with_key("print(k.export())"), "`export` is not a method of an `Ed25519Key`"),
        ("a key's field", with_key("print(k.seed)"), "has no fields"),
        ("a key as a map key", with_key("mut m = Map<Ed25519Key, int>()"), "a map key must fit `Key`"),
        (
            "a struct literal",
            "fn main[log]():\n  print(Ed25519Key(seed: Bytes.withCapacity(0)).publicKey())\n".to_string(),
            "`Ed25519Key` is a handle, not a struct",
        ),
        (
            "a call of the type's name",
            "fn main[log]():\n  print(Ed25519Key().publicKey())\n".to_string(),
            "unknown function `Ed25519Key`",
        ),
        (
            "an engine",
            "fn main[log]():\n  print(ed25519.engineVerify(Bytes.withCapacity(0), Bytes.withCapacity(0), \
             Bytes.withCapacity(0)))\n"
                .to_string(),
            "`ed25519.engineVerify` is not defined",
        ),
        (
            "an unknown function",
            "fn main[log]():\n  print(ed25519.sign(Bytes.withCapacity(0)))\n".to_string(),
            "`ed25519.sign` is not defined",
        ),
        (
            "a function named ed25519",
            "fn ed25519() -> int:\n  1\n\nfn main[log]():\n  print(ed25519())\n".to_string(),
            "`ed25519` is a built-in name, so your `fn ed25519` cannot take it",
        ),
    ];
    let mut wrong = Vec::new();
    for (what, source, needle) in &cases {
        let message = refused(what, source);
        eprintln!("{what}: {message}");
        if !message.contains(needle) {
            wrong.push(format!("{what}: {message:?} does not say {needle:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The three names are the language's, as `camera_names_are_reserved`
/// checks for the camera types (src/check/camera.rs): no struct, alias,
/// function or type parameter of a program takes `Ed25519Key` or
/// `Ed25519Error`, and no item of the root module takes `ed25519`, the
/// namespace's name, which names no type. Another module's item of any of the three names is refused by
/// `modules::builtin`.
#[test]
fn ed25519_names_are_reserved() {
    let mut cases: Vec<(String, String)> = Vec::new();
    for name in ["Ed25519Key", "Ed25519Error"] {
        for kind in ["struct", "type", "fn"] {
            let item = match kind {
                "struct" => format!("struct {name} {{}}\n"),
                "type" => format!("type {name} = int\n"),
                _ => format!("fn {name}(): pass\n"),
            };
            cases.push((
                format!("{item}fn main(): pass\n"),
                format!("`{name}` is a built-in name, so your `{kind} {name}`"),
            ));
        }
        cases.push((
            format!("struct Box<{name}> {{}}\nfn main(): pass\n"),
            "cannot name a type parameter".to_string(),
        ));
    }
    for (kind, item) in [
        ("struct", "struct ed25519 {}\n"),
        ("type", "type ed25519 = int\n"),
        ("fn", "fn ed25519(): pass\n"),
        ("interface", "interface ed25519:\n  fn size(self) -> int\n"),
        ("service", "service ed25519:\n  fn get() -> int:\n    1\n"),
    ] {
        cases.push((
            format!("{item}fn main(): pass\n"),
            format!("`ed25519` is a built-in name, so your `{kind} ed25519`"),
        ));
    }
    let mut wrong = Vec::new();
    for (i, (source, needle)) in cases.iter().enumerate() {
        match check_refusal(&format!("reserved-{i}"), source) {
            None => wrong.push(format!("accepted:\n{source}")),
            Some(message) if !message.contains(needle.as_str()) => {
                wrong.push(format!("{source}: {message:?} does not say {needle:?}"))
            }
            Some(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A program that uses every part of the namespace checks with no warning:
/// the hidden module's positions are its own lines, so a warning there
/// would point at no line of the user's (compiler/lsc2/carried/ed25519.lsc).
#[test]
fn the_hidden_module_checks_with_no_warning() {
    let source = "fn main[log]():\n  seed = Bytes.withCapacity(0)\n  made = ed25519.key(seed)\n  if made:\n    | is \
                  Ed25519Error: print(made.message)\n    | else: print(ed25519.verify(made.publicKey(), seed, \
                  made.sign(seed)))\n  print(ed25519.publicKey(seed) is Ed25519Error)\n";
    let file = scratch("warnings").join("main.lsc");
    std::fs::write(&file, source).unwrap();
    let out = Command::new(lsc_test_compiler::path()).args(["check", "--dev"]).arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "", "lsc check warned");
}

/// A library that signs RFC 8032's TEST 1 (empty message) and verifies it.
const LIBRARY: &str = "pub fn signed(seed_hex: str) -> str:
  seed = Bytes.fromHex(seed_hex) ?: Bytes.withCapacity(0)
  empty = Bytes.withCapacity(0)
  made = ed25519.key(seed)
  let out = \"\"
  if made:
    | is Ed25519Error: now out = made.message
    | else:
      signature = made.sign(empty)
      now out = made.publicKey().hex() + \" \" + signature.hex()
      if ed25519.verify(made.publicKey(), empty, signature): now out = out + \" valid\"
  out
";

/// A library build has no `node:` import, so that it loads in a browser.
/// On node it takes `node:crypto` from `process.getBuiltinModule` at load;
/// on a host with no `process`, as in a browser, or one whose
/// `getBuiltinModule` throws for `node:crypto`, it still loads, and
/// a call throws with a message (docs/ed25519.md, "On node").
#[test]
fn a_library_build_takes_node_crypto_at_load_and_throws_without_it() {
    let library = build("library", LIBRARY, &["--target", "node"], "lib.mjs");
    let js = std::fs::read_to_string(&library).unwrap();
    assert!(!js.contains("from \"node:crypto\""), "a library build imports node:crypto");
    assert!(js.contains("getBuiltinModule"), "a library build does not take node:crypto at load");
    let dir = scratch("library");
    let call = "let line;\ntry {\n  line = m.signed(\"9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60\");\n} \
                catch (e) {\n  line = \"threw: \" + e.message;\n}\nwrite(line + \"\\n\");\n";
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
    eprintln!("{}", lines.join(""));
    assert_eq!(
        lines[0],
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a \
         e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b \
         valid\n"
    );
    for line in &lines[1..] {
        assert!(line.starts_with("threw: ") && line.contains("no node:crypto"), "{line}");
    }
}

// ---------------------------------------------------------------------
// Speed (docs/ed25519.md, "Speed"): `cargo test --test ed25519 -- --ignored
// --nocapture signs_and_verifies_per_second`.

const SPEED: &str = "fn main[clock, log]():
  seed = Bytes.fromHex(\"9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60\") ?: Bytes.withCapacity(0)
  message = seed.slice(0, 32) ?: seed
  made = ed25519.key(seed)
  if made:
    | is Ed25519Error: print(made.message)
    | else:
      public_key = made.publicKey()
      let signature = made.sign(message)
      let rounds = 0
      start = clock.monoNs()
      while rounds < 2000:
        now signature = made.sign(message)
        now rounds = rounds + 1
      signed = clock.monoNs()
      let valid = 0
      now rounds = 0
      while rounds < 2000:
        if ed25519.verify(public_key, message, signature): now valid = valid.add(1, saturate)
        now rounds = rounds + 1
      verified = clock.monoNs()
      print((signed - start).text())
      print((verified - signed).text())
      print(valid.text())
";

#[test]
#[ignore]
fn signs_and_verifies_per_second() {
    let script = node_script("speed", SPEED);
    let node = stdout_of("speed on node", Command::new("node").arg(&script).output().unwrap());
    let version = stdout_of("node --version", Command::new("node").arg("--version").output().unwrap());
    eprintln!("node {}", version.trim());
    for (target, out) in [("native", run_native("speed", SPEED)), ("node", node)] {
        let numbers: Vec<f64> = out.lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(numbers[2], 2000.0, "{target}: every signature verifies");
        eprintln!(
            "{target}: {:.0} signs and {:.0} verifies a second (2,000 of each, 32-byte message)",
            2000.0 / (numbers[0] / 1e9),
            2000.0 / (numbers[1] / 1e9)
        );
    }
}
