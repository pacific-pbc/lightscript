//! P3b: key rotation, owner transfer, yanks and blocks.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("owners").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("keys")).unwrap();
        let w = Workspace(dir);
        for key in ["log", "alice", "bob", "carol"] {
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

    /// Runs `lsc`, which must succeed, and returns its stdout and stderr.
    fn ok(&self, args: &[&str]) -> (String, String) {
        let output = self.lsc(args);
        let err = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "lsc {args:?}: {err}");
        (String::from_utf8_lossy(&output.stdout).into_owned(), err)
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

    fn lock(&self) -> String {
        std::fs::read_to_string(self.path("app/package.lock")).unwrap()
    }

    fn public(&self, key: &str) -> String {
        std::fs::read_to_string(self.path(&format!("keys/{key}.pub")))
            .unwrap()
            .split(' ')
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const REG: [&str; 4] = ["--registry", "reg", "--log-key", "keys/log"];

fn args<'a>(head: &[&'a str], tail: &[&'a str]) -> Vec<&'a str> {
    head.iter().chain(REG.iter()).chain(tail).copied().collect()
}

/// Publishes `lsc/json` at `version`, whose `one()` returns `value`,
/// signed by `key`.
fn publish(w: &Workspace, version: &str, value: u32, key: &str) {
    let src = format!("src/json-{version}");
    w.write(&format!("{src}/package.lsc"), &format!("Package(name: \"lsc/json\", version: \"{version}\")\n"));
    w.write(&format!("{src}/json.lsc"), &format!("pub fn one() -> int in 0..10: {value}\n"));
    w.ok(&args(&["pkg", "publish"], &["--sign", key, &src]));
}

/// The app's manifest, requiring `lsc/json` at `version` or newer.
fn app(w: &Workspace, version: &str) {
    w.write(
        "app/package.lsc",
        &format!("Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"{version}\")])\n"),
    );
    w.write("app/main.lsc", "import json\n\nfn main[log](): print(json.one())\n");
}

/// A registry with a log, the owner `lsc` (key alice), `lsc/json` 1.0.0,
/// and an app locked to it.
fn logged(name: &str) -> Workspace {
    let w = Workspace::new(name);
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&args(&["pkg", "owner", "add"], &["lsc", "keys/alice.pub"]));
    publish(&w, "1.0.0", 1, "keys/alice");
    app(&w, "1.0");
    w.ok(&["pkg", "lock", "app"]);
    w
}

#[test]
fn a_rotation_keeps_old_releases_and_shows_in_the_lock() {
    let w = logged("rotate");
    // An update states its threshold.
    w.fails(
        &args(
            &["pkg", "owner", "update"],
            &["--sign", "keys/alice", "--sign", "keys/bob", "lsc", "keys/bob.pub"],
        ),
        "needs `--threshold <n>`",
    );
    // The new key must accept; the old key must authorize.
    w.fails(
        &args(
            &["pkg", "owner", "update"],
            &["--threshold", "1", "--sign", "keys/alice", "lsc", "keys/bob.pub"],
        ),
        "signatures of its new keys",
    );
    w.fails(
        &args(
            &["pkg", "owner", "update"],
            &["--threshold", "1", "--sign", "keys/bob", "lsc", "keys/bob.pub"],
        ),
        "signatures of its current keys",
    );
    w.ok(&args(
        &["pkg", "owner", "update"],
        &["--threshold", "1", "--sign", "keys/alice", "--sign", "keys/bob", "lsc", "keys/bob.pub"],
    ));
    // alice no longer publishes; bob does.
    w.write("src/json-1.1.0/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/json-1.1.0/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    w.fails(
        &args(&["pkg", "publish"], &["--sign", "keys/alice", "src/json-1.1.0"]),
        "is not a key of the owner `lsc`",
    );
    publish(&w, "1.1.0", 2, "keys/bob");
    // The old lock still fetches: 1.0.0 was signed by alice when she owned it.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.ok(&["pkg", "fetch", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]).0, "1\n");
    // Moving to 1.1 prints a notice, and the key line changes to bob's.
    app(&w, "1.1");
    // P4a: bob's key is new to the lock, so the manifest must accept it.
    w.fails(&["pkg", "lock", "app"], "is signed by a key new to package.lock");
    let out = Command::new("ssh-keygen").args(["-l", "-f"]).arg(w.path("keys/bob.pub")).output().unwrap();
    let fp = String::from_utf8_lossy(&out.stdout).split(' ').nth(1).unwrap().to_string();
    let manifest = std::fs::read_to_string(w.path("app/package.lsc")).unwrap();
    let accepted =
        manifest.replacen("])\n", &format!("], accept: [NewKey(pkg: \"lsc/json\", key: \"{fp}\")])\n"), 1);
    w.write("app/package.lsc", &accepted);
    let (_, err) = w.ok(&["pkg", "lock", "app"]);
    assert!(err.contains("the owner `lsc` changed its keys at log entry 2"), "{err}");
    assert!(w.lock().contains(&format!("  key    {}\n", w.public("bob"))), "{}", w.lock());
    assert_eq!(w.ok(&["run", "--dev", "app"]).0, "2\n");
}

#[test]
fn a_transfer_needs_the_new_holder_to_accept() {
    let w = logged("transfer");
    // A transfer to carol and bob, two of two: both must sign, and alice.
    w.fails(
        &args(
            &["pkg", "owner", "update"],
            &[
                "--threshold",
                "2",
                "--sign",
                "keys/alice",
                "--sign",
                "keys/bob",
                "lsc",
                "keys/bob.pub",
                "keys/carol.pub",
            ],
        ),
        "needs 2 signatures of its new keys",
    );
    w.ok(&args(
        &["pkg", "owner", "update"],
        &[
            "--threshold",
            "2",
            "--sign",
            "keys/alice",
            "--sign",
            "keys/bob",
            "--sign",
            "keys/carol",
            "lsc",
            "keys/bob.pub",
            "keys/carol.pub",
        ],
    ));
    w.write("src/json-1.1.0/package.lsc", "Package(name: \"lsc/json\", version: \"1.1.0\")\n");
    w.write("src/json-1.1.0/json.lsc", "pub fn one() -> int in 0..10: 2\n");
    w.fails(&args(&["pkg", "publish"], &["--sign", "keys/bob", "src/json-1.1.0"]), "needs 2 signatures");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/bob", "--sign", "keys/carol", "src/json-1.1.0"]));
}

#[test]
fn a_yank_keeps_old_locks_and_refuses_new_ones() {
    let w = logged("yank");
    w.fails(&args(&["pkg", "yank"], &["lsc/json", "1.0.0", "bug"]), "needs the owner's `--sign <key>`");
    w.ok(&args(&["pkg", "yank"], &["--sign", "keys/alice", "lsc/json", "1.0.0", "wrong results for 0"]));
    // The lock already selects it: it stays, with a warning.
    let (_, err) = w.ok(&["pkg", "lock", "app"]);
    assert!(err.contains("`lsc/json` 1.0.0 is yanked: wrong results for 0; the lock keeps it"), "{err}");
    let (_, err) = w.ok(&["pkg", "fetch", "app"]);
    assert!(err.contains("is yanked"), "{err}");
    let (out, err) = w.ok(&["run", "--dev", "app"]);
    assert_eq!(out, "1\n");
    assert!(
        err.contains(
            "warning: `lsc/json` 1.0.0 is yanked: wrong results for 0 (as of the registry's log at size"
        ),
        "{err}"
    );
    // A new lock never picks it.
    std::fs::remove_file(w.path("app/package.lock")).unwrap();
    w.fails(&["pkg", "lock", "app"], "`lsc/json` 1.0.0 is yanked: wrong results for 0: require a version");
    // An unyank takes it back.
    w.ok(&args(&["pkg", "unyank"], &["--sign", "keys/alice", "lsc/json", "1.0.0", "false alarm"]));
    let (_, err) = w.ok(&["pkg", "lock", "app"]);
    assert!(!err.contains("yanked"), "{err}");
    let (_, err) = w.ok(&["run", "--dev", "app"]);
    assert!(!err.contains("yanked"), "{err}");
}

#[test]
fn a_block_withholds_the_files_for_good() {
    let w = logged("block");
    w.ok(&["pkg", "fetch", "app"]);
    w.ok(&args(&["pkg", "block"], &["lsc/json", "1.0.0", "malware, reported by a user"]));
    assert!(!w.path("reg/lsc/json/1.0.0").exists());
    // The note: the trust record is only as fresh as the last
    // fetch, so an offline build that has not fetched since still builds.
    assert_eq!(w.ok(&["run", "--dev", "app"]).0, "1\n");
    // lock and fetch see the block, and the offline build then refuses it.
    w.fails(
        &["pkg", "lock", "app"],
        "`lsc/json` 1.0.0 is blocked: malware, reported by a user (blocked by the registry's operator)",
    );
    w.fails(&["pkg", "fetch", "app"], "is blocked");
    w.fails(&["run", "--dev", "app"], "`lsc/json` 1.0.0 is blocked: malware, reported by a user (blocked by the registry's operator) (as of the registry's log at size");
    // The version is never reused, and a block is final.
    w.fails(&args(&["pkg", "publish"], &["--sign", "keys/alice", "src/json-1.0.0"]), "already in the log");
    w.fails(
        &args(&["pkg", "block"], &["--sign", "keys/alice", "lsc/json", "1.0.0", "again"]),
        "a block is final",
    );
    // A new version builds again.
    publish(&w, "1.0.1", 3, "keys/alice");
    app(&w, "1.0.1");
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]).0, "3\n");
}

#[test]
fn an_owner_blocks_its_own_release() {
    let w = logged("owner-block");
    w.fails(
        &args(&["pkg", "block"], &["--sign", "keys/bob", "lsc/json", "1.0.0", "x"]),
        "is not a key of the owner",
    );
    w.ok(&args(&["pkg", "block"], &["--sign", "keys/alice", "lsc/json", "1.0.0", "published a secret"]));
    w.fails(&["pkg", "lock", "app"], "published a secret (blocked by its owner)");
}

/// A new owner or package name confusable with an existing one waits
/// for the registry operator's review, given as `--confusable-ok`.
#[test]
fn confusable_names_wait_for_the_operator() {
    let w = logged("confusable");
    w.ok(&args(&["pkg", "owner", "add"], &["pacific", "keys/bob.pub"]));
    for name in ["pacifc", "pacif1c", "pac_ific"] {
        w.fails(
            &args(&["pkg", "owner", "add"], &[name, "keys/carol.pub"]),
            "is confusable with the existing owner `pacific`",
        );
    }
    w.fails(
        &args(&["pkg", "owner", "add"], &["--confusable-ok", "lsc", "pacifc", "keys/carol.pub"]),
        "`--confusable-ok pacific`",
    );
    w.ok(&args(&["pkg", "owner", "add"], &["--confusable-ok", "pacific", "pacifc", "keys/carol.pub"]));
    // A new package name inside an owner, confusable with one it has.
    w.write("src/jsn/package.lsc", "Package(name: \"lsc/jsn\", version: \"1.0.0\")\n");
    w.write("src/jsn/j.lsc", "pub fn j() -> int: 1\n");
    w.fails(
        &args(&["pkg", "publish"], &["--sign", "keys/alice", "src/jsn"]),
        "`jsn` is confusable with the existing package of `lsc` `json`",
    );
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/alice", "--confusable-ok", "json", "src/jsn"]));
    // A new version of an existing name is not checked, and another owner's
    // names do not count.
    publish(&w, "1.1.0", 2, "keys/alice");
    w.write("src/pjson/package.lsc", "Package(name: \"pacific/jsom\", version: \"1.0.0\")\n");
    w.write("src/pjson/j.lsc", "pub fn j() -> int: 1\n");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/bob", "src/pjson"]));
    // The case: `lsd` resembles both `lsc` and `lsa`. The error
    // lists both, and the operator must name both.
    w.ok(&args(&["pkg", "owner", "add"], &["--confusable-ok", "lsc", "lsa", "keys/carol.pub"]));
    w.fails(
        &args(&["pkg", "owner", "add"], &["lsd", "keys/carol.pub"]),
        "confusable with the existing owner `lsc`, `lsa`",
    );
    w.fails(
        &args(&["pkg", "owner", "add"], &["--confusable-ok", "lsc", "lsd", "keys/carol.pub"]),
        "--confusable-ok lsa",
    );
    w.ok(&args(
        &["pkg", "owner", "add"],
        &["--confusable-ok", "lsc", "--confusable-ok", "lsa", "lsd", "keys/carol.pub"],
    ));
}
