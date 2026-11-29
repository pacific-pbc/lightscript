//! The pure LightScript TLS package, lib/tls (docs/l8-tls.md). Part 1 is
//! X25519 (RFC 7748), since part 3a a wrapper of the builtin
//! `crypto.x25519`, whose runtime unit tests/l8_crypto.rs checks; part 2
//! is HKDF (RFC 5869) and the key schedule (RFC 8446 section 7) on
//! lib/sha256; part 6a RSA signature checks on lib/bigint, and part 6b
//! ECDSA on P-256 and P-384 behind the one `verify` that also takes RSA
//! and Ed25519. The test programs run natively and on node, plain and
//! under tests/golden_node.rs's poisoned prelude. The key schedule's
//! functions that handle a secret are checked for no select in the node
//! module that lsc and lsc2 write; their check in the code clang
//! made of the Rust lsc's IR went with its sources.
//! RSA and ECDSA run on Wycheproof's vectors,
//! vendored in tests/l8_tls/, and on RFC 8448's CertificateVerify through
//! test-only entries.
#[path = "support/comments.rs"]
mod comments;
#[path = "support/js_control.rs"]
#[allow(dead_code)]
mod js_control;
#[path = "crdt/json.rs"]
#[allow(dead_code)]
mod json;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// A scratch directory for one test.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-tls")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so each test package is copied
/// out of its library, its relative dependency paths are pointed at the
/// libraries, and it is locked there, as tests/l7_sha1_base64.rs does.
fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = scratch(name);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root.join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

/// The script under the poisoned prelude, and then the gate that lets node
/// 26's own `diffieHellman`, which lib/tls/x25519.lsc reaches through
/// `crypto.x25519`, write a key's slot (tests/l8_crypto/node-key-gate.js).
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    const NODE_KEY_GATE: &str = include_str!("l8_crypto/node-key-gate.js");
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{NODE_KEY_GATE}\n{after}", poison_prelude()))
        .unwrap();
    out
}

/// Runs the package in `directory` natively, then builds it for node and
/// runs it plain and poisoned. Every run must succeed, and node's standard
/// output must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "."]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

/// X25519, through lib/tls's wrapper: RFC 7748 section 5.2's two vectors
/// and its iterated vector after 1 and 1,000 rounds, section 6.1's
/// Diffie-Hellman example, a u-coordinate of p + 9, the small-order points
/// 0 and 1, which are errors since part 3a, and inputs of the wrong
/// length. The key schedule: RFC 5869 appendix A.1 to A.3, the
/// longest HKDF-Expand (8160 bytes) and two traffic keys from OpenSSL 3,
/// and RFC 8448 section 3's secrets, keys, IVs and both Finished messages.
/// RSA: the key policy and the strict DER of `tls.rsaPublicKey`, each
/// refusal with its reason, and `tls.verifyRsa` around one good signature.
#[test]
fn tls_vectors_on_native_and_node() {
    let directory = workspace(
        "tls",
        include_str!("../lib/tls/tests/package.lsc"),
        include_str!("../lib/tls/tests/main.lsc"),
        &[("..", "lib/tls"), ("../../sha256", "lib/sha256"), ("../../bigint", "lib/bigint")],
    );
    assert_eq!(
        same_on_native_and_node(&directory),
        "x25519 cases passed\nkey schedule cases passed\nrsa cases passed\nroots cases passed\n"
    );
}

/// A program that uses lsc/tls as the 2026-11 release shipped it (parts 1
/// and 2), with no grant: `tls.x25519` and `tls.nextTrafficSecret`.
const NO_GRANT_MAIN: &str = r#"import tls

fn main[log]():
  k = Bytes.fromHex("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4") ?: Bytes.withCapacity(0)
  u = Bytes.fromHex("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c") ?: Bytes.withCapacity(0)
  out = tls.x25519(k, u)
  if out is tls.X25519Error: _ <= log.out(out.message) else: _ <= log.out(out.hex())
  secret = Bytes.fromHex("9e40646ce79a7f9dc05af8889bce6552875afa0b06df0087f792ebb7c17504a5") ?: Bytes.withCapacity(0)
  _ <= log.out(tls.nextTrafficSecret(secret).hex())
"#;

/// lsc/tls declares no capability, as it did when parts 1 and 2 shipped
/// in the 2026-11 release, so a program that depends on it with no grant
/// still locks, builds and runs (the lead's ruling 5: no existing program
/// may break). The TLS client, which draws its keys with `random`, is the
/// package lsc/tls_client (docs/l8-tls.md, part 4, "Review, round 3").
/// The wants are RFC 7748 section 5.2's first vector and lib/tls/tests'
/// next secret from OpenSSL 3.
#[test]
fn lsc_tls_still_needs_no_grant() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("lib/tls/package.lsc")).unwrap();
    assert!(manifest.contains("capabilities: []"), "lib/tls declares a capability: {manifest}");
    let directory = workspace(
        "no-grant",
        "Package(\n  name: \"lsc/tls_no_grant\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"tls\", path: \"../tls\")]\n)\n",
        NO_GRANT_MAIN,
        &[("../tls", "lib/tls")],
    );
    let lock = std::fs::read_to_string(directory.join("package.lock")).unwrap();
    let entry = lock.split("\nlsc/tls path ").nth(1).expect("the lock lists lsc/tls");
    assert!(entry.lines().nth(2) == Some("  caps   -"), "{lock}");
    assert_eq!(
        same_on_native_and_node(&directory),
        "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552\n\
         fcdfcc72725aaee48bf64e4fd8b749cdbdbab39d90da0b26e2245ca6ea167207\n"
    );
}

/// A library's package module: its `.lsc` files other than package.lsc
/// and `skip`, each with its path, in name order, as src/sources.rs's
/// `lsc_files` reads them.
fn package_files(library: &str, skip: &[&str]) -> Vec<(String, String)> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(library);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|e| e == "lsc") && !file.ends_with("package.lsc"))
        .filter(|file| !skip.iter().any(|name| file.ends_with(name)))
        .collect();
    files.sort();
    files
        .iter()
        .map(|file| {
            let name = format!("{library}/{}", file.file_name().unwrap().to_str().unwrap());
            (name, std::fs::read_to_string(file).unwrap())
        })
        .collect()
}

/// The text of a library's package module: `package_files` joined.
fn package_text(library: &str, skip: &[&str]) -> String {
    package_files(library, skip).into_iter().map(|(_, text)| text).collect()
}

/// The key schedule's program: its handshake, application and traffic
/// secrets and its Finished data, through lib/tls.
const KEY_SCHEDULE_NATIVE_ENTRY: &str = "import tls

fn main[log]() -> null | tls.KeyScheduleError:
  mut k = Bytes.withCapacity(32)
  while k.length() < 32:
    now k.push(uint8(7))
  handshake = tls.handshakeSecrets(k, k)!
  app = tls.appSecrets(handshake.master, k)!
  keys = tls.trafficKeys(tls.nextTrafficSecret(app.client), 16)!
  _ <= log.out(tls.finishedData(handshake.client, keys.key)!.hex())
  null
";

/// The functions of lib/tls/keyschedule.lsc, and of the built-in SHA-256
/// that lib/sha256 calls (compiler/lsc2/carried/hash.lsc), that handle a secret (a key, a
/// traffic secret, or a block that holds one), each with code of its own.
/// Each one's branches depend only on public lengths and counts. The check
/// covers each function's own code, not the code it calls: `compress256`
/// reads no block, since it takes `words256`'s sixteen words and makes the
/// message schedule from them itself, so that the check holds the schedule
/// and the rounds.
const KEY_SCHEDULE_FUNCTIONS: [&str; 8] = [
    "lsc-builtin::hash::compress256",
    "tls::hkdfExtract",
    "tls::deriveSecret",
    "tls::handshakeSecrets",
    "tls::appSecrets",
    "tls::trafficKeys",
    "tls::finishedData",
    "tls::nextTrafficSecret",
];

// ---------------------------------------------------------------------
// The key schedule on node. docs/l8-tls.md ("On node") makes no
// constant-time claim for node, where an `int` is a BigInt and the JIT
// decides the machine code. But the code generator must not add a branch
// or a select on a secret of its own: until the fix both node targets
// lowered each fast `shiftRight` to `(x === 0 ? x : x >>> n)`, a select on
// the shifted value, in every round of `compress256`. So the functions of
// `KEY_SCHEDULE_FUNCTIONS`, as lsc and lsc2 build them for node, hold no
// select (a conditional operator, a call of a helper of
// tests/support/js_control.rs's `SELECTING_HELPERS`, or a call of one of
// its `MODE_HELPERS` under a mode that picks by value, as a `saturate` or
// `checked` shift, power or sum), and no branch beyond
// the public ones `NODE_KEY_SCHEDULE_BRANCHES` names. The runtime's bit
// helpers pick by no value;
// tests/node_bits_parity.rs, which checked them, went with the Rust lsc's
// sources.

/// The most branches each function of `KEY_SCHEDULE_FUNCTIONS` may hold in
/// its node code, each on a public value:
/// 1. `compress256`: its loop of four passes of 16 rounds (`while`), the
///    `if` that makes the next 16 schedule words after each pass but the
///    last, and the `??` of each of the 16 round constants' reads from the
///    public table: 18, each on a public counter.
/// 2. `handshakeSecrets`, `appSecrets`, `trafficKeys` and `finishedData`:
///    the `if` that passes up `checkHash`'s or `checkKeyLength`'s error,
///    which reads a public length.
/// 3. The others: none.
const NODE_KEY_SCHEDULE_BRANCHES: [(&str, usize); 8] = [
    ("lsc-builtin::hash::compress256", 18),
    ("tls::hkdfExtract", 0),
    ("tls::deriveSecret", 0),
    ("tls::handshakeSecrets", 1),
    ("tls::appSecrets", 1),
    ("tls::trafficKeys", 1),
    ("tls::finishedData", 1),
    ("tls::nextTrafficSecret", 0),
];

/// The node module's name of `function`, a linked name in which lib/tls's
/// package is `tls`, as src/jsgen.rs's `js_name` and compiler/lsc2's node
/// target write it: lib/tls is the package `lsc/tls` in a build, and
/// `::` is `_m`, `/` `_s`, `-` `_h`, `.` `_d` and `_` `__`.
fn js_function_name(function: &str) -> String {
    let linked = match function.strip_prefix("tls::") {
        Some(rest) => format!("lsc/tls::{rest}"),
        None => function.to_string(),
    };
    let mut out = String::from("$f_");
    let mut chars = linked.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_ascii_alphanumeric() => out.push(c),
            '_' => out.push_str("__"),
            '.' => out.push_str("_d"),
            ':' if chars.next_if_eq(&':').is_some() => out.push_str("_m"),
            '/' => out.push_str("_s"),
            '-' => out.push_str("_h"),
            other => panic!("{function}: no node name for `{other}`"),
        }
    }
    out
}

/// Checks the node module `js`, which `compiler` built: each function of
/// `budgets` is in it, holds no select, and holds at most its number of
/// branches.
fn check_node_no_select(js: &str, budgets: &[(&str, usize)], compiler: &str) -> Result<(), String> {
    for &(function, most) in budgets {
        let name = js_function_name(function);
        let Some(code) = js_control::js_function(js, &name) else {
            return Err(format!("{compiler}: no `function {name}(` for {function} in the node module"));
        };
        let controls =
            js_control::js_controls(code, &js_control::SELECTING_HELPERS, &js_control::MODE_HELPERS);
        let kinds = |select: bool| -> Vec<&str> {
            controls.iter().filter(|c| c.is_select() == select).map(|c| c.kind.as_str()).collect()
        };
        let (selects, branches) = (kinds(true), kinds(false));
        if !selects.is_empty() {
            return Err(format!("{compiler}: {function} has a select ({}):\n{code}", selects.join(" ")));
        }
        if branches.len() > most {
            return Err(format!(
                "{compiler}: {function} has {} branches, over its budget of {most} ({}):\n{code}",
                branches.len(),
                branches.join(" ")
            ));
        }
    }
    Ok(())
}

/// The key schedule as both compilers build it for node, through
/// `KEY_SCHEDULE_NATIVE_ENTRY`, on lib/tls, lib/sha256 and the built-in
/// SHA-256 and HMAC: every function of
/// `KEY_SCHEDULE_FUNCTIONS` has code of its own, no select and no branch
/// beyond `NODE_KEY_SCHEDULE_BRANCHES`. lsc2's module must also be lsc's,
/// byte for byte, as tests/compiler_lsc2_n13.rs holds for tests/programs.
#[test]
fn the_node_key_schedule_has_no_select() {
    let listed: Vec<&str> = NODE_KEY_SCHEDULE_BRANCHES.iter().map(|&(function, _)| function).collect();
    assert_eq!(listed, KEY_SCHEDULE_FUNCTIONS, "NODE_KEY_SCHEDULE_BRANCHES lists KEY_SCHEDULE_FUNCTIONS");
    let directory = workspace(
        "ct-node",
        "Package(\n  name: \"lsc/tls_ct_node\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"tls\", path: \"../tls\")]\n)\n",
        KEY_SCHEDULE_NATIVE_ENTRY,
        &[("../tls", "lib/tls")],
    );
    let by_lsc = directory.join("lsc.mjs");
    succeeded(invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", by_lsc.to_str().unwrap()],
    ));
    let lsc_js = std::fs::read_to_string(&by_lsc).unwrap();
    check_node_no_select(&lsc_js, &NODE_KEY_SCHEDULE_BRANCHES, "lsc").unwrap_or_else(|e| panic!("{e}"));
    let by_lsc2 = directory.join("lsc2.mjs");
    succeeded(
        Command::new(shared_lsc2::lsc2())
            .current_dir(&directory)
            .args(["--target", "node", "--main", ".", "-o"])
            .arg(&by_lsc2)
            .output()
            .unwrap(),
    );
    let lsc2_js = std::fs::read_to_string(&by_lsc2).unwrap();
    check_node_no_select(&lsc2_js, &NODE_KEY_SCHEDULE_BRANCHES, "lsc2").unwrap_or_else(|e| panic!("{e}"));
    // The modules differ only in the source map each names on its last line.
    let body = |js: &str| js.rsplit_once("\n//# sourceMappingURL=").map_or(js, |(body, _)| body).to_string();
    assert!(body(&lsc_js) == body(&lsc2_js), "lsc2's node module of the key schedule is not lsc's");
}

/// The negative controls of the node check: the shift that was removed,
/// `(x === 0 ? x : x >>> n)`, in a function's code as the node targets
/// wrote it before, a call of a clamp, an unspaced `?` before a clamp, a
/// call of each width-rounding helper (written by hand: the generators
/// emit none), and a `saturate` or `checked` shift, power and sum as
/// compiler/lsc2/js_gen.lsc writes them, each fail it; the same three
/// under `wrap` (and the sum with no mode) pass it. (Its control of a
/// compression whose Ch picks by an `if`, which the Rust lsc's library
/// linked, went with its sources.)
#[test]
fn the_node_check_finds_a_select() {
    let old_shift = "\nfunction $f_sha2_mcompress256($v_e) {\n  \
                     let $v_e6 = ((($v_e === 0 ? $v_e : $v_e >>> 6) | (($v_e << 26) >>> 0)) >>> 0);\n  \
                     return \"a ? b\" + $v_e6;\n}\n";
    let error = check_node_no_select(old_shift, &[("sha2::compress256", 0)], "lsc")
        .expect_err("the node check passed the old shift's select");
    assert!(error.starts_with("lsc: sha2::compress256 has a select (?):"), "{error}");
    let helper = "\nfunction $f_sha2_mcompress256($v_e) {\n  return $clampHi($v_e, 255);\n}\n";
    let error = check_node_no_select(helper, &[("sha2::compress256", 0)], "lsc")
        .expect_err("the node check passed a call of `$clampHi`");
    assert!(error.starts_with("lsc: sha2::compress256 has a select ($clampHi):"), "{error}");
    // An unspaced `?` whose next byte starts a helper call: the
    // scanner once stepped over the `$` with the `?` and missed `$clamp`.
    let unspaced = "\nfunction $f_sha2_mcompress256($v_e) {\n  return $v_e?$clamp($v_e, 0, 9):0;\n}\n";
    let error = check_node_no_select(unspaced, &[("sha2::compress256", 0)], "lsc")
        .expect_err("the node check passed an unspaced select");
    assert!(error.starts_with("lsc: sha2::compress256 has a select (? $clamp):"), "{error}");
    // The width rounding of a `checked` or `saturate` bit operation.
    for helper in ["$roundInt", "$satInt", "$checkedInt"] {
        let code = format!(
            "\nfunction $f_sha2_mcompress256($v_e) {{\n  return {helper}($v_e, 32, false, true);\n}}\n"
        );
        let error = check_node_no_select(&code, &[("sha2::compress256", 0)], "lsc")
            .expect_err("the node check passed a rounding helper");
        assert!(error.starts_with(&format!("lsc: sha2::compress256 has a select ({helper}):")), "{error}");
    }
    // A shift, power or sum with an overflow mode, in the form js_gen.lsc
    // writes each (`$shiftLeft`, `$intPow`, `$listSumInt`): a select under
    // `saturate` or `checked`, none under `wrap` or the sum's no mode.
    let body = |call: &str| format!("\nfunction $f_sha2_mcompress256($v_e) {{\n  return {call};\n}}\n");
    for (call, helper) in [
        ("$shiftLeft($v_e, 3, 32, false, \"saturate\", true)", "$shiftLeft"),
        ("$shiftLeft($v_e, 3, 32, false, \"checked\", true)", "$shiftLeft"),
        ("$intPow($v_e, 2n, 64, true, \"saturate\", false)", "$intPow"),
        ("$intPow($v_e, 2n, 64, true, \"checked\", false)", "$intPow"),
        ("$listSumInt($v_e, 32, false, \"saturate\", true)", "$listSumInt"),
        ("$listSumInt($v_e, 32, false, \"checked\", true)", "$listSumInt"),
    ] {
        let error = check_node_no_select(&body(call), &[("sha2::compress256", 0)], "lsc")
            .expect_err("the node check passed a moded helper that picks");
        assert!(
            error.starts_with(&format!("lsc: sha2::compress256 has a select ({helper}):")),
            "{call}: {error}"
        );
    }
    for call in [
        "$shiftLeft($v_e, 3, 32, false, \"wrap\", true)",
        "$intPow($v_e, 2n, 64, true, \"wrap\", false)",
        "$listSumInt($v_e, 32, false, \"wrap\", true)",
        "$listSumInt($v_e, 32, false, \"\", true)",
    ] {
        check_node_no_select(&body(call), &[("sha2::compress256", 0)], "lsc")
            .unwrap_or_else(|e| panic!("{call}: {e}"));
    }
    // A `do` loop and a `for await (` loop are branches,
    // which the scanner once did not count. A `do` loop is one branch, by
    // its trailing `while`'s condition, which is not counted again.
    let looped = |code: &str| format!("\nfunction $f_sha2_mcompress256($v_e) {{\n{code}\n}}\n");
    for (code, kind, condition) in [
        ("  do {\n    $v_e = $v_e - 1;\n  } while ($v_e > 0);", "do", "$v_e > 0"),
        ("  for await (const $v_x of $v_e) {\n    $v_e = $v_x;\n  }", "for", "const $v_x of $v_e"),
    ] {
        let js = looped(code);
        let error = check_node_no_select(&js, &[("sha2::compress256", 0)], "lsc")
            .expect_err("the node check passed a loop over its budget");
        assert!(
            error.starts_with(&format!(
                "lsc: sha2::compress256 has 1 branches, over its budget of 0 ({kind}):"
            )),
            "{code}: {error}"
        );
        check_node_no_select(&js, &[("sha2::compress256", 1)], "lsc")
            .unwrap_or_else(|e| panic!("{code}: {e}"));
        let function = js_control::js_function(&js, "$f_sha2_mcompress256").unwrap();
        let controls =
            js_control::js_controls(function, &js_control::SELECTING_HELPERS, &js_control::MODE_HELPERS);
        let found: Vec<(&str, &str)> =
            controls.iter().map(|c| (c.kind.as_str(), c.condition.as_str())).collect();
        assert_eq!(found, [(kind, condition)], "{code}");
    }
}

// ---------------------------------------------------------------------
// RSA (part 6a): lib/tls/rsa.lsc on lib/bigint.

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The files of tests/l8_tls/ that come from elsewhere, and their sha256,
/// as tests/l8_tls/README.md records them.
const RSA_VECTOR_FILES: [(&str, &str); 11] = [
    ("wycheproof-LICENSE", "58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd"),
    (
        "wycheproof-rsa_pss_2048_sha256_mgf1_32_test.json",
        "7f6efafc160f4816b96cbf1c12188a31051d7e3f001e27505d9edb5f2a0e325c",
    ),
    (
        "wycheproof-rsa_signature_2048_sha256_test.json",
        "94a917b01ff50fb874cfc05bf29b4af44868d944a6558201cf18380da93fb393",
    ),
    (
        "wycheproof-rsa_signature_2048_sha384_test.json",
        "c571c105d261c0ff588a2888a529f152563fb3b77894b7620d4e4f8f934f2c1d",
    ),
    (
        "wycheproof-rsa_signature_2048_sha512_test.json",
        "16ea24b039905d054bdb6004f5fd179374e150b7b6d73a7ba654b6d00eab12ef",
    ),
    (
        "wycheproof-rsa_signature_3072_sha256_test.json",
        "0f5f18cabfaad3e2792e82f7e9882f8999049b456714de924b8a5e202f61ca43",
    ),
    (
        "wycheproof-rsa_signature_3072_sha384_test.json",
        "73499ee649d8fb703b3f0f455fa36f7682fde677c590a736958ebce05ab27dae",
    ),
    (
        "wycheproof-rsa_signature_3072_sha512_test.json",
        "09aa3336fdb7be216180ce944ca7b2a052e1de38c210435c19506327d4a36ebd",
    ),
    (
        "wycheproof-rsa_signature_4096_sha256_test.json",
        "957aca128e30bd02c8982f8ca482d6521d16683f4bbc3f193cdfd4c8f04bc667",
    ),
    (
        "wycheproof-rsa_signature_4096_sha384_test.json",
        "bc26f16b9fc9a90628864d3d1111ef48a4bd00b9d4870bfab88ff326e309e073",
    ),
    (
        "wycheproof-rsa_signature_4096_sha512_test.json",
        "9d6e67b1eb0d7040db411835238efd20e9302399a258bdff82de3f38e0f2855a",
    ),
];

fn rsa_read(file: &str) -> String {
    std::fs::read_to_string(root().join("tests/l8_tls").join(file)).unwrap()
}

/// The vector files are the ones tests/l8_tls/README.md pins.
#[test]
fn rsa_vector_files_match_their_recorded_hashes() {
    let readme = rsa_read("README.md");
    for (file, expected) in RSA_VECTOR_FILES {
        let bytes = std::fs::read(root().join("tests/l8_tls").join(file)).unwrap();
        let actual = sha256::hex(&sha256::digest(&bytes));
        assert_eq!(actual, expected, "tests/l8_tls/{file} changed");
        assert!(
            readme.contains(&format!("| `{file}` | `{expected}` |")),
            "tests/l8_tls/README.md does not record {file} as {expected}"
        );
    }
}

/// One Wycheproof case: its line for tests/l8_tls/rsa_vectors.lsc, the
/// line that program must print, and its class (the file, the result and
/// the flags).
struct RsaCase {
    input: String,
    expect: String,
    class: String,
    valid: bool,
}

/// Every case of the vendored files, with the TLS SignatureScheme that
/// names its group's padding and hash. "valid" must verify and "invalid"
/// must not. The one "acceptable" case of each PKCS#1 file, MissingNull,
/// must not either: lib/tls/rsa.lsc encodes the DigestInfo with its NULL
/// and compares, so a signature of the form without the NULL fails.
fn rsa_cases() -> Vec<RsaCase> {
    let mut cases = Vec::new();
    for (file, _) in RSA_VECTOR_FILES.iter().filter(|(file, _)| file.ends_with(".json")) {
        let vectors = json::parse(&rsa_read(file)).unwrap();
        let base = file.trim_start_matches("wycheproof-").trim_end_matches("_test.json");
        let mut count = 0;
        for group in vectors.field("testGroups").list() {
            let scheme = if base.starts_with("rsa_pss_") {
                let parameters =
                    (group.field("sha").str(), group.field("mgfSha").str(), group.field("sLen").uint());
                assert_eq!(parameters, ("SHA-256", "SHA-256", 32), "{file}");
                "0804"
            } else {
                match group.field("sha").str() {
                    "SHA-256" => "0401",
                    "SHA-384" => "0501",
                    "SHA-512" => "0601",
                    other => panic!("{file}: hash {other}"),
                }
            };
            let key = group.field("publicKeyDer").str();
            for test in group.field("tests").list() {
                let name = format!("{base}/{}", test.field("tcId").uint());
                let flags: Vec<&str> = test.field("flags").list().iter().map(|flag| flag.str()).collect();
                let result = test.field("result").str();
                let valid = match result {
                    "valid" => true,
                    "invalid" => false,
                    "acceptable" => {
                        assert_eq!(flags, ["MissingNull"], "{name}");
                        false
                    }
                    other => panic!("{name}: result {other}"),
                };
                let hex = |field: &str| match test.field(field).str() {
                    "" => "-".to_string(),
                    hex => hex.to_string(),
                };
                cases.push(RsaCase {
                    input: format!("{name} {scheme} {key} {} {}", hex("msg"), hex("sig")),
                    expect: format!("{name} {valid}"),
                    class: format!("{base} {result} {}", flags.join(",")),
                    valid,
                });
                count += 1;
            }
        }
        assert_eq!(count, vectors.field("numberOfTests").uint() as usize, "{file}");
    }
    assert_eq!(cases.len(), 2438);
    cases
}

const PLACEHOLDER: &str = "\"@CASES@\"";

/// A package whose program, tests/l8_tls/rsa_vectors.lsc, runs `cases`
/// through lib/tls, and the output it must print.
fn rsa_vectors_workspace(name: &str, cases: &[&RsaCase]) -> (PathBuf, String) {
    let program = include_str!("l8_tls/rsa_vectors.lsc");
    assert_eq!(program.matches(PLACEHOLDER).count(), 1);
    let lines: Vec<&str> = cases.iter().map(|case| case.input.as_str()).collect();
    let source = program.replace(PLACEHOLDER, &format!("\"{}\"", lines.join("\\n")));
    let manifest = "Package(
  name: \"lsc/tls_rsa_vectors\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"tls\", path: \"../tls\")]
)
";
    let directory = workspace(name, manifest, &source, &[("../tls", "lib/tls")]);
    (directory, cases.iter().map(|case| format!("{}\n", case.expect)).collect())
}

/// `got` is `want`, line for line, or the first lines that differ.
fn same_lines(got: &str, want: &str) {
    let wrong: Vec<String> = got
        .lines()
        .zip(want.lines())
        .filter(|(got, want)| got != want)
        .take(10)
        .map(|(got, want)| format!("got {got}, want {want}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(got.lines().count(), want.lines().count(), "the number of lines");
}

/// All 2,438 Wycheproof cases, natively.
#[test]
fn rsa_wycheproof_vectors_natively() {
    let cases = rsa_cases();
    let all: Vec<&RsaCase> = cases.iter().collect();
    let (directory, want) = rsa_vectors_workspace("rsa-all", &all);
    same_lines(&succeeded(invoke(&directory, &["run", "--dev", "."])), &want);
}

/// The first case of each class, and every valid case: 232 of them.
fn rsa_subset(cases: &[RsaCase]) -> Vec<&RsaCase> {
    let mut classes = HashSet::new();
    let subset: Vec<&RsaCase> =
        cases.iter().filter(|case| classes.insert(case.class.clone()) || case.valid).collect();
    assert_eq!(subset.len(), 232);
    subset
}

/// node runs RSA about 90 times slower than native (docs/l8-tls.md, "Part
/// 6a"), so node, plain and poisoned, takes `rsa_subset`. Native runs it
/// too, and the outputs must match.
#[test]
fn rsa_wycheproof_vectors_on_native_and_node() {
    let cases = rsa_cases();
    let (directory, want) = rsa_vectors_workspace("rsa-node", &rsa_subset(&cases));
    same_lines(&same_on_native_and_node(&directory), &want);
}

/// lsc2 builds the vectors program on lib/tls and lib/bigint as `lsc build`
/// does, x25519.lsc's `crypto` engines among them (docs/l8-tls.md, part
/// 3a). Its programs run on x86_64 Linux, where the build must give
/// `rsa_subset`'s verdicts too.
#[test]
fn lsc2_builds_the_rsa_vectors_program() {
    let cases = rsa_cases();
    let (directory, want) = rsa_vectors_workspace("rsa-lsc2", &rsa_subset(&cases));
    let out = directory.join("vectors-lsc2");
    let built =
        Command::new(shared_lsc2::lsc2()).current_dir(root()).arg(&directory).arg("-o").arg(&out).output();
    succeeded(built.unwrap());
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        same_lines(&succeeded(Command::new(&out).output().unwrap()), &want);
    } else {
        eprintln!("not running lsc2's build: its programs run on x86_64 Linux");
    }
}

/// A copy of lib/tls with the test-only file `file` added, its
/// dependencies pointed at lib/, and locked. lib/tls itself never has the
/// file.
fn tls_copy_with(name: &str, file: &str, text: &str) -> PathBuf {
    tls_copy(name, &[(file, text)])
}

/// A copy of lib/tls with the test-only `files` added, its dependencies
/// pointed at lib/, and locked.
fn tls_copy(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let copy = scratch(name);
    let source = root().join("lib/tls");
    for entry in std::fs::read_dir(&source).unwrap() {
        let path = entry.unwrap().path();
        let file_name = path.file_name().unwrap().to_str().unwrap().to_string();
        if path.extension().is_some_and(|e| e == "lsc") && file_name != "package.lsc" {
            std::fs::copy(&path, copy.join(&file_name)).unwrap();
        }
    }
    for (file, text) in files {
        std::fs::write(copy.join(file), text).unwrap();
    }
    let mut manifest = include_str!("../lib/tls/package.lsc").to_string();
    for library in ["sha256", "bigint"] {
        let absolute = root().join("lib").join(library);
        manifest = manifest
            .replace(&format!("path: \"../{library}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(copy.join("package.lsc"), manifest).unwrap();
    succeeded(invoke(&copy, &["pkg", "lock", "."]));
    copy
}

/// A package whose program is `source`, which imports `tls` from `copy`,
/// a copy of lib/tls that `tls_copy_with` made.
fn entry_workspace(name: &str, source: &str, copy: &Path) -> PathBuf {
    let manifest = format!(
        "Package(
  name: \"lsc/tls_{}\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [Dep(name: \"tls\", path: \"../tls\")]
)
",
        name.replace('-', "_")
    );
    workspace(name, &manifest, source, &[("../tls", copy.to_str().unwrap())])
}

/// RFC 8448 section 3's CertificateVerify (rsa_pss_rsae_sha256 by an
/// RSA-1024 key) and the certificate's own signature, which lib/tls's
/// public functions refuse for the key's size. The program runs on a copy
/// of lib/tls with tests/l8_tls/rsa_test_entry.lsc added; lib/tls itself
/// never has that file.
#[test]
fn rfc8448_certificate_verify_through_the_test_entry() {
    let copy =
        tls_copy_with("rsa-rfc8448-tls", "rsa_test_entry.lsc", include_str!("l8_tls/rsa_test_entry.lsc"));
    let directory = entry_workspace("rsa-rfc8448", include_str!("l8_tls/rsa_rfc8448.lsc"), &copy);
    assert_eq!(
        same_on_native_and_node(&directory),
        "tls.rsaPublicKey refuses the key: 42, RSA key: the modulus has 1024 bits: 2048 to 4096 are allowed
the test entry reads a 1024-bit key, 128 bytes
CertificateVerify, scheme 0804: true
with one bit flipped: false
through tls.verifyRsa: false
the certificate signs itself: true
"
    );
}

/// lib/tls keeps the 2048-bit floor: the one call of each `...Within`
/// function passes `rsaMinBits()`, which is 2048, and the test entry's
/// names appear nowhere in it.
#[test]
fn lib_tls_has_no_way_below_2048_bits() {
    let text = package_text("lib/tls", &[]);
    assert!(text.contains("\nfn rsaMinBits() -> int:\n  2048\n"));
    for function in ["rsaPublicKeyWithin(", "rsaVerifyWithin("] {
        let calls: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| line.contains(function) && !line.starts_with("fn ") && !comments::is_comment(line))
            .collect();
        assert_eq!(calls.len(), 1, "{function}: {calls:?}");
        assert!(calls[0].ends_with(", rsaMinBits())"), "{function}: {}", calls[0]);
    }
    for name in ["rsaPublicKey1024", "verifyRsa1024", "rsa_test_entry"] {
        assert!(!text.contains(name), "lib/tls names {name}");
    }
}

// ---------------------------------------------------------------------
// Signatures (part 6b): lib/tls/signature.lsc's `verify`, the one check
// that parts 4 and 5 call, with ECDSA on P-256 and P-384
// (lib/tls/ecdsa.lsc), Ed25519 through the built-in `ed25519.verify`, and
// RSA (lib/tls/rsa.lsc). `verify` is not `pub`, so the programs run on a
// copy of lib/tls with tests/l8_tls/verify_test_entry.lsc added.

/// The ECDSA files of tests/l8_tls/ and their sha256, as
/// tests/l8_tls/README.md records them. Their LICENSE is
/// `wycheproof-LICENSE`, which `RSA_VECTOR_FILES` checks.
const ECDSA_VECTOR_FILES: [(&str, &str); 2] = [
    (
        "wycheproof-ecdsa_secp256r1_sha256_test.json",
        "182db4f3e230f6f9fa9f800d2a614dede30284b8e8438bbfe1171905402e9332",
    ),
    (
        "wycheproof-ecdsa_secp384r1_sha384_test.json",
        "8a5b3ae1760975143414811f13588c24d951d9d8c904195087ba327591dfe9cc",
    ),
];

/// The ECDSA vector files are the ones tests/l8_tls/README.md pins.
#[test]
fn ecdsa_vector_files_match_their_recorded_hashes() {
    let readme = rsa_read("README.md");
    for (file, expected) in ECDSA_VECTOR_FILES {
        let bytes = std::fs::read(root().join("tests/l8_tls").join(file)).unwrap();
        let actual = sha256::hex(&sha256::digest(&bytes));
        assert_eq!(actual, expected, "tests/l8_tls/{file} changed");
        assert!(
            readme.contains(&format!("| `{file}` | `{expected}` |")),
            "tests/l8_tls/README.md does not record {file} as {expected}"
        );
    }
}

/// One case for tests/l8_tls/verify_vectors.lsc: its input line, the line
/// that program must print, and its class (the file, the result and the
/// flags).
struct VerifyCase {
    input: String,
    expect: String,
    class: String,
}

/// A case whose verdict is `valid`: it must verify, and any other case
/// must fail with bad_certificate (42), the alert `verify` gives for a key
/// of the right kind that is not DER or not on the curve, and for a
/// signature that does not verify.
fn verify_case(
    name: &str,
    scheme: &str,
    key: &str,
    message: &str,
    signature: &str,
    valid: bool,
    class: String,
) -> VerifyCase {
    let hex = |field: &str| if field.is_empty() { "-".to_string() } else { field.to_string() };
    VerifyCase {
        input: format!("{name} {scheme} {key} {} {}", hex(message), hex(signature)),
        expect: format!("{name} {}", if valid { "ok" } else { "42" }),
        class,
    }
}

/// Every case of the two Wycheproof ECDSA files (DER signatures): 484 on
/// P-256 with SHA-256, as 0x0403, and 504 on P-384 with SHA-384, as
/// 0x0503. Neither file has an "acceptable" case.
fn ecdsa_cases() -> Vec<VerifyCase> {
    let mut cases = Vec::new();
    for (file, _) in ECDSA_VECTOR_FILES {
        let vectors = json::parse(&rsa_read(file)).unwrap();
        let base = file.trim_start_matches("wycheproof-").trim_end_matches("_test.json");
        let (scheme, curve, sha) = if base.contains("secp256r1") {
            ("0403", "secp256r1", "SHA-256")
        } else {
            ("0503", "secp384r1", "SHA-384")
        };
        assert_eq!(vectors.field("schema").str(), "ecdsa_verify_schema_v1.json", "{file}");
        let mut count = 0;
        for group in vectors.field("testGroups").list() {
            assert_eq!(group.field("sha").str(), sha, "{file}");
            assert_eq!(group.field("publicKey").field("curve").str(), curve, "{file}");
            let key = group.field("publicKeyDer").str();
            for test in group.field("tests").list() {
                let name = format!("{base}/{}", test.field("tcId").uint());
                let flags: Vec<&str> = test.field("flags").list().iter().map(|flag| flag.str()).collect();
                let result = test.field("result").str();
                let valid = match result {
                    "valid" => true,
                    "invalid" => false,
                    other => panic!("{name}: result {other}"),
                };
                let class = format!("{base} {result} {}", flags.join(","));
                cases.push(verify_case(
                    &name,
                    scheme,
                    key,
                    test.field("msg").str(),
                    test.field("sig").str(),
                    valid,
                    class,
                ));
                count += 1;
            }
        }
        assert_eq!(count, vectors.field("numberOfTests").uint() as usize, "{file}");
    }
    assert_eq!(cases.len(), 988);
    cases
}

/// Wycheproof's Ed25519 file, which tests/ed25519/README.md pins, as
/// 0x0807 with each group's SubjectPublicKeyInfo: 210 cases. Of the
/// "acceptable" ones, a key of small order is refused and a key of mixed
/// order taken, as tests/ed25519.rs holds `ed25519.verify` to.
fn ed25519_cases() -> Vec<VerifyCase> {
    let text = std::fs::read_to_string(root().join("tests/ed25519/wycheproof-ed25519_test.json")).unwrap();
    let vectors = json::parse(&text).unwrap();
    let mut cases = Vec::new();
    for group in vectors.field("testGroups").list() {
        let key = group.field("publicKeyDer").str();
        for test in group.field("tests").list() {
            let name = format!("ed25519/{}", test.field("tcId").uint());
            let flags: Vec<&str> = test.field("flags").list().iter().map(|flag| flag.str()).collect();
            let result = test.field("result").str();
            let valid = match (result, flags.as_slice()) {
                ("valid", _) => true,
                ("invalid", _) => false,
                ("acceptable", ["SmallOrderPublicKey"]) => false,
                ("acceptable", ["MixedOrderPublicKey"]) => true,
                (other, _) => panic!("{name}: result {other}, flags {flags:?}"),
            };
            let class = format!("ed25519 {result} {}", flags.join(","));
            cases.push(verify_case(
                &name,
                "0807",
                key,
                test.field("msg").str(),
                test.field("sig").str(),
                valid,
                class,
            ));
        }
    }
    assert_eq!(cases.len(), 210);
    cases
}

/// The RSA cases of `rsa_cases`, through `verify`: a valid one verifies,
/// and every other one, MissingNull too, is bad_certificate (42).
fn rsa_verify_cases() -> Vec<VerifyCase> {
    rsa_cases()
        .into_iter()
        .map(|case| {
            let name = case.input.split(' ').next().unwrap().to_string();
            VerifyCase {
                expect: format!("{name} {}", if case.valid { "ok" } else { "42" }),
                input: case.input,
                class: case.class,
            }
        })
        .collect()
}

/// The first case of each class.
fn first_of_each_class(cases: &[VerifyCase]) -> Vec<&VerifyCase> {
    let mut classes = HashSet::new();
    cases.iter().filter(|case| classes.insert(case.class.clone())).collect()
}

/// A package whose program, tests/l8_tls/verify_vectors.lsc, runs `cases`
/// through `verify`, and the output it must print.
fn verify_vectors_workspace(name: &str, cases: &[&VerifyCase]) -> (PathBuf, String) {
    let program = include_str!("l8_tls/verify_vectors.lsc");
    assert_eq!(program.matches(PLACEHOLDER).count(), 1);
    let lines: Vec<&str> = cases.iter().map(|case| case.input.as_str()).collect();
    let source = program.replace(PLACEHOLDER, &format!("\"{}\"", lines.join("\\n")));
    let copy = tls_copy(
        &format!("{name}-tls"),
        &[("verify_test_entry.lsc", include_str!("l8_tls/verify_test_entry.lsc"))],
    );
    let directory = entry_workspace(name, &source, &copy);
    (directory, cases.iter().map(|case| format!("{}\n", case.expect)).collect())
}

/// Every ECDSA and Ed25519 case, and the first RSA case of each class
/// (`rsa_wycheproof_vectors_natively` runs every RSA case through
/// `tls.verifyRsa`), natively.
#[test]
fn verify_vectors_natively() {
    let ecdsa = ecdsa_cases();
    let ed25519 = ed25519_cases();
    let rsa = rsa_verify_cases();
    let mut cases: Vec<&VerifyCase> = ecdsa.iter().chain(ed25519.iter()).collect();
    cases.extend(first_of_each_class(&rsa));
    let (directory, want) = verify_vectors_workspace("verify-all", &cases);
    same_lines(&succeeded(invoke(&directory, &["run", "--dev", "."])), &want);
}

/// The first case of each class of each file: 171 cases. ECDSA takes
/// about 0.2 s a check on P-256 and 0.5 s on P-384 on node
/// (docs/l8-tls.md, "Part 6b"), so node, plain and poisoned, takes these.
/// Native runs them too, and the outputs must match.
fn verify_subset<'a>(
    ecdsa: &'a [VerifyCase],
    ed25519: &'a [VerifyCase],
    rsa: &'a [VerifyCase],
) -> Vec<&'a VerifyCase> {
    let mut subset = first_of_each_class(ecdsa);
    subset.extend(first_of_each_class(ed25519));
    subset.extend(first_of_each_class(rsa));
    assert_eq!(subset.len(), 171);
    subset
}

#[test]
fn verify_vectors_on_native_and_node() {
    let (ecdsa, ed25519, rsa) = (ecdsa_cases(), ed25519_cases(), rsa_verify_cases());
    let (directory, want) = verify_vectors_workspace("verify-node", &verify_subset(&ecdsa, &ed25519, &rsa));
    same_lines(&same_on_native_and_node(&directory), &want);
}

/// RSA keys whose moduli have an odd number of bits, from
/// Nov 5 2026: a Python script made
/// them (`git show 1e66f9c7:tests/l8_tls/rsa_odd_moduli.py`; the repo
/// keeps no Python tooling, tests/l8_tls/README.md), since OpenSSL rounds
/// an odd size down and no Wycheproof file has one. 2049, 2057, 3073 and
/// 4089 bits run `rsaPssSha256`'s emLen = k - 1 branch, where an encoding with a
/// nonzero byte in front must be refused; 2047, 4097 and 4103 bits are
/// outside the policy (42).
fn rsa_odd_cases() -> Vec<VerifyCase> {
    let read = |file: &str| std::fs::read_to_string(root().join("tests/l8_tls").join(file)).unwrap();
    let (inputs, expects) = (read("rsa_odd_moduli.cases"), read("rsa_odd_moduli.expect"));
    let cases: Vec<VerifyCase> = inputs
        .lines()
        .zip(expects.lines())
        .map(|(input, expect)| {
            let name = input.split(' ').next().unwrap();
            assert_eq!(expect.split(' ').next(), Some(name), "rsa_odd_moduli.expect is in the same order");
            VerifyCase { input: input.to_string(), expect: expect.to_string(), class: format!("odd {name}") }
        })
        .collect();
    assert_eq!((cases.len(), inputs.lines().count(), expects.lines().count()), (20, 20, 20));
    let topbyte = cases.iter().filter(|case| case.expect.contains("/pss-topbyte 42")).count();
    assert_eq!(topbyte, 4, "an encoding with a byte in front, for each emLen = k - 1 key");
    cases
}

#[test]
fn rsa_odd_moduli_on_native_and_node() {
    let cases = rsa_odd_cases();
    let (directory, want) = verify_vectors_workspace("verify-odd", &cases.iter().collect::<Vec<_>>());
    same_lines(&same_on_native_and_node(&directory), &want);
}

/// lsc2 builds the vectors program on the copy of lib/tls, lib/bigint and
/// lib/sha256 as `lsc build` does. Its programs run on x86_64 Linux, where
/// the build must give the subset's verdicts too.
#[test]
fn lsc2_builds_the_verify_vectors_program() {
    let (ecdsa, ed25519, rsa) = (ecdsa_cases(), ed25519_cases(), rsa_verify_cases());
    let (directory, want) = verify_vectors_workspace("verify-lsc2", &verify_subset(&ecdsa, &ed25519, &rsa));
    let out = directory.join("vectors-lsc2");
    let built =
        Command::new(shared_lsc2::lsc2()).current_dir(root()).arg(&directory).arg("-o").arg(&out).output();
    succeeded(built.unwrap());
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        same_lines(&succeeded(Command::new(&out).output().unwrap()), &want);
    } else {
        eprintln!("not running lsc2's build: its programs run on x86_64 Linux");
    }
}

/// RFC 8448 section 6's CertificateVerify, ecdsa_secp256r1_sha256 over the
/// transcript of the trace's messages, and the trace certificate's own
/// ecdsa-with-SHA256 signature.
#[test]
fn rfc8448_ecdsa_certificate_verify() {
    let copy = tls_copy_with(
        "ecdsa-rfc8448-tls",
        "verify_test_entry.lsc",
        include_str!("l8_tls/verify_test_entry.lsc"),
    );
    let directory = entry_workspace("ecdsa-rfc8448", include_str!("l8_tls/ecdsa_rfc8448.lsc"), &copy);
    assert_eq!(
        same_on_native_and_node(&directory),
        "transcript 859eaf14bd760766c74a398668367bc3a32687ce5a598b4383726ab82a911e26
CertificateVerify, scheme 1027: verifies
with one bit flipped: 42, the ECDSA signature does not verify
as ecdsa_secp384r1_sha384: 43, signature algorithm 0x0503 needs a P-384 key, not a P-256
the certificate signs itself: verifies
"
    );
}

/// tests/l8_tls/verify_cases.lsc: which key each scheme takes, each
/// refusal's alert and reason, the strict DER of ECDSA keys and
/// signatures, the point checks, Ed25519 keys and RSA through `verify`,
/// and ECDSA with a hash other than the key's curve's, which a
/// certificate's signature takes and `verify` refuses (decision 17).
#[test]
fn verify_cases_on_native_and_node() {
    let copy = tls_copy_with(
        "verify-cases-tls",
        "verify_test_entry.lsc",
        include_str!("l8_tls/verify_test_entry.lsc"),
    );
    let directory = entry_workspace("verify-cases", include_str!("l8_tls/verify_cases.lsc"), &copy);
    assert_eq!(
        same_on_native_and_node(&directory),
        concat!(
            "scheme cases passed\nkey cases passed\nsignature cases passed\ned25519 cases passed\n",
            "rsa cases passed\ncrossed cases passed\n"
        )
    );
}

/// `verify` stays inside lsc/tls: it is not `pub`, and lib/tls names no
/// test entry. Parts 4 and 5 call it; nothing in lib/tls skips it.
#[test]
fn lib_tls_keeps_verify_inside() {
    let signature = std::fs::read_to_string(root().join("lib/tls/signature.lsc")).unwrap();
    // `lsc fmt` puts each parameter on a line of its own.
    let signature = signature.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(signature.contains(
        " fn verify( spki: Bytes algorithm: int in 0..65535 message: Bytes signature: Bytes ) -> null | TlsError: "
    ));
    assert!(!signature.contains("pub fn verify("));
    let text = package_text("lib/tls", &[]);
    for name in ["verifyForTests", "verifyCertificateSignatureForTests", "verify_test_entry"] {
        assert!(!text.contains(name), "lib/tls names {name}");
    }
}

/// Times `verify` on one valid ECDSA signature of each curve, natively
/// with the default stack and with `--stack 16_mib`, and on node. It prints
/// the times; docs/l8-tls.md ("Part 6b") records them.
#[test]
#[ignore]
fn ecdsa_timing() {
    let copy = tls_copy_with(
        "ecdsa-timing-tls",
        "verify_test_entry.lsc",
        include_str!("l8_tls/verify_test_entry.lsc"),
    );
    let manifest = "Package(
  name: \"lsc/tls_ecdsa_timing\"
  version: \"0.1.0\"
  capabilities: [log, clock, args]
  deps: [Dep(name: \"tls\", path: \"../tls\")]
)
";
    let directory = workspace(
        "ecdsa-timing",
        manifest,
        include_str!("l8_tls/ecdsa_timing.lsc"),
        &[("../tls", copy.to_str().unwrap())],
    );
    for (label, flags) in [("native", &[][..]), ("native, --stack 16_mib", &["--stack", "16_mib"][..])] {
        let binary = directory.join("timing");
        let mut arguments = vec!["build"];
        arguments.extend_from_slice(flags);
        arguments.extend_from_slice(&[".", "-o", binary.to_str().unwrap()]);
        succeeded(invoke(&directory, &arguments));
        let out = succeeded(Command::new(&binary).arg("200").output().unwrap());
        eprintln!("{label}, 200 runs of each:\n{out}");
    }
    if node_available() {
        let script = directory.join("timing.mjs");
        succeeded(invoke(
            &directory,
            &["build", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
        ));
        let out =
            succeeded(Command::new("node").arg(&script).arg("5").current_dir(&directory).output().unwrap());
        eprintln!("node, 5 runs of each:\n{out}");
    }
}
