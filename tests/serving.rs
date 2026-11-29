//! P3c: a registry read at a URL, as a static server serves it. The tests
//! use `file://` URLs through `curl`, so they need no network.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("serving").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let w = Workspace(dir);
        for key in ["log", "alice"] {
            let out = Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-C", key, "-f"])
                .arg(w.0.join("keys").join(key))
                .output()
                .unwrap();
            assert!(out.status.success());
        }
        w
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn lsc(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .current_dir(&self.0)
            .env("LSC_CACHE", self.0.join("cache"))
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.lsc(args);
        assert!(output.status.success(), "lsc {args:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn fails(&self, args: &[&str], message: &str) {
        let output = self.lsc(args);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc {args:?} succeeded");
        assert!(err.contains(message), "lsc {args:?}: expected `{message}` in:\n{err}");
    }

    fn path(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    /// The `file://` URL of `p` in the workspace.
    fn url(&self, p: &str) -> String {
        format!("file://{}", std::fs::canonicalize(self.path(p)).unwrap().display())
    }
}

/// A local registry with a log, `lsc/json` 1.0.0 published to it, and an
/// app that reads the registry at `registry`.
fn served(name: &str) -> Workspace {
    let w = Workspace::new(name);
    let reg = ["--registry", "reg", "--log-key", "keys/log"];
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&[&["pkg", "owner", "add"][..], &reg, &["lsc", "keys/alice.pub"]].concat());
    w.write("src/json/package.lsc", "Package(name: \"lsc/json\", version: \"1.0.0\")\n");
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 1\n");
    w.ok(&[&["pkg", "publish"][..], &reg, &["--sign", "keys/alice", "src/json"]].concat());
    w
}

/// The file name a witness's cosignature is published under, in
/// `<registry>/log/witness/`: the first 32 hex digits of the SHA-256 of the
/// witness key's fingerprint, `SHA256:<base64>` as `ssh-keygen -l` prints
/// it (pkg/src/witness.rs, `file_name`, and pkg/src/sign.rs, `fingerprint`).
fn cosignature_name(public_key: &str) -> String {
    let mut child = Command::new("ssh-keygen")
        .args(["-l", "-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(format!("{public_key}\n").as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "ssh-keygen -l: {}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    let fingerprint = text.split(' ').find(|w| w.starts_with("SHA256:")).unwrap();
    sha256::hex(&sha256::digest(fingerprint.as_bytes()))[..32].to_string()
}

fn app(w: &Workspace, registry: &str) {
    w.write(
        "app/package.lsc",
        &format!("Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], registry: \"{registry}\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\")])\n"),
    );
    w.write("app/main.lsc", "import json\n\nfn main[log](): print(json.one())\n");
}

#[test]
fn a_served_registry_locks_fetches_and_builds_from_archives() {
    let w = served("basic");
    // The version directories are only for local use: a served registry
    // is read through its log and its archives alone.
    std::fs::remove_dir_all(w.path("reg/lsc")).unwrap();
    let url = w.url("reg");
    app(&w, &url);
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains(&format!("  log    {url} 1\n")), "{lock}");
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n");
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.ok(&["pkg", "fetch", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n");
}

#[test]
fn a_changed_archive_is_refused() {
    let w = served("tamper");
    let archives = w.path("reg/archives");
    let archive = std::fs::read_dir(&archives).unwrap().next().unwrap().unwrap().path();
    let mut bytes = std::fs::read(&archive).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&archive, bytes).unwrap();
    app(&w, &w.url("reg"));
    w.fails(&["pkg", "lock", "app"], "but the log states");
}

#[test]
fn a_served_registry_is_always_a_log() {
    let w = served("no-log");
    std::fs::remove_dir_all(w.path("reg/log")).unwrap();
    app(&w, &w.url("reg"));
    w.fails(&["pkg", "lock", "app"], "has no log key");
    // Plain HTTP is never a registry.
    app(&w, "http://127.0.0.1:9/reg");
    w.fails(&["pkg", "lock", "app"], "is not a registry: use an `https://` URL");
}

#[test]
fn a_block_removes_the_archive() {
    let w = served("block");
    let archives = w.path("reg/archives");
    assert_eq!(std::fs::read_dir(&archives).unwrap().count(), 1);
    w.ok(&["pkg", "block", "--registry", "reg", "--log-key", "keys/log", "lsc/json", "1.0.0", "malware"]);
    assert_eq!(std::fs::read_dir(&archives).unwrap().count(), 0);
}

/// P5a: `lsc pkg witness` cosigns a served log's checkpoint with a pinned
/// log key, refuses to start without `--first`, and refuses a rewritten log.
#[test]
fn a_witness_cosigns_a_served_log() {
    let w = served("witness");
    let out = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(w.path("keys/witness"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let url = w.url("reg");
    let base = [
        "pkg",
        "witness",
        "--sign",
        "keys/witness",
        "--log-key",
        "keys/log.pub",
        "--state",
        "wstate",
        "--out",
        "cosig",
    ];
    let with = |extra: &[&str]| -> Vec<String> {
        base.iter()
            .map(|s| s.to_string())
            .chain(extra.iter().map(|s| s.to_string()))
            .chain([url.clone()])
            .collect()
    };
    let run = |a: Vec<String>| w.lsc(&a.iter().map(String::as_str).collect::<Vec<_>>());
    let err = run(with(&[]));
    assert!(
        String::from_utf8_lossy(&err.stderr).contains("--first"),
        "{}",
        String::from_utf8_lossy(&err.stderr)
    );
    assert!(run(with(&["--first"])).status.success());
    let text = std::fs::read_to_string(w.path("cosig")).unwrap();
    assert!(text.starts_with("lightscript-cosignature v1\nwitness SHA256:"), "{text}");
    // Once the state exists, the next run extends it with no `--first`.
    assert!(run(with(&[])).status.success());
    // P5c: `witness-status` passes on the published cosignature, fails on a
    // witness with none, and refuses to pass with no witness at all.
    let w_pub = std::fs::read_to_string(w.path("keys/witness.pub")).unwrap();
    let w_pub = w_pub.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let name = cosignature_name(&w_pub);
    w.write(&format!("reg/log/witness/{name}"), &std::fs::read_to_string(w.path("cosig")).unwrap());
    let status = w.ok(&["pkg", "witness-status", "--witness", "keys/witness.pub", &url]);
    assert!(status.contains(": ok, cosigned size"), "{status}");
    let out = w.lsc(&[
        "pkg",
        "witness-status",
        "--witness",
        "keys/witness.pub",
        "--witness",
        "keys/alice.pub",
        &url,
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("STALE: no cosignature"));
    let out = w.lsc(&["pkg", "witness-status", &url]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no witness is pinned"));
    // A rewritten log is refused, and the report says it is a rollback.
    std::fs::remove_dir_all(w.path("reg/log")).unwrap();
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    let err = run(with(&[]));
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stderr).contains("refuses to cosign"));
    let out = w.lsc(&["pkg", "report-fork", "--log-key", "keys/log.pub", "wstate/fork"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, std::fs::read(w.path("wstate/fork")).unwrap());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("older checkpoint") && err.contains("ssh-keygen -Y verify"), "{err}");
    // Three owners in the rewritten log make it larger than the two entries
    // the witness cosigned, with another history: a fork, proved by the
    // leaves, in a second report.
    for owner in ["xx", "yy", "zz"] {
        w.ok(&["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", owner, "keys/alice.pub"]);
    }
    let err = run(with(&[]));
    assert!(
        String::from_utf8_lossy(&err.stderr).contains("fork.2"),
        "{}",
        String::from_utf8_lossy(&err.stderr)
    );
    // With no trusted key for the origin, the same report proves nothing
    // (both reviewers, #158); with the log key given, it proves the fork.
    let out = w.lsc(&["pkg", "report-fork", "wstate/fork.2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not trust for `test.local/reg`"));
    let out = w.lsc(&["pkg", "report-fork", "--log-key", "keys/alice.pub", "wstate/fork.2"]);
    assert_eq!(out.status.code(), Some(1));
    let out = w.lsc(&["pkg", "report-fork", "--log-key", "keys/log.pub", "wstate/fork.2"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && stderr.contains("This proves the log forked"), "{stderr}");
}
