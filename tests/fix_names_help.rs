//! Where the help under a missing `!` on an error value or a `let`
//! reassigned without `now` says "`lsc fix <file>` makes this edit"
//! (compiler/lsc2/typer_fix_names.lsc), `lsc fix` makes it: for each
//! tests/help program of those errors whose help lines say so, `lsc fix`
//! names `missing-bang` or `reassign-now` and the program then checks
//! clean. A build outside CI runs the fix where this line is
//! (tests/fix_on_build.rs), so the line must never promise an edit the
//! rule refuses (the language lead, Nov 24 2026).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::Path;
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn each_help_that_names_lsc_fix_for_these_errors_is_kept() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help");
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    let (mut seen, mut failures) = (0, Vec::new());
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".lsc") || name.ends_with(".fixed.lsc") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        if !source.lines().any(|l| l == "// help: `lsc fix <file>` makes this edit") {
            continue;
        }
        // `missing-bang` writes `!` for any error a method's receiver may
        // be (compiler/lsc2/fix_missing_bang.lsc, case 1), as
        // `flags.FlagError`, so its line is the error's, whichever.
        let rule = if source.lines().any(|l| l.starts_with("// help: the value may be the error `")) {
            "missing-bang"
        } else if source.lines().any(|l| l.starts_with("// error: ") && l.ends_with("` to reassign it")) {
            "reassign-now"
        } else {
            continue;
        };
        seen += 1;
        let work = std::env::temp_dir().join(format!("lsc-fix-names-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("main.lsc"), &source).unwrap();
        let fix = Command::new(lsc_test_compiler::path())
            .current_dir(&work)
            .args(["fix", "main.lsc"])
            .output()
            .unwrap();
        let check = Command::new(lsc_test_compiler::path())
            .current_dir(&work)
            .args(["check", "--dev", "main.lsc"])
            .output()
            .unwrap();
        if !text(&fix.stderr).contains(&format!("lsc fix: {rule} at")) || !check.status.success() {
            failures.push(format!(
                "{name}: fix said\n{}{}\ncheck said\n{}{}\nfixed:\n{}",
                text(&fix.stdout),
                text(&fix.stderr),
                text(&check.stdout),
                text(&check.stderr),
                std::fs::read_to_string(work.join("main.lsc")).unwrap_or_default()
            ));
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    assert!(seen >= 4, "only {seen} programs whose help names `lsc fix` for these errors");
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
