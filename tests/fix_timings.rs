//! `LSC_FIX_TIMINGS=on` makes `lsc fix` say on stderr how long each pass of
//! a program's fix took (compiler/lsc/fix_sources.lsc, `fxTimed`), so the
//! next slow fix can be split in one run. A no-op `lsc fix` of
//! a large tool program took 122 s on a PR build host: 6 s to load,
//! 17 s for the per-file imports, 17 s and 15 s for its two links, 26 s and
//! 10 s for its two checks (Nov 22 2026). Without the
//! variable it says nothing more; any value but `on` is refused before a
//! source is read, as `LSC_FIX_LOG`'s is. Each pass's lines name the pass:
//! `root`, `module <path>` for a module the root does not reach, or `lone
//! file` for a file fixed alone (compiler/lsc/fix.lsc, `fxRunLone`); each
//! pass that ends with its fix also says its checks of a whole program
//! (`<label>: pass: checks: <n>`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(dir: &PathBuf, target: &str, timings: Option<&str>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(dir)
        .args(["fix", target])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off");
    match timings {
        Some(value) => command.env("LSC_FIX_TIMINGS", value),
        None => command.env_remove("LSC_FIX_TIMINGS"),
    };
    command.output().unwrap()
}

fn fix(dir: &PathBuf, timings: bool) -> Output {
    run(dir, "app/", if timings { Some("on") } else { None })
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_timings")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

#[test]
fn lsc_fix_times_each_pass_when_asked() {
    let dir = workspace("app");
    // A program that imports a module links, so its pass has every step;
    // one that imports nothing is fixed unlinked, with no link to time.
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import items\n\nfn main():\n  print(items.twice(2))\n")
        .unwrap();
    std::fs::write(dir.join("app/items/item.lsc"), "pub fn twice(n: int) -> int:\n  n.add(n, saturate)\n")
        .unwrap();

    let timed = fix(&dir, true);
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    for step in [
        "load",
        "imports",
        "generators",
        "root: pass: link",
        "root: pass: check and repair (fxPrepare)",
        // The fix changes nothing here, so the link again and the check
        // after are the pass's own (fix_sources.lsc, `fxSameAsPrepared`).
        "root: pass: link again and check after: as the pass's",
        "the fix's pass",
        "write",
    ] {
        let line = said.lines().find(|l| l.starts_with(&format!("lsc fix: timing: {step}: ")));
        let line = line.unwrap_or_else(|| panic!("no `{step}` line in:\n{said}"));
        assert!(line.ends_with(" ms"), "{line}");
    }

    let plain = fix(&dir, false);
    let said = String::from_utf8_lossy(&plain.stderr).to_string();
    assert!(plain.status.success(), "{said}");
    assert!(!said.contains("lsc fix: timing:"), "{said}");
}

/// A fix whose rewrite changes the text after `fxPrepare` (here renaming an
/// old built-in spelling `bit_and` -> `bitAnd`), links again and checks after,
/// each step timed.
#[test]
fn lsc_fix_times_its_link_again_and_check_after_when_it_changes_text() {
    let dir = workspace("changed");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import items\n\nfn main():\n  print(items.nowMs().bit_and(1) > 0)\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/items/item.lsc"), "pub fn nowMs[clock]() -> int:\n  clock.monoMs()\n")
        .unwrap();
    let timed = fix(&dir, true);
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    for step in ["root: pass: link again", "root: pass: check after"] {
        let line = said.lines().find(|l| l.starts_with(&format!("lsc fix: timing: {step}: ")));
        let line = line.unwrap_or_else(|| panic!("no `{step}` line in:\n{said}"));
        assert!(line.ends_with(" ms"), "{line}");
    }
    assert!(!said.contains("as the pass's"), "{said}");
    // Each round of the check and repair that edits says its check, its
    // rule, the bytes the rules' epochs keep and the process's memory, and
    // the pass ends with the edits by rule.
    let round = said.lines().find(|l| l.starts_with("lsc fix: timing: round 1: text "));
    let round = round.unwrap_or_else(|| panic!("no round 1 line in:\n{said}"));
    assert!(round.contains(" ms, rule held-capability, in "), "{round}");
    assert!(round.contains(", epochs "), "{round}");
    assert!(round.contains(" bytes, rss "), "{round}");
    assert!(
        said.lines().any(|l| {
            l.starts_with("lsc fix: timing: edits by rule: ") && l.contains("held-capability=1")
        }),
        "no edits-by-rule line in:\n{said}"
    );
    // Off, it says nothing of them.
    let plain = fix(&dir, false);
    let quiet = String::from_utf8_lossy(&plain.stderr).to_string();
    assert!(!quiet.contains("timing:"), "{quiet}");
}

/// When `fxPrepare` repairs the text (here adding `[clock]` to `main`) and
/// `fxRewrite` makes no further change, `fxPrepare`'s final link and check
/// already proved the repaired text clean, so the pass reuses them and skips
/// the redundant whole-program guard check.
#[test]
fn lsc_fix_reuses_prepared_check_when_only_repairs_change_text() {
    let dir = workspace("repaired-reused");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import items\n\nfn main():\n  print(items.nowMs() > 0)\n")
        .unwrap();
    std::fs::write(dir.join("app/items/item.lsc"), "pub fn nowMs[clock]() -> int:\n  clock.monoMs()\n")
        .unwrap();
    let timed = fix(&dir, true);
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(
        said.lines().any(|l| {
            l.starts_with("lsc fix: timing: root: pass: link again and check after: as the pass's: ")
        }),
        "expected reused link/check after repair in:\n{said}"
    );
    assert!(
        said.lines().any(|l| {
            l.starts_with("lsc fix: timing: guard: the fixed program checked whole: reused from pass: ")
        }),
        "expected reused guard check after repair in:\n{said}"
    );
    let round = said.lines().find(|l| l.starts_with("lsc fix: timing: round 1: text "));
    let round = round.unwrap_or_else(|| panic!("no round 1 line in:\n{said}"));
    assert!(round.contains(" ms, rule held-capability, in "), "{round}");
    assert!(
        said.lines().any(|l| l == "lsc fix: timing: edits by rule: held-capability=1"),
        "no edits-by-rule line in:\n{said}"
    );
    let main = std::fs::read_to_string(dir.join("app/main.lsc")).unwrap();
    assert!(main.contains("fn main[clock]():"), "{main}");
}

/// Under `--errors-only --root-only`, multiple functions missing an error type
/// in the same module are batched into a single `fxPrepare` round, and the
/// clean prepared check and guard check are reused.
#[test]
fn lsc_fix_errors_only_batches_main_signature_repairs_in_one_round() {
    let dir = workspace("batched-main-sig");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import items\n\nfn first(s: str) -> int:\n  int.parse(s)!\n\nfn second(s: str) -> int:\n  int.parse(s)!\n\nfn main():\n  _ = items.twice(first(\"1\") catch 0)\n  _ = second(\"2\") catch 0\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/items/item.lsc"), "pub fn twice(n: int) -> int:\n  n.add(n, saturate)\n")
        .unwrap();
    let mut command = Command::new(lsc_test_compiler::path());
    let timed = command
        .current_dir(&dir)
        .args(["fix", "--errors-only", "--root-only", "app/"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(
        said.lines().any(|l| l == "lsc fix: timing: edits by rule: main-signature=2"),
        "expected both main-signature edits in:\n{said}"
    );
    assert!(
        !said.lines().any(|l| l.starts_with("lsc fix: timing: round 2:")),
        "expected both main-signature edits batched in round 1:\n{said}"
    );
    assert!(
        said.lines().any(|l| {
            l.starts_with("lsc fix: timing: root: pass: link again and check after: as the pass's: ")
        }),
        "expected reused link/check after batched repair in:\n{said}"
    );
    assert!(
        said.lines().any(|l| {
            l.starts_with("lsc fix: timing: guard: the fixed program checked whole: reused from pass: ")
        }),
        "expected reused guard check after batched repair in:\n{said}"
    );
    let main = std::fs::read_to_string(dir.join("app/main.lsc")).unwrap();
    assert!(main.contains("fn first(s: str) -> int | ParseError:"), "{main}");
    assert!(main.contains("fn second(s: str) -> int | ParseError:"), "{main}");
}

/// Any value but `on` is refused before a source is read, so a timing
/// meant to be on is not passed over in silence.
#[test]
fn lsc_fix_refuses_a_timings_value_it_does_not_take() {
    let dir = workspace("refused");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "fn main():\n  print(1)\n").unwrap();
    let refused = run(&dir, "app/", Some("1"));
    let said = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(!refused.status.success(), "{said}");
    assert!(said.contains("error: LSC_FIX_TIMINGS=1 is not a mode of lsc's fix: write on,"), "{said}");
}

/// A package's module that its root does not import is fixed as a program
/// of its own (fix_unreached.lsc), and its lines name it.
#[test]
fn lsc_fix_names_a_module_the_root_does_not_reach_on_its_timings() {
    let dir = workspace("unreached");
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    std::fs::create_dir_all(dir.join("kit/gen")).unwrap();
    std::fs::create_dir_all(dir.join("kit/vm")).unwrap();
    std::fs::write(dir.join("kit/package.lsc"), manifest).unwrap();
    std::fs::write(dir.join("kit/kit.lsc"), "pub fn version() -> int:\n  1\n").unwrap();
    std::fs::write(dir.join("kit/gen/order.lsc"), "pub fn order(n: int) -> int:\n  n\n").unwrap();
    std::fs::write(dir.join("kit/vm/rows.lsc"), "import gen\n\npub fn rows() -> int:\n  gen.order(2)\n")
        .unwrap();
    let timed = run(&dir, "kit", Some("on"));
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(
        said.lines().any(|l| l.starts_with("lsc fix: timing: module ") && l.contains(": pass: link: ")),
        "no module's `pass: link` line in:\n{said}"
    );
}

/// A program whose `while` head binds a name is checked first for the
/// loops `lsc migrate` writes (fix_loops.lsc, `fxLoopsHeld`). Where that
/// check passes, with nothing set aside, the fix's first round takes it
/// rather than checking the same program again; and where the fix then
/// changes nothing, the check after is that check too
/// (fix_sources.lsc, `fxSameAsPrepared`). So a passing program's pass
/// checks it once, where it checked it three times, 10 s each on
/// a large tool program. Every check of a whole program counts
/// (fix_repairs.lsc, `fxCheckCounted`), and each pass says its own.
#[test]
fn lsc_fix_checks_a_passing_program_with_a_loop_head_once() {
    let dir = workspace("loops");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import items\n\nfn main():\n  let i = 0\n  while x := items.next(i):\n    now i = x\n  print(i)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/items/item.lsc"),
        "pub fn next(n: int) -> int | null:\n  if n < 3: return n.add(1, saturate)\n  null\n",
    )
    .unwrap();
    let timed = run(&dir, "app/", Some("on"));
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(said.lines().any(|l| l == "lsc fix: timing: root: pass: checks: 1"), "in:\n{said}");
}

/// A program that imports nothing is fixed unlinked (fix_sources.lsc,
/// `fxFixUnlinked`); its pass counts and says its checks the same way.
#[test]
fn lsc_fix_counts_an_unlinked_programs_checks() {
    let dir = workspace("unlinked");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "fn next(n: int) -> int | null:\n  if n < 3: return n.add(1, saturate)\n  null\n\nfn main():\n  let i = 0\n  while x := next(i):\n    now i = x\n  print(i)\n",
    )
    .unwrap();
    let timed = run(&dir, "app/", Some("on"));
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(said.lines().any(|l| l == "lsc fix: timing: root: pass: checks: 2"), "in:\n{said}");
}

/// `lsc fix --prod` of a linked program ends its first pass early, where
/// its `--prod` check passes, and that pass still says its checks: the
/// loops' and `--prod`'s; its check after is the loops' check, as the fix
/// changes nothing before `--prod`'s rewrite (fix_sources.lsc,
/// `fxSameAsPrepared`). The second pass says its own.
#[test]
fn lsc_fix_prod_says_each_passs_checks() {
    let dir = workspace("prod");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import items\n\nfn main():\n  let i = 0\n  while x := items.next(i):\n    now i = x\n  print(i)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/items/item.lsc"),
        "pub fn next(n: int) -> int | null:\n  if n < 3: return n.add(1, saturate)\n  null\n",
    )
    .unwrap();
    let mut command = Command::new(lsc_test_compiler::path());
    let timed = command
        .current_dir(&dir)
        .args(["fix", "--prod", "--check", "app/"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    let lines: Vec<&str> = said.lines().filter(|l| l.contains(": pass: checks: ")).collect();
    assert!(lines.contains(&"lsc fix: timing: root: pass: checks: 2"), "in:\n{said}");
    assert!(
        lines.iter().any(|l| l.starts_with("lsc fix: timing: root, second pass: pass: checks: ")),
        "in:\n{said}"
    );
}

/// A file fixed alone (it imports nothing and has no test blocks) has no
/// program passes; its own pass says its time and its checks, labelled
/// `lone file` (compiler/lsc/fix.lsc, `fxRunLone`).
#[test]
fn lsc_fix_times_a_lone_file() {
    let dir = workspace("lone");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  print(1)\n").unwrap();
    let timed = run(&dir, "main.lsc", Some("on"));
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(timed.status.success(), "{said}");
    assert!(
        said.lines().any(|l| l.starts_with("lsc fix: timing: lone file: pass: ") && l.ends_with(" ms")),
        "in:\n{said}"
    );
    // Round 1's check (no loop head, so no loops' check) and the check
    // after (fix.lsc, `fxLonePass`).
    assert!(said.lines().any(|l| l == "lsc fix: timing: lone file: pass: checks: 2"), "in:\n{said}");
}

/// `lsc fix --prod` of a file alone makes a second pass, which says its own
/// time and checks, labelled `lone file, second pass`.
#[test]
fn lsc_fix_prod_times_a_lone_files_second_pass() {
    let dir = workspace("lone-prod");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  print(1)\n").unwrap();
    let timed = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "--prod", "--check", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    // The first pass: round 1's check, the check after and `--prod`'s. The
    // second pass runs without `--prod`; its 3 is from this build's run on
    // a PR build host (Nov 22 2026).
    assert!(said.lines().any(|l| l == "lsc fix: timing: lone file: pass: checks: 3"), "in:\n{said}");
    assert!(
        said.lines()
            .any(|l| l.starts_with("lsc fix: timing: lone file, second pass: pass: ") && l.ends_with(" ms")),
        "in:\n{said}"
    );
    assert!(
        said.lines().any(|l| l == "lsc fix: timing: lone file, second pass: pass: checks: 3"),
        "in:\n{said}"
    );
}

/// A pass that ends with an error says no checks line, as a program's
/// passes say it only at a fix they return (compiler/lsc/fix.lsc,
/// `fxRunLone`; fix_sources.lsc, `fxSayChecks`); its time line still prints.
#[test]
fn lsc_fix_says_no_checks_for_a_lone_pass_that_fails() {
    let dir = workspace("lone-fails");
    // The check after the fix refuses this (a user `bitAnd` beside the
    // built-in's call `lsc fix` would write), so the pass ends with an
    // error.
    std::fs::write(
        dir.join("main.lsc"),
        "fn bitAnd(value: int, other: int) -> int: 99\n\nfn main():\n  print(7.bit_and(3))\n",
    )
    .unwrap();
    let timed = run(&dir, "main.lsc", Some("on"));
    let said = String::from_utf8_lossy(&timed.stderr).to_string();
    assert!(!timed.status.success(), "{said}");
    // The check after's error (fix.lsc, `fxLonePass`), not a stand-aside.
    assert!(said.contains("error: `bit_and` is now `bitAnd`"), "in:\n{said}");
    assert!(!String::from_utf8_lossy(&timed.stdout).contains("stands aside"), "{said}");
    assert!(said.lines().any(|l| l.starts_with("lsc fix: timing: lone file: pass: ")), "in:\n{said}");
    assert!(!said.contains("pass: checks:"), "in:\n{said}");
}

/// A round that edits by another path than the general one says its line
/// too: `--saturate`'s counter step writes `saturate` and reads the
/// program again (fix_repairs.lsc, `fxPrepare`).
#[test]
fn lsc_fix_times_a_round_of_the_saturate_path_too() {
    let dir = workspace("saturate");
    let main = "fn main[log]():\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  log(runs)\n";
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "--saturate", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    let round = said.lines().find(|l| l.starts_with("lsc fix: timing: round 1: text "));
    let round = round.unwrap_or_else(|| panic!("no round 1 line in:\n{said}"));
    assert!(round.contains(", rule saturate, in "), "{round}");
}

/// The bytes the epochs keep in the last round line, with
/// `LSC_FIX_SHARE_EPOCHS` set to `share` (or unset). A program of two
/// files whose `main` lacks the two capabilities `both` holds takes two
/// edit rounds, and the file that does not change is the same text in
/// every epoch: shared by default, copied under `off` (the switch
/// reaches every rule set of the run through `fxShareEpochs`, fix.lsc).
fn epochs_kept(name: &str, share: Option<&str>) -> (u64, String) {
    let dir = workspace(name);
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import items\n\nfn main():\n  print(items.both() > 0)\n")
        .unwrap();
    let padding = "// a file that never changes, long enough to show in a count\n".repeat(200);
    std::fs::write(
        dir.join("app/items/item.lsc"),
        format!("{padding}pub fn both[clock, log]() -> int:\n  log.error(\"x\")\n  clock.monoMs()\n"),
    )
    .unwrap();
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(&dir)
        .args(["fix", "app/"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on");
    match share {
        Some(value) => command.env("LSC_FIX_SHARE_EPOCHS", value),
        None => command.env_remove("LSC_FIX_SHARE_EPOCHS"),
    };
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    let last = said
        .lines()
        .rfind(|l| l.starts_with("lsc fix: timing: round "))
        .unwrap_or_else(|| panic!("no round line in:\n{said}"));
    let after = last.split(" epochs ").nth(1).unwrap_or_else(|| panic!("no epochs in {last}"));
    let kept: u64 = after.split(" bytes").next().unwrap().parse().unwrap();
    let written = std::fs::read_to_string(dir.join("app/main.lsc")).unwrap();
    (kept, written)
}

/// `LSC_FIX_SHARE_EPOCHS=off` reaches the run's rules through the
/// environment: the epochs then keep every file again in each epoch, so
/// the bytes the round line counts rise, and what the fix writes does not
/// change.
#[test]
fn lsc_fix_share_epochs_off_keeps_every_text_in_each_epoch() {
    let (shared, shared_main) = epochs_kept("share-on", None);
    let (copied, copied_main) = epochs_kept("share-off", Some("off"));
    assert!(shared > 0, "{shared}");
    assert!(copied > shared + 6000, "shared {shared} bytes, copied {copied}");
    assert_eq!(shared_main, copied_main);
    assert!(shared_main.contains("fn main["), "{shared_main}");
}

/// Each round whose check reports errors says how many, and their shapes
/// (quoted parts as `_`), under `LSC_FIX_TIMINGS=on`: on the three-round
/// program, the check reports one error each round (two held
/// capabilities of `main`, then the wait its call now needs).
#[test]
fn lsc_fix_says_what_each_rounds_check_reported() {
    let dir = workspace("reported");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import items\n\nfn main():\n  print(items.both() > 0)\n")
        .unwrap();
    std::fs::write(
        dir.join("app/items/item.lsc"),
        "pub fn both[clock, log]() -> int:\n  log.error(\"x\")\n  await clock.sleepMs(0)\n  clock.monoMs()\n",
    )
    .unwrap();
    let out = fix(&dir, true);
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    let reported: Vec<&str> = said.lines().filter(|l| l.contains(": check reported ")).collect();
    assert_eq!(reported.len(), 3, "{said}");
    assert!(reported[0].starts_with("lsc fix: timing: round 1: check reported 1 error(s): "), "{said}");
    assert!(reported[1].starts_with("lsc fix: timing: round 2: check reported 1 error(s): "), "{said}");
    assert!(reported[2].starts_with("lsc fix: timing: round 3: check reported 1 error(s): "), "{said}");
    assert!(reported[2].contains("waits for I/O"), "{}", reported[2]);
    // The same rounds say how many lines their edit added (none here: each
    // edit rewrites a line) and how the reread's time split.
    let rounds: Vec<&str> =
        said.lines().filter(|l| l.starts_with("lsc fix: timing: round ") && l.contains(", rule ")).collect();
    assert_eq!(rounds.len(), 3, "{said}");
    assert!(rounds.iter().all(|l| l.contains("main.lsc, lines +0, epochs ")), "{said}");
    let parts: Vec<&str> = said.lines().filter(|l| l.starts_with("lsc fix: timing: reread: cut ")).collect();
    assert_eq!(parts.len(), 3, "{said}");
    assert!(parts[0].contains(" ms, root parse ") && parts[0].ends_with(" ms"), "{}", parts[0]);
    assert!(parts[0].contains(" ms, link "), "{}", parts[0]);
    assert!(parts[0].contains(", of which parsing the "), "{}", parts[0]);
    assert!(reported[0].contains("`_`"), "{}", reported[0]);
    let quiet = fix(&dir, false);
    assert!(!String::from_utf8_lossy(&quiet.stderr).contains("check reported"), "off says nothing");
}

/// A round whose edit drops a line in a module's file says so: the
/// `needless-catch` of `item.lsc` takes its fallback's line with it, so the
/// round line names that file (not the root) and `lines -1`.
#[test]
fn lsc_fix_names_the_module_file_and_the_line_a_round_dropped() {
    let dir = workspace("dropped");
    std::fs::create_dir_all(dir.join("app/items")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import items\n\nfn main():\n  print(items.next())\n").unwrap();
    std::fs::write(
        dir.join("app/items/item.lsc"),
        "import lsc/json\n\nstruct P:\n  x: int\n\npub fn next() -> str:\n  json.encode<P>(\n    P(x: 1)\n  ) catch\n  \"\"\n",
    )
    .unwrap();
    let out = fix(&dir, true);
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    let round = said
        .lines()
        .find(|l| l.starts_with("lsc fix: timing: round 1: text ") && l.contains(", rule needless-catch, "));
    let round = round.unwrap_or_else(|| panic!("no needless-catch round line in:\n{said}"));
    assert!(round.contains("item.lsc, lines -1, epochs "), "{round}");
    assert!(!round.contains("main.lsc"), "{round}");
}

const CHAIN: &str = "fn leaf[fs.read]() -> int:\n  1\n\nfn mid[fs.read]() -> int:\n  leaf()\n\nfn top[fs.read]() -> int:\n  mid()\n\nfn main[fs.read, log]():\n  log(top())\n";

/// `lsc fix` of `source` with `LSC_FIX_REUSE_DROP_CHECK` set to `reuse` (or
/// unset) and `LSC_FIX_TRANSITIVE_DROP` to `transitive` (or unset): the file
/// it writes, how many whole checks the run made (`pass: checks: N`) and its
/// `drop round` lines.
fn run_fix(
    name: &str,
    source: &str,
    reuse: Option<&str>,
    transitive: Option<&str>,
) -> (String, u64, Vec<String>) {
    run_fix_testing(name, source, reuse, transitive, None)
}

/// `run_fix` with `LSC_FIX_TRANSITIVE_DROP_TEST` set to `test` (or unset).
fn run_fix_testing(
    name: &str,
    source: &str,
    reuse: Option<&str>,
    transitive: Option<&str>,
    test: Option<&str>,
) -> (String, u64, Vec<String>) {
    run_fix_at(name, source, reuse, transitive, test, false)
}

fn run_fix_at(
    name: &str,
    source: &str,
    reuse: Option<&str>,
    transitive: Option<&str>,
    test: Option<&str>,
    folder: bool,
) -> (String, u64, Vec<String>) {
    let dir = workspace(name);
    let (path, target) = if folder {
        std::fs::create_dir_all(dir.join("app")).unwrap();
        ("app/main.lsc", "app/")
    } else {
        ("main.lsc", "main.lsc")
    };
    std::fs::write(dir.join(path), source).unwrap();
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(&dir)
        .args(["fix", target])
        .env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on");
    match reuse {
        Some(value) => command.env("LSC_FIX_REUSE_DROP_CHECK", value),
        None => command.env_remove("LSC_FIX_REUSE_DROP_CHECK"),
    };
    match transitive {
        Some(value) => command.env("LSC_FIX_TRANSITIVE_DROP", value),
        None => command.env_remove("LSC_FIX_TRANSITIVE_DROP"),
    };
    match test {
        Some(value) => command.env("LSC_FIX_TRANSITIVE_DROP_TEST", value),
        None => command.env_remove("LSC_FIX_TRANSITIVE_DROP_TEST"),
    };
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    let line = said
        .lines()
        .rfind(|l| l.contains("pass: checks: "))
        .unwrap_or_else(|| panic!("no checks line in:\n{said}"));
    let checks: u64 = line.rsplit("pass: checks: ").next().unwrap().trim().parse().unwrap();
    let rounds: Vec<String> =
        said.lines().filter(|l| l.starts_with("lsc fix: timing: drop round ")).map(String::from).collect();
    if folder {
        let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap();
        assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {said}");
    }
    (std::fs::read_to_string(dir.join(path)).unwrap(), checks, rounds)
}

/// `lsc fix` of a chain of capabilities that only pass `fs.read` on, with
/// `LSC_FIX_REUSE_DROP_CHECK` set to `reuse` (unset where it is `None`),
/// one removal per round (`LSC_FIX_TRANSITIVE_DROP=off`): the file it
/// writes, how many whole checks the run made (`pass: checks: N`) and its
/// `drop round` timing lines.
fn chain_checks(name: &str, reuse: Option<&str>) -> (String, u64, Vec<String>) {
    run_fix(name, CHAIN, reuse, Some("off"))
}

/// Each round of the unused-capability removal that edits ends on the check
/// of its text (`fxWithoutWaits`), which the next round used to make again:
/// a chain of three functions that only pass `fs.read` on takes fewer
/// checks, and writes the same file, and `LSC_FIX_REUSE_DROP_CHECK=off`
/// is the old count.
#[test]
fn lsc_fix_does_not_check_a_text_twice_between_rounds_of_the_capability_removal() {
    let (reused, reused_checks, on) = chain_checks("reuse-on", None);
    let (again, again_checks, off) = chain_checks("reuse-off", Some("off"));
    assert_eq!(reused, again);
    assert!(!reused.contains("fs.read"), "{reused}");
    assert!(reused_checks + 2 <= again_checks, "reused {reused_checks} checks, off {again_checks}");
    // Each round's line says whether it checked or took the check before.
    assert!(on.len() >= 3, "{on:?}");
    assert!(on[0].contains(": reread and check "), "{}", on[0]);
    assert!(on[1..].iter().all(|l| l.contains(": check reused, ")), "{on:?}");
    assert!(on.last().unwrap().contains(", 0 edits, "), "{on:?}");
    assert_eq!(on.len(), off.len(), "{on:?} {off:?}");
    assert!(off.iter().all(|l| l.contains(": reread and check ")), "{off:?}");
}

/// The removal of a chain of functions that only pass `fs.read` on takes one
/// round of removals, not one for each link (`LSC_FIX_TRANSITIVE_DROP`): the
/// four functions' capabilities go in the first round, the second finds
/// none, and the file is what `LSC_FIX_TRANSITIVE_DROP=off` writes in five.
#[test]
fn lsc_fix_removes_a_chain_of_pass_it_on_capabilities_in_one_round() {
    let chain = "fn leaf[fs.read]() -> int:\n  1\n\nfn mid[fs.read]() -> int:\n  leaf()\n\nfn top[fs.read]() -> int:\n  mid()\n\nfn deep[fs.read]() -> int:\n  top()\n\nfn main[fs.read, log]():\n  log(deep())\n";
    let (all, all_checks, on) = run_fix("transitive-on", chain, None, None);
    let (one, one_checks, off) = run_fix("transitive-off", chain, None, Some("off"));
    assert_eq!(all, one);
    assert!(!all.contains("fs.read"), "{all}");
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(on[0].contains(", 5 edits, 5 function capabilities removed: fs.read"), "{}", on[0]);
    assert!(on[1].contains(", 0 edits, "), "{}", on[1]);
    assert_eq!(off.len(), 6, "{off:?}");
    assert!(
        off[..5].iter().all(|l| l.contains(", 1 edits, 1 function capabilities removed: fs.read")),
        "{off:?}"
    );
    assert!(all_checks + 4 <= one_checks, "on {all_checks} checks, off {one_checks}");
}

/// A caller that also uses the capability itself keeps it, and so do the
/// callers that pass it on from there: only `leaf` loses `fs.read` in the
/// first round, and the file is what `LSC_FIX_TRANSITIVE_DROP=off` writes.
#[test]
fn lsc_fix_keeps_a_capability_the_caller_uses_itself_when_the_callee_drops_it() {
    let source = "fn leaf[fs.read]() -> int:\n  1\n\nfn mid[fs.read]() -> int:\n  n <= fs.readText(\"x.txt\") catch\n    \"\"\n  if n.length() > 0:\n    leaf()\n  else:\n    0\n\nfn top[fs.read]() -> int:\n  mid()\n\nfn main[fs.read, log]():\n  log(top())\n";
    let (on_text, _, on) = run_fix("direct-on", source, None, None);
    let (off_text, _, off) = run_fix("direct-off", source, None, Some("off"));
    assert_eq!(on_text, off_text);
    assert!(on_text.contains("fn leaf() ") && on_text.contains("fn mid[fs.read]() "), "{on_text}");
    assert!(
        on_text.contains("fn top[fs.read]() ") && on_text.contains("fn main[fs.read, log]()"),
        "{on_text}"
    );
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(on[0].contains(", 1 edits, 1 function capabilities removed: fs.read"), "{}", on[0]);
    assert_eq!(on.len(), off.len(), "{on:?} {off:?}");
}

/// A call through an interface, whose method any implementation may be, keeps
/// its caller's capability as it does without the widening.
#[test]
fn lsc_fix_keeps_an_interface_callers_capability_as_without_the_widening() {
    let interface = "interface Reader:\n  fn read[fs.read](self) -> int\n\nstruct R impl Reader:\n  n: int\n\n  fn read[fs.read](self) -> int:\n    leaf()\n\nfn leaf[fs.read]() -> int:\n  1\n\nfn use[fs.read](r: Reader) -> int:\n  r.read()\n\nfn main[fs.read, log]():\n  r = R(n: 1)\n  log(use(r as Reader))\n";
    let (on_text, _, _) = run_fix("interface-on", interface, None, None);
    let (off_text, _, _) = run_fix("interface-off", interface, None, Some("off"));
    assert_eq!(on_text, off_text);
    assert!(on_text.contains("fn use[fs.read]("), "{on_text}");
    assert!(on_text.contains("fn leaf() "), "{on_text}");
}

/// A call inside a closure counts as a call of the function it is written in,
/// so it widens like any other call of that function: the chain goes in one
/// round, and the file is the one the switch off writes in more.
#[test]
fn lsc_fix_widens_through_a_call_in_a_closure() {
    let closure = "fn leaf[fs.read]() -> int:\n  1\n\nfn mid[fs.read]() -> int:\n  xs = [1, 2].map(x => leaf())\n  xs.length()\n\nfn top[fs.read]() -> int:\n  mid()\n\nfn main[fs.read, log]():\n  log(top())\n";
    let (on_text, _, on) = run_fix("closure-on", closure, None, None);
    let (off_text, _, off) = run_fix("closure-off", closure, None, Some("off"));
    assert_eq!(on_text, off_text);
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(off.len() > on.len(), "{off:?}");
}

/// A widening that is wrong (`LSC_FIX_TRANSITIVE_DROP_TEST=trust-callers`
/// takes `fs.read` from `top` and `main`, whose callee `mid` still uses it)
/// leaves a program that does not check: the round is made again with its own
/// removals alone, says so on its line, and the file is the one the switch
/// off writes.
#[test]
fn lsc_fix_redoes_a_round_whose_widened_removals_do_not_check() {
    let source = "fn leaf[fs.read]() -> int:\n  1\n\nfn mid[fs.read]() -> int:\n  n <= fs.readText(\"x.txt\") catch\n    \"\"\n  if n.length() > 0:\n    leaf()\n  else:\n    0\n\nfn top[fs.read]() -> int:\n  mid()\n\nfn main[fs.read, log]():\n  log(top())\n";
    let (wrong, _, lines) = run_fix_testing("redo-on", source, None, None, Some("trust-callers"));
    let (off, _, _) = run_fix("redo-off", source, None, Some("off"));
    assert_eq!(wrong, off);
    assert!(wrong.contains("fn mid[fs.read]() "), "{wrong}");
    assert!(
        lines[0]
            .contains(", 1 edits, 1 function capabilities removed: fs.read (the widened removals did not go"),
        "{lines:?}"
    );
}

/// The accepted own-folder candidate publishes its actual drop-round timings,
/// including checks reused inside that same pass, without a replay or duplicates.
#[test]
fn lsc_fix_own_folder_keeps_drop_round_timings_without_replaying() {
    let (reused, reused_checks, on) = chain_checks_at("folder-reuse-on", None, true);
    let (again, again_checks, off) = chain_checks_at("folder-reuse-off", Some("off"), true);
    assert_eq!(reused, again);
    assert!(!reused.contains("fs.read"), "{reused}");
    assert!(reused_checks + 2 <= again_checks, "reused {reused_checks} checks, off {again_checks}");
    assert!(on.len() >= 3, "{on:?}");
    assert!(on[0].contains(": reread and check "), "{}", on[0]);
    assert!(on[1..].iter().all(|l| l.contains(": check reused, ")), "{on:?}");
    assert!(on.last().unwrap().contains(", 0 edits, "), "{on:?}");
    assert_eq!(on.iter().filter(|l| l.starts_with("lsc fix: timing: drop round 1:")).count(), 1);
    assert_eq!(on.len(), off.len(), "{on:?} {off:?}");
    assert!(off.iter().all(|l| l.contains(": reread and check ")), "{off:?}");
}

/// An accepted candidate refused at the stopped writer gate still publishes its
/// skipped targets, progress and measured timings once, without a fallback pass.
#[test]
fn lsc_fix_own_folder_stopped_gate_keeps_candidate_output() {
    let dir = workspace("progress-stopped-gate");
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let main = "fn leaf() -> int:\n  clock.monoMs()\n\nfn mid() -> int:\n  leaf()\n\nfn top() -> int:\n  mid()\n\nfn main():\n  print(top())\n";
    let target = "fn untouched():\n  pass\n";
    std::fs::write(dir.join("app/main.lsc"), main).unwrap();
    std::fs::write(dir.join("app/other.node.lsc"), target).unwrap();
    std::fs::write(dir.join("write-gate"), "stopped\n").unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "app/"])
        .env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"))
        .env("LSC_FIX_WRITE_GATE", dir.join("write-gate"))
        .env("LSC_FIX_TIMINGS", "on")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains("the build that started this fix stopped it at its limit; wrote no sources"),
        "{said}"
    );
    assert_eq!(said.matches("lsc fix: skipped `app/other.node.lsc`").count(), 1, "{said}");
    assert_eq!(said.matches("lsc fix: timing: load:").count(), 1, "{said}");
    assert!(said.contains("lsc fix: round "), "{said}");
    assert!(said.contains("lsc fix: timing: root: pass: checks:"), "{said}");
    let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap();
    assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
    assert_eq!(std::fs::read_to_string(dir.join("app/other.node.lsc")).unwrap(), target);
    assert!(!dir.join("app/.lightscript/fix.log").exists(), "{said}");
}

/// The accepted folder candidate retains ordinary progress and skipped-target
/// ordering, even without opt-in timings; check mode supplies the non-reused
/// pass's same round sequence without publishing speculative planning chatter.
#[test]
fn lsc_fix_own_folder_keeps_progress_before_write_details() {
    let mut reference = Vec::new();
    for (name, check, timed) in
        [("progress-check", true, false), ("progress-plain", false, false), ("progress-timed", false, true)]
    {
        let dir = workspace(name);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/main.lsc"), "fn leaf() -> int:\n  clock.monoMs()\n\nfn mid() -> int:\n  leaf()\n\nfn top() -> int:\n  mid()\n\nfn main():\n  print(top())\n").unwrap();
        std::fs::write(dir.join("app/other.node.lsc"), "fn untouched():\n  pass\n").unwrap();
        let mut command = Command::new(lsc_test_compiler::path());
        command
            .current_dir(&dir)
            .arg("fix")
            .env("LSC_FIX_ATTEMPT_REPORT", dir.join("attempt.json"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_CHECK_CACHE", "off");
        if check {
            command.arg("--check");
        }
        command.arg("app/");
        if timed {
            command.env("LSC_FIX_TIMINGS", "on");
        } else {
            command.env_remove("LSC_FIX_TIMINGS");
        }
        let out = command.output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.success(), !check, "{said}");
        let progress: Vec<String> =
            said.lines().filter(|l| l.starts_with("lsc fix: round ")).map(String::from).collect();
        assert!(!progress.is_empty(), "{said}");
        if check {
            reference = progress.clone();
        } else {
            assert_eq!(progress, reference, "{said}");
            let report = std::fs::read_to_string(dir.join("attempt.json")).unwrap();
            assert!(report.contains("\"ordinary_runs\":\"1\""), "{report}: {said}");
        }
        let skipped: Vec<usize> =
            said.match_indices("lsc fix: skipped `app/other.node.lsc`").map(|(at, _)| at).collect();
        assert_eq!(skipped.len(), 1, "{said}");
        let first_round = said.find("lsc fix: round ").unwrap();
        assert!(skipped[0] < first_round, "{said}");
        let last_round = said.rfind("lsc fix: round ").unwrap();
        let detail = said
            .find(if check { "app/main.lsc: would fix" } else { "app/main.lsc: fixed" })
            .unwrap_or_else(|| panic!("no write detail: {said}"));
        assert!(last_round < detail, "{said}");
    }
}

fn chain_checks_at(name: &str, reuse: Option<&str>, folder: bool) -> (String, u64, Vec<String>) {
    run_fix_at(name, CHAIN, reuse, Some("off"), None, folder)
}

/// A reused folder candidate also keeps the widened round's completed timing line.
#[test]
fn lsc_fix_own_folder_keeps_transitive_drop_timings_without_replaying() {
    let (widened, _, on) = run_fix_at("folder-transitive-on", CHAIN, None, None, None, true);
    let (narrow, _, off) = chain_checks_at("folder-transitive-off", None, true);
    assert_eq!(widened, narrow);
    assert_eq!(on.len(), 2, "{on:?}");
    assert!(on[0].contains(", 4 edits, 4 function capabilities removed: fs.read"), "{on:?}");
    assert!(on[1].contains(", 0 edits, "), "{on:?}");
    assert!(off.len() > on.len(), "{on:?} {off:?}");
}

/// `lsc fix` of `entry` in a folder holding `files` (programs of dead
/// `json.JsonError` tests), with `LSC_FIX_BATCH_DEAD_TEST` set to `batch` (or
/// unset): whether it succeeded, each file as written, the numbers of the
/// rounds that edited (`timing: round N: ... rule dead-type-test`) and the
/// stderr that is not a timing or round line (the summary's rules and place
/// counts, the notes and the last line), then the lines of the edit log
/// (`.lightscript/fix.log`, each edit's rule by file and line) as `log: ...`,
/// which the switch must not change.
fn dead_test_run(
    name: &str,
    files: &[(&str, String)],
    entry: &str,
    batch: Option<&str>,
) -> (bool, Vec<String>, Vec<String>, Vec<String>) {
    let dir = workspace(name);
    for (path, text) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(&dir)
        .args(["fix", entry])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env_remove("LSC_FIX_LOG")
        .env("LSC_FIX_TIMINGS", "on");
    match batch {
        Some(value) => command.env("LSC_FIX_BATCH_DEAD_TEST", value),
        None => command.env_remove("LSC_FIX_BATCH_DEAD_TEST"),
    };
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    let rounds = said
        .lines()
        .filter(|l| l.starts_with("lsc fix: timing: round ") && l.contains(", rule dead-type-test, "))
        .map(|l| l["lsc fix: timing: round ".len()..].split(':').next().unwrap().to_string())
        .collect();
    let written = files.iter().map(|(path, _)| std::fs::read_to_string(dir.join(path)).unwrap()).collect();
    let mut rest: Vec<String> = said
        .lines()
        .filter(|l| !l.starts_with("lsc fix: timing:") && !l.starts_with("lsc fix: round "))
        .map(|l| l.replace(dir.to_str().unwrap(), "DIR"))
        .collect();
    // The edit log, where each edit's rule is named by file and line: the
    // terminal gets only the summary, so the log is read as well.
    let log = said
        .lines()
        .find_map(|l| l.strip_prefix("lsc fix: made ")?.split(" each edit is in ").nth(1))
        .map(|p| std::fs::read_to_string(dir.join(p)).unwrap())
        .unwrap_or_else(|| panic!("a fix that edits names its log: {said}"));
    rest.extend(log.lines().map(|l| format!("log: {}", l.replace(dir.to_str().unwrap(), "DIR"))));
    (out.status.success(), written, rounds, rest)
}

/// `dead_test_run` of one file, `main.lsc`: `body` after the imports and `P`.
fn dead_test_rounds(name: &str, body: &str, batch: Option<&str>) -> (bool, String, Vec<String>, Vec<String>) {
    let main = format!("import lsc/json\n\nstruct P:\n  x: int\n\n{body}");
    let (ok, written, rounds, rest) = dead_test_run(name, &[("main.lsc", main)], "main.lsc", batch);
    (ok, written.concat(), rounds, rest)
}

const DEAD_ONE: &str =
    "fn one() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is json.JsonError:\n    return \"e\"\n  t\n\n";
const DEAD_TWO: &str = "fn two() -> str:\n  a = json.encode<P>(P(x: 2))\n  if a is json.JsonError:\n    return \"e\"\n  b = json.encode<P>(P(x: 3))\n  if b is json.JsonError:\n    return \"f\"\n  a + b\n\n";
const DEAD_THREE: &str =
    "fn three() -> str:\n  c = json.encode<P>(P(x: 4))\n  if c is json.JsonError:\n    return \"e\"\n  c\n\n";

/// A round edits the lowest dead test the check reported in each function,
/// so three functions with four tests take two rounds, not four, and the
/// file written is the one the switch off writes.
#[test]
fn lsc_fix_edits_dead_tests_of_different_functions_in_one_round() {
    let main = "fn main[log]():\n  log(one() + two() + three())\n";
    let body = format!("{DEAD_ONE}{DEAD_TWO}{DEAD_THREE}{main}");
    let (_, batched, on, on_said) = dead_test_rounds("batch-on", &body, None);
    let (_, single, off, off_said) = dead_test_rounds("batch-off", &body, Some("off"));
    assert_eq!(on_said, off_said);
    assert_eq!(batched, single);
    assert!(!batched.contains("JsonError"), "{batched}");
    assert_eq!(off, ["1", "2", "3", "4"], "one test a round with the switch off");
    assert_eq!(
        on,
        ["1", "2"],
        "one round for the lowest test of each function, one for the test left in `two`"
    );
}

/// Tests that interact, two in one function, stay in separate rounds as
/// before: the switch changes neither the rounds nor the file.
#[test]
fn lsc_fix_keeps_dead_tests_of_one_function_in_separate_rounds() {
    let main = "fn main[log]():\n  log(two())\n";
    let body = format!("{DEAD_TWO}{main}");
    let (_, batched, on, on_said) = dead_test_rounds("same-fn-on", &body, None);
    let (_, single, off, off_said) = dead_test_rounds("same-fn-off", &body, Some("off"));
    assert_eq!(on_said, off_said);
    assert_eq!(batched, single);
    assert_eq!(on, ["1", "2"]);
    assert_eq!(on, off);
}

/// A dead test `lsc fix` leaves (an `else` after it) is the lowest site of
/// the file and of its function: it takes neither its own function's other
/// sites nor the other functions' out of the round, and the round does not
/// fall back to one edit a round. The file written is the switch off's.
#[test]
fn lsc_fix_batches_past_a_dead_test_it_leaves() {
    let left = "fn left() -> str:\n  t = json.encode<P>(P(x: 5))\n  if t is json.JsonError:\n    return \"e\"\n  else:\n    return t\n\n";
    let main = "fn main[log]():\n  log(one() + two() + three() + left())\n";
    let body = format!("{DEAD_ONE}{DEAD_TWO}{DEAD_THREE}{left}{main}");
    let (ok_on, batched, on, on_said) = dead_test_rounds("left-on", &body, None);
    let (ok_off, single, off, off_said) = dead_test_rounds("left-off", &body, Some("off"));
    assert_eq!(on_said, off_said);
    assert_eq!(batched, single);
    assert_eq!(ok_on, ok_off);
    assert!(batched.contains("else:"), "{batched}");
    assert_eq!(off, ["1", "2", "3", "4"], "one test a round with the switch off");
    assert_eq!(on, ["1", "2"], "the test left is no round of its own, and does not end the batch");
}

/// A function whose lowest dead test is one `lsc fix` leaves still has its
/// editable test above it edited in the round of the other functions'.
#[test]
fn lsc_fix_edits_the_dead_test_above_one_it_leaves_in_the_same_function() {
    let mixed = "fn mixed() -> str:\n  a = json.encode<P>(P(x: 6))\n  if a is json.JsonError:\n    return \"e\"\n  b = json.encode<P>(P(x: 7))\n  if b is json.JsonError:\n    return \"f\"\n  else:\n    return b\n\n";
    let main = "fn main[log]():\n  log(one() + mixed() + three())\n";
    let body = format!("{DEAD_ONE}{mixed}{DEAD_THREE}{main}");
    let (_, batched, on, on_said) = dead_test_rounds("mixed-on", &body, None);
    let (_, single, off, off_said) = dead_test_rounds("mixed-off", &body, Some("off"));
    assert_eq!(on_said, off_said);
    assert_eq!(batched, single);
    assert_eq!(off, ["1", "2", "3"], "one test a round with the switch off");
    assert_eq!(on, ["1"], "one test of each of three functions in one round");
}

/// Dead tests in the six files of a program, five of a package and the
/// root's, each function with two: the first round edits the lowest test of
/// each (cutting each file back by its own line count and moving where the
/// later files start), the second the tests left, which sit a few lines into
/// files that start after several edits. The files written, the rest of stderr
/// and the edit log, which names the rule at each edit by file and line, are
/// the switch off's in twelve rounds.
#[test]
fn lsc_fix_edits_dead_tests_of_several_files_in_one_round() {
    let pair = |name: &str, n: i32| {
        format!(
            "pub fn {name}() -> str:\n  a = json.encode<P>(P(x: {n}))\n  if a is json.JsonError:\n    return \"e\"\n  b = json.encode<P>(P(x: {n}))\n  if b is json.JsonError:\n    return \"f\"\n  a + b\n"
        )
    };
    let mut files = vec![
        (
            "app/main.lsc".to_string(),
            "import items\nimport lsc/json\n\nstruct R:\n  x: int\n\nfn root() -> str:\n  a = json.encode<R>(R(x: 9))\n  if a is json.JsonError:\n    return \"e\"\n  b = json.encode<R>(R(x: 9))\n  if b is json.JsonError:\n    return \"f\"\n  a + b\n\nfn main[log]():\n  log(items.f0() + items.f1() + items.f2() + items.f3() + items.f4() + root())\n".to_string(),
        ),
        (
            "app/items/a0.lsc".to_string(),
            format!("import lsc/json\n\npub struct P:\n  x: int\n\n{}", pair("f0", 0)),
        ),
    ];
    for k in 1..5 {
        files.push((
            format!("app/items/a{k}.lsc"),
            format!("import lsc/json\n\n{}", pair(&format!("f{k}"), k)),
        ));
    }
    let files: Vec<(&str, String)> = files.iter().map(|(p, t)| (p.as_str(), t.clone())).collect();
    let (ok_on, on_files, on, on_said) = dead_test_run("files-on", &files, "app/", None);
    let (ok_off, off_files, off, off_said) = dead_test_run("files-off", &files, "app/", Some("off"));
    assert_eq!(on_said, off_said);
    assert_eq!(on_files, off_files);
    assert!(ok_on && ok_off);
    assert!(on_files.iter().all(|f| !f.contains("JsonError")), "{on_files:?}");
    assert_eq!(off.len(), 12, "{off:?}");
    assert_eq!(on, ["1", "2"], "one test of each of the six functions in a round, then the six left");
}

/// Multi-round root edits (`held-capability`, `missing-waits`, `main-signature`)
/// in a multi-module program incrementally relink in `fxReread` (`(patched)`),
/// verify bit-for-bit identical against full links under `LSC_LINK_PATCH=verify`,
/// and match `LSC_LINK_PATCH=off` byte-for-byte.
#[test]
fn lsc_fix_reread_incrementally_relinks_root_edits_and_matches_verify() {
    let run_mode = |name: &str, mode: Option<&str>| -> (String, String) {
        let dir = workspace(name);
        std::fs::create_dir_all(dir.join("app/items")).unwrap();
        std::fs::write(
            dir.join("app/main.lsc"),
            "import items\n\nfn parseNum(s: str) -> int:\n  int.parse(s)!\n\nfn main():\n  n = parseNum(\"42\") catch 0\n  print(items.both(n) > 0)\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("app/items/item.lsc"),
            "pub struct Opt:\n  step: int = 1\n\npub fn both[clock, log](n: int, step: int = 1) -> int:\n  log.error(\"x\")\n  await clock.sleepMs(0)\n  clock.monoMs().add(n, saturate).add(step, saturate)\n",
        )
        .unwrap();
        let mut command = Command::new(lsc_test_compiler::path());
        command
            .current_dir(&dir)
            .args(["fix", "--errors-only", "--root-only", "app/"])
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_CHECK_CACHE", "off")
            .env("LSC_FIX_TIMINGS", "on");
        match mode {
            Some(v) => command.env("LSC_LINK_PATCH", v),
            None => command.env_remove("LSC_LINK_PATCH"),
        };
        let out = command.output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(out.status.success(), "{mode:?}:\n{said}");
        let main = std::fs::read_to_string(dir.join("app/main.lsc")).unwrap();
        (main, said)
    };
    let (on_main, on_said) = run_mode("reread-patch-on", None);
    let (verify_main, verify_said) = run_mode("reread-patch-verify", Some("verify"));
    let (off_main, off_said) = run_mode("reread-patch-off", Some("off"));
    assert_eq!(on_main, off_main);
    assert_eq!(verify_main, off_main);
    assert!(on_main.contains("fn parseNum(s: str) -> int | ParseError:"), "{on_main}");
    assert!(on_main.contains("fn main[clock, log]():"), "{on_main}");
    let on_rereads: Vec<&str> =
        on_said.lines().filter(|l| l.starts_with("lsc fix: timing: reread: ")).collect();
    let verify_rereads: Vec<&str> =
        verify_said.lines().filter(|l| l.starts_with("lsc fix: timing: reread: ")).collect();
    let off_rereads: Vec<&str> =
        off_said.lines().filter(|l| l.starts_with("lsc fix: timing: reread: ")).collect();
    assert!(on_rereads.len() >= 3, "{on_said}");
    assert!(
        on_rereads.iter().all(|l| l.contains(" (patched), ")),
        "expected every root reread to patch:\n{on_said}"
    );
    assert!(
        verify_rereads.iter().all(|l| l.contains(" (patched), ")),
        "expected verify mode to patch and match full link:\n{verify_said}"
    );
    assert!(
        off_rereads.iter().all(|l| l.contains(" (full), ")),
        "expected LSC_LINK_PATCH=off to run full links:\n{off_said}"
    );
}

/// When a root edit changes the root module's line count (`needless-catch`
/// drops a line, moving later modules' `first_line`), `fxReread` cleanly falls
/// back to a full link and matches `LSC_LINK_PATCH=off` byte-for-byte.
#[test]
fn lsc_fix_reread_falls_back_cleanly_when_root_line_count_shifts() {
    let run_mode = |name: &str, mode: &str| -> (String, String) {
        let dir = workspace(name);
        std::fs::create_dir_all(dir.join("app/items")).unwrap();
        std::fs::write(
            dir.join("app/main.lsc"),
            "import items\nimport lsc/json\n\nstruct R:\n  x: int\n\nfn main():\n  s = json.encode<R>(\n    R(x: items.one())\n  ) catch\n  \"\"\n  print(s)\n",
        )
        .unwrap();
        std::fs::write(dir.join("app/items/item.lsc"), "pub fn one(n: int = 1) -> int:\n  n\n").unwrap();
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["fix", "app/"])
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_CHECK_CACHE", "off")
            .env("LSC_FIX_TIMINGS", "on")
            .env("LSC_LINK_PATCH", mode)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(out.status.success(), "{mode}:\n{said}");
        let main = std::fs::read_to_string(dir.join("app/main.lsc")).unwrap();
        (main, said)
    };
    let (verify_main, verify_said) = run_mode("reread-shift-verify", "verify");
    let (off_main, _) = run_mode("reread-shift-off", "off");
    assert_eq!(verify_main, off_main);
    let rereads: Vec<&str> =
        verify_said.lines().filter(|l| l.starts_with("lsc fix: timing: reread: ")).collect();
    assert!(!rereads.is_empty(), "{verify_said}");
    assert!(
        rereads.iter().any(|l| l.contains(" (full: unit 1's place changed), ")),
        "expected line-shift fallback:\n{verify_said}"
    );
}
