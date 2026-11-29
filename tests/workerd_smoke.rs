// A node-target library loads and hashes in workerd, the
// Cloudflare Workers runtime. workerd refuses random values in global scope,
// so the library's map-hasher seed falls back to the first hash.
// `tests/node_hasher_seed.rs` fakes that refusal in node; this test runs
// workerd itself, with `workerd test`, which loads the worker as workerd loads any
// Worker and then runs its `test` handler.
//
// workerd is not a cargo dependency. The test runs the binary that
// `LSC_WORKERD` names, and fails if it does not run. With no
// `LSC_WORKERD`, it runs `workerd` on PATH, and skips with one stderr line
// where that does not run, as the node tests do without node. CI runs it
// only on a box that has workerd.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The workerd binary to run, or `None` where none runs.
/// A binary that `LSC_WORKERD` names must run: a CI box that sets it
/// expects the test to run, so a broken install fails the test.
fn workerd() -> Option<PathBuf> {
    let named = std::env::var_os("LSC_WORKERD").map(PathBuf::from);
    let path = named.clone().unwrap_or_else(|| PathBuf::from("workerd"));
    let run = Command::new(&path).arg("--version").output();
    if run.as_ref().is_ok_and(|o| o.status.success()) {
        return Some(path);
    }
    assert!(named.is_none(), "LSC_WORKERD={} does not run: {run:?}", path.display());
    None
}

/// 1 for "b", which the list holds, plus 0 for "z", which it does not. A
/// `Bytes` key is a keyed map (`$kmap*`), so the call hashes and reads the
/// seed; a `String` key would use the host `Map` and never read it.
const LIBRARY: &str = "pub fn count(words: List<str>) -> int:
  mut seen = Map<Bytes, int in 0..9>()
  for word in words:
    now seen[word.bytes()] = 1
  b = seen.get(\"b\".bytes()) ?: 0
  z = seen.get(\"z\".bytes()) ?: 0
  b + z
";

/// The Worker. Its global scope first checks that workerd refuses random
/// values there, so a pass means the library loaded under that refusal.
/// The `test` handler sends a request to the Worker's own `fetch`, which
/// calls the export.
const WORKER: &str = "import { count } from \"./lib.mjs\";

let atLoad;
try {
  crypto.getRandomValues(new Uint8Array(8));
  atLoad = \"allowed\";
} catch (e) {
  atLoad = \"refused\";
}

const worker = {
  async fetch(request) {
    const words = new URL(request.url).searchParams.getAll(\"w\");
    return new Response(\"count \" + count(words));
  },
  async test() {
    const response = await worker.fetch(new Request(\"http://lsc.test/?w=a&w=b&w=b&w=c\"));
    console.log(\"random values at load \" + atLoad + \"; \" + (await response.text()));
  },
};
export default worker;
";

const CONFIG: &str = "using Workerd = import \"/workerd/workerd.capnp\";

const config :Workerd.Config = (
  services = [(name = \"main\", worker = .worker)],
);

const worker :Workerd.Worker = (
  modules = [
    (name = \"worker.mjs\", esModule = embed \"worker.mjs\"),
    (name = \"lib.mjs\", esModule = embed \"lib.mjs\"),
  ],
  compatibilityDate = \"2025-06-01\",
);
";

fn build(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let src = dir.join("lib.lsc");
    std::fs::write(&src, LIBRARY).unwrap();
    let lib = dir.join("lib.mjs");
    let out = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "node", src.to_str().unwrap(), "-o", lib.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "library build: {}", text(&out.stderr));
    std::fs::write(dir.join("worker.mjs"), WORKER).unwrap();
    std::fs::write(dir.join("config.capnp"), CONFIG).unwrap();
}

#[test]
fn a_library_with_a_keyed_map_runs_in_workerd() {
    let Some(workerd) = workerd() else {
        eprintln!("skipping: no workerd (set LSC_WORKERD, or put `workerd` on PATH)");
        return;
    };
    // One folder per run, removed after a pass: two runs that share a
    // target folder never meet.
    let name = format!("workerd_smoke-{}", std::process::id());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    build(&dir);
    let run = Command::new(&workerd).arg("test").arg(dir.join("config.capnp")).output().unwrap();
    let (stdout, stderr) = (text(&run.stdout), text(&run.stderr));
    assert!(run.status.success(), "workerd test failed:\nstdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stderr.contains("[ PASS ] main"), "no pass line from workerd:\n{stderr}");
    assert_eq!(stdout, "random values at load refused; count 1\n", "stderr:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
