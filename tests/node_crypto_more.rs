//! Stdlib S2-16 on `--target node`: the programs tests/crypto_more.rs runs
//! natively print the same on node (docs/reference.md, "Crypto"): a
//! program's own names hide the namespaces, a hasher's methods leave free
//! functions of their names alone, a million bytes hash as FIPS 180-4 says,
//! and SHA-256 of every length to 300 bytes is tests/support/sha256.rs's.
//!
//! Node hashes with `node:crypto` (compiler/lsc2/carried/jsgen-runtime-hash.js), and, in a
//! library on a host without it, with compiler/lsc2/carried/hash.lsc's LightScript: each
//! gives native's bytes for every form the hashes take.
//!
//! The whole file skips cleanly when `node` is not on PATH, except on CI.

mod crypto_more_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use crypto_more_common::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping: node is not installed");
    }
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_crypto_more").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `files` built natively with `lsc build`, run, and its standard output.
fn run_native(name: &str, files: &[(&str, &str)]) -> String {
    let dir = workspace(&format!("{name}-native"), files);
    let built = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(built.status.success(), "{name}: native build:\n{}", text(&built.stderr));
    let out = Command::new(dir.join("main")).output().unwrap();
    assert!(out.status.success(), "{name}: native run:\n{}", text(&out.stderr));
    text(&out.stdout)
}

/// `files` built with `lsc build --target node --main`, run under node,
/// and its standard output.
fn run_node(name: &str, files: &[(&str, &str)]) -> String {
    let dir = workspace(name, files);
    let built = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(built.status.success(), "{name}: build:\n{}", text(&built.stderr));
    let out = Command::new("node").arg(dir.join("main.mjs")).output().unwrap();
    assert!(out.status.success(), "{name}: run:\n{}", text(&out.stderr));
    text(&out.stdout)
}

#[test]
fn a_programs_own_names_of_the_namespaces_on_node() {
    if !node_available() {
        return;
    }
    assert_eq!(run_node("own-names", OWN_NAMES), OWN_NAMES_PRINT);
}

#[test]
fn a_hashers_methods_leave_free_functions_of_their_names_alone_on_node() {
    if !node_available() {
        return;
    }
    assert_eq!(run_node("beside", BESIDE), BESIDE_PRINT);
}

#[test]
fn a_million_bytes_hash_as_fips_180_4_says_on_node() {
    if !node_available() {
        return;
    }
    assert_eq!(run_node("million", &[("main.lsc", MILLION)]), MILLION_PRINT);
}

#[test]
fn every_length_to_300_bytes_hashes_as_lsc_pkg_does_on_node() {
    if !node_available() {
        return;
    }
    let data = lengths_data();
    let want: String = (0..=300).map(|n| format!("{}\n", sha256::hex(&sha256::digest(&data[..n])))).collect();
    assert_eq!(run_node("lengths", &[("main.lsc", LENGTHS)]), want);
}

/// On node, `hmac.verify` calls the runtime's `$bytesEqualSecret`, which
/// reads every byte when the lengths match, never `===` on the tags
/// (tests/crypto_more.rs, `hmac_verify_compares_with_equal_secret`). This
/// checks the module lsc writes, so it needs no node.
#[test]
fn hmac_verify_compares_with_equal_secret_on_node() {
    let source =
        "fn main[log]():\n  k = \"k\".bytes()\n  _ <= log.out(hmac.verify(k, k, hmac.sha256(k, k)))\n";
    let dir = workspace("verify", &[("main.lsc", source)]);
    let built = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(built.status.success(), "build:\n{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    let start =
        module.find("function $f_lsc_hbuiltin_mhmac_mverify(").expect("`hmac.verify` is in the module");
    let body = &module[start..];
    let body = &body[..body.find("\n}\n").expect("the function ends")];
    assert!(body.contains("$bytesEqualSecret("), "{body}");
    assert!(!body.contains("==="), "{body}");
}

/// A program whose only `hash` or `uuid` is a local writes a module with
/// none of the namespaces' code, as before S2-16.
#[test]
fn a_local_of_a_namespaces_name_adds_no_code_on_node() {
    let source = "fn main[log]():\n  hash = \"abc\"\n  uuid = 3\n  _ <= log.out(hash + uuid.text())\n";
    let dir = workspace("local", &[("main.lsc", source)]);
    let built = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(built.status.success(), "build:\n{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    assert!(!module.contains("lsc_hbuiltin_mhash") && !module.contains("lsc_hbuiltin_muuid"), "{module}");
    assert!(!module.contains("$hashEngine") && !module.contains("$hashNodeCrypto"), "{module}");
}

/// Every form the hashes take (`edges`) gives native's bytes on node,
/// where `node:crypto` hashes. Its one-shot SHA-256 lines are
/// tests/support/sha256.rs's too.
#[test]
fn node_crypto_hashes_as_native_does() {
    if !node_available() {
        return;
    }
    let source = edges();
    let native = run_native("edges", &[("main.lsc", &source)]);
    let node = run_node("edges", &[("main.lsc", &source)]);
    let lines: Vec<&str> = native.lines().collect();
    assert_eq!(lines.len(), 136, "{native}");
    for (line, n) in lines.iter().zip([
        0, 1, 55, 56, 57, 63, 64, 65, 111, 112, 113, 127, 128, 129, 1000, 16383, 16384, 16385, 65535, 65536,
        65537, 200000,
    ]) {
        let want = sha256::hex(&sha256::digest(&run_bytes(n, 3)));
        assert!(line.starts_with(&format!("{n} {want} ")), "{line}");
    }
    for (i, (want, got)) in native.lines().zip(node.lines()).enumerate() {
        assert_eq!(want, got, "line {} differs", i + 1);
    }
    assert_eq!(native, node);
}

/// A program build carries the hash runtime, which imports `node:crypto`,
/// and starts each of compiler/lsc2/carried/hash.lsc's and
/// compiler/lsc2/carried/hmac.lsc's public functions with the line that
/// hands the call to it.
#[test]
fn a_program_hands_the_hashes_to_node_crypto() {
    let dir = workspace("hands", &[("main.lsc", &edges())]);
    let built = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(built.status.success(), "build:\n{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    assert!(
        module.contains("createHash as $hashCreateHashImport") && module.contains("from \"node:crypto\";")
    );
    for (function, line) in [
        ("$f_lsc_hbuiltin_mhash_msha256(", "if ($hashEngine !== null) return $hashStart(0, $v_data);"),
        ("$f_lsc_hbuiltin_mhash_msha512(", "if ($hashEngine !== null) return $hashStart(1, $v_data);"),
        (
            "$f_lsc_hbuiltin_mhash_mSha256_dupdate(",
            "if ($hashEngine !== null) { $box_self.v = $hashUpdate($box_self.v, $v_data); return; }",
        ),
        (
            "$f_lsc_hbuiltin_mhash_mSha512_dupdate(",
            "if ($hashEngine !== null) { $box_self.v = $hashUpdate($box_self.v, $v_data); return; }",
        ),
        ("$f_lsc_hbuiltin_mhash_mSha256_dfinish(", "if ($hashEngine !== null) return $hashFinish($v_self);"),
        ("$f_lsc_hbuiltin_mhash_mSha512_dfinish(", "if ($hashEngine !== null) return $hashFinish($v_self);"),
        (
            "$f_lsc_hbuiltin_mhmac_msha256(",
            "if ($hashEngine !== null) return $hmacTag(0, $v_key, $v_message);",
        ),
        (
            "$f_lsc_hbuiltin_mhmac_msha512(",
            "if ($hashEngine !== null) return $hmacTag(1, $v_key, $v_message);",
        ),
    ] {
        let start = module.find(&format!("function {function}")).unwrap_or_else(|| panic!("no {function}"));
        let second = module[start..].lines().nth(1).unwrap_or_default();
        assert_eq!(second.trim(), line, "{function}");
    }
}

/// A library build has no `node:` import, so that it loads in a browser.
/// On node it takes `node:crypto` from `process.getBuiltinModule` at load
/// and hashes with it, handing it what a hasher holds at most twice however
/// often it is copied and finished. On a host with no `process`, and on
/// ones whose `node:crypto` gives other bytes for SHA-256 or for
/// HMAC-SHA-512 alone, it hashes with compiler/lsc2/carried/hash.lsc's LightScript. All four
/// give native's bytes.
#[test]
fn a_library_hashes_with_node_crypto_and_without_it() {
    if !node_available() {
        return;
    }
    let built = workspace("library-build", &[("lib.lsc", &library())]);
    let build = lsc(&built, &["build", "--target", "node", "lib.lsc", "-o", "lib.mjs"]);
    assert!(build.status.success(), "library build:\n{}", text(&build.stderr));
    let js = std::fs::read_to_string(built.join("lib.mjs")).unwrap();
    assert!(!js.contains("from \"node:crypto\""), "a library build imports node:crypto");
    assert!(js.contains("getBuiltinModule"), "a library build does not take node:crypto at load");
    let dir = workspace("library", &[("lib.mjs", &js)]);
    let call = |between: &str| {
        format!(
            "const m = await import(\"./lib.mjs\");\nwrite(m.digests() + \"\\n\");\n{between}\
             write(m.copies() + \"\\n\");\n"
        )
    };
    // Each `createHash` the library makes, counted, and each byte it hands
    // a `Hash`: the library takes `crypto.createHash` and the methods of
    // `Hash.prototype` at load, so it calls these.
    let node = format!(
        "const write = (s) => process.stdout.write(s);\n\
         const crypto = process.getBuiltinModule(\"node:crypto\");\n\
         const createHash = crypto.createHash;\n\
         let made = 0;\n\
         crypto.createHash = (...a) => {{ made++; return createHash(...a); }};\n\
         const proto = Object.getPrototypeOf(createHash(\"sha256\"));\n\
         const update = proto.update;\n\
         let fed = 0;\n\
         proto.update = function (data, ...rest) {{ fed += data.byteLength; return update.call(this, data, ...rest); }};\n\
         {}\
         if (made === 0) throw new Error(\"no createHash\");\n\
         if (fed !== {COPIES_FED}) throw new Error(`copies() handed node:crypto ${{fed}} bytes, not {COPIES_FED}`);\n",
        call("fed = 0;\n")
    );
    let browser = format!(
        "const stdout = process.stdout;\nconst write = (s) => stdout.write(s);\nglobalThis.process = undefined;\n{}",
        call("")
    );
    // A `node:crypto` whose SHA-256 gives 32 zero bytes fails the load's
    // known answer.
    let wrong = format!(
        "const write = (s) => process.stdout.write(s);\n\
         class Wrong {{ update() {{ return this; }} digest() {{ return new Uint8Array(32); }} copy() {{ return new Wrong(); }} }}\n\
         const fake = {{ createHash: () => new Wrong(), createHmac: () => new Wrong() }};\n\
         const get = process.getBuiltinModule;\n\
         process.getBuiltinModule = (name) => (name === \"node:crypto\" ? fake : get(name));\n{}",
        call("")
    );
    // A `node:crypto` right but for HMAC-SHA-512, which it keys with "x":
    // its tags are 64 bytes, but not the known answer's.
    let wrong_hmac = format!(
        "const write = (s) => process.stdout.write(s);\n\
         const crypto = process.getBuiltinModule(\"node:crypto\");\n\
         const fake = {{\n\
           createHash: crypto.createHash,\n\
           createHmac: (alg, key) => crypto.createHmac(alg, alg === \"sha512\" ? \"x\" : key),\n\
         }};\n\
         const get = process.getBuiltinModule;\n\
         process.getBuiltinModule = (name) => (name === \"node:crypto\" ? fake : get(name));\n{}",
        call("")
    );
    let want = run_native("library", &[("main.lsc", &library_main())]);
    for (name, host) in [("node", node), ("browser", browser), ("wrong", wrong), ("wrong-hmac", wrong_hmac)] {
        let file = dir.join(format!("{name}.mjs"));
        std::fs::write(&file, host).unwrap();
        let out = Command::new("node").arg(&file).output().unwrap();
        assert!(out.status.success(), "the {name} host: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), want, "the {name} host");
    }
}
