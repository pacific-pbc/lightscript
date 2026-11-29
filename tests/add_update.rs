//! P6: `lsc pkg add` and `lsc pkg update`, with the 3-day release age.
//! The registry
//! is a directory with a log, read at a `file://` URL or as a directory, so
//! the tests need no network. No command and no environment variable sets
//! a release's time, so an old release is published with `lsc pkg publish`
//! in a copy of the registry and its log entry appended to the registry's
//! log with an earlier time (tests/support/pkg_aged.rs).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/pkg_aged.rs"]
mod pkg_aged;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::PathBuf;
use std::process::{Command, Output};

const DAY: u64 = 24 * 60 * 60;

struct Workspace(PathBuf);

impl Workspace {
    /// A workspace with a registry `reg` whose log has the owner `lsc`.
    fn new(name: &str) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("add_update").join(name);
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
        w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
        w.ok(&["pkg", "owner", "add", "--registry", "reg", "--log-key", "keys/log", "lsc", "keys/alice.pub"]);
        w
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn lsc(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .current_dir(&self.0)
            .env("LSC_CACHE", self.0.join("cache"))
            // No test reaches the network: a curl to any https URL fails at
            // once on this closed port.
            .env("https_proxy", "http://127.0.0.1:9")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env_remove("no_proxy")
            .env_remove("NO_PROXY")
            .args(args)
            .output()
            .unwrap()
    }

    /// Runs `lsc`, expects success, and returns stdout and stderr.
    fn ok(&self, args: &[&str]) -> (String, String) {
        let output = self.lsc(args);
        let (out, err) = (
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        );
        assert!(output.status.success(), "lsc {args:?}:\n{out}\n{err}");
        (out, err)
    }

    /// Runs `lsc`, expects failure with `message` on stderr, and returns
    /// stdout and stderr.
    fn fails(&self, args: &[&str], message: &str) -> (String, String) {
        let output = self.lsc(args);
        let (out, err) = (
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        );
        assert!(!output.status.success(), "lsc {args:?} succeeded:\n{out}\n{err}");
        assert!(err.contains(message), "lsc {args:?}: expected `{message}` in:\n{err}");
        (out, err)
    }

    fn path(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    /// The `file://` URL of `p` in the workspace.
    fn url(&self, p: &str) -> String {
        format!("file://{}", std::fs::canonicalize(self.path(p)).unwrap().display())
    }

    /// Writes a package `name` at `version` into `src/<name>@<version>`,
    /// declaring `caps`, with one public function that uses them, and the
    /// given registry dependencies.
    fn package(&self, name: &str, version: &str, caps: &[&str], deps: &str) -> String {
        let dir = format!("src/{}@{version}", name.replace('/', "_"));
        let caps_list = caps.join(", ");
        self.write(
            &format!("{dir}/package.lsc"),
            &format!("Package(name: \"{name}\", version: \"{version}\", capabilities: [{caps_list}], deps: [{deps}])\n"),
        );
        let body = if caps.contains(&"clock?") {
            "pub fn one[clock?]() -> int in 0..10:\n  if clock != null: return 2\n  1\n"
        } else if caps.contains(&"clock") {
            "pub fn one[clock]() -> int in 0..10: clock.nowMs() * 0 + 1\n"
        } else {
            "pub fn one() -> int in 0..10: 1\n"
        };
        self.write(&format!("{dir}/lib.lsc"), body);
        dir
    }

    /// Publishes with `lsc pkg publish`: stamped now.
    fn publish_now(&self, name: &str, version: &str, caps: &[&str]) {
        let dir = self.package(name, version, caps, "");
        self.ok(&[
            "pkg",
            "publish",
            "--registry",
            "reg",
            "--log-key",
            "keys/log",
            "--sign",
            "keys/alice",
            &dir,
        ]);
    }

    /// Publishes with `lsc pkg publish`, stamped `days` ago: the test-only
    /// way to make an old release (tests/support/pkg_aged.rs). Times never
    /// go down along the log, so publish the oldest first.
    fn publish_aged(&self, name: &str, version: &str, caps: &[&str], deps: &str, days: u64) {
        let dir = self.package(name, version, caps, deps);
        // The publish resolves the package's dependencies, so a release it
        // requires that is not published yet (a younger one) is published
        // first to the copy the publish runs in, as `publish_now` writes it.
        let first: Vec<String> = requirements(deps)
            .into_iter()
            .filter(|(pkg, v)| !self.path("reg").join(pkg).join(v).exists())
            .map(|(pkg, v)| self.package(&pkg, &v, &[], ""))
            .collect();
        let registry =
            pkg_aged::Registry { root: &self.0, dir: "reg", log_key: "keys/log", sign: "keys/alice" };
        pkg_aged::publish_aged(&registry, &dir, &first, days * DAY);
    }

    /// An app whose manifest names `registry` and has `deps`.
    fn app(&self, registry: &str, deps: &str) {
        self.write(
            "app/package.lsc",
            &format!(
                "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  registry: \"{registry}\"\n  deps: [{deps}]\n)\n"
            ),
        );
        self.write("app/main.lsc", "fn main[log](): print(\"ok\")\n");
    }

    /// An app that declares and uses `clock` too, so it can grant it.
    fn clock_app(&self, registry: &str, deps: &str) {
        self.write(
            "app/package.lsc",
            &format!(
                "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log, clock]\n  registry: \"{registry}\"\n  deps: [{deps}]\n)\n"
            ),
        );
        self.write("app/main.lsc", "fn main[log, clock](): print(clock.nowMs() * 0 + 1)\n");
    }

    fn yank(&self, name: &str, version: &str, reason: &str) {
        self.ok(&[
            "pkg",
            "yank",
            "--registry",
            "reg",
            "--log-key",
            "keys/log",
            "--sign",
            "keys/alice",
            name,
            version,
            reason,
        ]);
    }
}

fn dep(name: &str, pkg: &str, version: &str, grant: &str) -> String {
    format!("Dep(name: \"{name}\", pkg: \"{pkg}\", version: \"{version}\", grant: [{grant}])")
}

/// The release each `dep` in `deps` requires, as Minimal Version Selection
/// picks it with no other requirement: its package at the smallest version
/// the requirement allows, `1.2` as 1.2.0.
fn requirements(deps: &str) -> Vec<(String, String)> {
    deps.split("pkg: \"")
        .skip(1)
        .map(|rest| {
            let pkg = rest.split('"').next().unwrap();
            let version = rest.split("version: \"").nth(1).unwrap().split('"').next().unwrap();
            let zeros = ".0".repeat(3 - version.split('.').count());
            (pkg.to_string(), format!("{version}{zeros}"))
        })
        .collect()
}

#[test]
fn add_takes_the_newest_release_at_least_three_days_old() {
    let w = Workspace::new("age");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/json", "1.1.0", &[], "", 4);
    w.publish_now("lsc/json", "1.2.0", &[]);
    let url = w.url("reg");
    w.app(&url, "");
    let (out, err) = w.ok(&["pkg", "add", "app", "lsc/json"]);
    // Where it comes from and what it is granted, before the edit.
    assert!(
        out.contains(&format!(
            "adding lsc/json 1.1.0 from {url}, log entry 2, signed by the owner `lsc` with key SHA256:"
        )),
        "{out}"
    );
    assert!(out.contains("it was published 4 days ago"), "{out}");
    assert!(
        out.contains("granted to lsc/json: nothing. It declares no capabilities, so it can do no IO."),
        "{out}"
    );
    assert!(
        out.contains(
            "added lsc/json 1.1.0 to app/package.lsc as `json`; package.lock selects lsc/json 1.1.0"
        ),
        "{out}"
    );
    // The newer release is named, with its age and the command that takes it.
    assert!(
        err.contains("note: `lsc/json` 1.2.0 is newer, but it was published 0 minutes ago, younger than 3 days; to take it, run `lsc pkg add app lsc/json@1.2.0`"),
        "{err}"
    );
    assert_eq!(
        w.read("app/package.lsc"),
        format!(
            "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  registry: \"{url}\"\n  deps: [{}]\n)\n",
            dep("json", "lsc/json", "1.1.0", "")
        )
    );
    let lock = w.read("app/package.lock");
    assert!(lock.contains("lsc/json 1.1.0\n"), "{lock}");
    // A name already in deps is refused.
    w.fails(
        &["pkg", "add", "app", "lsc/json"],
        "`lsc/json` is already a dependency in app/package.lsc, as `json`: run `lsc pkg update app lsc/json`",
    );
}

#[test]
fn nothing_old_enough_names_the_newest_and_the_command() {
    let w = Workspace::new("young");
    w.publish_now("lsc/json", "0.1.0", &[]);
    w.app(&w.url("reg"), "");
    let before = w.read("app/package.lsc");
    w.fails(
        &["pkg", "add", "app", "lsc/json"],
        "no release of `lsc/json` is at least 3 days old: the newest, 0.1.0, was published 0 minutes ago; to take it anyway, run `lsc pkg add app lsc/json@0.1.0`",
    );
    assert_eq!(w.read("app/package.lsc"), before);
    assert!(!w.path("app/package.lock").exists());
    // The command it names takes it: a named version skips the age rule.
    let (out, _) = w.ok(&["pkg", "add", "app", "lsc/json@0.1.0"]);
    assert!(out.contains("added lsc/json 0.1.0"), "{out}");
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "0.1.0", "")));
}

#[test]
fn add_on_a_line_and_from_a_registry_directory() {
    let w = Workspace::new("line");
    w.publish_aged("lsc/json", "1.4.0", &[], "", 20);
    w.publish_aged("lsc/json", "2.0.0", &[], "", 10);
    // A registry named by a directory, not a URL.
    w.app("../reg", "");
    w.ok(&["pkg", "add", "app", "lsc/json@1"]);
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "1.4.0", "")));
    assert!(w.read("app/package.lock").contains("lsc/json 1.4.0\n"));
    w.fails(
        &["pkg", "add", "app", "lsc/xml@1.2"],
        "`1.2` is not a version or a line: write `@1` for the line or `@1.2.0` for one version",
    );
}

#[test]
fn an_unknown_package_and_a_bad_spec() {
    let w = Workspace::new("unknown");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    let url = w.url("reg");
    w.app(&url, "");
    w.fails(
        &["pkg", "add", "app", "lsc/jsno"],
        &format!("`lsc/jsno` has no releases in the registry {url}: check the name"),
    );
    w.fails(&["pkg", "add", "app", "json"], "is not a package name");
    w.fails(&["pkg", "add", "app", "lsc/json@0"], "names no line");
    w.fails(
        &["pkg", "add", "app", "lsc/json@9.9.9"],
        "`lsc/json` has no release 9.9.9: its releases are 1.0.0",
    );
    w.fails(&["pkg", "add", "nowhere", "lsc/json"], "`nowhere` has no package.lsc");
}

#[test]
fn a_manifest_with_no_registry_gets_pkg_lightscript_org() {
    let w = Workspace::new("default-registry");
    w.write(
        "app/package.lsc",
        "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n)\n",
    );
    w.write("app/main.lsc", "fn main[log](): print(\"ok\")\n");
    // The tests reach no network, so the read of the default registry
    // fails; it names the registry, and the manifest is unchanged.
    let before = w.read("app/package.lsc");
    let output = w.lsc(&["pkg", "add", "app", "lsc/json"]);
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(err.contains("https://pkg.lightscript.org"), "{err}");
    assert_eq!(w.read("app/package.lsc"), before);
}

#[test]
fn a_dep_is_added_in_the_files_own_style() {
    let w = Workspace::new("style");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.write(
        "app/package.lsc",
        "// The app.\nPackage(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  registry: \"../reg\"\n  deps: [\n    // local first\n    Dep(name: \"frames\", path: \"../frames\") // ours\n  ]\n)\n",
    );
    w.write("frames/package.lsc", "Package(name: \"acme/frames\", version: \"0.1.0\")\n");
    w.write("frames/f.lsc", "pub fn two() -> int in 0..10: 2\n");
    w.write("app/main.lsc", "fn main[log](): print(\"ok\")\n");
    w.ok(&["pkg", "add", "app", "lsc/json"]);
    assert_eq!(
        w.read("app/package.lsc"),
        format!(
            "// The app.\nPackage(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  registry: \"../reg\"\n  deps: [\n    // local first\n    Dep(name: \"frames\", path: \"../frames\") // ours\n    {}\n  ]\n)\n",
            dep("json", "lsc/json", "1.0.0", "")
        )
    );
}

#[test]
fn add_grants_the_declared_capabilities_and_accepts_the_new_package() {
    let w = Workspace::new("grant");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/tick", "1.0.0", &["clock"], "", 9);
    // A package grants only what it declares: said before any edit.
    w.app(&w.url("reg"), "");
    let before = w.read("app/package.lsc");
    w.fails(
        &["pkg", "add", "app", "lsc/tick"],
        "`lsc/tick` 1.0.0 declares clock, which `acme/app` does not declare, and a package can grant only what it declares: declare it in `capabilities:` in app/package.lsc",
    );
    assert_eq!(w.read("app/package.lsc"), before);
    w.clock_app(&w.url("reg"), "");
    w.ok(&["pkg", "add", "app", "lsc/json"]);
    // With an old lock, a new package with capabilities is gated in
    // `lsc pkg lock`; `add` accepts it itself, as its `Dep` line grants
    // each capability in the same diff.
    let (out, _) = w.ok(&["pkg", "add", "app", "lsc/tick"]);
    assert!(
        out.contains("GRANTED to lsc/tick: clock. These are the capabilities lsc/tick 1.0.0 declares"),
        "{out}"
    );
    assert!(w.read("app/package.lsc").contains(&dep("tick", "lsc/tick", "1.0.0", "clock")));
    // The acceptance is not written, so `lock` stays quiet afterwards.
    let (_, err) = w.ok(&["pkg", "lock", "app"]);
    assert!(!err.contains("accept"), "{err}");
}

#[test]
fn update_within_the_line_then_by_name_then_to_a_new_line() {
    let w = Workspace::new("update");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/json", "1.1.0", &[], "", 5);
    w.publish_aged("lsc/json", "2.0.0", &["clock"], "", 4);
    w.publish_now("lsc/json", "1.2.0", &[]);
    w.clock_app(&w.url("reg"), &dep("json", "lsc/json", "1.0.0", ""));
    w.ok(&["pkg", "lock", "app"]);
    // Within its line: 1.1.0, not 1.2.0 (too young) nor 2.0.0 (another line).
    let (out, err) = w.ok(&["pkg", "update", "app", "lsc/json"]);
    assert!(out.contains("lsc/json 1.0.0 -> 1.1.0\n  capabilities: unchanged\n  owner: lsc (unchanged)   key: unchanged   new deps: none\n  source: 1 file changed, +1 -1    lsc pkg diff app lsc/json 1.0.0 1.1.0\n"), "{out}");
    assert!(
        out.contains(
            "updated lsc/json 1.0.0 -> 1.1.0 in app/package.lsc; package.lock selects lsc/json 1.1.0"
        ),
        "{out}"
    );
    assert!(err.contains("`lsc/json` 1.2.0 is newer, but it was published 0 minutes ago, younger than 3 days; to take it, run `lsc pkg update app lsc/json@1.2.0`"), "{err}");
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "1.1.0", "")));
    // Nothing to do is not an error.
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/json"]);
    assert!(
        out.contains("lsc/json: nothing to update: its minimum, 1.1.0, is already at or past 1.1.0"),
        "{out}"
    );
    assert!(out.contains("nothing to update in app/package.lsc"), "{out}");
    // A named version, of any age.
    w.ok(&["pkg", "update", "app", "lsc/json@1.2.0"]);
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "1.2.0", "")));
    assert!(w.read("app/package.lock").contains("lsc/json 1.2.0\n"));
    // A new line whose release asks for more than the grant: refused, with
    // the diff, and nothing changes.
    let before = (w.read("app/package.lsc"), w.read("app/package.lock"));
    let (out, _) = w.fails(
        &["pkg", "update", "app", "lsc/json@2"],
        "lsc/json 2.0.0 asks for `clock`, which its grant does not allow: add `clock` to the grant in app/package.lsc, or stay on 1.x",
    );
    assert!(
        out.contains("lsc/json 1.2.0 -> 2.0.0\n  capabilities: + clock       (not in grant: [])\n"),
        "{out}"
    );
    assert!(out.contains("lsc pkg diff app lsc/json 1.2.0 2.0.0"), "{out}");
    assert_eq!((w.read("app/package.lsc"), w.read("app/package.lock")), before);
    // With the grant widened, the lock's gate asks for the acceptance of the
    // wider package; with it, the move goes through.
    let manifest = w.read("app/package.lsc").replace("grant: [])", "grant: [clock])");
    w.write("app/package.lsc", &manifest);
    w.fails(&["pkg", "update", "app", "lsc/json@2"], "add MoreCaps(pkg: \"lsc/json\", caps: [clock])");
    assert_eq!(w.read("app/package.lsc"), manifest, "a failed lock puts package.lsc back");
    w.write(
        "app/package.lsc",
        &manifest.replace("  deps: [", "  accept: [MoreCaps(pkg: \"lsc/json\", caps: [clock])]\n  deps: ["),
    );
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/json@2"]);
    assert!(out.contains("updated lsc/json 1.2.0 -> 2.0.0"), "{out}");
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "2.0.0", "clock")));
}

#[test]
fn update_all_moves_each_dependency_within_its_line() {
    let w = Workspace::new("all");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/xml", "0.3.0", &[], "", 10);
    w.publish_aged("lsc/json", "1.3.0", &[], "", 5);
    w.publish_aged("lsc/xml", "0.3.2", &[], "", 5);
    w.publish_aged("lsc/xml", "0.4.0", &[], "", 5);
    w.publish_now("lsc/yaml", "1.0.0", &[]);
    w.app(
        &w.url("reg"),
        &format!(
            "{}, {}, {}",
            dep("json", "lsc/json", "1.0", ""),
            dep("xml", "lsc/xml", "0.3", ""),
            dep("yaml", "lsc/yaml", "1.0.0", "")
        ),
    );
    w.ok(&["pkg", "lock", "app"]);
    // `lsc/yaml` has only a release younger than 3 days: nothing to do for
    // it, and the others still move.
    let (out, _) = w.ok(&["pkg", "update", "app", "--all"]);
    assert!(out.contains("updated lsc/json 1.0.0 -> 1.3.0"), "{out}");
    assert!(out.contains("updated lsc/xml 0.3.0 -> 0.3.2"), "{out}");
    assert!(
        out.contains("lsc/yaml: nothing to update: no release on line 1 is at least 3 days old"),
        "{out}"
    );
    let manifest = w.read("app/package.lsc");
    assert!(
        manifest.contains(&format!(
            "{}, {}",
            dep("json", "lsc/json", "1.3.0", ""),
            dep("xml", "lsc/xml", "0.3.2", "")
        )),
        "{manifest}"
    );
    let (out, _) = w.ok(&["pkg", "update", "app", "--all"]);
    assert!(out.contains("nothing to update in app/package.lsc"), "{out}");
    // Up a line, then back: only a named version lowers the minimum.
    w.ok(&["pkg", "update", "app", "lsc/xml@0.4"]);
    w.fails(
        &["pkg", "update", "app", "lsc/xml@0.3"],
        "`lsc/xml` 0.3.2, the pick on line 0.3, is below the minimum 0.4.0: an update lowers a minimum only when the command names the version, as in `lsc pkg update app lsc/xml@0.3.2`",
    );
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/xml@0.3.2"]);
    assert!(
        out.contains("lsc/xml: lowers the minimum from 0.4.0 to 0.3.2, as the command names it"),
        "{out}"
    );
    assert!(w.read("app/package.lsc").contains(&dep("xml", "lsc/xml", "0.3.2", "")));
    w.fails(&["pkg", "update", "app"], "needs a package, such as `lsc/json`, or `--all`");
    w.fails(
        &["pkg", "update", "app", "lsc/toml"],
        "`lsc/toml` is not a registry dependency in app/package.lsc: add it with `lsc pkg add app lsc/toml`",
    );
    w.fails(&["pkg", "add", "app", "lsc/json", "--all"], "does not take `--all`");
}

#[test]
fn yanked_and_blocked_releases() {
    let w = Workspace::new("marks");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/json", "1.1.0", &[], "", 9);
    w.publish_aged("lsc/json", "1.2.0", &[], "", 8);
    w.yank("lsc/json", "1.2.0", "wrong results");
    w.ok(&["pkg", "block", "--registry", "reg", "--log-key", "keys/log", "lsc/json", "1.1.0", "malware"]);
    w.app(&w.url("reg"), "");
    // Neither a yanked nor a blocked release is picked.
    w.ok(&["pkg", "add", "app", "lsc/json"]);
    assert!(w.read("app/package.lsc").contains(&dep("json", "lsc/json", "1.0.0", "")));
    // A blocked one is refused even by name.
    w.fails(
        &["pkg", "update", "app", "lsc/json@1.1.0"],
        "`lsc/json` 1.1.0 is blocked: malware (blocked by the registry's operator)",
    );
    // A yanked one is taken by name, loudly, and the lock keeps it.
    let (_, err) = w.ok(&["pkg", "update", "app", "lsc/json@1.2.0"]);
    assert!(
        err.contains(
            "warning: `lsc/json` 1.2.0 is yanked: wrong results. It is taken because the command names it"
        ),
        "{err}"
    );
    assert!(w.read("app/package.lock").contains("lsc/json 1.2.0\n"));
    let (_, err) = w.ok(&["pkg", "lock", "app"]);
    assert!(err.contains("`lsc/json` 1.2.0 is yanked: wrong results; the lock keeps it"), "{err}");
    // A check warns of the locked yanked release, and so does each program
    // of `check --each`, whose parent reads no program and so says none of
    // the warnings itself (compiler/lsc2/check_each.lsc, `eachChildEnv`).
    let (_, alone) = w.ok(&["check", "--dev", "app"]);
    let (_, each) = w.ok(&["check", "--dev", "--each", "app", "app"]);
    let warned = |err: &str| err.lines().filter(|l| l.contains("`lsc/json` 1.2.0 is yanked")).count();
    assert_eq!(warned(&alone), 1, "{alone}");
    assert_eq!(warned(&each), 2, "{each}");
}

#[test]
fn a_young_release_of_a_dependency_is_refused_too() {
    let w = Workspace::new("transitive");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    // lsc/http, old, requires lsc/json 1.2, which is published only now.
    w.publish_aged("lsc/http", "1.0.0", &[], &dep("json", "lsc/json", "1.2", ""), 5);
    w.publish_now("lsc/json", "1.2.0", &[]);
    w.app(&w.url("reg"), "");
    let before = w.read("app/package.lsc");
    w.fails(
        &["pkg", "add", "app", "lsc/http"],
        "  `lsc/json` 1.2.0, which lsc/http requires, was published 0 minutes ago",
    );
    assert_eq!(w.read("app/package.lsc"), before, "a failed add puts package.lsc back");
    assert!(!w.path("app/package.lock").exists());
    // Named, it goes in; then lsc/http resolves to a version already locked.
    w.ok(&["pkg", "add", "app", "lsc/json@1.2.0"]);
    w.ok(&["pkg", "add", "app", "lsc/http"]);
    assert!(w.read("app/package.lock").contains("lsc/http 1.0.0\n"));
}

#[test]
fn add_takes_two_packages_that_neither_locks_alone() {
    let w = Workspace::new("two");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/http", "1.0.0", &["clock"], "", 9);
    w.clock_app(&w.url("reg"), "");
    // The program imports both, so each lock, which checks the whole
    // program, fails while either is missing.
    w.write(
        "app/main.lsc",
        "import json\nimport http\n\nfn main[log, clock](): print(json.one() + http.one())\n",
    );
    let before = w.read("app/package.lsc");
    w.fails(&["pkg", "add", "app", "lsc/json"], "`import http` names no module");
    w.fails(&["pkg", "add", "app", "lsc/http"], "`import json` names no module");
    assert_eq!(w.read("app/package.lsc"), before);
    assert!(!w.path("app/package.lock").exists());
    let (out, _) = w.ok(&["pkg", "add", "app", "lsc/json", "lsc/http"]);
    // Each is shown and granted as when added alone, before the one edit.
    assert!(out.contains("adding lsc/json 1.0.0 from "), "{out}");
    assert!(
        out.contains("granted to lsc/json: nothing. It declares no capabilities, so it can do no IO."),
        "{out}"
    );
    assert!(out.contains("adding lsc/http 1.0.0 from "), "{out}");
    assert!(
        out.contains("GRANTED to lsc/http: clock. These are the capabilities lsc/http 1.0.0 declares"),
        "{out}"
    );
    assert!(out.find("adding lsc/http").unwrap() < out.find("added lsc/json").unwrap(), "{out}");
    assert!(
        out.contains(
            "added lsc/json 1.0.0 to app/package.lsc as `json`; package.lock selects lsc/json 1.0.0"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "added lsc/http 1.0.0 to app/package.lsc as `http`; package.lock selects lsc/http 1.0.0"
        ),
        "{out}"
    );
    assert!(
        w.read("app/package.lsc").contains(&format!(
            "deps: [{}, {}]",
            dep("json", "lsc/json", "1.0.0", ""),
            dep("http", "lsc/http", "1.0.0", "clock")
        )),
        "{}",
        w.read("app/package.lsc")
    );
    let lock = w.read("app/package.lock");
    assert!(lock.contains("lsc/json 1.0.0\n") && lock.contains("lsc/http 1.0.0\n"), "{lock}");
    w.ok(&["pkg", "lock", "--check", "app"]);
}

#[test]
fn add_refuses_a_package_or_a_name_given_twice() {
    let w = Workspace::new("twice");
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.app(&w.url("reg"), "");
    let before = w.read("app/package.lsc");
    // Both are refused before the registry is read: `acme/json` is not in it.
    w.fails(
        &["pkg", "add", "app", "lsc/json", "lsc/json@1.0.0"],
        "`lsc/json` is given twice: name each package once",
    );
    w.fails(
        &["pkg", "add", "app", "lsc/json", "acme/json"],
        "`lsc/json` and `acme/json` would both be named `json` in app/package.lsc: add one, then add the other by hand under another name",
    );
    assert_eq!(w.read("app/package.lsc"), before);
    assert!(!w.path("app/package.lock").exists());
    // One already in deps is refused as when added alone.
    w.ok(&["pkg", "add", "app", "lsc/json"]);
    w.fails(
        &["pkg", "add", "app", "acme/json"],
        "app/package.lsc already has a dependency named `json`: add `acme/json` by hand under another name",
    );
}

#[test]
fn one_bad_spec_leaves_both_files_unchanged() {
    let w = Workspace::new("one-bad");
    w.publish_aged("lsc/util", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/json", "1.0.0", &[], "", 10);
    w.publish_aged("lsc/tick", "1.0.0", &["clock"], "", 10);
    w.publish_now("lsc/yaml", "0.1.0", &[]);
    let url = w.url("reg");
    w.app(&url, "");
    w.ok(&["pkg", "add", "app", "lsc/util"]);
    let before = (w.read("app/package.lsc"), w.read("app/package.lock"));
    // A package with no releases, a bad spec, a capability the root does
    // not declare, and nothing old enough: each after a good spec.
    w.fails(
        &["pkg", "add", "app", "lsc/json", "lsc/jsno"],
        &format!("`lsc/jsno` has no releases in the registry {url}: check the name"),
    );
    w.fails(&["pkg", "add", "app", "lsc/json", "json"], "is not a package name");
    w.fails(
        &["pkg", "add", "app", "lsc/json", "lsc/tick"],
        "`lsc/tick` 1.0.0 declares clock, which `acme/app` does not declare",
    );
    // The command it names keeps every other spec as given.
    let (out, _) = w.fails(
        &["pkg", "add", "app", "lsc/json@1", "lsc/yaml"],
        "no release of `lsc/yaml` is at least 3 days old: the newest, 0.1.0, was published 0 minutes ago; to take it anyway, run `lsc pkg add app lsc/json@1 lsc/yaml@0.1.0`",
    );
    assert!(!out.contains("adding"), "nothing is shown as added before every pick:\n{out}");
    assert_eq!((w.read("app/package.lsc"), w.read("app/package.lock")), before);
    // A lock that fails puts package.lsc back too.
    w.write("app/main.lsc", "import json\nimport nope\n\nfn main[log](): print(json.one())\n");
    w.fails(&["pkg", "add", "app", "lsc/json", "lsc/yaml@0.1.0"], "and app/package.lock are unchanged");
    assert_eq!((w.read("app/package.lsc"), w.read("app/package.lock")), before);
}

#[test]
fn every_named_version_skips_the_age_rule_and_nothing_else_does() {
    let w = Workspace::new("named");
    // lsc/http, old, requires lsc/xml 0.1, which is published only now.
    w.publish_aged("lsc/http", "1.0.0", &[], &dep("xml", "lsc/xml", "0.1.0", ""), 5);
    w.publish_now("lsc/xml", "0.1.0", &[]);
    w.publish_now("lsc/json", "0.1.0", &[]);
    w.publish_now("lsc/yaml", "0.1.0", &[]);
    w.app(&w.url("reg"), "");
    let before = w.read("app/package.lsc");
    // A named version does not let an unnamed young one in.
    w.fails(
        &["pkg", "add", "app", "lsc/json@0.1.0", "lsc/http"],
        "  `lsc/xml` 0.1.0, which lsc/http requires, was published 0 minutes ago",
    );
    assert_eq!(w.read("app/package.lsc"), before);
    assert!(!w.path("app/package.lock").exists());
    // Two exact versions, both younger than 3 days: both are taken.
    w.ok(&["pkg", "add", "app", "lsc/json@0.1.0", "lsc/yaml@0.1.0"]);
    let lock = w.read("app/package.lock");
    assert!(lock.contains("lsc/json 0.1.0\n") && lock.contains("lsc/yaml 0.1.0\n"), "{lock}");
    // Naming the young dependency of a dependency lets both in.
    w.ok(&["pkg", "add", "app", "lsc/http", "lsc/xml@0.1.0"]);
    let lock = w.read("app/package.lock");
    assert!(lock.contains("lsc/http 1.0.0\n") && lock.contains("lsc/xml 0.1.0\n"), "{lock}");
}

/// The log records `clock?` as `clock`, so `add` and `update` read the `?`
/// from the release's own package.lsc. An app that declares no `clock`
/// adds and updates a package that only optionally uses it, granting it
/// nothing, and builds.
#[test]
fn add_and_update_read_an_optional_capability_from_the_release() {
    let w = Workspace::new("optional");
    w.publish_aged("lsc/tick", "1.0.0", &["clock?"], "", 10);
    w.publish_aged("lsc/tick", "1.1.0", &["clock?"], "", 9);
    w.app(&w.url("reg"), "");
    let (out, _) = w.ok(&["pkg", "add", "app", "lsc/tick@1.0.0"]);
    assert!(
        out.contains("granted to lsc/tick: nothing. It declares only optional capabilities, clock?, which app/package.lsc does not declare, so it goes without them."),
        "{out}"
    );
    assert!(
        w.read("app/package.lsc").contains(&dep("tick", "lsc/tick", "1.0.0", "")),
        "{}",
        w.read("app/package.lsc")
    );
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/tick"]);
    assert!(out.contains("updated lsc/tick 1.0.0 -> 1.1.0"), "{out}");
    // Both sides of the summary are the releases' own words.
    assert!(out.contains("lsc/tick 1.0.0 -> 1.1.0\n  capabilities: unchanged\n"), "{out}");
    w.write("app/main.lsc", "import tick\n\nfn main[log](): print(tick.one())\n");
    let output = w.lsc(&["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1\n");
    // `clock?` made required, a breaking change, so a new line: shown as
    // the change it is, and refused.
    w.publish_aged("lsc/tick", "2.0.0", &["clock"], "", 8);
    let (out, _) = w.fails(
        &["pkg", "update", "app", "lsc/tick@2"],
        "lsc/tick 2.0.0 asks for `clock`, which its grant does not allow",
    );
    assert!(
        out.contains("lsc/tick 1.1.0 -> 2.0.0\n  capabilities: + clock - clock? (not in grant: [])\n"),
        "{out}"
    );
}

/// Where the release an update moves from
/// cannot be read, as a blocked one cannot, its log entry's plain words
/// would hide `clock?` against `clock`, so the summary says the
/// capabilities were not compared, and why; moving away still works.
#[test]
fn update_from_a_blocked_release_does_not_compare_capabilities() {
    let w = Workspace::new("optional-blocked");
    w.publish_aged("lsc/tick", "1.0.0", &["clock?"], "", 10);
    w.publish_aged("lsc/tick", "1.1.0", &["clock?"], "", 9);
    w.publish_aged("lsc/tick", "2.0.0", &["clock"], "", 8);
    w.app(&w.url("reg"), "");
    w.ok(&["pkg", "add", "app", "lsc/tick@1.0.0"]);
    w.ok(&["pkg", "block", "--registry", "reg", "--log-key", "keys/log", "lsc/tick", "1.0.0", "malware"]);
    // `clock?` to `clock`: not "unchanged".
    let (out, _) = w.fails(
        &["pkg", "update", "app", "lsc/tick@2"],
        "lsc/tick 2.0.0 asks for `clock`, which its grant does not allow",
    );
    assert!(
        out.contains(
            "lsc/tick 1.0.0 -> 2.0.0\n  capabilities: not compared (`lsc/tick` 1.0.0 is blocked: malware (blocked by the registry's operator)) (not in grant: [])\n"
        ),
        "{out}"
    );
    // `clock?` to `clock?`: not "+ clock? - clock", and the move goes on.
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/tick"]);
    assert!(
        out.contains(
            "lsc/tick 1.0.0 -> 1.1.0\n  capabilities: not compared (`lsc/tick` 1.0.0 is blocked: malware (blocked by the registry's operator))\n"
        ),
        "{out}"
    );
    assert!(out.contains("updated lsc/tick 1.0.0 -> 1.1.0"), "{out}");
}

/// Where the registry does not offer the
/// release an update moves from (here a directory registry with no log
/// whose release folder is gone), an empty list would read as `+ clock?`
/// or "unchanged", so the summary says the capabilities were not
/// compared, and why; the update goes on.
#[test]
fn update_from_a_release_gone_from_the_registry_does_not_compare_capabilities() {
    let w = Workspace::new("optional-gone");
    for (version, caps) in [("1.0.0", &["clock?"][..]), ("1.1.0", &["clock?"][..]), ("1.2.0", &[][..])] {
        let src = w.package("lsc/tick", version, caps, "");
        w.ok(&["pkg", "publish", "--registry", "plain", &src]);
    }
    w.app("../plain", "");
    w.ok(&["pkg", "add", "app", "lsc/tick@1.0.0"]);
    std::fs::remove_dir_all(w.path("plain/lsc/tick/1.0.0")).unwrap();
    // To another `clock?` release: not `+ clock?`.
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/tick@1.1.0"]);
    assert!(
        out.contains(
            "lsc/tick 1.0.0 -> 1.1.0\n  capabilities: not compared (`lsc/tick` 1.0.0 is not in the registry)\n"
        ),
        "{out}"
    );
    assert!(out.contains("updated lsc/tick 1.0.0 -> 1.1.0"), "{out}");
    std::fs::remove_dir_all(w.path("plain/lsc/tick/1.1.0")).unwrap();
    // To a release that declares nothing: not "unchanged".
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/tick@1.2.0"]);
    assert!(
        out.contains(
            "lsc/tick 1.1.0 -> 1.2.0\n  capabilities: not compared (`lsc/tick` 1.1.0 is not in the registry)\n"
        ),
        "{out}"
    );
}

/// A package.lsc minimum that was never
/// published, with no lock to say otherwise, is an old release the
/// registry does not offer: the summary says so, without claiming it was
/// ever there, and the update goes on.
#[test]
fn update_from_a_minimum_never_published_does_not_compare_capabilities() {
    let w = Workspace::new("optional-never");
    w.publish_aged("lsc/tick", "1.1.0", &["clock?"], "", 10);
    w.publish_aged("lsc/tick", "1.2.0", &["clock?"], "", 9);
    w.app(&w.url("reg"), &dep("tick", "lsc/tick", "1.0", ""));
    let (out, _) = w.ok(&["pkg", "update", "app", "lsc/tick"]);
    assert!(
        out.contains(
            "lsc/tick 1.0.0 -> 1.2.0\n  capabilities: not compared (`lsc/tick` 1.0.0 is not in the registry)\n"
        ),
        "{out}"
    );
    assert!(out.contains("updated lsc/tick 1.0.0 -> 1.2.0"), "{out}");
}
