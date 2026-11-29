//! The help under an `x = v`, plain or after `let`, `mut` or `let mut`,
//! whose `x` is a `for` loop's variable, a parameter or a `:=` name (compiler/lsc2/typer_scope.lsc, `rebindError`)
//! names a line that gives the new value a new name. tests/help_lines.rs
//! checks that `lsc check` prints each `tests/help/rebind-*.lsc` program's
//! help lines exactly, and builds and runs its `.fixed.lsc` twin. This
//! test ties the two: the twin holds the help's line exactly as written,
//! in place of the statement the error is at, so the line the help names
//! is one that compiles (Nov 24 2026). A program whose
//! statement is no line of its own has no `write` line; help_lines checks
//! that, as its help lines are exact.

use std::path::Path;

/// The line in `// help: write `X` here, and ...`, or None.
fn example(source: &str) -> Option<String> {
    source.lines().find_map(|l| {
        let rest = l.strip_prefix("// help: write `")?;
        let (line, _) = rest.split_once("` here, and `")?;
        Some(line.to_string())
    })
}

#[test]
fn each_rebind_help_names_a_line_its_built_twin_holds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help");
    let (mut seen, mut without) = (0, 0);
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("rebind-") || name.ends_with(".fixed.lsc") || !name.ends_with(".lsc") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let Some(line) = example(&source) else {
            without += 1;
            continue;
        };
        seen += 1;
        let fixed = std::fs::read_to_string(path.with_extension("fixed.lsc")).unwrap();
        let code = |text: &str| -> Vec<String> {
            text.lines().filter(|l| !l.starts_with("//")).map(str::to_string).collect()
        };
        let (before, after) = (code(&source), code(&fixed));
        assert_eq!(before.len(), after.len(), "{name}: the twin's code has another number of lines");
        // The first line that differs is the error's statement, which the
        // twin replaces with the help's line, at the same indent; the uses
        // after it differ too.
        let at = before
            .iter()
            .zip(&after)
            .position(|(b, a)| b != a)
            .unwrap_or_else(|| panic!("{name}: the twin changes nothing"));
        let indent = &before[at][..before[at].len() - before[at].trim_start().len()];
        assert_eq!(after[at], format!("{indent}{line}"), "{name}: the twin's line is not the help's");
    }
    assert!(seen >= 3, "only {seen} rebind programs with a `write` line in {}", dir.display());
    assert!(without >= 2, "only {without} rebind programs without a `write` line in {}", dir.display());
}
