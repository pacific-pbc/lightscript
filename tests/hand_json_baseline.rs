//! LightScript's own baseline of hand-built JSON sites (the hand-json baseline design):
//! `lsc-baselines.txt` at the repo's
//! root holds each file's count, and `lsc fix --write-baseline hand-json --check`
//! fails on a line for a file that is gone, is a test or fixture, or
//! counts more sites than the tree has, so a sweep lowers its count in the
//! same change. `lsc check` itself (with `LSC_HAND_JSON=on`, merged-compile's
//! check script) fails a file with more sites than its line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::Path;
use std::process::Command;

#[test]
fn the_baseline_matches_the_tree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(root)
        .args(["fix", "--write-baseline", "hand-json", "--check"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lsc-baselines.txt is out of date: run `lsc fix --write-baseline hand-json` at the repo's root\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A `--baselines` file that is a link, as Bazel's runfiles give one: the
/// folder it is given in is its root, not the folder its link points into,
/// so `--check` from that folder, where `.` resolves to the folder itself,
/// is not refused as "outside the folder of the given lsc-baselines.txt"
/// (a Bazel baselines test, at a5d2f1ad). The source
/// tree's own check, from the real folder, still passes.
#[test]
fn a_linked_baselines_file_keeps_the_folder_it_is_given_in() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let source = base.join("source");
    let runfiles = base.join("runfiles");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&runfiles).unwrap();
    std::fs::write(source.join("main.lsc"), "fn main() -> null:\n  null\n").unwrap();
    // A file with no sites needs no line: an empty baseline is the tree's.
    std::fs::write(source.join("lsc-baselines.txt"), "").unwrap();
    let control = Command::new(lsc_test_compiler::path())
        .current_dir(&source)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines", "lsc-baselines.txt", "."])
        .output()
        .unwrap();
    assert!(
        control.status.success(),
        "check in the source folder: {}{}",
        String::from_utf8_lossy(&control.stdout),
        String::from_utf8_lossy(&control.stderr)
    );
    for name in ["lsc-baselines.txt", "main.lsc"] {
        std::os::unix::fs::symlink(source.join(name), runfiles.join(name)).unwrap();
    }
    let given = runfiles.join("lsc-baselines.txt");
    let checked = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&checked.stdout), String::from_utf8_lossy(&checked.stderr));
    assert!(!said.contains("is outside the folder of the given"), "{said}");
    assert!(checked.status.success(), "check from the linked folder: {said}");

    // The linked tree is judged, not skipped: a line above main.lsc's sites
    // (it has none) fails as stale from the linked folder too.
    std::fs::write(source.join("lsc-baselines.txt"), "hand-json main.lsc 1\n").unwrap();
    let stale = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&stale.stdout), String::from_utf8_lossy(&stale.stderr));
    assert!(!stale.status.success() && said.contains("stale"), "a stale line from the linked folder: {said}");

    // The same with main.lsc named directly (a link into the source tree):
    // judged from the given folder, not refused as outside it.
    let named = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--check", "--baselines"])
        .arg(&given)
        .arg("main.lsc")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&named.stdout), String::from_utf8_lossy(&named.stderr));
    assert!(!said.contains("is outside the folder of the given"), "main.lsc named directly: {said}");
    assert!(!named.status.success() && said.contains("stale"), "main.lsc named directly: {said}");

    // `--counts` through a link of another name judges against the file it
    // names: a count of 3 over the named file's 2, not over the root
    // lsc-baselines.txt's 1.
    std::fs::write(source.join("other-baselines.txt"), "hand-json main.lsc 2\n").unwrap();
    std::os::unix::fs::symlink(source.join("other-baselines.txt"), runfiles.join("other-baselines.txt"))
        .unwrap();
    std::fs::write(runfiles.join("counts.txt"), "hand-json main.lsc 3\n").unwrap();
    // `--counts` judges only a check that is on (LSC_HAND_JSON=on, as under
    // Bazel's test_env).
    let counted = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .env("LSC_HAND_JSON", "on")
        .args(["fix", "--write-baseline", "hand-json", "--check", "--counts", "--baselines"])
        .arg(runfiles.join("other-baselines.txt"))
        .arg("counts.txt")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&counted.stdout), String::from_utf8_lossy(&counted.stderr));
    assert!(!counted.status.success() && said.contains("allows 2"), "--counts through another link: {said}");
    assert!(!said.contains("allows 1"), "--counts read the folder's lsc-baselines.txt: {said}");

    // A write through the link acts on the file it names, as before: the
    // rewrite drops the stale line, and with no lines left removes the real
    // file; the link itself stays a link.
    let wrote = Command::new(lsc_test_compiler::path())
        .current_dir(&runfiles)
        .args(["fix", "--write-baseline", "hand-json", "--baselines"])
        .arg(&given)
        .arg(".")
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&wrote.stdout), String::from_utf8_lossy(&wrote.stderr));
    assert!(wrote.status.success(), "a write through the link: {said}");
    assert!(!source.join("lsc-baselines.txt").exists(), "the real file is rewritten (removed): {said}");
    assert!(std::fs::symlink_metadata(&given).unwrap().file_type().is_symlink(), "the link stays a link");
    let _ = std::fs::remove_dir_all(&base);
}

/// A `.lsc` link to a file under the same root counts once, under the file's
/// own path, walked or named: `--initial` writes a line for the file and none
/// for the link. A
/// link to a file outside the root still counts by its own path, as the test
/// above shows.
#[test]
fn a_link_within_the_tree_is_not_counted_twice() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-in-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("real.lsc"), "fn body(x: str) -> str:\n  f'{\"name\": \"${x}\"}'\n").unwrap();
    std::os::unix::fs::symlink("../real.lsc", base.join("sub").join("link.lsc")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "").unwrap();
    let wrote = Command::new(lsc_test_compiler::path())
        .current_dir(&base)
        // The link named directly, as well as walked: it still counts as the file.
        .args(["fix", "--write-baseline", "hand-json", "--initial", "--baselines", "lsc-baselines.txt"])
        .args([".", "sub/link.lsc"])
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&wrote.stdout), String::from_utf8_lossy(&wrote.stderr));
    assert!(wrote.status.success(), "--initial: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert!(lines.contains("hand-json real.lsc 1"), "the file's own line: {lines}{said}");
    assert!(!lines.contains("link.lsc"), "no line for the link: {lines}");
    let _ = std::fs::remove_dir_all(&base);
}

/// `--raise` (the bump that brings the join-wrap rule): a file's line rises
/// by its join wraps alone, never for another new site, and says by how much;
/// a file with more sites than its line plus its wraps rises by its wraps
/// alone (the cap), not to its count; a file whose
/// only new sites are wraps gets a line; a second run lets that file gain up
/// to its wraps again, which is why it runs once; and `--raise` is a write, so
/// `--check` with it is refused.
#[test]
fn raise_adds_only_join_wraps() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-raise-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let key = "fn one(x: str) -> str:\n  \"{\\\"id\\\":\" + x + \"}\"\n";
    let wrap = "fn obj(m: List<str>) -> str:\n  \"{\" + m.join(\",\") + \"}\"\n";
    // a.lsc: its key site on its line, plus a wrap. b.lsc: a wrap alone.
    // c.lsc: a key site no line allows, which --raise leaves.
    // d.lsc: two key sites and a wrap on a line of 1: the cap stops it at
    // 1 + 1 wrap, not its count of 3.
    std::fs::write(base.join("a.lsc"), format!("{key}\n{wrap}")).unwrap();
    std::fs::write(base.join("b.lsc"), wrap).unwrap();
    std::fs::write(base.join("c.lsc"), key).unwrap();
    let key2 = key.replace("fn one", "fn two");
    std::fs::write(base.join("d.lsc"), format!("{key}\n{key2}\n{wrap}")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "hand-json a.lsc 1\nhand-json d.lsc 1\n").unwrap();
    let run = |extra: &[&str]| {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&base)
            .args(["fix", "--write-baseline", "hand-json"])
            .args(extra)
            .args(["--baselines", "lsc-baselines.txt", "."])
            .output()
            .unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), said)
    };
    // Before it, wraps are not counted against a line (step 1 of two):
    // --check names c.lsc and d.lsc for their key sites, not a.lsc or b.lsc.
    let (ok, said) = run(&["--check"]);
    assert!(!ok && said.contains("c.lsc") && said.contains("d.lsc: has 2 sites"), "--check before: {said}");
    assert!(!said.contains("a.lsc:") && !said.contains("b.lsc:"), "no wrap is over a line: {said}");
    // c.lsc's key site has no line, so the write names it, as `lsc check`
    // does, and fails; the raises are still written.
    let (ok, said) = run(&["--raise"]);
    assert!(
        !ok && said.contains("hand-json c.lsc: has 1 sites; lsc-baselines.txt allows 0"),
        "--raise: {said}"
    );
    assert!(!said.contains("hand-json d.lsc: has"), "d.lsc fits its raised line: {said}");
    let lines = std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap();
    assert!(lines.contains("hand-json a.lsc 2"), "a.lsc rises by its one wrap: {lines}{said}");
    assert!(lines.contains("hand-json b.lsc 1"), "b.lsc gets a line for its wrap: {lines}{said}");
    assert!(!lines.contains("c.lsc"), "no line for a key site: {lines}{said}");
    assert!(lines.contains("hand-json d.lsc 2"), "d.lsc: its wrap alone, not its count: {lines}{said}");
    assert!(said.contains("a.lsc 1 -> 2 (+1 join wraps)"), "says by how much: {said}");
    assert!(said.contains("d.lsc 1 -> 2 (+1 join wraps)"), "says d.lsc's raise: {said}");
    assert!(said.contains("raised 3 lines by 3 join wraps"), "says the total: {said}");
    // After it, c.lsc's key site still has no line. d.lsc's line now holds
    // its wrap, which step 1 does not count against it, so one key site
    // fits in that room until step 2 counts the wrap again; the cap above is
    // what keeps that room to its wraps.
    let (ok, said) = run(&["--check"]);
    assert!(!ok && said.contains("c.lsc"), "--check names c.lsc: {said}");
    assert!(!said.contains("a.lsc:") && !said.contains("b.lsc:"), "--check leaves a.lsc and b.lsc: {said}");
    // Run again, the cap is the new line plus the wraps: d.lsc's key site
    // goes through. That is the hazard the docs name: run it once.
    let (ok, said) = run(&["--raise"]);
    assert!(
        !ok && said.contains("d.lsc 2 -> 3 (+1 join wraps)") && said.contains("hand-json c.lsc: has"),
        "a second --raise lifts d.lsc, and c.lsc is still named: {said}"
    );
    assert!(!said.contains("a.lsc 2 ->") && !said.contains("b.lsc 1 ->"), "a.lsc and b.lsc stay: {said}");
    let (ok, said) = run(&["--raise", "--check"]);
    assert!(!ok && said.contains("--raise is a write"), "--raise with --check: {said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A plain write (no `--raise`, no `--check`) agrees with `lsc check`: a
/// file whose key sites are over its line, or have no line, is named with
/// `--check`'s message and the write fails; a file over its line only by
/// join wraps (step 1 of two: wraps are not counted against a line) is not
/// named, and a write that finds only that passes. No line is raised.
#[test]
fn a_plain_write_names_a_file_over_its_line() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-plain-over-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let key = "fn one(x: str) -> str:\n  \"{\\\"id\\\":\" + x + \"}\"\n";
    let wrap = "fn obj(m: List<str>) -> str:\n  \"{\" + m.join(\",\") + \"}\"\n";
    let run = || {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&base)
            .args(["fix", "--write-baseline", "hand-json", "--baselines", "lsc-baselines.txt", "."])
            .output()
            .unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), said)
    };
    // b.lsc: a wrap alone, no line. a.lsc: its key site on its line.
    std::fs::write(base.join("a.lsc"), key).unwrap();
    std::fs::write(base.join("b.lsc"), wrap).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "hand-json a.lsc 1\n").unwrap();
    let (ok, said) = run();
    assert!(ok && !said.contains("b.lsc: has"), "over only by a join wrap passes: {said}");
    assert_eq!(std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap(), "hand-json a.lsc 1\n");
    // c.lsc: a key site with no line; d.lsc: two key sites on a line of 1.
    let key2 = key.replace("fn one", "fn two");
    std::fs::write(base.join("c.lsc"), key).unwrap();
    std::fs::write(base.join("d.lsc"), format!("{key}\n{key2}")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "hand-json a.lsc 1\nhand-json d.lsc 1\n").unwrap();
    let (ok, said) = run();
    assert!(!ok, "the write fails: {said}");
    assert!(
        said.contains("hand-json c.lsc: has 1 sites; lsc-baselines.txt allows 0")
            && said.contains("hand-json d.lsc: has 2 sites; lsc-baselines.txt allows 1"),
        "names each file over its line, as --check does: {said}"
    );
    assert!(!said.contains("a.lsc: has") && !said.contains("b.lsc: has"), "and no other: {said}");
    assert_eq!(
        std::fs::read_to_string(base.join("lsc-baselines.txt")).unwrap(),
        "hand-json a.lsc 1\nhand-json d.lsc 1\n",
        "no line raised or added: {said}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Step 1 of two: join wraps are found and listed, not counted against a
/// line, so a pinned lsc that does not read them and this one agree on the
/// same lines. `--sites` lists a wrap with its note; a line may hold a
/// file's other sites (a.lsc) or those and its wraps (f.lsc), neither over
/// nor stale; an allow over a wrap is no error (e.lsc); and `lsc check` of a
/// program whose only site is a wrap passes with no line, while a key site
/// with no line still fails (the control).
#[test]
fn join_wraps_are_listed_not_counted() {
    let base = std::env::temp_dir().join(format!("lsc-baselines-wraps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let key = "fn one(x: str) -> str:\n  \"{\\\"id\\\":\" + x + \"}\"\n";
    let wrap = "fn obj(m: List<str>) -> str:\n  \"{\" + m.join(\",\") + \"}\"\n";
    let allowed = "fn obj(m: List<str>) -> str:\n  // allow: hand-json: a TOML list, not JSON\n  \"[\" + m.join(\",\") + \"]\"\n";
    std::fs::write(base.join("a.lsc"), format!("{key}\n{wrap}")).unwrap();
    std::fs::write(base.join("e.lsc"), format!("{allowed}\nfn main[log]():\n  log(obj([\"1\"]))\n")).unwrap();
    std::fs::write(base.join("f.lsc"), format!("{key}\n{wrap}")).unwrap();
    std::fs::write(base.join("lsc-baselines.txt"), "hand-json a.lsc 1\nhand-json f.lsc 2\n").unwrap();
    let fix = |extra: &[&str]| {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&base)
            .args(["fix", "--write-baseline", "hand-json"])
            .args(extra)
            .output()
            .unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), said)
    };
    let (ok, said) = fix(&["--check", "--baselines", "lsc-baselines.txt", "."]);
    assert!(ok, "a line of the other sites, or of those and the wraps, passes: {said}");
    let (ok, said) = fix(&["--sites", "--baselines", "lsc-baselines.txt", "a.lsc"]);
    assert!(
        ok && said.contains("a.lsc:5:3 (join wrap or computed-key member;"),
        "--sites lists the wrap, marked: {said}"
    );
    assert!(said.contains("a.lsc:2:3\n"), "and the key site, unmarked: {said}");
    let check = |file: &str| {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&base)
            .env("LSC_HAND_JSON", "on")
            .args(["check", file])
            .output()
            .unwrap();
        let said =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.success(), said)
    };
    std::fs::write(base.join("p.lsc"), format!("{wrap}\nfn main[log]():\n  log(obj([\"1\"]))\n")).unwrap();
    let (ok, said) = check("p.lsc");
    assert!(ok && !said.contains("hand-json"), "a wrap with no line is no error yet: {said}");
    // again, warm: the wrap comes back from the facts file still a wrap
    // (hand_json_facts.lsc, shape 3), so it is still no error
    let (ok, said) = check("p.lsc");
    assert!(ok && !said.contains("hand-json"), "a warm check keeps the wrap a wrap: {said}");
    std::fs::write(base.join("q.lsc"), format!("{key}\nfn main[log]():\n  log(one(\"1\"))\n")).unwrap();
    let (ok, said) = check("e.lsc");
    assert!(ok && !said.contains("nothing to allow"), "an allow over a wrap is no error: {said}");
    let (ok, said) = check("q.lsc");
    assert!(!ok && said.contains("q.lsc has 1 sites"), "the control: a key site with no line fails: {said}");
    let _ = std::fs::remove_dir_all(&base);
}
