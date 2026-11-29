//! P3a: signed releases and the registry's transparency log.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("log").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let w = Workspace(dir);
        for key in ["log", "alice", "bob", "mallory"] {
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
}

const PUBLISH: [&str; 7] = ["pkg", "publish", "--registry", "reg", "--log-key", "keys/log", "--sign"];

fn publish(w: &Workspace, key: &str, src: &str) -> Output {
    let mut args: Vec<&str> = PUBLISH.to_vec();
    args.extend([key, src]);
    w.lsc(&args)
}

/// A registry with a log, the owner `lsc` (key alice), and `lsc/json` 1.0.0.
fn logged(name: &str) -> Workspace {
    let w = Workspace::new(name);
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "lsc", "keys/alice.pub"]);
    w.write("src/json/package.lsc", "Package(name: \"lsc/json\", version: \"1.0.0\")\n");
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 1\n");
    let out = publish(&w, "keys/alice", "src/json");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    w.write(
        "app/package.lsc",
        "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\")])\n",
    );
    w.write("app/main.lsc", "import json\n\nfn main[log](): print(json.one())\n");
    w
}

#[test]
fn a_signed_release_locks_and_builds() {
    let w = logged("signed");
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/json 1.0.0\n"), "{lock}");
    assert!(lock.contains("  owner  lsc\n"), "{lock}");
    assert!(lock.contains("  key    ssh-ed25519 "), "{lock}");
    assert!(lock.contains("  log    ../reg 1\n"), "{lock}");
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n");
    // A fresh cache fetches, and checks the log again.
    std::fs::remove_dir_all(w.path("cache/registries")).ok();
    w.ok(&["pkg", "fetch", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n");
}

#[test]
fn publishing_needs_the_owner_and_its_keys() {
    let w = logged("publish-rules");
    w.write("src/v2/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/v2/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    // Another key, no key, and an unknown owner.
    let out = publish(&w, "keys/mallory", "src/v2");
    assert!(String::from_utf8_lossy(&out.stderr).contains("is not a key of the owner `lsc`"));
    w.fails(
        &["pkg", "publish", "--registry", "reg", "--log-key", "keys/log", "src/v2"],
        "the owner `lsc` needs 1 signatures of distinct keys; 0 given",
    );
    w.write("src/other/package.lsc", "Package(name: \"acme/tool\", version: \"1.0.0\")\n");
    w.write("src/other/t.lsc", "pub fn t() -> int: 1\n");
    let out = publish(&w, "keys/alice", "src/other");
    assert!(String::from_utf8_lossy(&out.stderr).contains("the owner `acme` is not in the registry's log"));
    // A refused publish wrote nothing: the version can still be published.
    assert!(!w.path("reg/lsc/json/1.1.0").exists());
    assert!(publish(&w, "keys/alice", "src/v2").status.success());
    // A second owner entry is refused: an update is signed by the owner.
    w.fails(
        &["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "lsc", "keys/mallory.pub"],
        "lsc pkg owner update",
    );
}

#[test]
fn a_changed_release_or_log_is_refused() {
    let w = logged("tamper");
    w.ok(&["pkg", "lock", "app"]);
    // A review note: the tree hash covers package.lsc, so an edited
    // dependency line in a published manifest fails the fetch.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    let manifest = w.path("reg/lsc/json/1.0.0/package.lsc");
    std::fs::write(&manifest, "Package(name: \"lsc/json\", version: \"1.0.0\", capabilities: [])\n").unwrap();
    w.fails(&["pkg", "fetch", "app"], "has tree hash");
    w.fails(&["pkg", "lock", "app"], "has tree hash");
    std::fs::write(&manifest, "Package(name: \"lsc/json\", version: \"1.0.0\")\n").unwrap();
    w.ok(&["pkg", "fetch", "app"]);
    // A checkpoint signed by another key, with that key offered as the log's:
    // the client pinned the first key, and refuses.
    let mallory = std::fs::read_to_string(w.path("keys/mallory.pub")).unwrap();
    std::fs::write(w.path("reg/log/key.pub"), &mallory).unwrap();
    let signed = std::fs::read_to_string(w.path("reg/log/checkpoint")).unwrap();
    let (body, _) = signed.split_once("\n\n").unwrap();
    w.write("forged", &format!("{body}\n"));
    let out = Command::new("ssh-keygen")
        .args(["-q", "-Y", "sign", "-n", "lightscript-log", "-f"])
        .arg(w.path("keys/mallory"))
        .arg(w.path("forged"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let sig = std::fs::read_to_string(w.path("forged.sig")).unwrap();
    std::fs::write(w.path("reg/log/checkpoint"), format!("{body}\n\n{sig}")).unwrap();
    w.fails(&["pkg", "fetch", "app"], "not signed by its pinned log key");
}

/// The checkpoint's size line: the number of entries in the log.
fn log_size(w: &Workspace) -> usize {
    let text = std::fs::read_to_string(w.path("reg/log/checkpoint")).unwrap();
    text.lines().nth(1).unwrap().parse().unwrap()
}

/// A registry that hides its log is refused, both by a
/// client that pinned its key and by a lock that recorded its log.
#[test]
fn a_hidden_log_is_a_downgrade() {
    let w = logged("hidden");
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    std::fs::rename(w.path("reg/log"), w.path("reg/hidden")).unwrap();
    w.fails(&["pkg", "lock", "app"], "the registry may be hiding its log");
    // A fresh cache has no pin, but the lock records the log.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.fails(&["pkg", "lock", "app"], "the registry now shows no log");
    assert_eq!(std::fs::read_to_string(w.path("app/package.lock")).unwrap(), lock);
    // A hand-edited lock that drops the log entry is a diff in review, and
    // CI's `lsc pkg lock --check` refuses it.
    std::fs::rename(w.path("reg/hidden"), w.path("reg/log")).unwrap();
    w.ok(&["pkg", "fetch", "app"]);
    let mut local: String = lock
        .lines()
        .filter(|l| !["  owner", "  key", "  log"].iter().any(|p| l.starts_with(p)))
        .map(|l| format!("{l}\n"))
        .collect();
    local.push_str("  local  ../reg\n");
    w.write("app/package.lock", &local);
    // P4a: relocking would bring back a key the edited lock dropped, so the
    // gate names it before `--check` compares the text.
    w.fails(&["pkg", "lock", "--check", "app"], "is signed by a key new to package.lock");
}

/// A wrong or missing log key fails before any write.
#[test]
fn a_wrong_log_key_writes_nothing() {
    let w = logged("log-key");
    let before = std::fs::read_to_string(w.path("reg/log/checkpoint")).unwrap();
    w.write("src/v2/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/v2/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    w.fails(
        &[
            "pkg",
            "publish",
            "--registry",
            "reg",
            "--log-key",
            "keys/mallory",
            "--sign",
            "keys/alice",
            "src/v2",
        ],
        "is not this registry's log key",
    );
    w.fails(&["pkg", "publish", "--registry", "reg", "--sign", "keys/alice", "src/v2"], "needs `--log-key`");
    w.fails(
        &["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/mallory", "acme", "keys/bob.pub"],
        "is not this registry's log key",
    );
    assert!(!w.path("reg/lsc/json/1.1.0").exists());
    assert_eq!(std::fs::read_to_string(w.path("reg/log/checkpoint")).unwrap(), before);
    assert!(publish(&w, "keys/alice", "src/v2").status.success());
}

/// Concurrent publishes never corrupt the log. Each one
/// either lands or is refused by the write lock.
#[test]
fn parallel_publishes_keep_the_log_whole() {
    let w = logged("parallel");
    // Names far apart, so the confusable check never refuses one.
    let names: Vec<String> =
        ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"].map(String::from).to_vec();
    for name in &names {
        w.write(
            &format!("src/{name}/package.lsc"),
            &format!("Package(name: \"lsc/{name}\", version: \"1.0.0\")\n"),
        );
        w.write(&format!("src/{name}/m.lsc"), "pub fn m() -> int: 1\n");
    }
    let children: Vec<_> = names
        .iter()
        .map(|name| {
            let mut args: Vec<String> = PUBLISH.iter().map(|s| s.to_string()).collect();
            args.extend(["keys/alice".to_string(), format!("src/{name}")]);
            Command::new(lsc_test_compiler::path())
                .current_dir(&w.0)
                .env("LSC_CACHE", w.0.join("cache"))
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut landed = 0;
    for child in children {
        let out = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        if out.status.success() {
            landed += 1;
        } else {
            assert!(err.contains("another writer holds"), "{err}");
        }
    }
    assert_eq!(log_size(&w), 2 + landed);
    // The log still verifies from a fresh cache.
    w.ok(&["pkg", "lock", "app"]);
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.ok(&["pkg", "fetch", "app"]);
}

/// Retry: a publish that stopped after the copy can finish
/// with the same tree, never with another.
#[test]
fn a_publish_can_finish_after_a_stop() {
    let w = logged("retry");
    w.write("src/v2/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/v2/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    w.write("reg/lsc/json/1.1.0/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("reg/lsc/json/1.1.0/json.lsc", "pub fn one() -> int in 0..10: 3\n");
    let out = publish(&w, "keys/alice", "src/v2");
    assert!(String::from_utf8_lossy(&out.stderr).contains("already published"));
    assert_eq!(log_size(&w), 2);
    w.write("reg/lsc/json/1.1.0/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    assert!(publish(&w, "keys/alice", "src/v2").status.success());
    assert_eq!(log_size(&w), 3);
}

/// The key checks: owner names, and distinct keys.
#[test]
fn owner_names_and_keys_are_checked() {
    let w = logged("owners");
    let add = |name: &str| -> Vec<String> {
        ["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", name, "keys/bob.pub"]
            .map(String::from)
            .to_vec()
    };
    for bad in ["log", "A", "acme\nsig", "../x", "x"] {
        let args = add(bad);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        w.fails(&args, "is not an owner name");
    }
    w.fails(
        &[
            "pkg",
            "owner",
            "add",
            "--registry",
            "reg",
            "--log-key",
            "keys/log",
            "--threshold",
            "2",
            "acme",
            "keys/bob.pub",
            "keys/bob.pub",
        ],
        "number of distinct keys, 1",
    );
    assert_eq!(log_size(&w), 2);
    w.ok(&["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "acme", "keys/bob.pub"]);
}

#[test]
fn a_rewritten_log_does_not_extend_the_one_seen() {
    let w = logged("fork");
    w.ok(&["pkg", "lock", "app"]);
    // The operator starts the log again with the same keys: the client
    // remembers the old checkpoint and refuses the new history.
    std::fs::remove_dir_all(w.path("reg")).unwrap();
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "lsc", "keys/bob.pub"]);
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 7\n");
    assert!(publish(&w, "keys/bob", "src/json").status.success());
    w.write("src/pad/package.lsc", "Package(name: \"lsc/pad\", version: \"1.0.0\")\n");
    w.write("src/pad/p.lsc", "pub fn p() -> int: 1\n");
    assert!(publish(&w, "keys/bob", "src/pad").status.success());
    w.fails(&["pkg", "fetch", "app"], "forked or shrank");
}

/// A review finding: a log with no checkpoint is a broken log, never
/// a P2 registry, so no unsigned publish burns a version.
#[test]
fn a_log_without_its_checkpoint_is_broken() {
    let w = logged("no-checkpoint");
    std::fs::rename(w.path("reg/log/checkpoint"), w.path("checkpoint.away")).unwrap();
    w.write("src/v2/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/v2/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    w.fails(&["pkg", "publish", "--registry", "reg", "src/v2"], "needs `--log-key`");
    w.fails(&PUBLISH.iter().copied().chain(["keys/alice", "src/v2"]).collect::<Vec<_>>(), "checkpoint");
    w.fails(&["pkg", "lock", "app"], "checkpoint");
    assert!(!w.path("reg/lsc/json/1.1.0").exists());
    std::fs::rename(w.path("checkpoint.away"), w.path("reg/log/checkpoint")).unwrap();
    assert!(publish(&w, "keys/alice", "src/v2").status.success());
    // A second `registry init` is refused.
    w.fails(
        &["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"],
        "never started twice",
    );
}

/// Each command takes only its own flags, each once.
#[test]
fn commands_refuse_flags_they_do_not_use() {
    let w = logged("flags");
    w.fails(&["pkg", "fetch", "--check", "app"], "does not take `--check`");
    w.fails(&["pkg", "lock", "--registry", "reg", "app"], "does not take `--registry`");
    w.fails(&["pkg", "lock", "--sign", "keys/alice", "app"], "does not take `--sign`");
    w.fails(
        &["pkg", "publish", "--registry", "reg", "--registry", "other", "--log-key", "keys/log", "src/json"],
        "`--registry` is given twice",
    );
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "lock", "--check", "app"]);
    w.fails(&["pkg", "lock", "--check", "--check", "app"], "`--check` is given twice");
}

/// A review note: a P2 registry from before the owner
/// `log` was reserved keeps working, whatever its `log/...` packages are
/// named, and `registry init` says what to do with them.
#[test]
fn legacy_log_packages_stay_p2() {
    let w = Workspace::new("legacy");
    w.write("src/json/package.lsc", "Package(name: \"lsc/json\", version: \"1.0.0\")\n");
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 1\n");
    for name in ["checkpoint", "lock", "tile", "util"] {
        std::fs::create_dir_all(w.path(&format!("reg/log/{name}/1.0.0"))).unwrap();
    }
    w.ok(&["pkg", "publish", "--registry", "reg", "src/json"]);
    w.fails(
        &["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"],
        "holds packages from before the owner `log` was reserved",
    );
    // With them moved out, the log starts.
    std::fs::rename(w.path("reg/log"), w.path("legacy")).unwrap();
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
}
