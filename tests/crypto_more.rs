//! Stdlib S2-16, natively: the crypto namespaces `hash`, `hmac`, `hkdf` and
//! `uuid`, and `ed25519.generate()` (docs/reference.md, "Crypto"). Their
//! vectors are tests/programs/crypto-*.lsc, which tests/golden.rs runs;
//! here are the rest: the hidden modules check with no warning, a program's
//! locals hide the namespaces and its items of their names are refused and
//! renamed, SHA-256 of every length to 300 bytes matches
//! tests/support/sha256.rs (pkg's, until it went with the Rust lsc), and
//! each misuse gets a message that says what to write.
//! tests/node_crypto_more.rs runs the same programs on node. Its checks of
//! which modules a program links, and of `hmac.verify`'s syntax tree, read
//! the Rust lsc's library and went with its sources.

mod crypto_more_common;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use crypto_more_common::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("crypto_more").join(name);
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
    let dir = workspace(name, files);
    let built = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(built.status.success(), "{name}: build:\n{}", text(&built.stderr));
    let out = Command::new(dir.join("main")).output().unwrap();
    assert!(out.status.success(), "{name}: run:\n{}", text(&out.stderr));
    text(&out.stdout)
}

/// `source` fails `lsc check`, and its standard error holds each of `want`.
fn refused(name: &str, source: &str, want: &[&str]) {
    let dir = workspace(name, &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "{name}: expected an error");
    let err = text(&out.stderr);
    for line in want {
        assert!(err.contains(line), "{name}: expected\n{line}\nin:\n{err}");
    }
}

/// Every diagnostic a hidden module could raise would point into a user's
/// file, at the module's own lines, so a program that reaches every
/// function checks with no warning at all.
#[test]
fn the_hidden_modules_check_with_no_warning() {
    let source = "fn main[log, random, clock]() -> null | IoError:
  mut h = hash.sha256()
  now h.update(\"a\".bytes())
  _ <= log.out(h.finish().hex())
  _ <= log.out(hash.sha512(\"ab\".bytes()).finish().hex())
  mut g = hash.sha384(\"a\".bytes())
  now g.update(\"b\".bytes())
  _ <= log.out(g.finish().hex())
  key <= random.bytes(32)!
  tag = hmac.sha256(key, \"m\".bytes())
  _ <= log.out(hmac.sha384(key, \"m\".bytes()).hex())
  _ <= log.out(hmac.sha512(key, \"m\".bytes()).hex())
  _ <= log.out(hmac.verify(key, \"m\".bytes(), tag))
  _ <= log.out(hkdf.sha256(key, key, key, 64).hex())
  _ <= log.out(uuid.v4().await!)
  _ <= log.out(uuid.v7().await!)
  read = uuid.parse(uuid.v7().await!)
  if read is Bytes: _ <= log.out(uuid.format(read) is str)
  _ <= log.out(ed25519.generate().await!.publicKey().hex())
  null
";
    let dir = workspace("warnings", &[("main.lsc", source)]);
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "lsc check warned");
}

/// A program's fields, parameters and locals of the namespaces' names keep
/// their meaning beside the namespaces. Its own items of those names are
/// refused, and `lsc fix` renames them, after which the
/// program is `OWN_NAMES` and prints what it printed before.
#[test]
fn a_programs_own_names_of_the_namespaces() {
    assert_eq!(run_native("own-names", OWN_NAMES), OWN_NAMES_PRINT);
    let items = own_items();
    let files: Vec<(&str, &str)> = items.iter().map(|(path, text)| (*path, text.as_str())).collect();
    let dir = workspace("own-items", &files);
    let checked = lsc(&dir, &["check", "main.lsc"]);
    assert!(
        text(&checked.stderr)
            .contains("error: `hash` is a built-in name, so your `fn hash` cannot take it: rename yours"),
        "{}",
        text(&checked.stderr)
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    for (path, want) in OWN_NAMES {
        assert_eq!(&std::fs::read_to_string(dir.join(path)).unwrap(), want, "{path}");
    }
}

/// A hasher's `update` and `finish` beside free functions of those names
/// called with method syntax, in the root module and in another, and the
/// namespace in a module beside a root module's `fn hash`.
#[test]
fn a_hashers_methods_leave_free_functions_of_their_names_alone() {
    assert_eq!(run_native("beside", BESIDE), BESIDE_PRINT);
}

/// FIPS 180-4's million `a`s, through each hasher.
#[test]
fn a_million_bytes_hash_as_fips_180_4_says() {
    assert_eq!(run_native("million", &[("main.lsc", MILLION)]), MILLION_PRINT);
}

/// SHA-256 of every length from 0 to 300 bytes, which crosses the padding's
/// edges of 55, 56 and 64 bytes and four blocks, is tests/support/sha256.rs's.
#[test]
fn every_length_to_300_bytes_hashes_as_lsc_pkg_does() {
    let data = lengths_data();
    let want: String = (0..=300).map(|n| format!("{}\n", sha256::hex(&sha256::digest(&data[..n])))).collect();
    assert_eq!(run_native("lengths", &[("main.lsc", LENGTHS)]), want);
}

/// Each misuse says what to write instead.
#[test]
fn each_misuse_says_what_to_write() {
    refused(
        "string",
        "fn main[log]():\n  _ <= log.out(hash.sha256(\"abc\").finish().hex())\n",
        &["expected `Bytes`, found `str`", "help: these take Bytes: `s.bytes()`"],
    );
    refused(
        "digest",
        "fn main[log]():\n  _ <= log.out(hash.sha256().digest().hex())\n",
        &[
            "unknown method `digest` for `hash.Sha256`",
            "help: `h.finish()` gives the digest as Bytes",
            "help: a SHA-2 state has `update(data)` and `finish()`",
            "`lsc doc crypto`",
        ],
    );
    refused(
        "write",
        "fn main[log]():\n  mut h = hash.sha512()\n  now h.write(\"a\".bytes())\n",
        &[
            "unknown method `write` for `hash.Sha512`",
            "help: `now h.update(data)` gives the state more bytes",
        ],
    );
    refused(
        "compare",
        "fn main[log]():\n  _ <= log.out(hash.sha256() == hash.sha256())\n",
        &[
            "cannot compare values of type `hash.Sha256`",
            "help: a SHA-2 state is a handle: use its digest, `h.finish()`",
        ],
    );
    refused(
        "print",
        "fn main[log]():\n  _ <= log.debug(hash.sha256())\n",
        &["`hash.Sha256`", "help: a SHA-2 state is a handle: use its digest"],
    );
    refused(
        "set",
        "fn main[log]():\n  s = Set([hash.sha256()])\n  _ <= log.out(s.length())\n",
        &["a set's element must fit `Key`", "help: a SHA-2 state is a handle: use its digest"],
    );
    refused(
        "map",
        "fn main[log]():\n  mut m = Map<hash.Sha512, int>()\n  now m[hash.sha512()] = 1\n",
        &["a map key must fit `Key`", "help: a SHA-2 state is a handle: use its digest"],
    );
    refused(
        "field",
        "fn main[log]():\n  h = hash.sha256()\n  _ <= log.out(h.taken)\n",
        &[
            "a `hash.Sha256` is a handle with no fields: use its methods",
            "help: a SHA-2 state has `update(data)`",
        ],
    );
    refused(
        "literal",
        "fn main[log]():\n  h = hash.Sha256(taken: 0)\n",
        &["a `hash.Sha256` comes from `hash.sha256()`, not a literal: write `mut h = hash.sha256()`"],
    );
    refused(
        "md5",
        "fn main[log]():\n  _ <= log.out(hash.md5(\"a\".bytes()))\n",
        &[
            "`hash.md5` is not defined: `hash` has `sha256`, `sha384` and `sha512`, and the types `Sha256`, `Sha384` and `Sha512`",
        ],
    );
    refused(
        "verify-arity",
        "fn main[log]():\n  _ <= log.out(hmac.verify(\"k\".bytes(), \"m\".bytes()))\n",
        &["`hmac.verify` takes 3 arguments, found 2"],
    );
    refused(
        "hkdf-length",
        "fn main[log]():\n  b = Bytes.withCapacity(0)\n  _ <= log.out(hkdf.sha256(b, b, b, 9000).hex())\n",
        &["fits in `int in 1..8160`", "help: `hkdf.sha256` derives 1 to 8160 bytes"],
    );
    refused(
        "v7-clock",
        "fn main[log, random]():\n  _ <= uuid.v7()\n",
        &["`uuid.v7` needs `clock`", "fn main[log, random, clock]():"],
    );
    refused(
        "generate-random",
        "fn main[log]():\n  _ <= ed25519.generate()\n",
        &["`ed25519.generate` needs `random`", "fn main[log, random]():"],
    );
    refused(
        "hidden",
        "fn hash(n: int) -> int:\n  n.add(1, saturate)\n\nfn main[log]():\n  _ <= log.out(hash.sha256().finish().hex())\n",
        &[
            "error: `hash` is a built-in name, so your `fn hash` cannot take it: rename yours",
            "help: the built-in `hash` is a namespace of functions, as in `hash.sha256(data)`",
            "help: `lsc fix` renames yours to `myHash`, with a number after it where that name is taken, and every use of it",
        ],
    );
    refused(
        "two-pieces",
        "fn main[log]():\n  key = \"k\".bytes()\n  _ <= log.out(hash.sha256(key, \"m\".bytes()).finish().hex())\n",
        &[
            "main.lsc:3:36: error: `hash.sha256` takes one Bytes or none, found 2",
            "help: to hash data in pieces, `mut h = hash.sha256()`, then `now h.update(piece)` for each; for a tag of `message` under `key`, `hmac.sha256(key, message)`: a hash of a key and a message together is no MAC",
        ],
    );
    refused(
        "three-pieces",
        "fn main[log]():\n  b = \"b\".bytes()\n  _ <= log.out(hash.sha512(b, b, b).finish().hex())\n",
        &["`hash.sha512` takes one Bytes or none, found 3", "`hmac.sha512(key, message)`"],
    );
    refused(
        "spread",
        "fn main[log]():\n  parts = [\"a\".bytes()]\n  _ <= log.out(hash.sha256(...parts).finish().hex())\n",
        &["`hash.sha256` takes one Bytes or none, not a spread list"],
    );
    refused(
        "state-for-bytes",
        "fn main[log]():\n  digest: Bytes = hash.sha512(\"a\".bytes())\n  _ <= log.out(digest.hex())\n",
        &[
            "expected `Bytes`, found `hash.Sha512`",
            "help: `hash.sha512(...)` starts a SHA-512 state, not its digest: add `.finish()`, as in `hash.sha512(data).finish()`, for the 64-byte digest",
        ],
    );
    refused(
        "state-for-bytes-384",
        "fn main[log]():\n  digest: Bytes = hash.sha384(\"a\".bytes())\n  _ <= log.out(digest.hex())\n",
        &[
            "expected `Bytes`, found `hash.Sha384`",
            "help: `hash.sha384(...)` starts a SHA-384 state, not its digest: add `.finish()`, as in `hash.sha384(data).finish()`, for the 48-byte digest",
        ],
    );
    refused(
        "two-pieces-384",
        "fn main[log]():\n  b = \"b\".bytes()\n  _ <= log.out(hash.sha384(b, b).finish().hex())\n",
        &["`hash.sha384` takes one Bytes or none, found 2", "`hmac.sha384(key, message)`"],
    );
    refused(
        "field-384",
        "fn main[log]():\n  h = hash.sha384()\n  _ <= log.out(h.inner)\n",
        &["a `hash.Sha384` is a handle with no fields: use its methods"],
    );
    refused(
        "literal-384",
        "fn main[log]():\n  h = hash.Sha384(inner: hash.sha512())\n",
        &["a `hash.Sha384` comes from `hash.sha384()`, not a literal: write `mut h = hash.sha384()`"],
    );
    refused(
        "state-for-tag",
        "fn main[log]():\n  k = \"k\".bytes()\n  _ <= log.out(hmac.verify(k, k, hash.sha256(k)))\n",
        &["expected `Bytes`, found `hash.Sha256`", "add `.finish()`"],
    );
    refused(
        "interpolated",
        "fn main[log]():\n  h = hash.sha256(\"a\".bytes())\n  _ <= log.out(f'${h}')\n",
        &["`hash.Sha256` does not impl `Text`", "help: a SHA-2 state is a handle: use its digest"],
    );
    refused(
        "parameter-hides",
        "fn f(hash: str) -> str:\n  hash.sha256(hash.bytes()).finish().hex()\n\nfn main[log]():\n  _ <= log.out(f(\"x\"))\n",
        &[
            "unknown method `sha256` for `str`",
            "help: the local `hash` hides the `hash` namespace while it is in scope: rename the local, or the parameter, to call `hash.sha256(data)` here",
        ],
    );
    refused(
        "interface-hides",
        "interface uuid:\n  fn n(self) -> int\n\nfn main[log, random]():\n  _ <= uuid.v4()\n",
        &["error: `uuid` is a built-in name, so your `interface uuid` cannot take it: rename yours"],
    );
    refused(
        "struct-hides",
        "struct hmac:\n  n: int\n\nfn main[log]():\n  b = \"b\".bytes()\n  _ <= log.out(hmac.sha256(b, b).hex())\n",
        &["error: `hmac` is a built-in name, so your `struct hmac` cannot take it: rename yours"],
    );
    refused(
        "ed25519-members",
        "fn main[log]():\n  _ <= log.out(ed25519.sign(Bytes.withCapacity(0)))\n",
        &["`ed25519` has `key`, `generate`, `publicKey` and `verify`"],
    );
}
