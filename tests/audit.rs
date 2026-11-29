//! P4a: `lsc pkg audit`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Workspace {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("audit").join(name);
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

    fn ok(&self, args: &[&str]) -> String {
        let output = self.lsc(args);
        assert!(output.status.success(), "lsc {args:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// `ssh-keygen -l`'s fingerprint of `keys/<name>.pub`.
    fn fingerprint(&self, name: &str) -> String {
        let out = Command::new("ssh-keygen")
            .args(["-l", "-f"])
            .arg(self.0.join(format!("keys/{name}.pub")))
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).split(' ').nth(1).unwrap().to_string()
    }
}

const REG: [&str; 4] = ["--registry", "reg", "--log-key", "keys/log"];

fn args<'a>(head: &[&'a str], tail: &[&'a str]) -> Vec<&'a str> {
    head.iter().chain(REG.iter()).chain(tail).copied().collect()
}

#[test]
fn audit_lists_the_widest_capabilities_first() {
    let w = Workspace::new("order");
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&args(&["pkg", "owner", "add"], &["lsc", "keys/alice.pub"]));
    w.write("src/json/package.lsc", "Package(name: \"lsc/json\", version: \"1.0.0\")\n");
    w.write("src/json/json.lsc", "pub fn one() -> int in 0..10: 1\n");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/alice", "src/json"]));
    w.write(
        "src/clock/package.lsc",
        "Package(name: \"lsc/clock\", version: \"1.0.0\", capabilities: [clock])\n",
    );
    w.write("src/clock/c.lsc", "pub fn stamp[clock]() -> int: clock.nowMs()\n");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/alice", "src/clock"]));
    w.write(
        "app/package.lsc",
        "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, clock], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\"), Dep(name: \"ticker\", pkg: \"lsc/clock\", version: \"1.0\", grant: [clock])])\n",
    );
    w.write(
        "app/main.lsc",
        "import json\nimport ticker\n\nfn main[log, clock](): print(json.one() + ticker.stamp() * 0)\n",
    );
    w.ok(&["pkg", "lock", "app"]);
    // P4c: an audit needs the advisory cache that `fetch` writes.
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.ok(&["pkg", "audit", "app"]);
    let fp = w.fingerprint("alice");
    let expected = format!(
        "lsc/clock 1.0.0\n  caps     clock\n  grant    clock\n  origin   registry ../reg, log entry 2\n  signed   owner lsc, key {fp}\n  state    no yank or block recorded\n\
         lsc/json 1.0.0\n  caps     none\n  grant    none\n  origin   registry ../reg, log entry 1\n  signed   owner lsc, key {fp}\n  state    no yank or block recorded\n"
    );
    assert_eq!(out, expected);
    // A yank shows, dated, once `lock` or `fetch` has seen it.
    w.ok(&args(&["pkg", "yank"], &["--sign", "keys/alice", "lsc/json", "1.0.0", "wrong results"]));
    w.ok(&["pkg", "lock", "app"]);
    let out = w.ok(&["pkg", "audit", "app"]);
    assert!(
        out.contains(
            "  state    `lsc/json` 1.0.0 is yanked: wrong results (as of the registry's log at size 4"
        ),
        "{out}"
    );
}

impl Workspace {
    fn fails(&self, args: &[&str], message: &str) -> String {
        let output = self.lsc(args);
        let err = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success(), "lsc {args:?} succeeded");
        assert!(err.contains(message), "lsc {args:?}: expected `{message}` in:\n{err}");
        err
    }

    fn path(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }

    fn stderr_of(&self, args: &[&str]) -> String {
        let output = self.lsc(args);
        let err = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "lsc {args:?}: {err}");
        err
    }
}

/// Publishes `lsc/json` at `version` with `caps`, signed by `keys`.
fn publish_json(w: &Workspace, version: &str, caps: &str, keys: &[&str]) {
    let src = format!("src/json-{version}");
    let body = if caps.is_empty() {
        "pub fn one() -> int in 0..10: 1\n".to_string()
    } else if caps == "fs.read" {
        "pub fn one[fs.read]() -> int in 0..10: 1\n".to_string()
    } else if caps == "clock?" {
        "pub fn one[clock?]() -> int in 0..10:\n  if clock != null: return 2\n  1\n".to_string()
    } else {
        "pub fn one[clock]() -> int in 0..10: clock.nowMs() * 0 + 1\n".to_string()
    };
    let caps_field = if caps.is_empty() { String::new() } else { format!(", capabilities: [{caps}]") };
    w.write(
        &format!("{src}/package.lsc"),
        &format!("Package(name: \"lsc/json\", version: \"{version}\"{caps_field})\n"),
    );
    w.write(&format!("{src}/json.lsc"), &body);
    let mut a: Vec<&str> = vec!["pkg", "publish"];
    a.extend(REG);
    for k in keys {
        a.extend(["--sign", k]);
    }
    a.push(&src);
    w.ok(&a);
}

/// The app, requiring `lsc/json` at `version` with `grant`, and `accept`.
fn gated_app(w: &Workspace, version: &str, grant: &str, accept: &str) {
    let caps = if grant.is_empty() { "log" } else { "log, clock" };
    let effects = if grant.is_empty() { "log" } else { "log, clock" };
    w.write(
        "app/package.lsc",
        &format!("Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [{caps}], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"{version}\", grant: [{grant}])], accept: [{accept}])\n"),
    );
    w.write("app/main.lsc", &format!("import json\n\nfn main[{effects}](): print(json.one())\n"));
}

fn gated(name: &str) -> Workspace {
    let w = Workspace::new(name);
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&args(&["pkg", "owner", "add"], &["lsc", "keys/alice.pub"]));
    publish_json(&w, "1.0.0", "", &["keys/alice"]);
    gated_app(&w, "1.0", "", "");
    w.ok(&["pkg", "lock", "app"]);
    w
}

#[test]
fn a_new_signing_key_waits_for_the_manifest() {
    let w = gated("new-key");
    w.ok(&args(
        &["pkg", "owner", "update"],
        &["--threshold", "1", "--sign", "keys/alice", "--sign", "keys/bob", "lsc", "keys/bob.pub"],
    ));
    publish_json(&w, "1.1.0", "", &["keys/bob"]);
    gated_app(&w, "1.1", "", "");
    let bob = w.fingerprint("bob");
    let line = format!("NewKey(pkg: \"lsc/json\", key: \"{bob}\")");
    let err = w.fails(&["pkg", "lock", "app"], "is signed by a key new to package.lock");
    assert!(err.contains(&line), "{err}");
    // A line naming a key the build does not have is an error.
    let carol = w.fingerprint("carol");
    gated_app(&w, "1.1", "", &format!("{line}, NewKey(pkg: \"lsc/json\", key: \"{carol}\")"));
    w.fails(&["pkg", "lock", "app"], "names a change the build does not have");
    gated_app(&w, "1.1", "", &line);
    w.ok(&["pkg", "lock", "app"]);
    // The next lock finds the line stale: a warning, never a failure, so
    // CI's `lock --check` stays green.
    let err = w.stderr_of(&["pkg", "lock", "app"]);
    assert!(err.contains("is recorded in package.lock now; remove it"), "{err}");
    w.stderr_of(&["pkg", "lock", "--check", "app"]);
}

#[test]
fn more_capabilities_wait_for_the_manifest() {
    let w = gated("more-caps");
    publish_json(&w, "2.0.0", "clock", &["keys/alice"]);
    // The grant allows `clock`, but the locked version did not use it.
    gated_app(&w, "2.0", "clock", "");
    let err = w.fails(&["pkg", "lock", "app"], "`lsc/json` now declares clock, which no locked version did");
    assert!(err.contains("MoreCaps(pkg: \"lsc/json\", caps: [clock])"), "{err}");
    gated_app(&w, "2.0", "clock", "MoreCaps(pkg: \"lsc/json\", caps: [clock])");
    w.ok(&["pkg", "lock", "app"]);
}

#[test]
fn a_new_capable_package_waits_and_a_new_lock_shows_the_audit() {
    let w = gated("new-package");
    w.write(
        "src/tick/package.lsc",
        "Package(name: \"lsc/tick\", version: \"1.0.0\", capabilities: [clock])\n",
    );
    w.write("src/tick/t.lsc", "pub fn stamp[clock]() -> int: clock.nowMs()\n");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/alice", "src/tick"]));
    let manifest = |accept: &str| {
        format!(
            "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, clock], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\"), Dep(name: \"tick\", pkg: \"lsc/tick\", version: \"1.0\", grant: [clock])], accept: [{accept}])\n"
        )
    };
    w.write("app/package.lsc", &manifest(""));
    w.write(
        "app/main.lsc",
        "import json\nimport tick\n\nfn main[log, clock](): print(json.one() + tick.stamp() * 0)\n",
    );
    w.fails(
        &["pkg", "lock", "app"],
        "`lsc/tick` is new to the build and holds clock: if you accept it, add NewPackage(pkg: \"lsc/tick\")",
    );
    w.write("app/package.lsc", &manifest("NewPackage(pkg: \"lsc/tick\")"));
    w.ok(&["pkg", "lock", "app"]);
    // Deleting the lock skips the gates, so the
    // new lock prints the audit of every package with capabilities.
    w.write("app/package.lsc", &manifest(""));
    std::fs::remove_file(w.path("app/package.lock")).unwrap();
    let err = w.stderr_of(&["pkg", "lock", "app"]);
    assert!(err.contains("package.lock is new") && err.contains("lsc/tick 1.0.0\n  caps     clock"), "{err}");
    assert!(!err.contains("lsc/json"), "{err}");
}

#[test]
fn bad_acceptances_are_refused_by_the_manifest() {
    let w = gated("bad-accept");
    gated_app(&w, "1.0", "", "NewKey(pkg: \"lsc/json\", key: \"SHA256:short\")");
    w.fails(&["pkg", "lock", "app"], "`key` is a full key fingerprint");
    gated_app(&w, "1.0", "", "NewPackage(pkg: \"lsc/json\", key: \"x\")");
    w.fails(&["pkg", "lock", "app"], "`key` is not a field of `NewPackage`");
    gated_app(&w, "1.0", "", "Trust(pkg: \"lsc/json\")");
    w.fails(&["pkg", "lock", "app"], "is not an acceptance");
}

/// An old lock that fails to parse is
/// an error, and an empty but valid lock gates like any other.
#[test]
fn a_broken_or_empty_lock_never_turns_the_gates_off() {
    let w = gated("broken-lock");
    std::fs::write(w.path("app/package.lock"), "this is not a lock\n").unwrap();
    w.fails(&["pkg", "lock", "app"], "package.lock:1: the first line must be");
    std::fs::write(w.path("app/package.lock"), "# package.lock: written by lsc pkg; do not edit\n").unwrap();
    publish_json(&w, "2.0.0", "clock", &["keys/alice"]);
    gated_app(&w, "2.0", "clock", "");
    w.fails(&["pkg", "lock", "app"], "`lsc/json` is new to the build and holds clock");
}

/// A signed package that now comes
/// unsigned, from a registry with no log, is gated.
#[test]
fn losing_a_signature_waits_for_the_manifest() {
    let w = gated("unsigned");
    w.ok(&["pkg", "publish", "--registry", "plain", "src/json-1.0.0"]);
    let manifest = std::fs::read_to_string(w.path("app/package.lsc")).unwrap();
    w.write("app/package.lsc", &manifest.replace("registry: \"../reg\"", "registry: \"../plain\""));
    let err =
        w.fails(&["pkg", "lock", "app"], "was signed, and now comes unsigned from a registry with no log");
    assert!(err.contains("Unsigned(pkg: \"lsc/json\")"), "{err}");
    let accepted = manifest
        .replace("registry: \"../reg\"", "registry: \"../plain\"")
        .replace("accept: []", "accept: [Unsigned(pkg: \"lsc/json\")]");
    w.write("app/package.lsc", &accepted);
    w.ok(&["pkg", "lock", "app"]);
    let lock = std::fs::read_to_string(w.path("app/package.lock")).unwrap();
    assert!(lock.contains("  local  ../plain\n"), "{lock}");
}

/// Only a missing file is no lock; one
/// that cannot be read fails.
#[test]
fn an_unreadable_lock_fails() {
    let w = gated("unreadable");
    std::fs::remove_file(w.path("app/package.lock")).unwrap();
    std::fs::create_dir(w.path("app/package.lock")).unwrap();
    w.fails(&["pkg", "lock", "app"], "package.lock");
}

/// P4b: `lsc pkg diff` shows capabilities, keys, dependencies and source,
/// in that order, with every line escaped.
#[test]
fn diff_shows_what_an_update_changes() {
    let w = gated("diff");
    w.ok(&args(
        &["pkg", "owner", "update"],
        &["--threshold", "1", "--sign", "keys/alice", "--sign", "keys/bob", "lsc", "keys/bob.pub"],
    ));
    publish_json(&w, "2.0.0", "clock", &["keys/bob"]);
    // A source comment with a bidi override, which must not reach the
    // terminal as one. (Source text refuses a raw escape byte.)
    let src = w.path("src/json-2.0.0/json.lsc");
    let mut body = std::fs::read_to_string(&src).unwrap();
    body.push_str("// note \u{202e}evil\n");
    std::fs::write(&src, &body).unwrap();
    w.write(
        "src/json-2.0.0/package.lsc",
        "Package(name: \"lsc/json\", version: \"2.1.0\", capabilities: [clock])\n",
    );
    let mut a: Vec<&str> = vec!["pkg", "publish"];
    a.extend(REG);
    a.extend(["--sign", "keys/bob", "src/json-2.0.0"]);
    w.ok(&a);
    let out = w.ok(&["pkg", "diff", "app", "lsc/json", "1.0.0", "2.1.0"]);
    let (alice, bob) = (w.fingerprint("alice"), w.fingerprint("bob"));
    let head = format!(
        "lsc/json 1.0.0 -> 2.1.0\ncapabilities  none -> clock\n  gained      clock\nsigned        {alice} (entry 1) -> {bob} (entry 4)\n  the owner `lsc` changed its keys at log entry 2 after 1.0.0\ndependencies  unchanged\nsurface       a breaking change\n  breaking    declares the capability `clock`, which no capability of the release before covers\n  breaking    adds `clock` to `fn one() -> int in 0..10`: a caller that lacks it no longer builds\nsource\n"
    );
    assert!(out.starts_with(&head), "{out}");
    assert!(out.contains("-pub fn one() -> int in 0..10: 1"), "{out}");
    assert!(out.contains("+pub fn one[clock]() -> int in 0..10: clock.nowMs() * 0 + 1"), "{out}");
    assert!(out.contains("+// note \\u{202e}evil"), "{out}");
    assert!(!out.contains('\u{202e}'), "{out}");
    // A version not in the log is refused, as `lock` refuses it.
    let err = w.lsc(&["pkg", "diff", "app", "lsc/json", "1.0.0", "9.0.0"]);
    assert!(String::from_utf8_lossy(&err.stderr).contains("is not in the registry's log"));
    // One version twice is refused before anything is fetched, and a
    // version written two ways is still one version.
    w.fails(&["pkg", "diff", "app", "lsc/json", "1.0.0", "1.0.0"], "is given twice");
    w.fails(&["pkg", "diff", "app", "lsc/json", "1.0.0", "../x"], "");
}

/// P4c: advisories from the registry and from another source, cached by
/// `lsc pkg fetch`, reported by `lsc pkg audit`, which then fails.
#[test]
fn audit_reports_advisories_from_every_source() {
    let w = gated("advisories");
    let osv = |id: &str, summary: &str, fixed: &str, affected: bool| {
        let aff = if affected {
            format!(
                r#"[{{"package":{{"ecosystem":"LightScript","name":"lsc/json"}},"ranges":[{{"type":"SEMVER","events":[{{"introduced":"0"}},{{"fixed":"{fixed}"}}]}}]}}]"#
            )
        } else {
            "[]".to_string()
        };
        format!(r#"{{"id":"{id}","summary":"{summary}","affected":{aff}}}"#)
    };
    w.write("reg/advisories/LSA-1.json", &osv("LSA-1", "one() is slow", "1.0.1", true));
    // Gap 2: the registry serves an empty advisory under the id of one that
    // another source holds, which must not hide it.
    w.write("reg/advisories/GHSA-2.json", &osv("GHSA-2", "nothing here", "0", false));
    w.write("reg/advisories/index", "LSA-1.json\nGHSA-2.json\n");
    w.write("osv/GHSA-2.json", &osv("GHSA-2", "one() leaks", "2.0.0", true));
    w.write("osv/index", "GHSA-2.json\n");
    let manifest = std::fs::read_to_string(w.path("app/package.lsc")).unwrap();
    w.write("app/package.lsc", &manifest.replace("accept: []", "accept: [], advisories: [\"../osv\"]"));
    // Gap 4: before a fetch there is no cache, and the audit says so.
    w.fails(
        &["pkg", "audit", "app"],
        "no advisory cache for `app/../reg/advisories`: run `lsc pkg fetch` first",
    );
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.lsc(&["pkg", "audit", "app"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("  advisory LSA-1: one() is slow (fixed in 1.0.1; from app/../reg/advisories)\n"),
        "{text}"
    );
    assert!(text.contains("  advisory GHSA-2: one() leaks (fixed in 2.0.0; from app/../osv)\n"), "{text}");
    // The registry's empty GHSA-2 did not hide the other source's.
    assert_eq!(text.matches("advisory GHSA-2").count(), 1, "{text}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("2 advisories affect this build"));
    // Gap 1: a newline in a summary, which could forge a line of the report,
    // is refused when the source is read.
    let good = std::fs::read_to_string(w.path("osv/GHSA-2.json")).unwrap();
    w.write("osv/GHSA-2.json", &osv("GHSA-2", "x\\n  state    reviewed", "2.0.0", true));
    w.fails(&["pkg", "fetch", "app"], "holds control characters");
    // A bad advisory file fails the fetch, and names the file.
    w.write("osv/GHSA-2.json", "{\"id\": \"GHSA-2\", \"id\": \"again\"}");
    w.fails(&["pkg", "fetch", "app"], "GHSA-2.json");
    // Gap 3: a source that fails to read (here a directory in place of its
    // index) fails the fetch and leaves the cache as it was.
    w.write("osv/GHSA-2.json", &good);
    std::fs::remove_file(w.path("osv/index")).unwrap();
    std::fs::create_dir(w.path("osv/index")).unwrap();
    w.fails(&["pkg", "fetch", "app"], "osv/index");
    let text = String::from_utf8_lossy(&w.lsc(&["pkg", "audit", "app"]).stdout).into_owned();
    assert!(text.contains("advisory GHSA-2"), "the cache was emptied: {text}");
}

/// P4c part 2: review records. `require_review` makes a `safe-to-run`
/// record by a key in `reviewers:` mandatory for packages with the listed
/// capabilities; a record by another key never counts; a diff record
/// carries a review to the next version.
#[test]
fn review_records_count_only_from_listed_reviewers() {
    let w = gated("reviews");
    publish_json(&w, "2.0.0", "clock", &["keys/alice"]);
    let carol = w.fingerprint("carol");
    let manifest = |version: &str, accept: &str| {
        format!(
            "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, clock], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"{version}\", grant: [clock])], accept: [{accept}], audits: [\"../audits\"], reviewers: [\"{carol}\"], require_review: [clock])\n"
        )
    };
    w.write("app/package.lsc", &manifest("2.0", "MoreCaps(pkg: \"lsc/json\", caps: [clock])"));
    w.write("app/main.lsc", "import json\n\nfn main[log, clock](): print(json.one())\n");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.lsc(&["pkg", "audit", "app"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("  review   none\n  review   missing: a `safe-to-run` record"), "{text}");
    // A record by bob, who is not listed, does not count.
    w.ok(&[
        "pkg",
        "review",
        "--sign",
        "keys/bob",
        "--criteria",
        "safe-to-run",
        "app",
        "lsc/json",
        "2.0.0",
        "audits",
    ]);
    w.ok(&["pkg", "fetch", "app"]);
    assert!(!w.lsc(&["pkg", "audit", "app"]).status.success());
    // carol's record counts.
    w.ok(&[
        "pkg",
        "review",
        "--sign",
        "keys/carol",
        "--criteria",
        "safe-to-run,does-what-it-says",
        "app",
        "lsc/json",
        "2.0.0",
        "audits",
    ]);
    w.ok(&["pkg", "fetch", "app"]);
    let text = w.ok(&["pkg", "audit", "app"]);
    assert!(text.contains("  review   does-what-it-says safe-to-run\n"), "{text}");
    // A diff record from 2.0.0 carries safe-to-run to 2.1.0, but not the
    // criterion it does not state.
    publish_json(&w, "2.1.0", "clock", &["keys/alice"]);
    w.ok(&[
        "pkg",
        "review",
        "--sign",
        "keys/carol",
        "--criteria",
        "safe-to-run",
        "--from",
        "2.0.0",
        "app",
        "lsc/json",
        "2.1.0",
        "audits",
    ]);
    w.write("app/package.lsc", &manifest("2.1", ""));
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "fetch", "app"]);
    let text = w.ok(&["pkg", "audit", "app"]);
    assert!(text.contains("  review   safe-to-run\n"), "{text}");
    // A tampered record still parses, since its form is canonical; its
    // signature is what fails.
    let records = w.path("audits");
    let name = std::fs::read_to_string(records.join("index")).unwrap().lines().last().unwrap().to_string();
    let rec = std::fs::read_to_string(records.join(&name)).unwrap();
    std::fs::write(
        records.join(&name),
        rec.replace("criteria safe-to-run", "criteria does-what-it-says safe-to-run"),
    )
    .unwrap();
    // A record whose text was changed no longer verifies, so it counts for
    // nothing: not the forged criterion, and not the one it had.
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.lsc(&["pkg", "audit", "app"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success() && text.contains("  review   none\n"), "a forged record counted: {text}");
    // A bad review command is refused.
    w.fails(
        &[
            "pkg",
            "review",
            "--sign",
            "keys/carol",
            "--criteria",
            "fine",
            "app",
            "lsc/json",
            "2.1.0",
            "audits",
        ],
        "the criteria are one or more of",
    );
}

/// A path package is reviewed with this
/// repository, so `require_review` does not ask it for a record.
#[test]
fn require_review_leaves_path_packages_to_the_repository() {
    let w = gated("path-review");
    w.write("local/package.lsc", "Package(name: \"acme/tick\", version: \"0.1.0\", capabilities: [clock])\n");
    w.write("local/t.lsc", "pub fn stamp[clock]() -> int: clock.nowMs()\n");
    w.write(
        "app/package.lsc",
        "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, clock], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"1.0\"), Dep(name: \"tick\", path: \"../local\", grant: [clock])], audits: [\"../audits\"], require_review: [clock])\n",
    );
    w.write(
        "app/main.lsc",
        "import json\nimport tick\n\nfn main[log, clock](): print(json.one() + tick.stamp() * 0)\n",
    );
    w.write("audits/index", "");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "fetch", "app"]);
    let text = w.ok(&["pkg", "audit", "app"]);
    assert!(
        text.contains("acme/tick\n") && text.contains("  review   path: reviewed with this repository\n"),
        "{text}"
    );
    assert!(!text.contains("missing"), "{text}");
}

/// `lsc pkg diff`'s scratch folder goes to `/tmp` when `TMPDIR` is empty,
/// never to the working directory, so `diff` runs from a folder it cannot
/// write.
#[test]
fn diff_with_an_empty_tmpdir_runs_from_a_read_only_folder() {
    use std::os::unix::fs::PermissionsExt;
    let w = gated("diff-tmpdir");
    publish_json(&w, "1.1.0", "", &["keys/alice"]);
    let read_only = w.path("read-only");
    std::fs::create_dir(&read_only).unwrap();
    std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root passes the folder's mode, so the refusal needs another user.
    if std::fs::create_dir(read_only.join("probe")).is_err() {
        let output = Command::new(lsc_test_compiler::path())
            .current_dir(&read_only)
            .env("LSC_CACHE", w.path("cache"))
            .env("TMPDIR", "")
            .args(["pkg", "diff", "../app", "lsc/json", "1.0.0", "1.1.0"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{err}");
        assert!(String::from_utf8_lossy(&output.stdout).starts_with("lsc/json 1.0.0 -> 1.1.0\n"), "{err}");
    }
    std::fs::set_permissions(&read_only, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// In a registry with a log, publish reads the release below through
/// the log, as `lsc pkg lock` does, and skips a blocked one.
#[test]
fn publish_checks_the_surface_through_the_log() {
    let w = gated("semver-log");
    let publish = |version: &str, body: &str| -> Output {
        let src = format!("src/q12-{version}");
        w.write(
            &format!("{src}/package.lsc"),
            &format!("Package(name: \"lsc/json\", version: \"{version}\")\n"),
        );
        w.write(&format!("{src}/json.lsc"), body);
        let mut a: Vec<&str> = vec!["pkg", "publish"];
        a.extend(REG);
        a.extend(["--sign", "keys/alice", &src]);
        w.lsc(&a)
    };
    let stderr = |o: &Output| String::from_utf8_lossy(&o.stderr).into_owned();
    let one = "pub fn one() -> int in 0..10: 1\n";
    let out = publish("1.0.1", "pub fn other() -> int: 1\n");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains(
            "`lsc/json` 1.0.1 has a breaking change since 1.0.0: publish it as 2.0.0\n  breaking: removes `fn one() -> int in 0..10`"
        ),
        "{}",
        stderr(&out)
    );
    let out = publish("1.1.0", &format!("{one}pub fn two() -> int: 2\n"));
    assert!(out.status.success(), "{}", stderr(&out));
    // Against 1.1.0, a 1.1.1 without `two` is breaking; once 1.1.0 is
    // blocked, it is compared with 1.0.0, and adds `three`: a minor change.
    let without_two = format!("{one}pub fn three() -> int: 3\n");
    let out = publish("1.1.1", &without_two);
    assert!(stderr(&out).contains("has a breaking change since 1.1.0"), "{}", stderr(&out));
    w.ok(&args(&["pkg", "block"], &["--sign", "keys/alice", "lsc/json", "1.1.0", "it was broken"]));
    let out = publish("1.1.1", &without_two);
    assert!(out.status.success(), "{}", stderr(&out));
}

/// A package that declares `clock?` needs the same review that
/// `require_review: [clock]` asks of `clock`. Its log entry records the
/// plain word, which every lsc reads, and its own package.lsc the `?`.
#[test]
fn require_review_asks_an_optional_capability_too() {
    let w = gated("reviews-optional");
    publish_json(&w, "2.0.0", "clock?", &["keys/alice"]);
    let mut logged = String::new();
    let mut stack = vec![w.path("reg")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_none_or(|e| e != "lsc") {
                logged.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap()));
            }
        }
    }
    assert!(logged.contains("caps clock\n") && !logged.contains("caps clock?"), "the log:\n{logged}");
    let carol = w.fingerprint("carol");
    w.write(
        "app/package.lsc",
        &format!(
            "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, clock], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"2.0\", grant: [clock?])], accept: [MoreCaps(pkg: \"lsc/json\", caps: [clock?])], audits: [\"../audits\"], reviewers: [\"{carol}\"], require_review: [clock])\n"
        ),
    );
    w.write("app/main.lsc", "import json\n\nfn main[log, clock](): print(json.one())\n");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.lsc(&["pkg", "audit", "app"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "the audit passed with no review:\n{text}");
    assert!(text.contains("  review   missing: a `safe-to-run` record"), "{text}");
}

/// The broader matching changes plain
/// words too (docs/upgrading/next/require-review-matches-every-spelling-of-a-capability.md):
/// `require_review: [fs]` asks a review of a package that declares
/// `fs.read`, which passed before.
#[test]
fn require_review_asks_a_part_of_the_word_it_names() {
    let w = gated("reviews-part");
    publish_json(&w, "2.0.0", "fs.read", &["keys/alice"]);
    let carol = w.fingerprint("carol");
    w.write(
        "app/package.lsc",
        &format!(
            "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log, fs], registry: \"../reg\", deps: [Dep(name: \"json\", pkg: \"lsc/json\", version: \"2.0\", grant: [fs.read])], accept: [MoreCaps(pkg: \"lsc/json\", caps: [fs.read])], audits: [\"../audits\"], reviewers: [\"{carol}\"], require_review: [fs])\n"
        ),
    );
    w.write("app/main.lsc", "import json\n\nfn main[log, fs]():\n  n <= json.one()\n  print(n)\n");
    w.ok(&["pkg", "lock", "app"]);
    w.ok(&["pkg", "fetch", "app"]);
    let out = w.lsc(&["pkg", "audit", "app"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "the audit passed with no review:\n{text}");
    assert!(text.contains("  review   missing: a `safe-to-run` record"), "{text}");
}

/// A deps.lsc program's `app/deps.lsc`: a registry row for `lsc/json` at
/// `version`, one for each of `rows`, and `accept` (the items of its
/// `Accept(accept: [...])`).
fn deps_app(w: &Workspace, version: &str, rows: &str, accept: &str) {
    let entries = if accept.is_empty() { String::new() } else { format!("  Accept(accept: [{accept}])\n") };
    w.write(
        "app/deps.lsc",
        &format!(
            "[\n  Registry(at: \"../reg\")\n  Dep(name: \"json\", pkg: \"lsc/json\", version: \"{version}\")\n{rows}{entries}]\n"
        ),
    );
    w.write("app/main.lsc", "import json\n\nfn main[log](): print(json.one())\n");
}

fn deps_gated(name: &str) -> Workspace {
    let w = Workspace::new(name);
    w.ok(&["pkg", "registry", "init", "reg", "--origin", "test.local/reg", "--log-key", "keys/log"]);
    w.ok(&args(&["pkg", "owner", "add"], &["lsc", "keys/alice.pub"]));
    publish_json(&w, "1.0.0", "", &["keys/alice"]);
    deps_app(&w, "1.0", "", "");
    w.ok(&["pkg", "lock", "app"]);
    w
}

/// The update gates of package.lock hold for deps.lock: more capabilities
/// and a new capable package wait for an entry in deps.lsc.
#[test]
fn deps_lock_gates_more_capabilities_and_new_packages() {
    let w = deps_gated("deps-gates");
    publish_json(&w, "2.0.0", "clock", &["keys/alice"]);
    deps_app(&w, "2.0", "", "");
    let err = w.fails(&["pkg", "lock", "app"], "`lsc/json` now declares clock, which no locked version did");
    assert!(err.contains("accepted by one line in `Accept(accept: [...])` in app/deps.lsc"), "{err}");
    assert!(err.contains("MoreCaps(pkg: \"lsc/json\", caps: [clock])"), "{err}");
    deps_app(&w, "2.0", "", "MoreCaps(pkg: \"lsc/json\", caps: [clock])");
    w.ok(&["pkg", "lock", "app"]);
    // A new package that holds capabilities.
    w.write(
        "src/tick/package.lsc",
        "Package(name: \"lsc/tick\", version: \"1.0.0\", capabilities: [clock])\n",
    );
    w.write("src/tick/t.lsc", "pub fn stamp[clock]() -> int: clock.nowMs()\n");
    w.ok(&args(&["pkg", "publish"], &["--sign", "keys/alice", "src/tick"]));
    let tick = "  Dep(name: \"tick\", pkg: \"lsc/tick\", version: \"1.0\")\n";
    let more = "MoreCaps(pkg: \"lsc/json\", caps: [clock])";
    deps_app(&w, "2.0", tick, more);
    w.fails(
        &["pkg", "lock", "app"],
        "`lsc/tick` is new to the build and holds clock: if you accept it, add Accept(accept: [NewPackage(pkg: \"lsc/tick\")]) to app/deps.lsc",
    );
    let both = format!("{more}, NewPackage(pkg: \"lsc/tick\")");
    deps_app(&w, "2.0", tick, &both);
    w.ok(&["pkg", "lock", "app"]);
    // A fresh lock has nothing to compare with: it prints the audit of
    // each package with capabilities, with no grant it could not have.
    std::fs::remove_file(w.path("app/deps.lock")).unwrap();
    deps_app(&w, "2.0", tick, "");
    let err = w.stderr_of(&["pkg", "lock", "app"]);
    assert!(err.contains("deps.lock is new"), "{err}");
    assert!(
        err.contains("lsc/tick 1.0.0\n  caps     clock\n  grant    no grant layer: a deps.lsc program grants no package\n"),
        "{err}"
    );
}

/// A deps.lock that does not parse, or cannot be read, is an error: one
/// bad edit never turns the gates off.
#[test]
fn a_broken_or_unreadable_deps_lock_never_turns_the_gates_off() {
    let w = deps_gated("deps-broken-lock");
    std::fs::write(w.path("app/deps.lock"), "this is not a lock\n").unwrap();
    w.fails(&["pkg", "lock", "app"], "deps.lock:1: the first line must be");
    std::fs::write(w.path("app/deps.lock"), [0xff, 0xfe, 0x80]).unwrap();
    w.fails(&["pkg", "lock", "app"], "app/deps.lock");
    std::fs::remove_file(w.path("app/deps.lock")).unwrap();
    std::fs::create_dir(w.path("app/deps.lock")).unwrap();
    w.fails(&["pkg", "lock", "app"], "cannot read app/deps.lock");
}
