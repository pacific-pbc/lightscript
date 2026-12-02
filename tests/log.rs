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

/// `lsc` with LSC_PKG_MIRRORS set to `mirrors`, or unset where it is
/// `None`, whatever the host sets.
fn lsc_mirrors(w: &Workspace, args: &[&str], mirrors: Option<&str>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(&w.0).env("LSC_CACHE", w.0.join("cache")).env_remove("LSC_PKG_MIRRORS");
    if let Some(bases) = mirrors {
        command.env("LSC_PKG_MIRRORS", bases);
    }
    command.args(args).output().unwrap()
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

const DEPS_TOOL: &str =
    "[\n  Registry(at: \"../reg\")\n  Dep(name: \"tool\", pkg: \"pacific/tool\", version: \"1.0\")\n]\n";

/// A deps.lsc folder, `dapp`, locked against the logged registry, and
/// `eapp`, locked against `evil`, a registry with no log whose `pacific/tool`
/// 1.0.0 has other files; both releases' tars in the folder mirror
/// `by-hash/`, with the logged registry's log under `by-hash/registry/reg/`.
/// The registry is then emptied and the cache keeps only this host's trust
/// record (the log key it pinned and the checkpoint it saw), so only the
/// mirror serves the release and the log.
fn mirrored_log(name: &str) -> Workspace {
    let w = logged(name);
    // The log before `pacific/tool` is published, as a stale mirror holds it.
    copy_tree(&w.path("reg/log"), &w.path("stale/registry/reg/log"));
    let ok = |w: &Workspace, args: &[&str]| {
        let out = lsc_mirrors(w, args, None);
        assert!(out.status.success(), "lsc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    ok(
        &w,
        &["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "pacific", "keys/alice.pub"],
    );
    w.write("src/tool/package.lsc", "Package(name: \"pacific/tool\", version: \"1.0.0\")\n");
    w.write("src/tool/tool.lsc", "pub fn one() -> int in 0..10: 1\n");
    let out = publish(&w, "keys/alice", "src/tool");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    w.write("dapp/deps.lsc", DEPS_TOOL);
    w.write("src/evil/package.lsc", "Package(name: \"pacific/tool\", version: \"1.0.0\")\n");
    w.write("src/evil/tool.lsc", "pub fn one() -> int in 0..10: 7\n");
    ok(&w, &["pkg", "publish", "--registry", "evil", "src/evil"]);
    w.write("eapp/deps.lsc", &DEPS_TOOL.replace("../reg", "../evil"));
    for app in ["dapp", "eapp"] {
        ok(&w, &["pkg", "lock", app]);
        ok(&w, &["pkg", "mirror", app, "--to", "by-hash"]);
    }
    copy_tree(&w.path("reg/log"), &w.path("by-hash/registry/reg/log"));
    std::fs::rename(w.path("cache/registries"), w.path("registries-kept")).unwrap();
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    std::fs::create_dir_all(w.path("cache")).unwrap();
    std::fs::rename(w.path("registries-kept"), w.path("cache/registries")).unwrap();
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    std::fs::create_dir_all(w.path("reg")).unwrap();
    w
}

/// With LSC_PKG_MIRRORS set, `lsc pkg lock --check` reads the registry's
/// log through the mirror, at `<base>/registry/<registry>/log/`, and checks
/// what the registry route checks: each locked tree is
/// the one the log states, the checkpoint is signed by the key this host
/// pinned (never one the mirror offers), `--bzl` and the update gates hold,
/// and a mirror without the log fails naming each source.
#[test]
fn mirror_lock_check_reads_the_log_through_the_mirror() {
    let w = mirrored_log("mirror-lock-check");
    let url = format!("file://{}", w.path("by-hash").display());
    let check = |w: &Workspace, flags: &[&str]| {
        let mut args = vec!["pkg", "lock", "--check"];
        args.extend_from_slice(flags);
        args.push("dapp");
        lsc_mirrors(w, &args, Some(&url))
    };
    let fails = |out: Output, message: &str| {
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success(), "lock --check succeeded; expected `{message}`");
        assert!(err.contains(message), "expected `{message}` in:\n{err}");
    };
    // Without the mirror, the check reads the registry, which shows no log.
    assert!(!lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], None).status.success());
    let out = check(&w, &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let lock = std::fs::read_to_string(w.path("dapp/deps.lock")).unwrap();
    assert!(lock.contains("  log    ../reg "), "{lock}");
    // A hand-edited lock naming another tree the mirror holds, with its tar:
    // the files agree with the lock, but the log states the release's tree.
    let evil = std::fs::read_to_string(w.path("eapp/deps.lock")).unwrap();
    let tree =
        |text: &str| text.split("pacific/tool 1.0.0\n  tree   sha256:").nth(1).unwrap()[..64].to_string();
    let tar = |text: &str| text.lines().find(|l| l.starts_with("  tar ")).unwrap().to_string();
    assert_ne!(tree(&lock), tree(&evil));
    let swapped = lock.replace(&tree(&lock), &tree(&evil)).replace(&tar(&lock), &tar(&evil));
    w.write("dapp/deps.lock", &swapped);
    let out = check(&w, &[]);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    // What the checked log states fails at once, not as a log that could
    // not be read.
    assert!(!err.contains("Could not read the log"), "{err}");
    fails(out, "but the registry's log states sha256:");
    w.write("dapp/deps.lock", &lock);
    // `--bzl` asks for deps.lock.bzl, which is not there.
    fails(check(&w, &["--bzl"]), "dapp/deps.lock.bzl is not current: run `lsc pkg lock dapp`");
    // The update gates: an acceptance that names a change the build lacks.
    w.write(
        "dapp/deps.lsc",
        &DEPS_TOOL.replace("]\n", "  Accept(accept: [NewPackage(pkg: \"pacific/other\")])\n]\n"),
    );
    fails(check(&w, &[]), "names a change the build does not have");
    w.write("dapp/deps.lsc", DEPS_TOOL);
    // A checkpoint signed by another key, with that key offered as the
    // log's: the pinned key refuses it, and no other source serves the log.
    let served = w.path("by-hash/registry/reg/log");
    let signed = std::fs::read_to_string(served.join("checkpoint")).unwrap();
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
    std::fs::write(served.join("checkpoint"), format!("{body}\n\n{sig}")).unwrap();
    std::fs::copy(w.path("keys/mallory.pub"), served.join("key.pub")).unwrap();
    fails(check(&w, &[]), "not signed by its pinned log key");
    std::fs::write(served.join("checkpoint"), &signed).unwrap();
    // A mirror without the log names each source it tried.
    std::fs::rename(w.path("by-hash/registry"), w.path("by-hash/away")).unwrap();
    let out = check(&w, &[]);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(err.contains("Could not read the log of the registry `"), "{err}");
    assert!(err.contains(&format!("{url}/registry/reg/log/: ")), "{err}");
    std::fs::rename(w.path("by-hash/away"), w.path("by-hash/registry")).unwrap();
    let out = check(&w, &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A plain HTTP server on 127.0.0.1 for the files under `root`, for the
/// rest of the test: GET and HEAD, each answered 200 with the file or 404.
/// Each request's path is added to the returned list.
fn http_serve(root: PathBuf) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let paths = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = paths.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut header = String::new();
                match reader.read_line(&mut header) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if header.trim().is_empty() => break,
                    Ok(_) => {}
                }
            }
            let mut words = line.split_whitespace();
            let method = words.next().unwrap_or("").to_string();
            let path = words.next().unwrap_or("").to_string();
            log.lock().unwrap().push(path.clone());
            let file = root.join(path.trim_start_matches('/'));
            let body = if path.contains("..") || !file.is_file() { None } else { std::fs::read(&file).ok() };
            let _ = match body {
                Some(bytes) => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    stream
                        .write_all(head.as_bytes())
                        .and_then(|_| if method == "HEAD" { Ok(()) } else { stream.write_all(&bytes) })
                }
                None => stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            };
        }
    });
    (base, paths)
}

/// The real mirror is plain `http://` on the tailnet: `lsc pkg lock --check`
/// reads the release and the registry's log from an `http://` base, and
/// asks it only for the tar and the log's checkpoint and tiles, never a
/// key.
#[test]
fn mirror_lock_check_reads_the_log_over_http() {
    let w = mirrored_log("mirror-lock-check-http");
    let (base, paths) = http_serve(w.path("by-hash"));
    let out = lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(&base));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let asked = paths.lock().unwrap().clone();
    assert!(asked.iter().any(|p| p == "/registry/reg/log/checkpoint"), "{asked:?}");
    assert!(asked.iter().any(|p| p.starts_with("/registry/reg/log/tile/entries/")), "{asked:?}");
    assert!(asked.iter().any(|p| p.starts_with("/registry/reg/log/tile/0/")), "{asked:?}");
    assert!(asked.iter().any(|p| p.starts_with("/sha256-") && p.ends_with(".tar")), "{asked:?}");
    for p in &asked {
        let allowed = p == "/registry/reg/log/checkpoint"
            || p.starts_with("/registry/reg/log/tile/")
            || (p.starts_with("/sha256-") && p.ends_with(".tar"));
        assert!(allowed, "asked for {p}: {asked:?}");
    }
}

/// The log key is the one lsc pins or this host pinned before: on a host
/// that has pinned none, the mirror's log is not read on its say-so.
#[test]
fn mirror_lock_check_needs_a_pinned_log_key() {
    let w = mirrored_log("mirror-lock-check-unpinned");
    std::fs::remove_dir_all(w.path("cache/registries")).unwrap();
    let url = format!("file://{}", w.path("by-hash").display());
    let out = lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(&url));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(err.contains("this host has not pinned the log key of `"), "{err}");
}

/// A checked log that shows a locked release blocked fails at once, since a
/// block is final: a later source whose log is older, and shows the
/// release unblocked, is never tried.
#[test]
fn mirror_lock_check_fails_on_a_block_in_a_checked_log() {
    let w = mirrored_log("mirror-lock-check-blocked");
    let url = |dir: &str| format!("file://{}", w.path(dir).display());
    // The log as it is now, with the release unblocked, as a mirror that
    // has not caught up holds it.
    copy_tree(&w.path("by-hash/registry/reg/log"), &w.path("unblocked/registry/reg/log"));
    let out = lsc_mirrors(
        &w,
        &[
            "pkg",
            "block",
            "--registry",
            "reg-away",
            "--log-key",
            "keys/log",
            "pacific/tool",
            "1.0.0",
            "malware",
        ],
        None,
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    copy_tree(&w.path("reg-away/log"), &w.path("blocked/registry/reg/log"));
    // The release's tar is under `by-hash/` alone, which every check names
    // last; its log is the unblocked one too.
    let check = |bases: &str| {
        let bases = format!("{bases},{}", url("by-hash"));
        lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(&bases))
    };
    // The unblocked copy first passes: what a stale mirror can still hide.
    let out = check(&url("unblocked"));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = check(&format!("{},{}", url("blocked"), url("unblocked")));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "a block in the first source passed");
    assert!(err.contains("`pacific/tool` 1.0.0 is blocked: ") && err.contains("malware"), "{err}");
    assert!(!err.contains("Could not read the log"), "{err}");
}

/// The checkpoint's size line in the signed checkpoint file at `path`.
fn checkpoint_size(w: &Workspace, path: &str) -> usize {
    let text = std::fs::read_to_string(w.path(path)).unwrap();
    text.lines().nth(1).unwrap().parse().unwrap()
}

/// In a `mirrored_log` workspace, another history signed by the same log
/// key, of the seen checkpoint's size, with `origin`: the registry `dir`
/// holds `lsc/json` 1.0.0 with another tree, then two more releases, and a
/// mirror base `<dir>-base` serves its log where the logged registry's
/// belongs, at `registry/reg/log`. Gives the seen checkpoint's size.
fn other_history(w: &Workspace, dir: &str, origin: &str) -> usize {
    let ok = |args: &[&str]| {
        let out = lsc_mirrors(w, args, None);
        assert!(out.status.success(), "lsc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    ok(&["pkg", "registry", "init", dir, "--origin", origin, "--log-key", "keys/log"]);
    ok(&["pkg", "owner", "add", "--registry", dir, "--log-key", "keys/log", "lsc", "keys/bob.pub"]);
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 7\n");
    for name in ["alpha", "bravo"] {
        w.write(
            &format!("src/{name}/package.lsc"),
            &format!("Package(name: \"lsc/{name}\", version: \"1.0.0\")\n"),
        );
        w.write(&format!("src/{name}/m.lsc"), "pub fn m() -> int: 1\n");
    }
    for src in ["src/json", "src/alpha", "src/bravo"] {
        ok(&["pkg", "publish", "--registry", dir, "--log-key", "keys/log", "--sign", "keys/bob", src]);
    }
    let seen = checkpoint_size(w, "reg-away/log/checkpoint");
    assert_eq!(checkpoint_size(w, &format!("{dir}/log/checkpoint")), seen);
    copy_tree(&w.path(&format!("{dir}/log")), &w.path(&format!("{dir}-base/registry/reg/log")));
    seen
}

/// A review finding: a base whose checkpoint is signed under the pinned key
/// and as large as the one this host saw, but does not extend it, shows
/// the log forked. That fails at once, as a block does, and a later
/// source that serves the honest log is never tried. An older checkpoint,
/// the honest log before its last entries, is still passed over.
#[test]
fn mirror_lock_check_fails_on_a_fork_of_the_seen_checkpoint() {
    let w = mirrored_log("mirror-lock-check-fork");
    let url = |dir: &str| format!("file://{}", w.path(dir).display());
    // Another history under the same origin and log key.
    let seen = other_history(&w, "forked", "test.local/reg");
    let url_forked = url("forked-base");
    let check = |bases: &str| lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(bases));
    let out = check(&format!("{url_forked},{}", url("by-hash")));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "a fork in the first source passed");
    assert!(err.contains("forked or shrank"), "{err}");
    assert!(err.contains(&format!("as read at `{url_forked}/registry/reg/log/`")), "{err}");
    assert!(!err.contains("Could not read the log"), "{err}");
    // The stale log is older than the checkpoint this host saw: it is
    // passed over for the next base, which serves the log.
    assert!(checkpoint_size(&w, "stale/registry/reg/log/checkpoint") < seen);
    let out = check(&format!("{},{}", url("stale"), url("by-hash")));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = check(&url("stale"));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(err.contains("Could not read the log of the registry `"), "{err}");
    assert!(err.contains(&format!("{}/registry/reg/log/: ", url("stale"))), "{err}");
}

/// A review finding: a log key may sign the logs of registries of other
/// origins, so a base serving a checkpoint of another origin under the
/// pinned key, as large as the one this host saw, shows another log, not a
/// fork of this one. It is passed over for the next base, as a base that
/// serves no log is, and alone it is named in the list of sources tried.
#[test]
fn mirror_lock_check_passes_over_a_checkpoint_of_another_origin() {
    let w = mirrored_log("mirror-lock-check-origin");
    let url = |dir: &str| format!("file://{}", w.path(dir).display());
    other_history(&w, "other", "other.local/reg");
    let url_other = url("other-base");
    let check = |bases: &str| lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(bases));
    let out = check(&format!("{url_other},{}", url("by-hash")));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = check(&url_other);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "a log of another origin alone passed");
    assert!(err.contains("Could not read the log of the registry `"), "{err}");
    assert!(err.contains(&format!("{url_other}/registry/reg/log/: ")), "{err}");
    assert!(err.contains("the log's origin changed from `test.local/reg` to `other.local/reg`"), "{err}");
}

/// The log's sources in order: each base, then the registry. A base with
/// no log, or with an older log that lacks the locked release, is passed
/// over for the next base; with no base serving it, the registry does.
#[test]
fn mirror_lock_check_falls_through_to_a_later_source() {
    let w = mirrored_log("mirror-lock-check-sources");
    let url = |dir: &str| format!("file://{}", w.path(dir).display());
    let check = |bases: &str| lsc_mirrors(&w, &["pkg", "lock", "--check", "dapp"], Some(bases));
    // The first base has no log at all.
    std::fs::create_dir_all(w.path("bare")).unwrap();
    let out = check(&format!("{},{}", url("bare"), url("by-hash")));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // This host forgets the checkpoint it saw, which an older log does not
    // extend, and keeps its key.
    let forget = || {
        for entry in std::fs::read_dir(w.path("cache/registries")).unwrap() {
            let dir = entry.unwrap().path();
            for name in ["checkpoint", "received"] {
                let file = dir.join(name);
                if file.is_dir() {
                    std::fs::remove_dir_all(&file).unwrap();
                } else if file.exists() {
                    std::fs::remove_file(&file).unwrap();
                }
            }
        }
    };
    // The first base's log is older than the release.
    forget();
    let out = check(&format!("{},{}", url("stale"), url("by-hash")));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // The stale log alone: the release is not in it, and the registry is gone.
    forget();
    let out = check(&url("stale"));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(err.contains("`pacific/tool` 1.0.0 is not in the registry's log"), "{err}");
    // No base serves the log, and the registry is back: it serves it.
    std::fs::rename(w.path("by-hash/registry"), w.path("by-hash-log")).unwrap();
    std::fs::remove_dir(w.path("reg")).unwrap();
    std::fs::rename(w.path("reg-away"), w.path("reg")).unwrap();
    let out = check(&url("by-hash"));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
