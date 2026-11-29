//! https in LightScript (L8 part 9):
//!
//! 1. lib/https/tests, natively, on node and on node under the poisoned
//!    prelude: `https.fetch` against two servers of lsc/http's server side
//!    in the same program, over plain HTTP on 127.0.0.1 (each framing, the
//!    body cap, the one deadline against a server that never answers and
//!    one that drips its head, redirects off and on, the method and
//!    headers a redirect keeps or drops, the refusals), then lsc/http's
//!    client over a `Conn` that ends with close_notify or cut, as a TLS
//!    connection does: a cut never reads as a whole body where only the
//!    close would end it.
//! 2. Ignored by default, since it needs the network: tests/l8_https_live
//!    fetches www.google.com, api.github.com and
//!    api.anthropic.com with `https.fetch` and the system's roots, and
//!    reads imap.gmail.com:993's `* OK` greeting through `https.connect`
//!    and `t as http.Conn`, natively and on node:
//!
//!        cargo test --test l8_https -- --ignored --nocapture
//!
//!    `LSC_HTTPS_LIVE_RUNS=native` or `node` runs one of the two;
//!    `LSC_HTTPS_LIVE_TARGETS=url,...` replaces the list;
//!    `LSC_HTTPS_LIVE_EXTRA=url,...` adds to it (our own forge, for one);
//!    `LSC_HTTPS_LIVE_LOG=path` appends each run's lines to `path`.
//! 3. lsc/json beside lsc/https in one program (tests/l8_https_json), which
//!    links the `crypto` unit, natively with the `lsc` under test and, on
//!    x86_64 Linux, with lsc2.
//! 4. The proxy variables, natively only (tests/l8_https_proxy), since each
//!    call gets them through `env.with`, which the node target does not
//!    take yet: an https URL and `https.connect` through a CONNECT proxy
//!    in the program (its CONNECT request, then a TLS ClientHello), a
//!    proxy's 403 and 407 (with a body), one that never answers, one that
//!    sends bytes after its 200, closes in the middle of it or resets the
//!    connection, the status lines it takes (any 2xx, HTTP/1.0) and
//!    refuses (HTTP/2, four digits), heads of exactly 8 KiB and past it,
//!    `https_proxy` and `no_proxy` before their uppercase twins, hosts
//!    refused before CONNECT (a line break, an IP address), malformed
//!    proxy URLs, `NO_PROXY`, http URLs, which go straight whatever the
//!    proxy variable holds, and redirects from http to https, which tunnel
//!    or go straight by the https host; then `https.bypassesProxy`'s
//!    table. The connection-error case forces a SandboxError through
//!    net.only and checks that its member and proxy prefix are preserved.
//!    Whole exchanges through a proxy, on node too, are
//!    tests/l8_tls_interop.rs's, against `openssl s_server`.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn succeeded(output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{stdout}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

fn invoke(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).current_dir(directory).output().unwrap()
}

/// A scratch package directory with `files` from `from`, its manifest's
/// relative paths made absolute against `from`, and locked.
fn package(name: &str, from: &Path, files: &[&str], manifest: String) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l8-https")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    for file in files {
        std::fs::copy(from.join(file), directory.join(file)).unwrap();
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// lib/https/tests, with its dependencies' paths absolute.
fn cases_package(name: &str) -> PathBuf {
    let tests = root().join("lib/https/tests");
    let lib = root().join("lib");
    let manifest = std::fs::read_to_string(tests.join("package.lsc"))
        .unwrap()
        .replace("path: \"../../http\"", &format!("path: \"{}\"", lib.join("http").display()))
        .replace("path: \"../../tls\"", &format!("path: \"{}\"", lib.join("tls").display()))
        .replace("path: \"../../testing\"", &format!("path: \"{}\"", lib.join("testing").display()))
        .replace("path: \"..\"", &format!("path: \"{}\"", lib.join("https").display()));
    package(name, &tests, &["main.lsc", "server.lsc"], manifest)
}

/// What lib/https/tests prints when every case passes.
const CASES_OUTPUT: &str = "https cases passed: fetch 39, http over a Conn 9\n";

/// `tests/golden_node.rs`'s raw string constant `name`, so that the
/// poisoned run poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The poisoned copy of `script`: the prelude, then `NET_UNPOISON`, as
/// `tests/golden_node.rs` runs a program that grants `net` or `listen`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let unpoison = golden_const("NET_UNPOISON");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{unpoison}\n{after}")).unwrap();
    out
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn node_script(directory: &Path, name: &str) -> PathBuf {
    let script = directory.join(name);
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", ".", "-o", script.to_str().unwrap()],
    ));
    script
}

#[test]
fn fetch_and_http_over_a_conn_natively() {
    let directory = cases_package("native");
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(output, CASES_OUTPUT);
}

#[test]
fn fetch_and_http_over_a_conn_on_node() {
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let directory = cases_package("node");
    let script = node_script(&directory, "cases.mjs");
    for script in [script.clone(), poisoned(&script)] {
        let output = succeeded(Command::new("node").arg(&script).output().unwrap());
        assert_eq!(output, CASES_OUTPUT, "{}", script.display());
    }
}

/// tests/l8_https_proxy, with lib's paths absolute.
fn proxy_package() -> PathBuf {
    let lib = root().join("lib");
    let manifest = format!(
        "Package(\n  name: \"lsc/https_proxy_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, listen, clock, random, fs.read, env, task]\n  deps: [\n    Dep(name: \"http\", path: \"{}\")\n    Dep(name: \"https\", path: \"{}\", grant: [net, clock, random, fs.read, env, task])\n    Dep(name: \"testing\", path: \"{}\", grant: [listen, random])\n    Dep(name: \"tls\", path: \"{}\")\n  ]\n)\n",
        lib.join("http").display(),
        lib.join("https").display(),
        lib.join("testing").display(),
        lib.join("tls").display()
    );
    package("proxy", &root().join("tests/l8_https_proxy"), &["main.lsc"], manifest)
}

/// What tests/l8_https_proxy prints when every case passes.
const PROXY_OUTPUT: &str = "https proxy cases passed: proxy 66, no_proxy 22\n";

/// Natively only: each case gives its call the proxy variables through
/// `env.with`, which the node target does not take yet.
#[test]
fn proxy_variables_natively() {
    let directory = proxy_package();
    let output = succeeded(invoke(&directory, &["run", "--dev", "."]));
    assert_eq!(output, PROXY_OUTPUT);
}

/// The live check's targets: three public https URLs, and IMAPS.
const TARGETS: &[&str] = &[
    "https://www.google.com/",
    "https://api.github.com/",
    "https://api.anthropic.com/",
    "imaps:imap.gmail.com:993",
];

fn live_package() -> PathBuf {
    let lib = root().join("lib");
    let manifest = format!(
        "Package(\n  name: \"lsc/https_live_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, clock, random, fs.read, env, task, args]\n  deps: [\n    Dep(name: \"http\", path: \"{}\")\n    Dep(name: \"https\", path: \"{}\", grant: [net, clock, random, fs.read, env, task])\n    Dep(name: \"tls\", path: \"{}\")\n  ]\n)\n",
        lib.join("http").display(),
        lib.join("https").display(),
        lib.join("tls").display()
    );
    package("live", &root().join("tests/l8_https_live"), &["main.lsc"], manifest)
}

/// Each target's line must say `ok`; prints and logs them all, and gives
/// those that do not.
fn judge(run: &str, output: &str, targets: &[String]) -> Vec<String> {
    let mut log = format!("== {run}\n");
    let mut wrong = Vec::new();
    for target in targets {
        let line = output
            .lines()
            .find(|l| l.starts_with(&format!("{target} ")))
            .map(str::to_string)
            .unwrap_or_else(|| format!("{target} (no line)"));
        let good = line.starts_with(&format!("{target} ok "));
        log.push_str(&format!("{} {line}\n", if good { "  " } else { "X " }));
        if !good {
            wrong.push(format!("{run}: {line}"));
        }
    }
    eprint!("{log}");
    if let Ok(path) = std::env::var("LSC_HTTPS_LIVE_LOG") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(log.as_bytes()).unwrap();
    }
    wrong
}

#[test]
#[ignore = "needs the network: cargo test --test l8_https -- --ignored --nocapture"]
fn https_fetch_and_imaps_reach_real_servers() {
    let directory = live_package();
    let targets: Vec<String> = match std::env::var("LSC_HTTPS_LIVE_TARGETS") {
        Ok(list) => list.split(',').filter(|t| !t.is_empty()).map(str::to_string).collect(),
        Err(_) => TARGETS.iter().map(|t| t.to_string()).collect(),
    };
    let mut targets = targets;
    if let Ok(list) = std::env::var("LSC_HTTPS_LIVE_EXTRA") {
        targets.extend(list.split(',').filter(|t| !t.is_empty()).map(str::to_string));
    }
    let runs = std::env::var("LSC_HTTPS_LIVE_RUNS").unwrap_or_else(|_| "native,node".to_string());
    let mut wrong = Vec::new();
    let mut ran = 0;
    if runs.split(',').any(|r| r == "native") {
        let binary = directory.join("live");
        succeeded(invoke(&directory, &["build", "--dev", ".", "-o", binary.to_str().unwrap()]));
        let output =
            succeeded(Command::new(&binary).args(&targets).current_dir(&directory).output().unwrap());
        wrong.extend(judge("native", &output, &targets));
        ran += 1;
    }
    if runs.split(',').any(|r| r == "node") {
        if node_available() {
            let script = node_script(&directory, "live.mjs");
            let output = succeeded(Command::new("node").arg(&script).args(&targets).output().unwrap());
            wrong.extend(judge("node", &output, &targets));
            ran += 1;
        } else {
            eprintln!("skipping the node run: `node` is not on PATH");
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(ran > 0, "LSC_HTTPS_LIVE_RUNS named no run: {runs}");
    assert!(wrong.is_empty(), "targets that failed:\n{}", wrong.join("\n"));
}

/// What tests/l8_https_json prints when it is given no URL.
const JSON_OUTPUT: &str = "object\n8 $[1]\n";

/// lsc/json beside lsc/https in one program, tests/l8_https_json: lsc/https's
/// TLS client links the `crypto` unit, beside which lsc2 refused a
/// generator, a `?.` call and a `?.f` on a value that holds a buffer, such
/// as lsc/json's `?.text()` (lib/json/parse.lsc, `parseBytes`), until
/// lsc2 built it. It builds and runs natively with the `lsc` under test, lsc2's
/// stage 2 in the stage-2 runs (`LSC_TEST_COMPILER`), and on x86_64 Linux
/// with lsc2 too.
#[test]
fn json_beside_https_natively() {
    let lib = root().join("lib");
    let manifest = format!(
        "Package(\n  name: \"lsc/https_json_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, clock, random, fs.read, env, task, args]\n  deps: [\n    Dep(name: \"https\", path: \"{}\", grant: [net, clock, random, fs.read, env, task])\n    Dep(name: \"json\", path: \"{}\")\n  ]\n)\n",
        lib.join("https").display(),
        lib.join("json").display()
    );
    let directory = package("json", &root().join("tests/l8_https_json"), &["main.lsc"], manifest);
    #[allow(unused_mut)]
    let mut builds = vec![("lsc", PathBuf::from(lsc_test_compiler::path()))];
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    builds.push(("lsc2", shared_lsc2::lsc2().to_path_buf()));
    for (compiler, binary) in builds {
        let exe = directory.join(compiler);
        let built = Command::new(&binary)
            .current_dir(&directory)
            .args(["build", "--dev", ".", "-o"])
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{compiler}'s build: {:?}\n{}{}",
            built.status,
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
        let ran = Command::new(&exe).output().unwrap();
        assert_eq!(succeeded(ran), JSON_OUTPUT, "{compiler}'s build");
    }
}
