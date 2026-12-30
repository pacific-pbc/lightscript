//! Versioned packages from a local registry, Minimal Version Selection,
//! the cache, fetch, vendor and offline builds.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str, files: &[(&str, &str)]) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("registry").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Workspace(dir)
    }

    fn lsc(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .current_dir(&self.0)
            .env("LSC_CACHE", self.0.join("cache"))
            // A host's mirror setting would send the fetch to its mirror.
            .env_remove("LSC_PKG_MIRRORS")
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.lsc(args);
        assert!(output.status.success(), "lsc {args:?}: {}", stderr(&output));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn fails(&self, args: &[&str], message: &str) {
        let output = self.lsc(args);
        assert!(!output.status.success(), "lsc {args:?} succeeded");
        assert!(
            stderr(&output).contains(message),
            "lsc {args:?}: expected `{message}` in:\n{}",
            stderr(&output)
        );
    }

    fn path(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    /// `lsc` with `args`, `PATH` starting at `bin` and `vars` set.
    fn lsc_env(&self, args: &[&str], bin: &Path, vars: &[(&str, &Path)]) -> Output {
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let mut command = Command::new(lsc_test_compiler::path());
        command.current_dir(&self.0).env("LSC_CACHE", self.0.join("cache")).env("PATH", path);
        // A host's mirror setting would send the fetch to its mirror; a
        // test that wants one sets it in `vars` (`with_mirrors`).
        command.env_remove("LSC_PKG_MIRRORS");
        for (name, value) in vars {
            command.env(name, value);
        }
        command.args(args).output().unwrap()
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn manifest(name: &str, version: &str, caps: &str, deps: &str) -> String {
    format!("Package(name: \"{name}\", version: \"{version}\", capabilities: [{caps}], deps: [{deps}])\n")
}

const APP_MAIN: &str = "import json\n\nfn main[log](): print(json.one() + json.two())\n";

fn app_manifest(deps: &str) -> String {
    format!(
        "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [{deps}])\n"
    )
}

/// A workspace with `util` 1.0.0 and 1.1.0 and `json` 1.2.0 published.
fn published(name: &str) -> Workspace {
    let w = Workspace::new(
        name,
        &[
            ("src/util10/package.lsc", &manifest("lsc/util", "1.0.0", "", "")),
            ("src/util10/u.lsc", "pub fn two() -> int in 0..10: 1\n"),
            ("src/util11/package.lsc", &manifest("lsc/util", "1.1.0", "", "")),
            ("src/util11/u.lsc", "pub fn two() -> int in 0..10: 2\n"),
            (
                "src/json/package.lsc",
                &manifest(
                    "lsc/json",
                    "1.2.0",
                    "",
                    "Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.0\")",
                ),
            ),
            (
                "src/json/json.lsc",
                "import util\n\npub fn one() -> int in 0..10: 1\n\npub fn two() -> int in 0..10: util.two()\n",
            ),
            ("app/package.lsc", &app_manifest("Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")")),
            ("app/main.lsc", APP_MAIN),
        ],
    );
    for src in ["src/util10", "src/util11", "src/json"] {
        let hash = w.ok(&["pkg", "publish", "--registry", "reg", src]);
        assert!(hash.starts_with("sha256:"), "{hash}");
    }
    w
}

#[test]
fn lock_fetch_and_build_offline() {
    let w = published("lock_fetch_and_build_offline");
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/json 1.2.0\n  tree   sha256:"), "{lock}");
    assert!(lock.contains("  local  ../reg\n"), "{lock}");
    // MVS: json needs util 1.0, and nothing asks for more.
    assert!(lock.contains("lsc/util 1.0.0\n"), "{lock}");
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
    // Offline: the build reads the cache, never the registry.
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
    std::fs::rename(w.path("reg-away"), w.path("reg")).unwrap();
    // A fresh cache needs `lsc pkg fetch`.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.fails(&["check", "--dev", "app"], "run `lsc pkg fetch app`");
    w.ok(&["pkg", "fetch", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
}

#[test]
fn minimal_version_selection_takes_the_highest_minimum() {
    let w = published("minimal_version_selection_takes_the_highest_minimum");
    // The app asks for util 1.1 as well: MVS picks 1.1.0 for both.
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest(
            "Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\"), Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.1\")",
        ),
    )
    .unwrap();
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/util 1.1.0\n"), "{lock}");
    // 1.0.0 was visited (json asks for it) but not selected: only its
    // requirements are locked, so a build can re-run the selection.
    let visited = lock.split("lsc/util 1.0.0\n").nth(1).unwrap_or("");
    assert!(visited.contains("  only   requirements\n"), "{lock}");
    assert_eq!(w.ok(&["run", "--dev", "app"]), "3\n");
    // A fresh clone fetches the visited version too and builds offline.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.ok(&["pkg", "fetch", "app"]);
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), "3\n");
}

/// The reviewers' probes of Sep 28 2026.
#[test]
fn a_hand_edited_lock_cannot_add_or_change_a_selection() {
    let w = published("a_hand_edited_lock_cannot_add_or_change_a_selection");
    w.ok(&["pkg", "lock", "app"]);
    let good = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    // An entry that nothing requires.
    std::fs::create_dir_all(w.path("src/evil")).unwrap();
    std::fs::write(w.path("src/evil/package.lsc"), manifest("lsc/evil", "1.0.0", "", "")).unwrap();
    std::fs::write(w.path("src/evil/e.lsc"), "pub fn e() -> int: 1\n").unwrap();
    let hash = w.ok(&["pkg", "publish", "--registry", "reg", "src/evil"]);
    let extra = format!("{good}\nlsc/evil 1.0.0\n  tree   {}\n  caps   -\n  local  ../reg\n", hash.trim());
    std::fs::write(w.path("app/package.lock"), extra).unwrap();
    // fetch runs the selection check too.
    w.fails(
        &["pkg", "fetch", "app"],
        "app/package.lock selects `lsc/evil` 1.0.0, which the manifests do not select",
    );
    w.fails(
        &["run", "--dev", "app"],
        "app/package.lock selects `lsc/evil` 1.0.0, which the manifests do not select",
    );
    // A selection moved to another version: util 1.1.0 where MVS gives 1.0.0.
    let moved = good.replace("lsc/util 1.0.0\n", "lsc/util 1.1.0\n");
    let hash11 = {
        let snap = w.path("reg/lsc/util/1.1.0");
        assert!(snap.is_dir());
        // The tree hash of util 1.1.0, as published.
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&w.0)
            .env("LSC_CACHE", w.path("cache"))
            .args(["pkg", "publish", "--registry", "reg2", "src/util11"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let line = good.lines().skip_while(|l| *l != "lsc/util 1.0.0").nth(1).unwrap().to_string();
    let moved = moved.replace(&line, &format!("  tree   {hash11}"));
    std::fs::write(w.path("app/package.lock"), moved).unwrap();
    let _ = w.lsc(&["pkg", "fetch", "app"]);
    // MVS needs util 1.0.0, which the edited lock no longer holds: refused.
    w.fails(&["run", "--dev", "app"], "`lsc/util` 1.0.0 is not in app/package.lock: run `lsc pkg lock app`");
}

#[test]
fn vendor_updates_after_a_new_lock() {
    let w = published("vendor_updates_after_a_new_lock");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "vendor", "app"]);
    // Raise a requirement, lock again, and vendor again.
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest(
            "Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\"), Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.1\")",
        ),
    )
    .unwrap();
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "vendor", "app"]);
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), "3\n");
}

#[test]
fn a_file_named_like_the_manifest_is_source() {
    let w = published("a_file_named_like_the_manifest_is_source");
    std::fs::create_dir_all(w.path("src/sub")).unwrap();
    std::fs::write(w.path("src/sub/package.lsc"), manifest("lsc/sub", "1.0.0", "", "")).unwrap();
    std::fs::write(w.path("src/sub/subpackage.lsc"), "pub fn s() -> int in 0..10: 4\n").unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/sub"]);
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest("Dep(name: \"sub\", pkg: \"lsc/sub\", version: \"1.0\")"),
    )
    .unwrap();
    std::fs::write(w.path("app/main.lsc"), "import sub\n\nfn main[log](): print(sub.s())\n").unwrap();
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "4\n");
}

#[test]
fn a_changed_cache_or_vendor_tree_fails_the_build() {
    let w = published("a_changed_cache_or_vendor_tree_fails_the_build");
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    let hash = lock.split("lsc/json 1.2.0\n  tree   sha256:").nth(1).unwrap()[..64].to_string();
    let cached = w.path("cache").join(&hash).join("json.lsc");
    let original = std::fs::read_to_string(&cached).unwrap();
    std::fs::write(&cached, original.replace("in 0..10: 1", "in 0..10: 9")).unwrap();
    w.fails(&["run", "--dev", "app"], "its files changed; delete the directory and run `lsc pkg fetch app`");
    std::fs::write(&cached, &original).unwrap();
    // vendor/ replaces the cache, with the same check.
    w.ok(&["pkg", "vendor", "app"]);
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
    let vendored = w.path("app/vendor").join(&hash).join("json.lsc");
    std::fs::write(&vendored, original.replace("in 0..10: 1", "in 0..10: 9")).unwrap();
    w.fails(&["run", "--dev", "app"], "run `lsc pkg vendor app`");
}

/// A path dependency's tree is recorded as 64 zeros,
/// but a registry entry's still names the tree it fetched: zeros there
/// are a wrong hash, which fetch and the build refuse.
#[test]
fn a_registry_entry_with_a_zero_tree_is_refused() {
    let w = published("a_registry_entry_with_a_zero_tree_is_refused");
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    let hash = lock.split("lsc/json 1.2.0\n  tree   sha256:").nth(1).unwrap()[..64].to_string();
    let zeros = "0".repeat(64);
    std::fs::write(w.path("app/package.lock"), lock.replace(&hash, &zeros)).unwrap();
    for args in [&["pkg", "lock", "--check", "app"][..], &["pkg", "fetch", "app"], &["run", "--dev", "app"]] {
        let output = w.lsc(args);
        assert!(!output.status.success(), "{args:?} took a zero tree for lsc/json: {}", stderr(&output));
    }
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    let output = w.lsc(&["pkg", "fetch", "app"]);
    assert!(!output.status.success(), "a fresh fetch took a zero tree for lsc/json: {}", stderr(&output));
}

#[test]
fn publish_rules() {
    let w = published("publish_rules");
    w.fails(&["pkg", "publish", "--registry", "reg", "src/json"], "`lsc/json` 1.2.0 is already published");
    // The owner `log` is reserved, since
    // `reg/log/` is the registry's log.
    std::fs::create_dir_all(w.path("src/logpkg")).unwrap();
    std::fs::write(w.path("src/logpkg/package.lsc"), manifest("log/util", "1.0.0", "", "")).unwrap();
    std::fs::write(w.path("src/logpkg/l.lsc"), "pub fn f() -> int: 1\n").unwrap();
    w.fails(&["pkg", "publish", "--registry", "reg", "src/logpkg"], "the owner `log` is reserved");
    assert!(!w.path("reg/log").exists());
    // A versioned registry that already holds a `log/...` package stays one: a `log/` with no checkpoint, key, tiles or lock is no log.
    std::fs::create_dir_all(w.path("reg/log/util/1.0.0")).unwrap();
    std::fs::create_dir_all(w.path("src/json13")).unwrap();
    std::fs::write(w.path("src/json13/package.lsc"), manifest("lsc/json", "1.3.0", "", "")).unwrap();
    // The same surface as 1.2.0 and one more function: a minor release.
    std::fs::write(
        w.path("src/json13/j.lsc"),
        "pub fn one() -> int in 0..10: 1\n\npub fn two() -> int in 0..10: 2\n\npub fn f() -> int: 1\n",
    )
    .unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/json13"]);
    std::fs::create_dir_all(w.path("src/local")).unwrap();
    std::fs::write(
        w.path("src/local/package.lsc"),
        manifest("lsc/local", "1.0.0", "", "Dep(name: \"u\", path: \"../util10\")"),
    )
    .unwrap();
    std::fs::write(w.path("src/local/l.lsc"), "pub fn f() -> int: 1\n").unwrap();
    w.fails(
        &["pkg", "publish", "--registry", "reg", "src/local"],
        "a published package names its dependencies with `pkg:`",
    );
    // A registry package's capabilities are checked like any package's.
    std::fs::create_dir_all(w.path("src/netty")).unwrap();
    std::fs::write(w.path("src/netty/package.lsc"), manifest("lsc/netty", "1.0.0", "", "")).unwrap();
    std::fs::write(w.path("src/netty/n.lsc"), "pub fn t[clock]() -> int: clock.nowMs()\n").unwrap();
    w.fails(&["pkg", "publish", "--registry", "reg", "src/netty"], "which its package.lsc does not declare");
    // A library has no `main`, and only a root package names a registry.
    std::fs::write(w.path("src/netty/package.lsc"), manifest("lsc/netty", "1.0.0", "log", "")).unwrap();
    std::fs::write(w.path("src/netty/n.lsc"), "fn main[log](): print(1)\n").unwrap();
    w.fails(&["pkg", "publish", "--registry", "reg", "src/netty"], "a published package is a library");
    let with_registry = "Package(name: \"lsc/netty\", version: \"1.0.0\", registry: \"/etc\")\n";
    std::fs::write(w.path("src/netty/package.lsc"), with_registry).unwrap();
    std::fs::write(w.path("src/netty/n.lsc"), "pub fn f() -> int: 1\n").unwrap();
    w.fails(
        &["pkg", "publish", "--registry", "reg", "src/netty"],
        "names a `registry:`, which only a root package uses",
    );
}

#[test]
fn a_registry_package_needs_a_grant_like_any_other() {
    let w = published("a_registry_package_needs_a_grant_like_any_other");
    std::fs::create_dir_all(w.path("src/clocky")).unwrap();
    std::fs::write(w.path("src/clocky/package.lsc"), manifest("lsc/clocky", "1.0.0", "clock", "")).unwrap();
    std::fs::write(w.path("src/clocky/c.lsc"), "pub fn t[clock]() -> int: clock.nowMs()\n").unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/clocky"]);
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest("Dep(name: \"clocky\", pkg: \"lsc/clocky\", version: \"1.0\")"),
    )
    .unwrap();
    std::fs::write(w.path("app/main.lsc"), "import clocky\n\nfn main[log](): print(1)\n").unwrap();
    w.fails(
        &["pkg", "lock", "app"],
        "the dependency `clocky` declares `clock`, which its grant does not allow",
    );
}

#[test]
fn a_missing_registry_or_version_is_named() {
    let w = published("a_missing_registry_or_version_is_named");
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest("Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.3\")"),
    )
    .unwrap();
    w.fails(&["pkg", "lock", "app"], "`lsc/json` 1.3.0 is not in the registry");
    let no_registry = "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")])\n";
    std::fs::write(w.path("app/package.lsc"), no_registry).unwrap();
    w.fails(&["pkg", "lock", "app"], "a `pkg:` dependency needs `registry:` in app/package.lsc");
}

#[test]
fn names_path_is_in_registry() {
    // Helper check: the published registry layout.
    let w = published("names_path_is_in_registry");
    assert!(Path::new(&w.path("reg/lsc/json/1.2.0/package.lsc")).is_file());
}

#[test]
fn two_major_lines_share_one_build() {
    let w = published("two_major_lines_share_one_build");
    std::fs::create_dir_all(w.path("src/util20")).unwrap();
    std::fs::write(w.path("src/util20/package.lsc"), manifest("lsc/util", "2.0.0", "", "")).unwrap();
    std::fs::write(w.path("src/util20/u.lsc"), "pub fn two() -> int in 0..10: 5\n").unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/util20"]);
    std::fs::write(
        w.path("app/package.lsc"),
        app_manifest(
            "Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\"), Dep(name: \"util\", pkg: \"lsc/util\", version: \"2.0\")",
        ),
    )
    .unwrap();
    std::fs::write(
        w.path("app/main.lsc"),
        "import json\nimport util\n\nfn main[log]():\n  print(json.two())\n  print(util.two())\n",
    )
    .unwrap();
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/util 1.0.0\n") && lock.contains("lsc/util 2.0.0\n"), "{lock}");
    // json sees util 1.x; the app sees util 2.x.
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n5\n");
}

/// Follow-ups of a registry review.
#[test]
fn stale_lock_data_fails_every_command() {
    let w = published("stale_lock_data_fails_every_command");
    w.ok(&["pkg", "lock", "app"]);
    let good = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    // A visited-only entry that resolution never reads.
    let hash = w.ok(&["pkg", "publish", "--registry", "reg2", "src/util11"]);
    let extra = format!(
        "{good}\nlsc/util 1.1.0\n  tree   {}\n  caps   -\n  only   requirements\n  local  ../reg\n",
        hash.trim()
    );
    std::fs::write(w.path("app/package.lock"), &extra).unwrap();
    w.fails(
        &["run", "--dev", "app"],
        "lists `lsc/util` 1.1.0 for its requirements, which resolution does not read",
    );
    // fetch runs the same check.
    w.fails(&["pkg", "fetch", "app"], "which resolution does not read");
    // A visited-only entry cannot carry capabilities.
    std::fs::write(w.path("app/package.lock"), extra.replace("  caps   -\n  only", "  caps   net\n  only"))
        .unwrap();
    w.fails(&["run", "--dev", "app"], "is locked only for its requirements, so it has no capabilities");
}

#[test]
fn vendor_removes_trees_the_lock_no_longer_lists() {
    let w = published("vendor_removes_trees_the_lock_no_longer_lists");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "vendor", "app"]);
    let count = || std::fs::read_dir(w.path("app/vendor")).unwrap().count();
    assert_eq!(count(), 2, "json and util");
    // Drop json: nothing is left to vendor.
    std::fs::write(w.path("app/package.lsc"), app_manifest("")).unwrap();
    std::fs::write(w.path("app/main.lsc"), "fn main[log](): print(1)\n").unwrap();
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "vendor", "app"]);
    assert_eq!(count(), 0);
}

/// A registry package's snapshot keeps every file, and its hash covers
/// them, so a module folder of it may hold a package.lsc: only a path
/// dependency's lock hash leaves such a folder out.
#[test]
fn a_registry_package_may_hold_a_nested_package() {
    let w = Workspace::new(
        "a_registry_package_may_hold_a_nested_package",
        &[
            ("src/json/package.lsc", &manifest("lsc/json", "1.2.0", "", "")),
            (
                "src/json/json.lsc",
                "import fmt\n\npub fn one() -> int in 0..10: fmt.one()\n\npub fn two() -> int in 0..10: 2\n",
            ),
            ("src/json/fmt/package.lsc", &manifest("lsc/fmt", "0.1.0", "", "")),
            ("src/json/fmt/fmt.lsc", "pub fn one() -> int in 0..10: 1\n"),
            ("app/package.lsc", &app_manifest("Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")")),
            ("app/main.lsc", APP_MAIN),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/json"]);
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "3\n");
    w.ok(&["pkg", "lock", "--check", "app"]);
}

/// Publish compares a release's public surface with its line's releases
/// below and above it, and refuses a version too small for the change.
#[test]
fn publish_refuses_a_version_too_small_for_its_change() {
    let w = published("publish_refuses_a_version_too_small");
    let util = |version: &str, caps: &str, body: &str| -> String {
        let dir = format!("src/util-{version}");
        std::fs::create_dir_all(w.path(&dir)).unwrap();
        std::fs::write(w.path(&format!("{dir}/package.lsc")), manifest("lsc/util", version, caps, ""))
            .unwrap();
        std::fs::write(w.path(&format!("{dir}/u.lsc")), body).unwrap();
        dir
    };
    fn publish(dir: &str) -> Vec<&str> {
        vec!["pkg", "publish", "--registry", "reg", dir]
    }
    let two = "pub fn two() -> int in 0..10: 2\n";
    // 1. A removal in a minor release: the change and the next major.
    let dir = util("1.2.0", "", "pub fn three() -> int: 3\n");
    w.fails(
        &publish(&dir),
        "`lsc/util` 1.2.0 has a breaking change since 1.1.0: publish it as 2.0.0\n  breaking: removes `fn two() -> int in 0..10`",
    );
    assert!(!w.path("reg/lsc/util/1.2.0").exists());
    // 2. An addition in a patch release: the next minor. As that, it lands.
    let three = format!("{two}pub fn three() -> int: 3\n");
    let dir = util("1.1.1", "", &three);
    w.fails(
        &publish(&dir),
        "`lsc/util` 1.1.1 has a minor change since 1.1.0: publish it as 1.2.0\n  minor: adds `fn three() -> int`",
    );
    w.ok(&publish(&util("1.2.0", "", &three)));
    // 3. A change to bodies alone is a patch.
    w.ok(&publish(&util("1.2.1", "", &format!("{two}pub fn three() -> int: 4\n"))));
    // 4. Widening the declared capabilities is refused within a line.
    let clock = format!("{three}pub fn stamp[clock]() -> int: clock.nowMs()\n");
    let err = w.lsc(&publish(&util("1.3.0", "clock", &clock)));
    let err = stderr(&err);
    assert!(err.contains("has a breaking change since 1.2.1: publish it as 2.0.0"), "{err}");
    assert!(err.contains("breaking: declares the capability `clock`"), "{err}");
    // 5. A release above the new one must keep what the new one has: 1.4.0
    // lands first, and a 1.3.0 with a function 1.4.0 lacks is refused.
    let six = format!("{three}pub fn six() -> int: 6\n");
    w.ok(&publish(&util("1.4.0", "", &six)));
    w.fails(
        &publish(&util("1.3.0", "", &format!("{three}pub fn five() -> int: 5\n"))),
        "`lsc/util` 1.3.0 would come before 1.4.0, which has a breaking change from it: a later release of a line keeps what an earlier one has\n  breaking: removes `fn five() -> int`\ndrop those changes from 1.3.0, or publish it after 1.4.0",
    );
    w.ok(&publish(&util("1.3.0", "", &six)));
    // 6. Publishes take turns: a held lock refuses another, which never
    // checks against a line the holder is changing.
    std::fs::write(w.path("reg/.publish-lock"), format!("pid {}\nstarted 0\n", std::process::id())).unwrap();
    w.fails(&publish(&util("1.6.0", "", &six)), ".publish-lock");
    std::fs::remove_file(w.path("reg/.publish-lock")).unwrap();
    // 7. A version larger than the change needs is allowed, and a new line
    // compares with nothing.
    w.ok(&publish(&util("1.6.0", "", &six)));
    w.ok(&publish(&util("2.0.0", "clock", &clock)));
}

/// In a `0.y` line: a breaking change needs a new minor, and a minor
/// change only a later version (Cargo's rule).
#[test]
fn a_zero_line_takes_cargo_rule() {
    let w = Workspace::new(
        "a_zero_line_takes_cargo_rule",
        &[
            ("src/a/package.lsc", &manifest("lsc/zero", "0.3.0", "", "")),
            ("src/a/z.lsc", "pub fn one() -> int: 1\n"),
            ("src/b/package.lsc", &manifest("lsc/zero", "0.3.1", "", "")),
            ("src/b/z.lsc", "pub fn one() -> int: 1\npub fn two() -> int: 2\n"),
            ("src/c/package.lsc", &manifest("lsc/zero", "0.3.2", "", "")),
            ("src/c/z.lsc", "pub fn two() -> int: 2\n"),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/a"]);
    w.ok(&["pkg", "publish", "--registry", "reg", "src/b"]);
    w.fails(
        &["pkg", "publish", "--registry", "reg", "src/c"],
        "`lsc/zero` 0.3.2 has a breaking change since 0.3.1: publish it as 0.4.0",
    );
    std::fs::write(w.path("src/c/package.lsc"), manifest("lsc/zero", "0.4.0", "", "")).unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/c"]);
}

/// A release below that no longer loads cannot
/// be compared, so publish asks for the next line.
#[test]
fn a_previous_release_that_does_not_load_needs_a_new_line() {
    let w = published("a_previous_release_that_does_not_load");
    // `lsc/json` 1.2.0 needs `lsc/util` 1.0.0, which is gone.
    std::fs::remove_dir_all(w.path("reg/lsc/util/1.0.0")).unwrap();
    std::fs::create_dir_all(w.path("src/json121")).unwrap();
    std::fs::write(w.path("src/json121/package.lsc"), manifest("lsc/json", "1.2.1", "", "")).unwrap();
    std::fs::write(
        w.path("src/json121/j.lsc"),
        "pub fn one() -> int in 0..10: 1\n\npub fn two() -> int in 0..10: 2\n",
    )
    .unwrap();
    let err = stderr(&w.lsc(&["pkg", "publish", "--registry", "reg", "src/json121"]));
    assert!(
        err.contains("`lsc/json` 1.2.0, the release before 1.2.1 in its line, does not load with this lsc"),
        "{err}"
    );
    assert!(err.contains("publish it as 2.0.0, the first version of the next line"), "{err}");
}

/// A function that returns a union with a registry package's type has a
/// quoted return type holding the package's line, `%"union.int|lsc/shape@1.Bad"`,
/// and the stack pass of a prod build took that `@` for the function's
/// symbol and stopped (found with lsc/json from pkg.lightscript.org).
#[test]
fn a_prod_build_takes_a_registry_type_in_a_returned_union() {
    let w = Workspace::new(
        "a_prod_build_takes_a_registry_type_in_a_returned_union",
        &[
            ("src/shape/package.lsc", &manifest("lsc/shape", "1.0.0", "", "")),
            (
                "src/shape/shape.lsc",
                "pub error struct Bad:\n  n: int\n\npub fn check(n: int) -> int | Bad:\n  if n > 10: return Bad(n: n)\n  n\n",
            ),
            ("app/package.lsc", &app_manifest("Dep(name: \"shape\", pkg: \"lsc/shape\", version: \"1.0\")")),
            (
                "app/main.lsc",
                "import shape\n\nfn main[log]():\n  r = shape.check(4)\n  if r is int: log(r)\n",
            ),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/shape"]);
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["build", "app", "-o", "app-bin"]);
    let out = Command::new(w.path("app-bin")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "4\n");
}

/// A 0.x line `lsc/shape` 0.1.0 whose surface names a type from its own
/// module `parts` and one from its 0.x dependency `lsc/doc` 0.2.0, and an
/// app that uses both. A 0.x package's key held its line's `.`
/// (`lsc/doc@0.2`), so the link's names, `lsc/doc@0.2::Doc`, read as a
/// type from a module: the publish, and every build of a program with a
/// 0.x registry dependency, stood aside (found with lsc/json 0.1.0).
fn zero_line_published(name: &str) -> Workspace {
    let w = Workspace::new(
        name,
        &[
            ("src/doc/package.lsc", &manifest("lsc/doc", "0.2.0", "", "")),
            (
                "src/doc/doc.lsc",
                "pub struct Doc:\n  text: str\n\npub fn make(text: str) -> Doc: Doc(text: text)\n",
            ),
            (
                "src/shape/package.lsc",
                &manifest("lsc/shape", "0.1.0", "", "Dep(name: \"doc\", pkg: \"lsc/doc\", version: \"0.2\")"),
            ),
            (
                "src/shape/parts/parts.lsc",
                "pub struct Part:\n  n: int\n\npub fn part(n: int) -> Part: Part(n: n)\n",
            ),
            (
                "src/shape/shape.lsc",
                "import doc\nimport parts\n\npub fn labelled(n: int) -> doc.Doc:\n  p = parts.part(n)\n  doc.make(f'part ${p.n}')\n\npub fn sized(n: int) -> parts.Part: parts.part(n)\n",
            ),
            ("app/package.lsc", &app_manifest("Dep(name: \"shape\", pkg: \"lsc/shape\", version: \"0.1\")")),
            (
                "app/main.lsc",
                "import shape\n\nfn main[log]():\n  log(shape.labelled(4).text)\n  log(shape.sized(5).n)\n",
            ),
        ],
    );
    for src in ["src/doc", "src/shape"] {
        let out = w.lsc(&["pkg", "publish", "--registry", "reg", src]);
        assert!(out.status.success(), "publish {src}: {}", stderr(&out));
        // The surface was read, so the version was checked.
        assert!(!stderr(&out).contains("warning"), "publish {src}: {}", stderr(&out));
    }
    w.ok(&["pkg", "lock", "app"]);
    w
}

const ZERO_LINE_OUT: &str = "part 4\n5\n";

#[test]
fn a_zero_line_package_with_module_types_builds_from_vendor() {
    let w = zero_line_published("a_zero_line_package_with_module_types_builds_from_vendor");
    w.ok(&["pkg", "vendor", "app"]);
    // vendor/ alone: no cache and no registry.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    w.ok(&["check", "--dev", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), ZERO_LINE_OUT);
    w.ok(&["build", "app", "-o", "app-bin"]);
    let out = Command::new(w.path("app-bin")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), ZERO_LINE_OUT);
    // A changed vendored file fails its tree's hash.
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    let hash = lock.split("lsc/shape 0.1.0\n  tree   sha256:").nth(1).unwrap()[..64].to_string();
    let vendored = w.path("app/vendor").join(&hash).join("shape.lsc");
    let original = std::fs::read_to_string(&vendored).unwrap();
    std::fs::write(&vendored, original.replace("part ${p.n}", "PART ${p.n}")).unwrap();
    w.fails(&["run", "--dev", "app"], "run `lsc pkg vendor app`");
}

#[test]
fn a_zero_line_package_with_module_types_builds_from_the_cache() {
    let w = zero_line_published("a_zero_line_package_with_module_types_builds_from_the_cache");
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/doc 0.2.0\n  tree   sha256:"), "{lock}");
    assert!(lock.contains("lsc/shape 0.1.0\n  tree   sha256:"), "{lock}");
    assert!(!w.path("app/vendor").exists());
    // The cache alone: no registry.
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    w.ok(&["check", "--dev", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), ZERO_LINE_OUT);
    w.ok(&["build", "app", "-o", "app-bin"]);
    let out = Command::new(w.path("app-bin")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), ZERO_LINE_OUT);
}

/// Two 0.x lines of one registry package, and a path dependency of the
/// same name at a third line, stay apart in one build: their keys are
/// `lsc/util@0_1`, `lsc/util@0_2` and the path package's own.
#[test]
fn zero_lines_and_a_path_dependency_of_one_name_stay_apart() {
    let w = Workspace::new(
        "zero_lines_and_a_path_dependency_of_one_name_stay_apart",
        &[
            ("src/util01/package.lsc", &manifest("lsc/util", "0.1.0", "", "")),
            ("src/util01/u.lsc", "pub fn two() -> int in 0..10: 1\n"),
            ("src/util02/package.lsc", &manifest("lsc/util", "0.2.0", "", "")),
            ("src/util02/u.lsc", "pub fn two() -> int in 0..10: 2\n"),
            (
                "src/wrap/package.lsc",
                &manifest(
                    "lsc/wrap",
                    "0.1.0",
                    "",
                    "Dep(name: \"util\", pkg: \"lsc/util\", version: \"0.1\")",
                ),
            ),
            ("src/wrap/w.lsc", "import util\n\npub fn two() -> int in 0..10: util.two()\n"),
            ("local/util03/package.lsc", &manifest("lsc/util", "0.3.0", "", "")),
            ("local/util03/u.lsc", "pub fn two() -> int in 0..10: 3\n"),
            (
                "app/package.lsc",
                &app_manifest(
                    "Dep(name: \"wrap\", pkg: \"lsc/wrap\", version: \"0.1\"), Dep(name: \"util\", pkg: \"lsc/util\", version: \"0.2\"), Dep(name: \"localutil\", path: \"../local/util03\")",
                ),
            ),
            (
                "app/main.lsc",
                "import wrap\nimport util\nimport localutil\n\nfn main[log]():\n  print(wrap.two())\n  print(util.two())\n  print(localutil.two())\n",
            ),
        ],
    );
    for src in ["src/util01", "src/util02", "src/wrap"] {
        w.ok(&["pkg", "publish", "--registry", "reg", src]);
    }
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("lsc/util 0.1.0\n") && lock.contains("lsc/util 0.2.0\n"), "{lock}");
    // wrap sees util 0.1; the app sees util 0.2 and its own 0.3.
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n2\n3\n");
}

/// A deps.lsc program with one registry row, from a throwaway registry
/// its `Registry(at: ...)` names, and one path row; `lsc/json` stays
/// implicit for it and for the registry package, which imports
/// `lsc/json` from the packages lsc carries and names no `lsc/...`
/// registry dependency. The package's public functions use a type from
/// its own module and one from `lsc/json`. Locked in app/deps.lock.
fn deps_published(name: &str) -> Workspace {
    let w = Workspace::new(
        name,
        &[
            ("src/greet/package.lsc", &manifest("pacific/greet", "0.1.0", "", "")),
            (
                "src/greet/parts/parts.lsc",
                "pub struct Part:\n  n: int\n\npub fn part(n: int) -> Part: Part(n: n)\n",
            ),
            (
                "src/greet/greet.lsc",
                "import lsc/json\nimport parts\n\npub fn sized(n: int) -> parts.Part: parts.part(n)\n\npub fn named(text: str) -> str | json.JsonError:\n  doc = json.parse(text)!\n  doc.getString(doc.root(), \"name\")\n",
            ),
            ("local/shout/shout.lsc", "pub fn shout(s: str) -> str: s + \"!\"\n"),
            ("app/deps.lsc", DEPS_LSC),
            (
                "app/main.lsc",
                "import greet\nimport lsc/json\nimport shout\n\nfn main[log]():\n  name = greet.named(\"{\\\"name\\\": \\\"ada\\\"}\")\n  if name is json.JsonError:\n    log(name.message)\n    return\n  log(shout.shout(name))\n  log(greet.sized(5).n)\n",
            ),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/greet"]);
    w.ok(&["pkg", "lock", "app"]);
    w
}

const DEPS_LSC: &str = "[\n  Registry(at: \"../reg\")\n  Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")\n  Dep(name: \"shout\", path: \"../local/shout\")\n]\n";

const DEPS_OUT: &str = "ada!\n5\n";

fn greet_tree(w: &Workspace) -> String {
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    lock.split("pacific/greet 0.1.0\n  tree   sha256:").nth(1).unwrap()[..64].to_string()
}

#[test]
fn a_deps_lsc_registry_row_locks_fetches_and_builds_from_the_cache() {
    let w = deps_published("a_deps_lsc_registry_row_locks_fetches_and_builds_from_the_cache");
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    assert!(lock.starts_with("# deps.lock: written by lsc pkg; do not edit\n"), "{lock}");
    assert!(lock.contains("pacific/greet 0.1.0\n  tree   sha256:"), "{lock}");
    assert!(lock.contains("  local  ../reg\n"), "{lock}");
    // Only the registry row is locked: the path row and lsc/json are not.
    assert!(!lock.contains("shout") && !lock.contains("json"), "{lock}");
    w.ok(&["pkg", "lock", "--check", "app"]);
    // A fresh cache: the build names the fetch, which fills it from the lock.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.fails(&["run", "--dev", "app"], "run `lsc pkg fetch app`");
    w.ok(&["pkg", "fetch", "app"]);
    // The cache alone: no registry, and no vendor/ read or written.
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    w.ok(&["check", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
    assert_eq!(w.ok(&["run", "--dev", "app/main.lsc"]), DEPS_OUT);
    w.ok(&["build", "app", "-o", "app-bin"]);
    let out = Command::new(w.path("app-bin")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), DEPS_OUT);
    assert!(!w.path("app/vendor").exists());
}

#[test]
fn a_tampered_cache_file_of_a_deps_lsc_registry_row_is_refused() {
    let w = deps_published("a_tampered_cache_file_of_a_deps_lsc_registry_row_is_refused");
    let tree = w.path("cache").join(greet_tree(&w));
    // A good copy in vendor/, which a deps.lsc build never reads.
    copy_tree(&tree, &w.path("app/vendor").join(greet_tree(&w)));
    let cached = tree.join("greet.lsc");
    let original = std::fs::read_to_string(&cached).unwrap();
    std::fs::write(&cached, original.replace("parts.part(n)", "parts.part(n + 1)")).unwrap();
    w.fails(&["run", "--dev", "app"], "its files changed; delete the directory and run `lsc pkg fetch app`");
    w.fails(&["build", "app", "-o", "app-bin"], "run `lsc pkg fetch app`");
    std::fs::write(&cached, &original).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
}

fn copy_tree(from: &Path, to: &Path) {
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

#[test]
fn deps_lock_is_stale_when_deps_lsc_changes() {
    let w = deps_published("deps_lock_is_stale_when_deps_lsc_changes");
    std::fs::write(w.path("app/deps.lsc"), DEPS_LSC.replace("version: \"0.1\"", "version: \"0.1.1\""))
        .unwrap();
    w.fails(&["run", "--dev", "app"], "app/deps.lock: run `lsc pkg lock app` and review the diff");
    w.fails(&["pkg", "lock", "--check", "app"], "`pacific/greet` 0.1.1 is not in the registry");
    // A row deps.lock does not hold.
    std::fs::write(
        w.path("app/deps.lsc"),
        DEPS_LSC.replace("]\n", "  Dep(name: \"more\", pkg: \"pacific/more\", version: \"0.1\")\n]\n"),
    )
    .unwrap();
    w.fails(&["check", "app"], "is not in app/deps.lock: run `lsc pkg lock app`");
    // Back as it was, the lock is current.
    std::fs::write(w.path("app/deps.lsc"), DEPS_LSC).unwrap();
    w.ok(&["pkg", "lock", "--check", "app"]);
    // No deps.lock at all.
    std::fs::remove_file(w.path("app/deps.lock")).unwrap();
    w.fails(&["run", "--dev", "app"], "app/deps.lock does not exist: run `lsc pkg lock app`");
}

#[test]
fn transitive_deps_lsc_registry_row_allows_matching_and_refuses_different_registry() {
    let w = deps_published("transitive_deps_lsc_registry_row_allows_matching_and_refuses_different_registry");
    // Add a local dependency `mid` whose own deps.lsc declares the same
    // registry and a matching, version-satisfied registry row for `greet`.
    std::fs::create_dir_all(w.path("local/mid")).unwrap();
    std::fs::write(
        w.path("local/mid/deps.lsc"),
        "[\n  Registry(at: \"../../reg\")\n  Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")\n]\n",
    )
    .unwrap();
    std::fs::write(
        w.path("local/mid/mid.lsc"),
        "import greet\nimport lsc/json\n\npub fn who(text: str) -> str:\n  name = greet.named(text)\n  if name is json.JsonError: return name.message\n  name\n",
    )
    .unwrap();
    std::fs::write(
        w.path("app/deps.lsc"),
        "[\n  Registry(at: \"../reg\")\n  Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")\n  Dep(name: \"mid\", path: \"../local/mid\")\n]\n",
    )
    .unwrap();
    std::fs::write(
        w.path("app/main.lsc"),
        "import mid\n\nfn main[log]():\n  log(mid.who(\"{\\\"name\\\": \\\"ada\\\"}\"))\n",
    )
    .unwrap();
    w.ok(&["check", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "ada\n");

    // A different local Registry(at: ...) in mid/deps.lsc is refused naming both files.
    std::fs::create_dir_all(w.path("other-reg")).unwrap();
    std::fs::write(
        w.path("local/mid/deps.lsc"),
        "[\n  Registry(at: \"../../other-reg\")\n  Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")\n]\n",
    )
    .unwrap();
    w.fails(
        &["check", "app"],
        "local/mid/deps.lsc: error: registry `other-reg` here does not match `reg` in `app/deps.lsc`",
    );

    // Omitting Registry(...) in mid/deps.lsc (defaulting to https://pkg.lightscript.org)
    // while root pins ../reg is also refused naming both files.
    std::fs::write(
        w.path("local/mid/deps.lsc"),
        "[\n  Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")\n]\n",
    )
    .unwrap();
    w.fails(
        &["check", "app"],
        "local/mid/deps.lsc: error: registry `https://pkg.lightscript.org` here does not match `reg` in `app/deps.lsc`",
    );
}

/// A package.lsc consumer of the same release: it and the root see the
/// packages lsc carries, since neither package.lsc names an `lsc/...`
/// registry dependency, and the lock pins no `lsc/...` entry.
#[test]
fn a_package_lsc_consumer_takes_a_release_that_imports_lsc_json() {
    let w = deps_published("a_package_lsc_consumer_takes_a_release_that_imports_lsc_json");
    std::fs::create_dir_all(w.path("app2")).unwrap();
    std::fs::write(
        w.path("app2/package.lsc"),
        app_manifest("Dep(name: \"greet\", pkg: \"pacific/greet\", version: \"0.1\")"),
    )
    .unwrap();
    let main = std::fs::read_to_string(w.path("app/main.lsc")).unwrap();
    std::fs::write(
        w.path("app2/main.lsc"),
        main.replace("import shout\n", "").replace("shout.shout(name)", "name + \"!\""),
    )
    .unwrap();
    w.ok(&["pkg", "lock", "app2"]);
    let lock = std::fs::read_to_string(w.path("app2/package.lock")).unwrap();
    assert!(lock.contains("pacific/greet 0.1.0\n") && !lock.contains("json"), "{lock}");
    assert_eq!(w.ok(&["run", "--dev", "app2"]), DEPS_OUT);
}

/// A package whose package.lsc names an `lsc/...` registry row still sees
/// every other package lsc carries: its `import lsc/json` names the
/// carried one, and `lsc pkg publish` takes it.
#[test]
fn a_package_with_an_lsc_row_still_sees_the_other_carried_packages() {
    let w = Workspace::new(
        "a_package_with_an_lsc_row_still_sees_the_other_carried_packages",
        &[
            ("src/util/package.lsc", &manifest("lsc/util", "0.1.0", "", "")),
            ("src/util/u.lsc", "pub fn two() -> int in 0..10: 2\n"),
            (
                "src/pinned/package.lsc",
                &manifest(
                    "pacific/pinned",
                    "0.1.0",
                    "",
                    "Dep(name: \"util\", pkg: \"lsc/util\", version: \"0.1\")",
                ),
            ),
            (
                "src/pinned/p.lsc",
                "import lsc/json\nimport lsc/util\n\npub fn bad(text: str) -> bool: json.parse(text) is json.JsonError\n\npub fn two() -> int in 0..10: util.two()\n",
            ),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/util"]);
    w.ok(&["pkg", "publish", "--registry", "reg", "src/pinned"]);
}

/// The source the `lsc/...` row tests build: `json.quote` is in the
/// carried `lsc/json` and in the stand-in `lsc/json` 0.2.0 published here,
/// whose `quote` says it is the row's, so the output shows which one a
/// build took.
const LSC_ROW_MAIN: &str = "import lsc/json\n\nfn main[log]():\n  log(json.quote(\"a\"))\n";

/// A workspace with a stand-in `lsc/json` 0.2.0 and 1.0.0, and
/// `lsc/greeting` 0.1.0, which lsc does not carry, published in `reg`.
fn lsc_rows_published(name: &str) -> Workspace {
    let w = Workspace::new(
        name,
        &[
            ("src/json02/package.lsc", &manifest("lsc/json", "0.2.0", "", "")),
            ("src/json02/json.lsc", "pub fn quote(s: str) -> str: \"row 0.2:\" + s\n"),
            ("src/json10/package.lsc", &manifest("lsc/json", "1.0.0", "", "")),
            ("src/json10/json.lsc", "pub fn quote(s: str) -> str: \"row 1.0:\" + s\n"),
            ("src/greeting/package.lsc", &manifest("lsc/greeting", "0.1.0", "", "")),
            ("src/greeting/greeting.lsc", "pub fn hi() -> str: \"hi from the row\"\n"),
            ("plain/main.lsc", LSC_ROW_MAIN),
        ],
    );
    for src in ["src/json02", "src/json10", "src/greeting"] {
        w.ok(&["pkg", "publish", "--registry", "reg", src]);
    }
    w
}

fn lsc_row_tool(w: &Workspace, deps: &str, main: &str) {
    std::fs::create_dir_all(w.path("tool")).unwrap();
    std::fs::write(
        w.path("tool/package.lsc"),
        format!(
            "Package(name: \"pacific/tool\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [{deps}])\n"
        ),
    )
    .unwrap();
    std::fs::write(w.path("tool/main.lsc"), main).unwrap();
}

/// Inside a package, `import lsc/<x>` names the one registry row whose
/// `pkg` is `lsc/<x>`, whatever the row's name: one source builds in place
/// with the carried `lsc/json` and as a package with its row's, and
/// `lsc check` warns, naming both versions, where the two differ in public
/// surface. Carried only, the row only (an `lsc/greeting` lsc does not
/// carry) and both.
#[test]
fn inside_a_package_import_lsc_x_names_its_lsc_x_row() {
    let w = lsc_rows_published("inside_a_package_import_lsc_x_names_its_lsc_x_row");
    // In place, with no package.lsc: the carried `lsc/json`.
    assert_eq!(w.ok(&["run", "plain/main.lsc"]), "\"a\"\n");
    // Carried only: a package with no `lsc/json` row keeps the carried one.
    lsc_row_tool(&w, "", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    let quiet = w.lsc(&["check", "tool"]);
    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert!(!stderr(&quiet).contains("warning"), "{}", stderr(&quiet));
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "\"a\"\n");
    // Both: the same source as a package with a row named otherwise takes
    // the row's `lsc/json`, and the check says so, naming both versions.
    lsc_row_tool(&w, "Dep(name: \"jsonrow\", pkg: \"lsc/json\", version: \"0.2\")", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    let checked = w.lsc(&["check", "tool"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let warned = stderr(&checked);
    assert!(
        warned.contains("warning: tool/package.lsc: the row `Dep(name: \"jsonrow\", pkg: \"lsc/json\", version: \"0.2\")` takes `lsc/json` at lsc/json@0.2.0, in place of the `lsc/json` that lsc ")
            && warned.contains("carries, and the two differ in public surface (from the carried copy to the row's, a breaking change: removes `")
            && warned.contains("`import lsc/json` in this package names the row's; to keep the row on purpose, add `KnownSurface(pkg: \"lsc/json\", version: \"0.2.0\", carried: \"sha256:"),
        "{warned}"
    );
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 0.2:a\n");
    // The row's own name still names it too.
    lsc_row_tool(
        &w,
        "Dep(name: \"jsonrow\", pkg: \"lsc/json\", version: \"0.2\")",
        "import jsonrow\n\nfn main[log]():\n  log(jsonrow.quote(\"a\"))\n",
    );
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 0.2:a\n");
    // A row moved to another line, then dropped: each build takes what the
    // package.lsc and its lock name now, not a cached copy.
    lsc_row_tool(&w, "Dep(name: \"jsonrow\", pkg: \"lsc/json\", version: \"1.0\")", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 1.0:a\n");
    lsc_row_tool(&w, "", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "\"a\"\n");
    // The row only: `lsc/greeting`, which lsc does not carry.
    lsc_row_tool(
        &w,
        "Dep(name: \"greet\", pkg: \"lsc/greeting\", version: \"0.1\")",
        "import lsc/greeting\n\nfn main[log]():\n  log(greeting.hi())\n",
    );
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "hi from the row\n");
    // Outside a package nothing changes: lsc carries no `lsc/greeting`.
    std::fs::write(w.path("plain/main.lsc"), "import lsc/greeting\n\nfn main[log](): print(greeting.hi())\n")
        .unwrap();
    w.fails(&["check", "plain/main.lsc"], "`import lsc/greeting` names no module: lsc carries bigint");
}

/// A row wins over a folder `lsc/json` of the package's own, and
/// `lsc check` says what it replaced; a consumer of a release whose own
/// package.lsc has an `lsc/json` row gets no warning for that row, which
/// it cannot change.
#[test]
fn an_lsc_row_wins_over_the_packages_own_folder_and_a_releases_row_is_not_warned_about() {
    let w = lsc_rows_published(
        "an_lsc_row_wins_over_the_packages_own_folder_and_a_releases_row_is_not_warned_about",
    );
    lsc_row_tool(&w, "", LSC_ROW_MAIN);
    std::fs::create_dir_all(w.path("tool/lsc/json")).unwrap();
    std::fs::write(w.path("tool/lsc/json/json.lsc"), "pub fn quote(s: str) -> str: \"own:\" + s\n").unwrap();
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "own:a\n");
    lsc_row_tool(&w, "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\")", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 0.2:a\n");
    let checked = w.lsc(&["check", "tool"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(
        stderr(&checked).contains(
            "warning: tool/package.lsc: the row `Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\")` takes `lsc/json` at lsc/json@0.2.0, in place of the package's own folder `tool/lsc/json/`: `import lsc/json` in this package names the row's"
        ),
        "{}",
        stderr(&checked)
    );
    std::fs::remove_dir_all(w.path("tool/lsc")).unwrap();
    // A release with an `lsc/json` row of its own.
    std::fs::create_dir_all(w.path("src/usesjson")).unwrap();
    std::fs::write(
        w.path("src/usesjson/package.lsc"),
        manifest("pacific/usesjson", "0.1.0", "", "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\")"),
    )
    .unwrap();
    std::fs::write(w.path("src/usesjson/u.lsc"), "import lsc/json\n\npub fn q() -> str: json.quote(\"a\")\n")
        .unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/usesjson"]);
    lsc_row_tool(
        &w,
        "Dep(name: \"usesjson\", pkg: \"pacific/usesjson\", version: \"0.1\")",
        "import usesjson\n\nfn main[log]():\n  log(usesjson.q())\n",
    );
    w.ok(&["pkg", "lock", "tool"]);
    let consumer = w.lsc(&["check", "tool"]);
    assert!(consumer.status.success(), "{}", stderr(&consumer));
    assert!(!stderr(&consumer).contains("warning"), "{}", stderr(&consumer));
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 0.2:a\n");
}

/// A row whose root module is the carried `lsc/json`'s, file for file,
/// has the same public surface: `lsc check` says nothing.
#[test]
fn an_lsc_row_with_the_carried_surface_is_not_warned_about() {
    let w = lsc_rows_published("an_lsc_row_with_the_carried_surface_is_not_warned_about");
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    std::fs::create_dir_all(w.path("src/jsoncopy")).unwrap();
    for entry in std::fs::read_dir(&lib).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_file() && name.ends_with(".lsc") && !name.ends_with(".test.lsc") && name != "package.lsc" {
            std::fs::copy(&path, w.path("src/jsoncopy").join(&name)).unwrap();
        }
    }
    std::fs::write(w.path("src/jsoncopy/package.lsc"), manifest("lsc/json", "0.3.0", "", "")).unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/jsoncopy"]);
    lsc_row_tool(&w, "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.3\")", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    let checked = w.lsc(&["check", "tool"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(!stderr(&checked).contains("warning"), "{}", stderr(&checked));
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "\"a\"\n");
}

/// A row whose root module re-spells the carried `lsc/json`'s surface
/// without changing a type (a private alias for `str` in `quote`) has the
/// same typed surface: `lsc check` says nothing, where a comparison of the
/// text would.
#[test]
fn an_lsc_row_that_only_re_spells_the_carried_surface_is_not_warned_about() {
    let w = lsc_rows_published("an_lsc_row_that_only_re_spells_the_carried_surface_is_not_warned_about");
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    std::fs::create_dir_all(w.path("src/jsonalias")).unwrap();
    for entry in std::fs::read_dir(&lib).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_file() && name.ends_with(".lsc") && !name.ends_with(".test.lsc") && name != "package.lsc" {
            let text = std::fs::read_to_string(&path).unwrap();
            let text =
                text.replace("pub fn quote(s: str) -> str:", "pub fn quote(s: QuoteText) -> QuoteText:");
            std::fs::write(w.path("src/jsonalias").join(&name), text).unwrap();
        }
    }
    let doc = w.path("src/jsonalias/doc.lsc");
    let text = std::fs::read_to_string(&doc).unwrap();
    std::fs::write(&doc, format!("{text}\n// `quote`'s text, spelled otherwise.\ntype QuoteText = str\n"))
        .unwrap();
    std::fs::write(w.path("src/jsonalias/package.lsc"), manifest("lsc/json", "0.3.0", "", "")).unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/jsonalias"]);
    lsc_row_tool(&w, "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.3\")", LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    let checked = w.lsc(&["check", "tool"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(!stderr(&checked).contains("warning"), "{}", stderr(&checked));
}

/// The `KnownSurface` the warning names, added to the package.lsc's
/// `accept:`, keeps `lsc check` quiet, and `lsc pkg lock` passes it by;
/// once the row moves to another release the warning comes back, naming
/// the entry to replace, and once the row is gone the entry is named as
/// quieting nothing.
#[test]
fn a_known_surface_acceptance_quiets_the_lsc_row_warning_until_the_row_moves() {
    let w = lsc_rows_published("a_known_surface_acceptance_quiets_the_lsc_row_warning_until_the_row_moves");
    let row02 = "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\")";
    lsc_row_tool(&w, row02, LSC_ROW_MAIN);
    w.ok(&["pkg", "lock", "tool"]);
    let warned = stderr(&w.lsc(&["check", "tool"]));
    let start = warned.find("add `KnownSurface(").expect(&warned) + "add `".len();
    let end = start + warned[start..].find('`').expect(&warned);
    let known = warned[start..end].to_string();
    assert!(
        known.starts_with("KnownSurface(pkg: \"lsc/json\", version: \"0.2.0\", carried: \"sha256:"),
        "{known}"
    );
    let with_accepts = |deps: &str, accept: &str| {
        std::fs::write(
            w.path("tool/package.lsc"),
            format!(
                "Package(name: \"pacific/tool\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [{deps}], accept: [{accept}])\n"
            ),
        )
        .unwrap();
    };
    let with_accept = |deps: &str| with_accepts(deps, &known);
    with_accept(row02);
    w.ok(&["pkg", "lock", "tool"]);
    let quiet = w.lsc(&["check", "tool"]);
    assert!(quiet.status.success(), "{}", stderr(&quiet));
    assert!(!stderr(&quiet).contains("warning"), "{}", stderr(&quiet));
    // An old entry kept beside the one that quiets the row quiets nothing.
    let old = "KnownSurface(pkg: \"lsc/json\", version: \"0.1.0\", carried: \"sha256:0123456789abcdef\")";
    with_accepts(row02, &format!("{old}, {known}"));
    let beside = stderr(&w.lsc(&["check", "tool"]));
    assert!(
        beside.contains(&format!(
            "warning: tool/package.lsc: `{old}` in its `accept:` names another release or carried copy of the row for `lsc/json`, which `{known}` already quiets: remove it"
        )) && !beside.contains("differ in public surface"),
        "{beside}"
    );
    // The entry that quiets the row, pasted twice: one line, for the copy.
    with_accepts(row02, &format!("{known}, {known}"));
    let twice = stderr(&w.lsc(&["check", "tool"]));
    let line = format!("warning: tool/package.lsc: `{known}` is in its `accept:` twice: remove the copy");
    assert_eq!(twice.matches(&line).count(), 1, "{twice}");
    assert!(!twice.contains("names another release"), "{twice}");
    with_accept("Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\")");
    w.ok(&["pkg", "lock", "tool"]);
    let again = stderr(&w.lsc(&["check", "tool"]));
    assert!(
        again.contains(&format!(
            "to keep the row on purpose, replace `{known}` in the `accept:` of tool/package.lsc"
        )) && again.contains("with `KnownSurface(pkg: \"lsc/json\", version: \"1.0.0\", carried: \"sha256:"),
        "{again}"
    );
    // Two stale entries for a row that differs: the line names the first
    // to replace, and the other is said too.
    let row10 = "Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\")";
    with_accepts(row10, &format!("{known}, {old}"));
    let two = stderr(&w.lsc(&["check", "tool"]));
    assert!(
        two.contains(&format!("replace `{known}` in the `accept:` of tool/package.lsc"))
            && two.contains(&format!(
                "warning: tool/package.lsc: `{old}` in its `accept:` also names another release or carried copy of the row for `lsc/json`, so it quiets nothing: remove it"
            )),
        "{two}"
    );
    // The row removed, the entry left: it quiets nothing, and the check
    // says so.
    with_accept("");
    w.ok(&["pkg", "lock", "tool"]);
    let orphan = w.lsc(&["check", "tool"]);
    assert!(orphan.status.success(), "{}", stderr(&orphan));
    assert!(
        stderr(&orphan).contains(&format!(
            "warning: tool/package.lsc: `{known}` in its `accept:` names `lsc/json`, which no row of this package takes, so it quiets nothing: remove it"
        )),
        "{}",
        stderr(&orphan)
    );
}

/// A `KnownSurface` for a row that has moved to a release with the carried
/// `lsc/json`'s surface quiets nothing: `lsc check` says so.
#[test]
fn a_known_surface_for_a_row_with_the_carried_surface_is_named_as_quieting_nothing() {
    let w =
        lsc_rows_published("a_known_surface_for_a_row_with_the_carried_surface_is_named_as_quieting_nothing");
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/json");
    std::fs::create_dir_all(w.path("src/jsoncopy")).unwrap();
    for entry in std::fs::read_dir(&lib).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_file() && name.ends_with(".lsc") && !name.ends_with(".test.lsc") && name != "package.lsc" {
            std::fs::copy(&path, w.path("src/jsoncopy").join(&name)).unwrap();
        }
    }
    std::fs::write(w.path("src/jsoncopy/package.lsc"), manifest("lsc/json", "0.3.0", "", "")).unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/jsoncopy"]);
    let known = "KnownSurface(pkg: \"lsc/json\", version: \"0.2.0\", carried: \"sha256:0123456789abcdef\")";
    let second = "KnownSurface(pkg: \"lsc/json\", version: \"1.0.0\", carried: \"sha256:fedcba9876543210\")";
    std::fs::create_dir_all(w.path("tool")).unwrap();
    std::fs::write(
        w.path("tool/package.lsc"),
        format!(
            "Package(name: \"pacific/tool\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.3\")], accept: [{known}, {second}])\n"
        ),
    )
    .unwrap();
    std::fs::write(w.path("tool/main.lsc"), LSC_ROW_MAIN).unwrap();
    w.ok(&["pkg", "lock", "tool"]);
    let checked = w.lsc(&["check", "tool"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    // Each stale entry is named, not only the last.
    for entry in [known, second] {
        assert!(
            stderr(&checked).contains(&format!(
                "warning: tool/package.lsc: `{entry}` in its `accept:` names the row for `lsc/json`, which now has the public surface of the `lsc/json` this lsc carries, so it quiets nothing: remove it"
            )),
            "{}",
            stderr(&checked)
        );
    }
}

/// `lsc pkg publish` drops a `KnownSurface` from the published package.lsc:
/// a release's entries are never read, and an lsc that predates them
/// refuses a manifest that holds one. The source keeps it, and a consumer
/// builds with the release.
#[test]
fn publish_drops_a_known_surface_from_the_released_manifest() {
    let w = lsc_rows_published("publish_drops_a_known_surface_from_the_released_manifest");
    let known = "KnownSurface(pkg: \"lsc/json\", version: \"0.2.0\", carried: \"sha256:0123456789abcdef\")";
    std::fs::create_dir_all(w.path("src/kept")).unwrap();
    std::fs::write(
        w.path("src/kept/package.lsc"),
        format!(
            "Package(\n  name: \"pacific/kept\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\")]\n  accept: [{known}, NewPackage(pkg: \"lsc/greeting\")]\n)\n"
        ),
    )
    .unwrap();
    std::fs::write(w.path("src/kept/k.lsc"), "import lsc/json\n\npub fn q() -> str: json.quote(\"a\")\n")
        .unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/kept"]);
    assert!(std::fs::read_to_string(w.path("src/kept/package.lsc")).unwrap().contains(known));
    // Each copy of the release's package.lsc in the registry: none holds it,
    // and the other acceptance stays.
    let mut found = 0;
    let mut stack = vec![w.path("reg")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "package.lsc") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("pacific/kept") {
                    found += 1;
                    assert!(!text.contains("KnownSurface"), "{}: {text}", path.display());
                    assert!(
                        text.contains("accept: [NewPackage(pkg: \"lsc/greeting\")]"),
                        "{}: {text}",
                        path.display()
                    );
                }
            }
        }
    }
    assert!(found > 0, "no published package.lsc of pacific/kept under reg");
    lsc_row_tool(
        &w,
        "Dep(name: \"kept\", pkg: \"pacific/kept\", version: \"0.1\")",
        "import kept\n\nfn main[log]():\n  log(kept.q())\n",
    );
    w.ok(&["pkg", "lock", "tool"]);
    assert_eq!(w.ok(&["run", "--dev", "tool"]), "row 0.2:a\n");
}

/// A package that pins `lsc/json` and passes its row's `Doc` to a carried
/// package that takes the carried `json.Doc` gets a type error at the
/// call: the two are separate packages.
#[test]
fn a_rows_type_passed_to_a_carried_package_is_a_type_error() {
    let w = lsc_rows_published("a_rows_type_passed_to_a_carried_package_is_a_type_error");
    std::fs::create_dir_all(w.path("src/docjson")).unwrap();
    std::fs::write(w.path("src/docjson/package.lsc"), manifest("lsc/json", "0.4.0", "", "")).unwrap();
    std::fs::write(
        w.path("src/docjson/json.lsc"),
        "pub struct Doc:\n  n: int\n\npub fn make() -> Doc: Doc(n: 1)\n",
    )
    .unwrap();
    w.ok(&["pkg", "publish", "--registry", "reg", "src/docjson"]);
    // A package of the tool's own, which has no `lsc/json` row, so its
    // `json.Doc` is the carried one: the test names no carried package's
    // signature.
    std::fs::create_dir_all(w.path("tool/deps/take")).unwrap();
    std::fs::write(w.path("tool/deps/take/package.lsc"), manifest("pacific/take", "0.1.0", "", "")).unwrap();
    std::fs::write(
        w.path("tool/deps/take/take.lsc"),
        "import lsc/json\n\npub fn size(d: json.Doc) -> int: 1\n",
    )
    .unwrap();
    lsc_row_tool(
        &w,
        "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.4\"), Dep(name: \"take\", path: \"deps/take\")",
        "import lsc/json\nimport take\n\nfn main[log]():\n  n = take.size(json.make())\n  log(f'${n}')\n",
    );
    w.ok(&["pkg", "lock", "tool"]);
    let checked = w.lsc(&["check", "tool"]);
    assert!(!checked.status.success(), "check passed");
    let err = stderr(&checked);
    assert!(err.contains("tool/main.lsc:5:21: error: expected `lsc/json.Doc`, found `json.Doc`"), "{err}");
    // The help says which is the row's, with its version line.
    assert!(
        err.contains("help: `json` is this package's row for `lsc/json`, version line 0.4, and `lsc/json` the copy this lsc carries"),
        "{err}"
    );
}

/// Inside a package, an `import lsc/<x>` that neither a row nor a carried
/// package names is an error naming the row to add, and one that two rows
/// name is an error naming both: lsc picks none.
#[test]
fn lsc_row_errors_name_the_rows() {
    let w = lsc_rows_published("lsc_row_errors_name_the_rows");
    lsc_row_tool(&w, "", "import lsc/greeting\n\nfn main[log](): print(greeting.hi())\n");
    w.fails(
        &["check", "tool"],
        "add `Dep(name: \"greeting\", pkg: \"lsc/greeting\", version: \"...\")` to the deps of its package.lsc",
    );
    lsc_row_tool(
        &w,
        "Dep(name: \"json\", pkg: \"lsc/json\", version: \"0.2\"), Dep(name: \"json1\", pkg: \"lsc/json\", version: \"1.0\")",
        LSC_ROW_MAIN,
    );
    w.fails(
        &["pkg", "lock", "tool"],
        "`import lsc/json` names 2 rows of this package's package.lsc whose `pkg` is `lsc/json`, `Dep(name: \"json\", pkg: \"lsc/json\", ...)` (version line 0.2), `Dep(name: \"json1\", pkg: \"lsc/json\", ...)` (version line 1): lsc picks none",
    );
}

/// deps.lsc's own refusals for registry rows, and the commands around
/// them.
#[test]
fn deps_lsc_registry_refusals() {
    let w = deps_published("deps_lsc_registry_refusals");
    let refused = |text: &str, message: &str| {
        std::fs::write(w.path("app/deps.lsc"), text).unwrap();
        w.fails(&["check", "app"], message);
    };
    refused(
        &DEPS_LSC.replace("]\n", "  Registry(at: \"../reg\")\n]\n"),
        "deps.lsc names one `Registry(at: \"...\")`: remove the other",
    );
    refused(
        &DEPS_LSC.replace("Registry(at:", "Registry(url:"),
        "`url` is not a field of `Registry`: write `Registry(at: \"https://...\")`, or a directory",
    );
    // `Registry()` with no field parses as no struct literal at all.
    refused(
        &DEPS_LSC.replace("Registry(at: \"../reg\")", "Registry()"),
        "each entry of deps.lsc is `Dep(name: \"...\", path: \"...\")`",
    );
    // Acceptances are package.lsc's `accept:` items, in one `Accept`.
    let accept = |items: &str| DEPS_LSC.replace("]\n", &format!("  Accept(accept: [{items}])\n]\n"));
    refused(&accept("NewKey(pkg: \"lsc/util\")"), "`NewKey` needs `key`");
    refused(
        &accept("NewPackage(pkg: \"lsc/util\", key: \"x\")"),
        "`key` is not a field of `NewPackage`: use pkg",
    );
    refused(&accept("Trust(pkg: \"lsc/util\")"), "is not an acceptance");
    refused(
        &accept("KnownSurface(pkg: \"lsc/json\", version: \"0.2.0\", carried: \"sha256:0123456789abcdef\")"),
        "`KnownSurface` is package.lsc's: a deps.lsc takes no `lsc/...` row",
    );
    refused(
        &DEPS_LSC.replace("]\n", "  Accept(accept: [])\n  Accept(accept: [])\n]\n"),
        "deps.lsc names one `Accept(accept: [...])`: put every acceptance in it",
    );
    refused(&DEPS_LSC.replace("]\n", "  Accept(list: [])\n]\n"), "`list` is not a field of `Accept`");
    refused(&DEPS_LSC.replace("]\n", "  Accept()\n]\n"), "each entry of deps.lsc is");
    // A bare acceptance beside the rows, as the gate's error might be pasted,
    // is refused with the entry to write.
    refused(
        &DEPS_LSC.replace("]\n", "  NewPackage(pkg: \"lsc/util\")\n]\n"),
        "an acceptance goes inside `Accept(accept: [...])`: write `Accept(accept: [NewPackage(...)])`",
    );
    refused(
        &DEPS_LSC.replace("Dep(name: \"greet\"", "Dep(name: \"lsc\""),
        "the name `lsc` is lsc's own packages: give the registry dependency another name",
    );
    std::fs::write(w.path("app/deps.lsc"), DEPS_LSC).unwrap();
    // A `--dep` may not name a registry row.
    w.fails(
        &["check", "--dep", "greet=local/shout", "app"],
        "`--dep greet=...` names a folder, and app/deps.lsc names `greet` a registry package: give it once",
    );
    // A command that is not given the environment cannot find the cache.
    w.fails(&["expand", "app/main.lsc", "--type", "Part"], "cannot find the package cache");
    // A deps.lsc with path rows alone has nothing to lock.
    std::fs::write(w.path("app/deps.lsc"), "[\n  Dep(name: \"shout\", path: \"../local/shout\")\n]\n")
        .unwrap();
    w.fails(&["pkg", "lock", "app"], "lists no registry dependency");
}

/// A deps.lsc program whose root folder holds an `lsc/` folder of its own
/// carries no `lsc` package, so the release's `import lsc/json` names no
/// module, and says so.
#[test]
fn a_release_in_a_program_with_its_own_lsc_folder_names_no_module() {
    let w = deps_published("a_release_in_a_program_with_its_own_lsc_folder_names_no_module");
    std::fs::create_dir_all(w.path("app/lsc/json")).unwrap();
    std::fs::write(w.path("app/lsc/json/json.lsc"), "pub struct JsonError:\n  message: str\n").unwrap();
    w.fails(&["check", "app"], "names no module");
}

/// A package.lsc program's path dependency sees the packages lsc carries
/// when its package.lsc names no `lsc/...` registry dependency, and none
/// when its folder holds an `lsc/` folder of its own; the message under a
/// mistyped `import lsc/...` names what lsc carries, and the help under
/// `import json` names `import lsc/json`, not a dependency.
#[test]
fn a_path_dependency_of_a_package_lsc_program_sees_carried_lsc() {
    let w = Workspace::new(
        "a_path_dependency_of_a_package_lsc_program_sees_carried_lsc",
        &[
            (
                "app/package.lsc",
                "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"names\", path: \"../names\")])\n",
            ),
            (
                "app/main.lsc",
                "import names\n\nfn main[log]():\n  log(names.first(\"{\\\"name\\\": \\\"ada\\\"}\"))\n",
            ),
            ("names/package.lsc", &manifest("pacific/names", "0.1.0", "", "")),
            (
                "names/names.lsc",
                "import lsc/json\n\npub fn first(text: str) -> str:\n  doc = json.parse(text)\n  if doc is json.JsonError: return doc.message\n  doc.getStringOr(doc.root(), \"name\", \"\")\n",
            ),
        ],
    );
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "ada\n");
    // A mistyped import names what lsc carries.
    let main = std::fs::read_to_string(w.path("app/main.lsc")).unwrap();
    std::fs::write(w.path("app/main.lsc"), format!("import lsc/nosuch\n{main}")).unwrap();
    w.fails(&["check", "app"], "`import lsc/nosuch` names no module: lsc carries bigint");
    std::fs::write(w.path("app/main.lsc"), format!("import json\n{main}")).unwrap();
    w.fails(&["check", "app"], "lsc carries the package `lsc/json`: write `import lsc/json`");
    std::fs::write(w.path("app/main.lsc"), &main).unwrap();
    // An `lsc/` folder of its own: the dependency sees nothing carried.
    std::fs::create_dir_all(w.path("names/lsc/other")).unwrap();
    std::fs::write(w.path("names/lsc/other/o.lsc"), "pub fn o() -> int: 1\n").unwrap();
    w.fails(&["check", "app"], "`import lsc/json` names no module");
}

/// In a deps.lsc program given `--dep lsc=<dir>`, a release that sees the
/// carried packages takes the program's `lsc`: that folder.
#[test]
fn a_release_takes_the_programs_dep_lsc_folder() {
    let w = deps_published("a_release_takes_the_programs_dep_lsc_folder");
    std::fs::create_dir_all(w.path("mylsc/json")).unwrap();
    std::fs::write(
        w.path("mylsc/json/json.lsc"),
        "pub struct JsonError:\n  message: str\n\npub struct Doc:\n  name: str\n\npub fn parse(text: str) -> Doc | JsonError: Doc(name: \"folder\")\n\npub fn root() -> int: 0\n",
    )
    .unwrap();
    // greet's `json.parse(text)!` now names the folder's json, whose
    // `parse` cannot fail: the release compiled against that folder, not
    // the carried package.
    w.fails(
        &["check", "--dep", "lsc=mylsc", "app"],
        "pacific/greet@0.1.0/greet.lsc:7:25: error: nothing to bubble: `json.parse(text)` has no error type",
    );
}

/// `acme/widget`, whose root file imports its own folder `sub` by the
/// package's own name, `import widget/sub`, as a build that reads the
/// folder as a dependency named `widget` would; and `pacific/app`, which
/// takes it from the registry and imports it as `widget`.
fn self_named(name: &str, widget_deps: &str, extra: &[(&str, &str)]) -> Workspace {
    let widget_manifest = format!(
        "Package(name: \"acme/widget\", version: \"0.1.0\", capabilities: [], deps: [{widget_deps}])\n"
    );
    let mut files: Vec<(&str, &str)> = vec![
        ("src/widget/package.lsc", &widget_manifest),
        ("src/widget/widget.lsc", "import widget/sub\n\npub fn one() -> int in 0..10: sub.one()\n"),
        ("src/widget/sub/sub.lsc", "pub fn one() -> int in 0..10: 1\n"),
    ];
    files.extend_from_slice(extra);
    let app = app_manifest("Dep(name: \"widget\", pkg: \"acme/widget\", version: \"0.1\")");
    files.push(("app/package.lsc", &app));
    files.push(("app/main.lsc", "import widget\n\nfn main[log](): log(widget.one())\n"));
    Workspace::new(name, &files)
}

/// A package's `import <name>/<sub>` names its own folder `<sub>` where
/// its package.lsc names it `<owner>/<name>` and no dependency of it
/// takes `<name>`: its lock, check, build and publish read it, and so does
/// a consumer's build of the release.
#[test]
fn a_package_imports_its_own_folder_by_its_own_name() {
    let w = self_named("a_package_imports_its_own_folder_by_its_own_name", "", &[]);
    w.ok(&["pkg", "lock", "src/widget"]);
    w.ok(&["check", "--lib", "src/widget"]);
    w.ok(&["pkg", "publish", "--registry", "reg", "src/widget"]);
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["check", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "1\n");
    w.ok(&["build", "app", "-o", "app-bin"]);
    let out = Command::new(w.path("app-bin")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n");
    // A deps.lsc consumer of the same release reads it the same way, under
    // another local name.
    std::fs::create_dir_all(w.path("app2")).unwrap();
    std::fs::write(
        w.path("app2/deps.lsc"),
        "[\n  Registry(at: \"../reg\")\n  Dep(name: \"w\", pkg: \"acme/widget\", version: \"0.1\")\n]\n",
    )
    .unwrap();
    std::fs::write(w.path("app2/main.lsc"), "import w\n\nfn main[log](): log(w.one())\n").unwrap();
    w.ok(&["pkg", "lock", "app2"]);
    assert_eq!(w.ok(&["run", "--dev", "app2"]), "1\n");
}

/// A dependency named like the package wins over its own name: there
/// `import widget/sub` names the dependency's folder `sub`.
#[test]
fn a_dependency_named_like_the_package_wins_over_its_own_name() {
    let w = self_named(
        "a_dependency_named_like_the_package_wins_over_its_own_name",
        "Dep(name: \"widget\", pkg: \"acme/other\", version: \"0.1\")",
        &[
            (
                "src/other/package.lsc",
                "Package(name: \"acme/other\", version: \"0.1.0\", capabilities: [], deps: [])\n",
            ),
            ("src/other/other.lsc", "pub fn zero() -> int in 0..10: 0\n"),
            ("src/other/sub/sub.lsc", "pub fn one() -> int in 0..10: 2\n"),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/other"]);
    w.ok(&["pkg", "publish", "--registry", "reg", "src/widget"]);
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
}

/// In a deps.lsc program, a dependency of the program named like a
/// release wins over the release's own name, as it did before the release
/// could take it: the release's `import widget/sub` names the program's
/// `widget`.
#[test]
fn a_deps_lsc_dependency_named_like_a_release_wins_over_its_own_name() {
    let w = self_named(
        "a_deps_lsc_dependency_named_like_a_release_wins_over_its_own_name",
        "",
        &[
            ("local/widget/widget.lsc", "pub fn zero() -> int in 0..10: 0\n"),
            ("local/widget/sub/sub.lsc", "pub fn one() -> int in 0..10: 3\n"),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/widget"]);
    std::fs::create_dir_all(w.path("app2")).unwrap();
    std::fs::write(
        w.path("app2/deps.lsc"),
        "[\n  Registry(at: \"../reg\")\n  Dep(name: \"w\", pkg: \"acme/widget\", version: \"0.1\")\n  Dep(name: \"widget\", path: \"../local/widget\")\n]\n",
    )
    .unwrap();
    std::fs::write(w.path("app2/main.lsc"), "import w\n\nfn main[log](): log(w.one())\n").unwrap();
    w.ok(&["pkg", "lock", "app2"]);
    assert_eq!(w.ok(&["run", "--dev", "app2"]), "3\n");
}

/// The package's own folder of that path wins over its own name: with a
/// folder `widget/sub` of its own, `import widget/sub` names that folder.
#[test]
fn a_package_folder_of_the_path_wins_over_its_own_name() {
    let w = self_named(
        "a_package_folder_of_the_path_wins_over_its_own_name",
        "",
        &[
            ("src/widget/widget/widget.lsc", "pub fn zero() -> int in 0..10: 0\n"),
            ("src/widget/widget/sub/sub.lsc", "pub fn one() -> int in 0..10: 4\n"),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/widget"]);
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "4\n");
}

/// A package named `<owner>/lsc` takes no own name: `import lsc/json` names
/// the `lsc/json` lsc carries (an `lsc/util` row leaves the others
/// carried), not its own folder `json`.
#[test]
fn a_package_named_lsc_takes_no_own_name() {
    let w = Workspace::new(
        "a_package_named_lsc_takes_no_own_name",
        &[
            ("src/util/package.lsc", &manifest("lsc/util", "0.1.0", "", "")),
            ("src/util/u.lsc", "pub fn two() -> int in 0..10: 2\n"),
            (
                "src/mine/package.lsc",
                &manifest(
                    "acme/lsc",
                    "0.1.0",
                    "",
                    "Dep(name: \"util\", pkg: \"lsc/util\", version: \"0.1\")",
                ),
            ),
            ("src/mine/json/json.lsc", "pub fn one() -> int in 0..10: 1\n"),
            (
                "src/mine/m.lsc",
                "import lsc/json\nimport util\n\npub fn three() -> int in 0..10: json.one() + util.two()\n",
            ),
        ],
    );
    w.ok(&["pkg", "publish", "--registry", "reg", "src/util"]);
    w.fails(
        &["pkg", "publish", "--registry", "reg", "src/mine"],
        "error: module `lsc/json` has no item `one`",
    );
}

/// The bare own name names the package's root module, as a folder
/// dependency's own files read their own name: a folder of the package
/// imports the root as `widget`, as a consumer's build of it reads (the
/// package's own lock, check and publish read only the folders its root's
/// imports reach, so not `top`); the root importing itself is an import
/// cycle.
#[test]
fn a_package_imports_its_root_by_its_own_name() {
    let w = self_named(
        "a_package_imports_its_root_by_its_own_name",
        "",
        &[("src/widget/top/top.lsc", "import widget\n\npub fn two() -> int: widget.one() + 1\n")],
    );
    std::fs::write(w.path("app/main.lsc"), "import widget/top\n\nfn main[log](): log(top.two())\n").unwrap();
    w.ok(&["pkg", "lock", "src/widget"]);
    w.ok(&["pkg", "publish", "--registry", "reg", "src/widget"]);
    // The consumer's build reads the folder `top` and its `import widget`.
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(w.ok(&["run", "--dev", "app"]), "2\n");
    std::fs::write(
        w.path("src/widget/widget.lsc"),
        "import widget\nimport widget/sub\n\npub fn one() -> int in 0..10: sub.one()\n",
    )
    .unwrap();
    w.fails(&["check", "--lib", "src/widget"], "in a cycle");
}

/// The sha256 of a file's bytes in hex, by the system's own tool, so the
/// tests check lsc's hashes against code other than lsc's.
fn sha256_file(path: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .or_else(|_| Command::new("shasum").args(["-a", "256"]).arg(path).output())
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap().to_string()
}

/// The fixed tree whose tar `a_tar_is_deterministic` pins: an upper-case
/// name, which sorts first by bytes, an empty file, a file past one
/// 512-byte block, a path past ustar's 100-byte name that splits one way,
/// and one that splits two ways, which rule 3 splits at its last `/` that
/// fits (prefix `p/q...q/r...r`, name `f.lsc`).
fn golden_tree() -> Vec<(String, String)> {
    vec![
        ("a.lsc".to_string(), "pub fn one() -> int: 1\n".to_string()),
        (format!("long/{}/f.lsc", "d".repeat(120)), "pub fn f() -> int: 2\n".to_string()),
        ("sub/c.lsc".to_string(), format!("{}\n", "x".repeat(600))),
        ("empty.txt".to_string(), String::new()),
        ("B.txt".to_string(), "upper\n".to_string()),
        (format!("p/{}/{}/f.lsc", "q".repeat(60), "r".repeat(60)), "pub fn g() -> int: 3\n".to_string()),
    ]
}

/// The sha256 of `golden_tree`'s tar by "pkg tar v1", 7,168 bytes, which a
/// separate writer of the rules in Python gives too. Python's tarfile
/// differs in three ways: it leaves the device numbers as NULs for a
/// regular file, where rule 4 writes `0000000` and a NUL; it splits a long
/// path at its first `/` that fits, where rule 3 takes the last; and it
/// pads the archive to a 10,240-byte record. A
/// change here is a new tar format: it needs a new object name in the
/// mirror, never a new value for this one.
const GOLDEN_TAR_SHA256: &str = "bcc5b5e9043b6353d3367de4633e9b0313cbb67e878843d0cf3aa7ddd190c53d";

#[test]
fn a_tar_is_deterministic() {
    let files = golden_tree();
    let pairs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let w = Workspace::new("a_tar_is_deterministic", &[]);
    for (dir, order) in [("one", pairs.clone()), ("two", pairs.iter().rev().cloned().collect::<Vec<_>>())] {
        for (path, text) in order {
            let path = w.path(dir).join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }
    // Modes and times are not part of the tar.
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(w.path("two/a.lsc"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let printed = w.ok(&["pkg", "tar", "one", "-o", "one.tar"]);
    assert_eq!(printed, format!("sha256:{GOLDEN_TAR_SHA256}\n"));
    assert_eq!(sha256_file(&w.path("one.tar")), GOLDEN_TAR_SHA256);
    assert_eq!(w.ok(&["pkg", "tar", "two", "-o", "out/two.tar"]), printed);
    let one = std::fs::read(w.path("one.tar")).unwrap();
    assert_eq!(one, std::fs::read(w.path("out/two.tar")).unwrap());
    assert_eq!(one.len(), 7168);
    // Two zero blocks end it, with no padding to a larger record.
    assert!(one[one.len() - 1024..].iter().all(|b| *b == 0));
    // A path no ustar header holds is refused, not written with pax.
    let long = w.path("three").join(format!("{}/f.lsc", "e".repeat(160)));
    std::fs::create_dir_all(long.parent().unwrap()).unwrap();
    std::fs::write(&long, "x\n").unwrap();
    w.fails(&["pkg", "tar", "three", "-o", "three.tar"], "does not fit a tar header");
    assert!(!w.path("three.tar").exists());
    w.fails(&["pkg", "tar", "one"], "`lsc pkg tar` needs `-o <file>`");
    w.fails(&["pkg", "tar", "one", "-o", "a", "--out", "b"], "not both");
}

/// The `tar sha256:<hex>` line `lsc pkg lock` writes for a deps.lock's
/// selected release.
fn greet_tar(w: &Workspace) -> String {
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    lock.split("\n  tar    sha256:").nth(1).unwrap()[..64].to_string()
}

#[test]
fn a_deps_lock_records_each_release_tar() {
    let w = deps_published("a_deps_lock_records_each_release_tar");
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    assert!(
        lock.contains(&format!("pacific/greet 0.1.0\n  tree   sha256:{}\n  tar    sha256:", greet_tree(&w))),
        "{lock}"
    );
    // The line is the tar of the cached tree, as `lsc pkg tar` writes it.
    let tree = format!("cache/{}", greet_tree(&w));
    assert_eq!(w.ok(&["pkg", "tar", &tree, "-o", "greet.tar"]), format!("sha256:{}\n", greet_tar(&w)));
    assert_eq!(sha256_file(&w.path("greet.tar")), greet_tar(&w));
    // A lock written before the line still reads and builds, and `lock`
    // adds the line back; `--check` names the lock as stale meanwhile.
    let old: String = lock.lines().filter(|l| !l.starts_with("  tar ")).map(|l| format!("{l}\n")).collect();
    std::fs::write(w.path("app/deps.lock"), &old).unwrap();
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
    w.fails(&["pkg", "lock", "--check", "app"], "app/deps.lock is not current: run `lsc pkg lock app`");
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(std::fs::read_to_string(w.path("app/deps.lock")).unwrap(), lock);
    // A malformed `tar` line is refused at its line.
    std::fs::write(w.path("app/deps.lock"), lock.replace("  tar    sha256:", "  tar    sha1:")).unwrap();
    w.fails(&["check", "app"], "has a bad tar hash");
}

#[test]
fn lock_bzl_writes_deps_lock_bzl_and_check_keeps_it_current() {
    let w = deps_published("lock_bzl_writes_deps_lock_bzl_and_check_keeps_it_current");
    // None until `--bzl` asks for one.
    assert!(!w.path("app/deps.lock.bzl").exists());
    w.ok(&["pkg", "lock", "--check", "app"]);
    w.ok(&["pkg", "lock", "--bzl", "app"]);
    let bzl = std::fs::read_to_string(w.path("app/deps.lock.bzl")).unwrap();
    // The registry row alone, by its name: the tree in bare hex and the
    // tar's sha256, and no URL.
    let want = format!(
        "# deps.lock.bzl: written by lsc pkg lock from deps.lock; do not edit\nLSC_REGISTRY_DEPS = {{\n    \"greet\": {{\n        \"tree\": \"{}\",\n        \"sha256\": \"{}\",\n    }},\n}}\n",
        greet_tree(&w),
        greet_tar(&w)
    );
    assert_eq!(bzl, want);
    w.ok(&["pkg", "lock", "--check", "app"]);
    // A changed hash in it is stale; a plain lock rewrites it while it is there.
    std::fs::write(w.path("app/deps.lock.bzl"), bzl.replace(&greet_tar(&w), &"0".repeat(64))).unwrap();
    w.fails(&["pkg", "lock", "--check", "app"], "app/deps.lock.bzl is not current: run `lsc pkg lock app`");
    w.ok(&["pkg", "lock", "app"]);
    assert_eq!(std::fs::read_to_string(w.path("app/deps.lock.bzl")).unwrap(), bzl);
    // A deps.lock with no `tar` line fails the check, naming the lock.
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    let old: String = lock.lines().filter(|l| !l.starts_with("  tar ")).map(|l| format!("{l}\n")).collect();
    std::fs::write(w.path("app/deps.lock"), old).unwrap();
    w.fails(&["pkg", "lock", "--check", "app"], "app/deps.lock is not current: run `lsc pkg lock app`");
    w.ok(&["pkg", "lock", "app"]);
    w.fails(&["pkg", "lock", "--bzl", "src/greet"], "`--bzl` writes deps.lock.bzl beside a deps.lock");
}

#[test]
fn verify_checks_an_unpacked_folder_against_a_tree_hash() {
    let w = deps_published("verify_checks_an_unpacked_folder_against_a_tree_hash");
    let tree = greet_tree(&w);
    // An unpacked copy of the release's tar, as a Bazel rule leaves it.
    w.ok(&["pkg", "tar", "app", "--out", "tars"]);
    std::fs::create_dir_all(w.path("unpacked/greet")).unwrap();
    let tar = w.path("tars").join(format!("sha256-{tree}.tar"));
    let out =
        Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(w.path("unpacked/greet")).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    // Offline: the registry, the cache and the lock are not read.
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    std::fs::rename(w.path("cache"), w.path("cache-away")).unwrap();
    std::fs::remove_file(w.path("app/deps.lock")).unwrap();
    assert_eq!(
        w.ok(&["pkg", "verify", "--tree", &tree, "unpacked/greet"]),
        format!("unpacked/greet sha256:{tree} ok\n")
    );
    w.ok(&["pkg", "verify", "unpacked/greet", "--tree", &format!("sha256:{tree}")]);
    // A tampered file fails, naming both hashes.
    let file = w.path("unpacked/greet/greet.lsc");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("parts.part(n)", "parts.part(n + 1)")).unwrap();
    let out = w.lsc(&["pkg", "verify", "--tree", &tree, "unpacked/greet"]);
    assert!(!out.status.success());
    let said = stderr(&out);
    assert!(said.contains("`unpacked/greet` has tree hash sha256:"), "{said}");
    assert!(said.contains(&format!("but the lock records sha256:{tree}")), "{said}");
    // An added file fails too.
    std::fs::write(&file, &text).unwrap();
    w.ok(&["pkg", "verify", "--tree", &tree, "unpacked/greet"]);
    std::fs::write(w.path("unpacked/greet/extra.lsc"), "pub fn x() -> int: 1\n").unwrap();
    w.fails(&["pkg", "verify", "--tree", &tree, "unpacked/greet"], "has tree hash");
    w.fails(&["pkg", "verify", "--tree", "abc", "unpacked/greet"], "is not a tree hash");
    w.fails(&["pkg", "verify", "unpacked/greet"], "`lsc pkg verify` needs `--tree <hex>`");
}

#[test]
fn mirror_writes_each_locked_tar_to_a_folder() {
    let w = deps_published("mirror_writes_each_locked_tar_to_a_folder");
    let name = format!("sha256-{}.tar", greet_tree(&w));
    let wrote = w.ok(&["pkg", "mirror", "app", "--to", "mirror"]);
    assert!(wrote.starts_with("wrote pacific/greet 0.1.0 mirror/"), "{wrote}");
    let object = w.path("mirror").join(&name);
    assert_eq!(sha256_file(&object), greet_tar(&w));
    // Again: the object is there and checked, never written twice.
    assert!(w.ok(&["pkg", "mirror", "app", "--to", "mirror/"]).starts_with("present "));
    assert_eq!(
        w.ok(&["pkg", "mirror", "app", "--to", "mirror", "--check"]),
        format!("ok pacific/greet 0.1.0 mirror/{name}\n")
    );
    let url = format!("file://{}", w.path("mirror").display());
    w.ok(&["pkg", "mirror", "app", "--check", "--to", &url]);
    // `lsc pkg tar --out` writes the same local mirror.
    w.ok(&["pkg", "tar", "app", "--out", "local"]);
    assert_eq!(std::fs::read(w.path("local").join(&name)).unwrap(), std::fs::read(&object).unwrap());
    // One release from the registry, with no lock of the caller's: the
    // same object.
    let one = w.ok(&[
        "pkg",
        "mirror",
        "--release",
        "pacific/greet@0.1.0",
        "--registry",
        "reg",
        "--to",
        "byrelease",
    ]);
    assert!(one.starts_with("wrote pacific/greet 0.1.0 byrelease/"), "{one}");
    assert_eq!(std::fs::read(w.path("byrelease").join(&name)).unwrap(), std::fs::read(&object).unwrap());
    w.fails(
        &["pkg", "mirror", "--release", "pacific/greet@0.9.0", "--registry", "reg", "--to", "byrelease"],
        "`pacific/greet@0.9.0`:",
    );
    w.fails(&["pkg", "mirror", "--release", "greet", "--to", "byrelease"], "is not `<owner/name>@<version>`");
    w.fails(
        &["pkg", "mirror", "app", "--release", "pacific/greet@0.1.0", "--to", "x"],
        "a folder with a deps.lock or `--release`, not both",
    );
    // Other bytes under the name are refused and never overwritten.
    std::fs::write(&object, b"not the tar").unwrap();
    w.fails(
        &["pkg", "mirror", "app", "--to", "mirror"],
        "the mirror holds other bytes; it is never overwritten",
    );
    assert_eq!(std::fs::read(&object).unwrap(), b"not the tar");
    w.fails(
        &["pkg", "mirror", "app", "--to", "mirror", "--check"],
        "1 of 1 locked releases are not in the mirror",
    );
    // A missing object is listed by `--check`, which writes nothing.
    std::fs::remove_file(&object).unwrap();
    let out = w.lsc(&["pkg", "mirror", "app", "--to", "mirror", "--check"]);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("missing pacific/greet 0.1.0 mirror/{name}\n"));
    assert!(!object.exists());
    // Over `file://` too: a missing object is listed, not an error.
    let out = w.lsc(&["pkg", "mirror", "app", "--to", &url, "--check"]);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("missing pacific/greet 0.1.0 {url}/{name}\n"));
    // A lock whose tar line is not this lsc's tar of the tree uploads nothing.
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    std::fs::write(w.path("app/deps.lock"), lock.replace(&greet_tar(&w), &"0".repeat(64))).unwrap();
    w.fails(&["pkg", "mirror", "app", "--to", "mirror2"], "writes another tar format");
    assert!(!w.path("mirror2").exists());
    std::fs::write(w.path("app/deps.lock"), &lock).unwrap();
    w.fails(&["pkg", "mirror", "app", "--to", &url], "is read-only here");
    w.fails(&["pkg", "mirror", "app"], "`lsc pkg mirror` needs `--to");
    // A release missing from the cache names the fetch.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    w.fails(&["pkg", "mirror", "app", "--to", "mirror"], "run `lsc pkg fetch app`");
}

/// A stand-in on `PATH`, written to `bin/<name>` with `script`.
fn stand_in(w: &Workspace, name: &str, script: &str) -> PathBuf {
    let bin = w.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let path = bin.join(name);
    std::fs::write(&path, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// A stand-in `aws` that keeps objects in `$FAKE_S3/<bucket>/<key>` and
/// logs each call: `s3api list-objects-v2` answers for a bucket folder
/// that exists, `s3 cp` copies and answers a missing source as S3's 404 does,
/// and `$FAKE_S3_DENY` makes every `s3 cp` an access error.
const FAKE_AWS: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE_S3_LOG"
if [ "$1" = s3api ] && [ "$2" = list-objects-v2 ]; then
  [ -d "$FAKE_S3/$4" ] && { echo '{"KeyCount": 0}'; exit 0; }
  echo "An error occurred (NoSuchBucket) when calling the ListObjectsV2 operation: The specified bucket does not exist" >&2
  exit 254
fi
[ "$1" = s3 ] && [ "$2" = cp ] || exit 2
if [ -n "$FAKE_S3_DENY" ]; then
  echo "fatal error: An error occurred (403) when calling the HeadObject operation: Forbidden" >&2
  exit 1
fi
shift 2
[ "$1" = --only-show-errors ] && shift
map() { case "$1" in s3://*) echo "$FAKE_S3/${1#s3://}";; *) echo "$1";; esac; }
src=$(map "$1"); dst=$(map "$2")
if [ ! -f "$src" ]; then
  echo "fatal error: An error occurred (404) when calling the HeadObject operation: Key does not exist" >&2
  exit 1
fi
mkdir -p "$(dirname "$dst")" && cp "$src" "$dst"
"#;

/// `lsc pkg mirror --to s3://...` through the stand-in `aws`: the put
/// carries no tag, is read back, and happens once; a missing bucket and an
/// access error are errors, never a mirror missing every object.
#[test]
fn mirror_writes_to_s3_through_the_aws_cli_with_no_tags() {
    let w = deps_published("mirror_writes_to_s3_through_the_aws_cli_with_no_tags");
    let bin = stand_in(&w, "aws", FAKE_AWS);
    let store = w.path("s3");
    std::fs::create_dir_all(store.join("ex-test-bucket")).unwrap();
    let log = w.path("aws.log");
    let vars = [("FAKE_S3", store.as_path()), ("FAKE_S3_LOG", log.as_path())];
    let to = "s3://ex-test-bucket/pkg-mirror";
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", to], &bin, &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    let name = format!("sha256-{}.tar", greet_tree(&w));
    assert_eq!(sha256_file(&store.join("ex-test-bucket/pkg-mirror").join(&name)), greet_tar(&w));
    let calls = std::fs::read_to_string(&log).unwrap();
    let copies = |calls: &str| calls.lines().filter(|l| l.starts_with("s3 cp ")).count();
    // The bucket, a read that finds nothing, the put, and the read back.
    assert!(
        calls
            .starts_with("s3api list-objects-v2 --bucket ex-test-bucket --max-keys 1 --prefix pkg-mirror/\n"),
        "{calls}"
    );
    assert_eq!(copies(&calls), 3, "{calls}");
    assert_eq!(calls.lines().filter(|l| l.ends_with(&format!("{to}/{name}"))).count(), 1, "{calls}");
    assert!(!calls.contains("tag") && !calls.contains("metadata"), "{calls}");
    // Again: one read, which finds it, and no put.
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", to], &bin, &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("present "));
    assert_eq!(copies(&std::fs::read_to_string(&log).unwrap()), 4);
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", to, "--check"], &bin, &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    // A bucket-only `--to` lists the bucket with no `--prefix`.
    std::fs::remove_file(&log).unwrap();
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", "s3://ex-test-bucket", "--check"], &bin, &vars);
    assert!(
        std::fs::read_to_string(&log)
            .unwrap()
            .starts_with("s3api list-objects-v2 --bucket ex-test-bucket --max-keys 1\n"),
        "{}",
        stderr(&out)
    );
    // A misspelled bucket is named, and nothing is read or put.
    std::fs::remove_file(&log).unwrap();
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", "s3://ex-tset-bucket/pkg-mirror"], &bin, &vars);
    assert!(!out.status.success());
    assert!(
        stderr(&out)
            .contains("the bucket `ex-tset-bucket` of `s3://ex-tset-bucket/pkg-mirror` cannot be read")
    );
    assert_eq!(copies(&std::fs::read_to_string(&log).unwrap()), 0);
    // An access error is an error, not a missing object, so no put follows.
    std::fs::remove_dir_all(store.join("ex-test-bucket/pkg-mirror")).unwrap();
    let deny = w.path("deny");
    let denied =
        [("FAKE_S3", store.as_path()), ("FAKE_S3_LOG", log.as_path()), ("FAKE_S3_DENY", deny.as_path())];
    let out = w.lsc_env(&["pkg", "mirror", "app", "--to", to], &bin, &denied);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("(403)"), "{}", stderr(&out));
    assert!(!store.join("ex-test-bucket/pkg-mirror").exists());
}

/// `lsc pkg mirror --check` against an `http://` base URL, through a
/// stand-in `curl` that serves `$FAKE_HTTP/<path>`: a 200 is checked, a
/// 404 is listed as missing, and any other status is an error.
#[test]
fn mirror_check_reads_an_http_mirror() {
    let w = deps_published("mirror_check_reads_an_http_mirror");
    let bin = stand_in(
        &w,
        "curl",
        r#"#!/bin/sh
out=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --output) out="$2"; shift 2;;
    --proto|--max-filesize|--write-out|--proto-redir) shift 2;;
    --) url="$2"; shift 2;;
    *) shift;;
  esac
done
path="$FAKE_HTTP/${url#http://mirror.test/}"
if [ -f "$FAKE_HTTP/broken" ]; then printf 503; exit 0; fi
if [ -f "$path" ]; then cp "$path" "$out"; printf 200; exit 0; fi
printf 404
"#,
    );
    let served = w.path("served");
    let vars = [("FAKE_HTTP", served.as_path())];
    let name = format!("sha256-{}.tar", greet_tree(&w));
    let to = "http://mirror.test/pkg-mirror";
    let out = w.lsc_env(&["pkg", "mirror", "app", "--check", "--to", to], &bin, &vars);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("missing pacific/greet 0.1.0 {to}/{name}\n"));
    w.ok(&["pkg", "mirror", "app", "--to", "served/pkg-mirror"]);
    let out = w.lsc_env(&["pkg", "mirror", "app", "--check", "--to", to], &bin, &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("ok pacific/greet 0.1.0 {to}/{name}\n"));
    std::fs::write(served.join("broken"), "").unwrap();
    let out = w.lsc_env(&["pkg", "mirror", "app", "--check", "--to", to], &bin, &vars);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("the server answered HTTP 503"), "{}", stderr(&out));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("missing"));
}

/// deps.lock.bzl lists the rows, so `--bzl` refuses a lock that holds a
/// release no row selects: one a row's release needs, or a version the
/// selection read and did not select.
#[test]
fn lock_bzl_refuses_a_release_no_row_selects() {
    let w = published("lock_bzl_refuses_a_release_no_row_selects");
    let deps = |rows: &str| format!("[\n  Registry(at: \"../reg\")\n{rows}]\n");
    let json = "  Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")\n";
    std::fs::create_dir_all(w.path("bz")).unwrap();
    std::fs::write(w.path("bz/deps.lsc"), deps(json)).unwrap();
    w.fails(
        &["pkg", "lock", "--bzl", "bz"],
        "deps.lock also holds `lsc/util` 1.0.0, which no row selects: a Bazel build from it could not fetch that release",
    );
    assert!(!w.path("bz/deps.lock.bzl").exists());
    // A row at 1.1 selects 1.1, and 1.0 stays a version the selection read.
    let util11 = "  Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.1\")\n";
    std::fs::write(w.path("bz/deps.lsc"), deps(&format!("{json}{util11}"))).unwrap();
    w.fails(
        &["pkg", "lock", "--bzl", "bz"],
        "`lsc/util` 1.0.0, a version the selection read and did not select, whose requirements a build reads: deps.lock.bzl cannot serve it; lower the row that selects a later `lsc/util` to that version, or remove deps.lock.bzl",
    );
    // With every release a row's, it writes both rows.
    let util10 = "  Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.0\")\n";
    std::fs::write(w.path("bz/deps.lsc"), deps(&format!("{json}{util10}"))).unwrap();
    w.ok(&["pkg", "lock", "--bzl", "bz"]);
    let bzl = std::fs::read_to_string(w.path("bz/deps.lock.bzl")).unwrap();
    assert!(bzl.contains("    \"json\": {\n") && bzl.contains("    \"util\": {\n"), "{bzl}");
    w.ok(&["pkg", "lock", "--check", "bz"]);
}

/// `lsc` with `args` and `LSC_PKG_MIRRORS` set to `mirrors`, with `bin` at
/// the front of `PATH` (a stand-in `curl`, where a test writes one).
fn with_mirrors(w: &Workspace, args: &[&str], mirrors: &str, vars: &[(&str, &Path)]) -> Output {
    let mut all: Vec<(&str, &Path)> = vec![("LSC_PKG_MIRRORS", Path::new(mirrors))];
    all.extend_from_slice(vars);
    w.lsc_env(args, &w.path("bin"), &all)
}

/// A workspace whose deps.lock pins `pacific/greet` 0.1.0, its tar in the
/// folder mirror `mirror/`, its cache empty and its registry moved away,
/// so only the mirror can serve the release.
fn mirrored(name: &str) -> Workspace {
    let w = deps_published(name);
    w.ok(&["pkg", "mirror", "app", "--to", "mirror"]);
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    w
}

/// `lsc pkg fetch` with LSC_PKG_MIRRORS set fills the cache from a
/// `file://` mirror, trying the bases in order, and the build then needs
/// no registry; a release already in the cache is not fetched again.
#[test]
fn mirror_fetch_fills_the_cache_from_a_file_mirror() {
    let w = mirrored("mirror_fetch_fills_the_cache_from_a_file_mirror");
    let name = format!("sha256-{}.tar", greet_tree(&w));
    let empty = format!("file://{}", w.path("empty").display());
    let url = format!("file://{}", w.path("mirror").display());
    let bases = format!("{empty}, {url}/");
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &bases, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("fetched pacific/greet 0.1.0 {url}/{name}\n"));
    assert!(w.path("cache").join(greet_tree(&w)).join("greet.lsc").exists());
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
    // A cache hit fetches nothing: with the mirror gone, the fetch passes
    // and says nothing.
    std::fs::remove_file(w.path("mirror").join(&name)).unwrap();
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    // Only http(s):// and file:// bases.
    for bad in ["s3://example-release-bucket/pkg-mirror", "mirror"] {
        let out = with_mirrors(&w, &["pkg", "fetch", "app"], bad, &[]);
        assert!(!out.status.success());
        assert!(
            stderr(&out).contains(&format!(
                "LSC_PKG_MIRRORS names `{bad}`, which is not an `http://`, `https://` or `file://` base URL"
            )),
            "{}",
            stderr(&out)
        );
    }
}

/// Bytes whose sha256 is not deps.lock's `tar` line are refused, on every
/// base, and nothing reaches the cache.
#[test]
fn mirror_fetch_refuses_a_tar_with_another_sha256() {
    let w = mirrored("mirror_fetch_refuses_a_tar_with_another_sha256");
    let object = w.path("mirror").join(format!("sha256-{}.tar", greet_tree(&w)));
    let tar = std::fs::read(&object).unwrap();
    // The release's tar with one byte of a file changed.
    let mut other = tar.clone();
    let at = other.windows(5).position(|s| s == b"parts").unwrap();
    other[at] = b'P';
    std::fs::write(&object, &other).unwrap();
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[]);
    assert!(!out.status.success());
    let said = stderr(&out);
    assert!(said.contains(&format!("{url}/sha256-{}.tar: has sha256 sha256:", greet_tree(&w))), "{said}");
    assert!(said.contains(&format!("but deps.lock records sha256:{}", greet_tar(&w))), "{said}");
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
    // A second base with the right bytes serves it.
    std::fs::create_dir_all(w.path("good")).unwrap();
    std::fs::write(w.path("good").join(format!("sha256-{}.tar", greet_tree(&w))), &tar).unwrap();
    let good = format!("file://{}", w.path("good").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &format!("{url},{good}"), &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
}

/// A release no base holds fails, naming each URL tried, what it gave, the
/// lock's tar line and the mirror check, as the Bazel rule's message does.
#[test]
fn mirror_fetch_names_each_url_when_no_base_holds_the_release() {
    let w = mirrored("mirror_fetch_names_each_url_when_no_base_holds_the_release");
    let name = format!("sha256-{}.tar", greet_tree(&w));
    std::fs::remove_file(w.path("mirror").join(&name)).unwrap();
    let one = format!("file://{}", w.path("mirror").display());
    let two = format!("file://{}", w.path("other").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &format!("{one},{two}"), &[]);
    assert!(!out.status.success());
    let want = format!(
        "error: Could not get registry package `pacific/greet` 0.1.0 (tree sha256:{tree}) from the by-hash mirror, from:\n  {one}/{name}: not there\n  {two}/{name}: not there\n  tar sha256:{tar} (app/deps.lock)\nLSC_PKG_MIRRORS names these bases, and lsc reads no registry while it is set.",
        tree = greet_tree(&w),
        tar = greet_tar(&w)
    );
    assert!(stderr(&out).starts_with(&want), "{}", stderr(&out));
    assert!(stderr(&out).contains("`lsc pkg mirror app --check --to <base>`"), "{}", stderr(&out));
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
}

/// A deps.lock written before `tar` lines can't be fetched from a mirror:
/// the fetch names `lsc pkg lock` and downloads nothing.
#[test]
fn mirror_fetch_refuses_a_lock_with_no_tar_line() {
    let w = mirrored("mirror_fetch_refuses_a_lock_with_no_tar_line");
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    let old: String = lock.lines().filter(|l| !l.starts_with("  tar ")).map(|l| format!("{l}\n")).collect();
    std::fs::write(w.path("app/deps.lock"), old).unwrap();
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains(
            "app/deps.lock has no `tar` line for `pacific/greet` 0.1.0, so LSC_PKG_MIRRORS cannot fetch it checked, and lsc fetches nothing unchecked: run `lsc pkg lock app` with an lsc that writes `tar` lines"
        ),
        "{}",
        stderr(&out)
    );
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
}

/// With LSC_PKG_MIRRORS set, `lsc pkg lock --check` ties each locked tree
/// to the registry's log, read through the mirror (tests/log.rs,
/// `mirror_lock_check_reads_the_log_through_the_mirror`). A registry with
/// no log has nothing to tie a tree to, so its entries fail, naming the
/// check without the mirror, before any fetch; a deps.lsc that names
/// another registry than the lock's is not current.
#[test]
fn mirror_lock_check_refuses_a_registry_with_no_log() {
    let w = mirrored("mirror_lock_check_refuses_a_registry_with_no_log");
    let url = format!("file://{}", w.path("mirror").display());
    let check = |w: &Workspace| with_mirrors(w, &["pkg", "lock", "--check", "app"], &url, &[]);
    let fails = |w: &Workspace, message: &str| {
        let out = check(w);
        assert!(!out.status.success(), "lock --check succeeded; expected `{message}`");
        assert!(stderr(&out).contains(message), "expected `{message}` in:\n{}", stderr(&out));
    };
    fails(
        &w,
        "app/deps.lock has `pacific/greet` 0.1.0 from `../reg`, a registry with no log, so with LSC_PKG_MIRRORS set nothing ties its tree to the registry",
    );
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
    std::fs::write(w.path("app/deps.lsc"), DEPS_LSC.replace("../reg", "https://pkg.example.invalid"))
        .unwrap();
    fails(&w, "app/deps.lock is not current: run `lsc pkg lock app`");
}

/// With LSC_PKG_MIRRORS set, `lsc pkg fetch` reads no registry: the
/// registry folder is gone, and a stand-in `curl` that logs every URL it
/// is given sees only the mirror's. A lock that is not current then fails
/// naming `lsc pkg lock`, still with no registry read.
#[test]
fn mirror_fetch_never_reads_the_registry() {
    let w = mirrored("mirror_fetch_never_reads_the_registry");
    stand_in(
        &w,
        "curl",
        r#"#!/bin/sh
out=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --output) out="$2"; shift 2;;
    --proto|--max-filesize|--write-out|--proto-redir) shift 2;;
    --) url="$2"; shift 2;;
    *) shift;;
  esac
done
echo "$url" >> "$CURL_LOG"
path="$FAKE_HTTP/${url#http://mirror.test/}"
if [ -f "$path" ]; then cp "$path" "$out"; printf 200; exit 0; fi
printf 404
"#,
    );
    let log = w.path("curl.log");
    let served = w.path("mirror");
    let vars = [("FAKE_HTTP", served.as_path()), ("CURL_LOG", log.as_path())];
    let base = "http://mirror.test";
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], base, &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    let urls = std::fs::read_to_string(&log).unwrap();
    assert_eq!(urls, format!("{base}/sha256-{}.tar\n", greet_tree(&w)));
    assert_eq!(w.ok(&["run", "--dev", "app"]), DEPS_OUT);
    // A deps.lsc the lock no longer matches: the fetch names the lock and
    // makes no request at all, the release being cached.
    std::fs::remove_file(&log).unwrap();
    std::fs::write(w.path("app/deps.lsc"), DEPS_LSC.replace("version: \"0.1\"", "version: \"0.1.1\""))
        .unwrap();
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], base, &vars);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("run `lsc pkg lock app` and review the diff"), "{}", stderr(&out));
    assert!(!log.exists());
    assert!(!w.path("reg").exists());
}

/// One ustar entry: a header for `name` of type `kind` holding `body`,
/// with every other field as "pkg tar v1" writes it, then `edit` applied
/// to the header before its checksum, then the body padded to a block.
fn tar_entry(name: &[u8], kind: u8, body: &[u8], edit: impl FnOnce(&mut [u8; 512])) -> Vec<u8> {
    let mut head = [0u8; 512];
    let put =
        |head: &mut [u8; 512], at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
    put(&mut head, 0, name);
    put(&mut head, 100, b"0000644");
    put(&mut head, 108, b"0000000");
    put(&mut head, 116, b"0000000");
    put(&mut head, 124, format!("{:011o}", body.len()).as_bytes());
    put(&mut head, 136, b"00000000000");
    head[156] = kind;
    put(&mut head, 257, b"ustar\0");
    put(&mut head, 263, b"00");
    put(&mut head, 329, b"0000000");
    put(&mut head, 337, b"0000000");
    edit(&mut head);
    head[148..156].copy_from_slice(b"        ");
    let sum: u32 = head.iter().map(|b| *b as u32).sum();
    head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut out = head.to_vec();
    out.extend_from_slice(body);
    out.resize(out.len() + (512 - body.len() % 512) % 512, 0);
    out
}

/// A tar of `entries` and the two zero blocks that end one.
fn tar_of(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out: Vec<u8> = entries.concat();
    out.resize(out.len() + 1024, 0);
    out
}

/// Serves `bytes` as the mirror's object for `pacific/greet` and pins
/// their sha256 in deps.lock's `tar` line, so the fetch's sha256 check
/// passes and the later checks judge them; the fetch must fail naming
/// `message` and write nothing to the cache.
fn refused_tar(name: &str, bytes: &[u8], message: &str) {
    let w = mirrored(name);
    let object = w.path("mirror").join(format!("sha256-{}.tar", greet_tree(&w)));
    std::fs::write(&object, bytes).unwrap();
    let lock = std::fs::read_to_string(w.path("app/deps.lock")).unwrap();
    std::fs::write(w.path("app/deps.lock"), lock.replace(&greet_tar(&w), &sha256_file(&object))).unwrap();
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[]);
    assert!(!out.status.success());
    let said = stderr(&out);
    assert!(
        said.contains(&format!(
            "sha256-{}.tar: has the sha256 deps.lock records, but {message}",
            greet_tree(&w)
        )),
        "{said}"
    );
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
}

fn one_file(name: &[u8]) -> Vec<u8> {
    tar_of(&[tar_entry(name, b'0', b"pub fn f() -> int: 1\n", |_| {})])
}

#[test]
fn mirror_tar_refuses_an_absolute_path() {
    refused_tar(
        "mirror_tar_refuses_an_absolute_path",
        &one_file(b"/abs.lsc"),
        "its tar entry `/abs.lsc` is absolute",
    );
}

#[test]
fn mirror_tar_refuses_a_dot_dot_segment() {
    refused_tar(
        "mirror_tar_refuses_a_dot_dot_segment",
        &one_file(b"a/../b.lsc"),
        "its tar entry `a/../b.lsc` has a `.` or `..` segment",
    );
}

#[test]
fn mirror_tar_refuses_an_empty_segment() {
    refused_tar(
        "mirror_tar_refuses_an_empty_segment",
        &one_file(b"a//b.lsc"),
        "its tar entry `a//b.lsc` has an empty segment",
    );
}

#[test]
fn mirror_tar_refuses_a_backslash() {
    refused_tar(
        "mirror_tar_refuses_a_backslash",
        &one_file(b"a\\b.lsc"),
        "its tar entry `a\\b.lsc` holds a backslash",
    );
}

#[test]
fn mirror_tar_refuses_a_nul_inside_a_name() {
    refused_tar(
        "mirror_tar_refuses_a_nul_inside_a_name",
        &one_file(b"a.lsc\0hidden"),
        "its tar header's name field holds a NUL inside its text",
    );
}

#[test]
fn mirror_tar_refuses_a_symbolic_link() {
    let tar = tar_of(&[tar_entry(b"link.lsc", b'2', b"", |h| h[157..167].copy_from_slice(b"/etc/hosts"))]);
    refused_tar(
        "mirror_tar_refuses_a_symbolic_link",
        &tar,
        "its tar entry `link.lsc` is a symbolic link: a release holds only regular files",
    );
}

#[test]
fn mirror_tar_refuses_a_hard_link() {
    let tar = tar_of(&[tar_entry(b"link.lsc", b'1', b"", |h| h[157..162].copy_from_slice(b"a.lsc"))]);
    refused_tar("mirror_tar_refuses_a_hard_link", &tar, "its tar entry `link.lsc` is a hard link");
}

#[test]
fn mirror_tar_refuses_a_folder_entry() {
    let tar = tar_of(&[tar_entry(b"parts", b'5', b"", |_| {})]);
    refused_tar("mirror_tar_refuses_a_folder_entry", &tar, "its tar entry `parts` is a folder");
}

#[test]
fn mirror_tar_refuses_a_size_that_is_not_octal() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[124..136].copy_from_slice(b"0000000009x\0"))]);
    refused_tar(
        "mirror_tar_refuses_a_size_that_is_not_octal",
        &tar,
        "its tar header's size field is not an octal number",
    );
}

#[test]
fn mirror_tar_refuses_a_mode_that_is_not_octal() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[100..108].copy_from_slice(b"0000644x"))]);
    refused_tar(
        "mirror_tar_refuses_a_mode_that_is_not_octal",
        &tar,
        "its tar header's mode field is not an octal number",
    );
}

#[test]
fn mirror_tar_refuses_an_owner_that_is_not_octal() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[108..116].copy_from_slice(b"000000x\0"))]);
    refused_tar(
        "mirror_tar_refuses_an_owner_that_is_not_octal",
        &tar,
        "its tar header's owner field is not an octal number",
    );
}

#[test]
fn mirror_tar_refuses_a_group_that_is_not_octal() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[116..124].copy_from_slice(b"000000x\0"))]);
    refused_tar(
        "mirror_tar_refuses_a_group_that_is_not_octal",
        &tar,
        "its tar header's group field is not an octal number",
    );
}

#[test]
fn mirror_tar_refuses_a_time_that_is_not_octal() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[136..148].copy_from_slice(b"0000000000x\0"))]);
    refused_tar(
        "mirror_tar_refuses_a_time_that_is_not_octal",
        &tar,
        "its tar header's time field is not an octal number",
    );
}

/// `tar_entry` writes the checksum after its edit, so the bad checksum
/// field is written over the finished header.
#[test]
fn mirror_tar_refuses_a_checksum_that_is_not_octal() {
    let mut entry = tar_entry(b"a.lsc", b'0', b"x\n", |_| {});
    entry[148..156].copy_from_slice(b"00x000\0 ");
    refused_tar(
        "mirror_tar_refuses_a_checksum_that_is_not_octal",
        &tar_of(&[entry]),
        "its tar header's checksum field is not an octal number",
    );
}

/// An octal checksum that is not the sum of the header's bytes.
#[test]
fn mirror_tar_refuses_a_wrong_checksum() {
    let mut entry = tar_entry(b"a.lsc", b'0', b"x\n", |_| {});
    entry[148..156].copy_from_slice(b"000001\0 ");
    refused_tar(
        "mirror_tar_refuses_a_wrong_checksum",
        &tar_of(&[entry]),
        "its tar header's checksum field holds 000001, but the header's bytes sum to 010120 (octal)",
    );
}

/// A GNU header's magic and version, `ustar` and a space, then a space
/// and a NUL, in place of POSIX ustar's.
#[test]
fn mirror_tar_refuses_a_header_without_the_ustar_magic() {
    let tar = tar_of(&[tar_entry(b"a.lsc", b'0', b"x\n", |h| h[257..265].copy_from_slice(b"ustar  \0"))]);
    refused_tar(
        "mirror_tar_refuses_a_header_without_the_ustar_magic",
        &tar,
        "its tar header lacks the ustar magic and version",
    );
}

#[test]
fn mirror_tar_refuses_a_nul_inside_a_prefix() {
    let tar = tar_of(&[tar_entry(b"b.lsc", b'0', b"x\n", |h| h[345..348].copy_from_slice(b"a\0x"))]);
    refused_tar(
        "mirror_tar_refuses_a_nul_inside_a_prefix",
        &tar,
        "its tar header's prefix field holds a NUL inside its text",
    );
}

#[test]
fn mirror_tar_refuses_paths_out_of_order() {
    let tar = tar_of(&[tar_entry(b"b.lsc", b'0', b"x\n", |_| {}), tar_entry(b"a.lsc", b'0', b"y\n", |_| {})]);
    refused_tar(
        "mirror_tar_refuses_paths_out_of_order",
        &tar,
        "its tar entry `a.lsc` is out of byte order or repeated",
    );
}

#[test]
fn mirror_tar_refuses_an_entry_past_its_end() {
    // A header that claims 1,000 bytes, with 512 after it and no end blocks.
    let mut tar = tar_entry(b"a.lsc", b'0', b"x\n", |h| h[124..136].copy_from_slice(b"00000001750\0"));
    tar.truncate(1024);
    refused_tar(
        "mirror_tar_refuses_an_entry_past_its_end",
        &tar,
        "its tar entry `a.lsc` runs past the end of the tar",
    );
}

/// Another tree's canonical tar under this tree's name, with deps.lock's
/// `tar` line pointing at it: its files hash to the other tree.
#[test]
fn mirror_tar_refuses_another_trees_tar() {
    let w = Workspace::new(
        "mirror_tar_refuses_another_trees_tar-other",
        &[("other/x.lsc", "pub fn x() -> int: 1\n")],
    );
    w.ok(&["pkg", "tar", "other", "-o", "other.tar"]);
    let other = std::fs::read(w.path("other.tar")).unwrap();
    refused_tar("mirror_tar_refuses_another_trees_tar", &other, "its files have tree hash sha256:");
}

/// The release's own tar with one more zero block: its files are the
/// locked tree, but it is not their canonical tar.
#[test]
fn mirror_tar_refuses_a_tar_that_is_not_canonical() {
    let w = deps_published("mirror_tar_refuses_a_tar_that_is_not_canonical-src");
    w.ok(&["pkg", "tar", "app", "--out", "tars"]);
    let mut tar = std::fs::read(w.path("tars").join(format!("sha256-{}.tar", greet_tree(&w)))).unwrap();
    tar.resize(tar.len() + 512, 0);
    refused_tar(
        "mirror_tar_refuses_a_tar_that_is_not_canonical",
        &tar,
        "is not the pkg tar v1 tar of its own files",
    );
}

/// Bytes with another sha256 never reach the tar reader: a body that is
/// not a tar at all fails on the sha256 line, not on a tar line.
#[test]
fn mirror_fetch_checks_the_sha256_before_reading_the_tar() {
    let w = mirrored("mirror_fetch_checks_the_sha256_before_reading_the_tar");
    let object = w.path("mirror").join(format!("sha256-{}.tar", greet_tree(&w)));
    let mut junk = vec![0xffu8; 700];
    junk.extend_from_slice(b"/etc/passwd");
    std::fs::write(&object, &junk).unwrap();
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[]);
    assert!(!out.status.success());
    let said = stderr(&out);
    assert!(said.contains(&format!("but deps.lock records sha256:{}", greet_tar(&w))), "{said}");
    assert!(
        !said.contains("tar entry") && !said.contains("tar header") && !said.contains("its tar"),
        "{said}"
    );
}

/// A version the selection read and did not select has no `tar` line, so
/// a mirror fetch that needs it names the row to lower.
#[test]
fn mirror_fetch_names_a_version_locked_only_for_its_requirements() {
    let w = published("mirror_fetch_names_a_version_locked_only_for_its_requirements");
    let rows = "[\n  Registry(at: \"../reg\")\n  Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.2\")\n  Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.1\")\n]\n";
    std::fs::create_dir_all(w.path("bz")).unwrap();
    std::fs::write(w.path("bz/deps.lsc"), rows).unwrap();
    w.ok(&["pkg", "lock", "bz"]);
    w.ok(&["pkg", "mirror", "bz", "--to", "mirror"]);
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    std::fs::rename(w.path("reg"), w.path("reg-away")).unwrap();
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "bz"], &url, &[]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("bz/deps.lock holds `lsc/util` 1.0.0, a version the selection read and did not select, which has no `tar` line"),
        "{}",
        stderr(&out)
    );
}

/// A base whose read fails (HTTP 503 here) is passed over for the next.
#[test]
fn mirror_fetch_falls_through_a_failing_base() {
    let w = mirrored("mirror_fetch_falls_through_a_failing_base");
    stand_in(
        &w,
        "curl",
        r#"#!/bin/sh
out=""; url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --output) out="$2"; shift 2;;
    --proto|--max-filesize|--write-out|--proto-redir) shift 2;;
    --) url="$2"; shift 2;;
    *) shift;;
  esac
done
case "$url" in http://down.test/*) printf 503; exit 0;; esac
path="$FAKE_HTTP/${url#http://mirror.test/}"
if [ -f "$path" ]; then cp "$path" "$out"; printf 200; exit 0; fi
printf 404
"#,
    );
    let served = w.path("mirror");
    let vars = [("FAKE_HTTP", served.as_path())];
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], "http://down.test,http://mirror.test", &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("fetched pacific/greet 0.1.0 http://mirror.test/sha256-{}.tar\n", greet_tree(&w))
    );
    // With only the failing base, the miss names its HTTP status.
    std::fs::remove_dir_all(w.path("cache")).unwrap();
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], "http://down.test", &vars);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("the server answered HTTP 503"), "{}", stderr(&out));
}

/// The trusted-runner split: a runner fetches into an explicit cache
/// (`LSC_CACHE`) with LSC_PKG_MIRRORS set, and a later run that names the
/// same cache, with no mirror variable, no registry and a `curl` on PATH
/// that fails and logs any call, builds with no network at all.
#[test]
fn a_fetch_into_an_explicit_cache_serves_a_later_offline_run() {
    let w = mirrored("a_fetch_into_an_explicit_cache_serves_a_later_offline_run");
    let job_cache = w.path("job-cache");
    let url = format!("file://{}", w.path("mirror").display());
    let out = with_mirrors(&w, &["pkg", "fetch", "app"], &url, &[("LSC_CACHE", job_cache.as_path())]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(job_cache.join(greet_tree(&w)).join("greet.lsc").exists());
    assert!(!w.path("cache").join(greet_tree(&w)).exists());
    std::fs::remove_dir_all(w.path("mirror")).unwrap();
    let log = w.path("curl.log");
    stand_in(&w, "curl", "#!/bin/sh\necho \"$@\" >> \"$CURL_LOG\"\nexit 7\n");
    let vars = [("LSC_CACHE", job_cache.as_path()), ("CURL_LOG", log.as_path())];
    let out = w.lsc_env(&["run", "--dev", "app"], &w.path("bin"), &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), DEPS_OUT);
    let out = w.lsc_env(&["check", "app"], &w.path("bin"), &vars);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!log.exists(), "{}", std::fs::read_to_string(&log).unwrap_or_default());
}

#[test]
fn mirror_tar_refuses_a_dot_segment() {
    refused_tar(
        "mirror_tar_refuses_a_dot_segment",
        &one_file(b"a/./b.lsc"),
        "its tar entry `a/./b.lsc` has a `.` or `..` segment",
    );
}

/// LSC_PKG_MIRRORS set but naming no base is an error naming the variable,
/// not a quiet fall back to the registry.
#[test]
fn mirror_fetch_refuses_a_set_variable_that_names_no_base() {
    let w = mirrored("mirror_fetch_refuses_a_set_variable_that_names_no_base");
    for empty in ["", " , ,", ","] {
        let out = with_mirrors(&w, &["pkg", "fetch", "app"], empty, &[]);
        assert!(!out.status.success());
        assert!(
            stderr(&out).contains("LSC_PKG_MIRRORS is set but names no mirror base URL"),
            "{empty:?}: {}",
            stderr(&out)
        );
    }
}
