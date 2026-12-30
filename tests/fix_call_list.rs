//! A call whose own capability list leaves out a capability its function
//! holds, "`tick` needs `log`, which this call's capability list leaves
//! out": `lsc fix` adds it at the end of that list (compiler/lsc/
//! fix_call_list.lsc, `fxCallList`), and the error's help says so where it
//! will (typer_waits.lsc, `callListFixable`), so a failed build's own fix
//! makes it too. 160 such errors in one day of lsc's diagnostics logs
//! (one of the five most common of lsc's errors, Nov 23 to 24 2026).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_call_list")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// lsc with fix on build off, unless `fix` is `on`.
fn lsc(dir: &Path, args: &[&str], fix: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", fix)
        .env_remove("CI")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const LEAVES_OUT: &str = "which this call's capability list leaves out";
const FIX_HELP: &str = "help: `lsc fix <file>` makes this edit";

const TICK: &str = "fn tick[clock, log]():\n  await clock.sleepMs(0)\n  log(clock.nowMs().text())\n\n";
const BOX: &str = "struct Box:\n  n: int\n\n  fn send[clock, log](self, to: str) -> bool:\n    await clock.sleepMs(0)\n    log(to + clock.nowMs().text())\n    true\n\n";

/// Each case: its source, then the lines `lsc fix` leaves, after which
/// the program checks clean. The first check says `lsc fix` makes the
/// edit.
#[test]
fn lsc_fix_adds_a_capability_to_a_calls_own_list() {
    let cases: [(&str, String, &[&str]); 7] = [
        (
            "one",
            format!("{TICK}fn main[clock, log]():\n  await tick[clock]()\n"),
            &["  await tick[clock, log]()"],
        ),
        (
            "a-full-list-stays",
            format!(
                "{TICK}fn other[log]():\n  log(\"o\")\n\nfn main[clock, log]():\n  await tick[clock]()\n  other[log]()\n"
            ),
            &["  await tick[clock, log]()", "  other[log]()"],
        ),
        (
            "empty",
            format!("{TICK}fn main[clock, log]():\n  await tick[]()\n"),
            &["  await tick[clock, log]()"],
        ),
        (
            "trailing-comma",
            format!("{TICK}fn main[clock, log]():\n  await tick[clock,]()\n"),
            &["  await tick[clock, log]()"],
        ),
        (
            "method",
            format!("{BOX}fn main[clock, log]():\n  b = Box(n: 1)\n  ok <= b.send[clock](\"x\")\n  _ = ok\n"),
            &["  ok <= b.send[clock, log](\"x\")"],
        ),
        (
            "non-ascii-before",
            format!(
                "{BOX}fn main[clock, log]():\n  ok <= Box(n: \"é\".length()).send[clock](\"x\")\n  _ = ok\n"
            ),
            &["  ok <= Box(n: \"é\".length()).send[clock, log](\"x\")"],
        ),
        (
            "optional-method",
            format!(
                "{BOX}fn pick(n: int) -> Box | null:\n  if n > 0: Box(n: n) else: null\n\nfn main[clock, log]():\n  b = pick(1)\n  ok <= b?.send[clock](\"x\")\n  _ = ok\n"
            ),
            &["  ok <= b?.send[clock, log](\"x\")"],
        ),
    ];
    for (name, source, lines) in cases {
        let dir = workspace(name, &source);
        let before = lsc(&dir, &["check", "main.lsc"], "off");
        let stderr = text(&before.stderr);
        assert!(!before.status.success(), "{name}: check should fail first:\n{stderr}");
        assert!(stderr.contains(LEAVES_OUT) && stderr.contains(FIX_HELP), "{name}:\n{stderr}");
        let fix = lsc(&dir, &["fix", "main.lsc"], "off");
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(
            fix.status.success(),
            "{name}: lsc fix failed:\n{}\n{}\n{fixed}",
            text(&fix.stdout),
            text(&fix.stderr)
        );
        for line in lines {
            assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
        }
        let after = lsc(&dir, &["check", "main.lsc"], "off");
        assert!(after.status.success(), "{name}: check after fix:\n{}\n{fixed}", text(&after.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A list across lines, or one with a comment, is left as it is, and its
/// help makes no promise: the error stays.
#[test]
fn lsc_fix_leaves_a_call_list_across_lines() {
    for (name, call) in [
        ("across-lines", "  await tick[\n    clock\n  ]()\n"),
        ("comment", "  await tick[clock, // c\n  ]()\n"),
    ] {
        let source = format!("{TICK}fn main[clock, log]():\n{call}");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"], "off");
        let stderr = text(&check.stderr);
        assert!(stderr.contains(LEAVES_OUT) && !stderr.contains(FIX_HELP), "{name}:\n{stderr}");
        let _ = lsc(&dir, &["fix", "main.lsc"], "off");
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A failed `lsc check` whose only error is this one runs the fix and
/// checks again, which passes; a check that passes only after its own fix
/// exits 3 (fix_on_build.lsc), and the next check of the source as
/// written passes.
#[test]
fn a_failed_check_adds_the_capability_and_passes() {
    let source = format!("{TICK}fn main[clock, log]():\n  await tick[clock]()\n");
    let dir = workspace("on-build", &source);
    let out = lsc(&dir, &["check", "main.lsc"], "on");
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(out.status.code(), Some(3), "{}\n{fixed}", text(&out.stderr));
    assert!(text(&out.stderr).contains("call-capability-list at 1 place"), "{}", text(&out.stderr));
    assert!(fixed.contains("  await tick[clock, log]()"), "{fixed}");
    let again = lsc(&dir, &["check", "main.lsc"], "off");
    assert!(again.status.success(), "{}\n{fixed}", text(&again.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
