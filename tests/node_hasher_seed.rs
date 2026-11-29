// The node runtime read its map-hasher seed at module
// load, with `crypto.getRandomValues`. Cloudflare Workers (workerd) refuse
// random values in global scope, so a Worker built with `--target node`
// failed at startup. The seed is still read at load, inside `try`; where
// the host refuses, the first hash reads it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-hasher-seed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 1 for "b", which the list holds, plus 0 for "z", which it does not. A
/// `Bytes` key is a keyed map (`$kmap*`), so each call hashes; a `String`
/// key would use the host `Map` and never read the seed.
const LIBRARY: &str = "pub fn count(words: List<str>) -> int:
  mut seen = Map<Bytes, int in 0..9>()
  for word in words:
    now seen[word.bytes()] = 1
  b = seen.get(\"b\".bytes()) ?: 0
  z = seen.get(\"z\".bytes()) ?: 0
  b + z
";

/// The host makes `crypto.getRandomValues` throw while the module loads, as
/// workerd does in global scope, then lets it work and uses a map. Each
/// host call is counted, so the test can tell when the seed was read.
const HOST: &str = "const real = globalThis.crypto.getRandomValues;
let loading = true;
let calls = 0;
globalThis.crypto.getRandomValues = function (array) {
  calls += 1;
  if (loading) throw new Error(\"random values in global scope\");
  return Reflect.apply(real, globalThis.crypto, [array]);
};
const m = await import(\"./lib.mjs\");
const atLoad = calls;
loading = false;
let result;
try {
  result = \"count \" + m.count([\"a\", \"b\", \"b\", \"c\"]);
} catch (e) {
  result = \"refused: \" + e.message;
}
process.stdout.write(result + \" load \" + atLoad + \" total \" + calls + \"\\n\");
";

/// Builds the library and runs `host` beside it.
fn run(name: &str, host: &str) -> String {
    let dir = fresh(name);
    let src = dir.join("lib.lsc");
    std::fs::write(&src, LIBRARY).unwrap();
    let out = lsc(&[
        "build",
        "--target",
        "node",
        src.to_str().unwrap(),
        "-o",
        dir.join("lib.mjs").to_str().unwrap(),
    ]);
    assert!(out.status.success(), "library build: {}", text(&out.stderr));
    std::fs::write(dir.join("host.mjs"), host).unwrap();
    let out = Command::new("node").arg(dir.join("host.mjs")).output().unwrap();
    assert!(out.status.success(), "the host failed: {}", text(&out.stderr));
    text(&out.stdout)
}

/// The refused load-time read leaves the seed to the first hash, which
/// reads it once, when the host allows it.
#[test]
fn a_library_loads_where_random_values_are_refused_at_load() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    assert_eq!(run("worker", HOST), "count 1 load 1 total 2\n");
}

/// The control: with no refusal, the seed is read once, at load.
#[test]
fn the_same_host_counts_with_random_values_allowed() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let host = HOST.replace("let loading = true;", "let loading = false;");
    assert_eq!(run("control", &host), "count 1 load 1 total 1\n");
}

/// A host that keeps refusing makes the first hash throw the host's own
/// error: no map ever hashes with the unset `0n` keys.
#[test]
fn a_map_fails_loudly_while_random_values_stay_refused() {
    if !node_available() {
        eprintln!("skipping: node is not installed");
        return;
    }
    let host = HOST.replace("loading = false;\nlet result;", "let result;");
    assert_eq!(run("refused", &host), "refused: random values in global scope load 1 total 2\n");
}
