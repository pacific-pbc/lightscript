//! The help under an `int | null` position from `indexOf` or
//! `lastIndexOf` used where an `int` goes (compiler/lsc2/typer_positions.lsc)
//! names code to write. tests/help_lines.rs checks that `lsc check` prints
//! each `tests/help/position-*.lsc` program's help lines exactly, and
//! builds and runs its `.fixed.lsc` twin. This test ties the two, so the
//! help names only code that compiles (Nov 24 2026):
//! - "write `W` in place of `O`": the twin is the program with the first
//!   `O` written `W`, and nothing else changed, so the rest of the line
//!   (an `if`, a `while`, an `and`) stays;
//! - "write `L` and, in it, `M`": each of `L` and `M` is a line of the
//!   twin exactly as written.
//!
//! A position used another way, or one a `now` may change, gets no such
//! line, which help_lines checks, as its help lines are exact.

use std::path::Path;

/// The code lines, without the comment lines the fixtures open with.
fn code(text: &str) -> Vec<String> {
    text.lines().filter(|l| !l.starts_with("//")).map(str::to_string).collect()
}

/// The span after `marker` in `line`, up to the next backtick.
fn span_after(line: &str, marker: &str) -> Option<String> {
    let (_, rest) = line.split_once(marker)?;
    let (span, _) = rest.split_once('`')?;
    Some(span.to_string())
}

#[test]
fn each_position_help_names_code_its_built_twin_holds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help");
    let (mut replaced, mut lines, mut without) = (0, 0, 0);
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("position-") || name.ends_with(".fixed.lsc") || !name.ends_with(".lsc") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let fixed = std::fs::read_to_string(path.with_extension("fixed.lsc")).unwrap();
        let help: Vec<&str> = source.lines().filter(|l| l.contains(" write `")).collect();
        let Some(line) = help.first() else {
            without += 1;
            continue;
        };
        if let Some(old) = span_after(line, "` in place of `") {
            replaced += 1;
            let new = span_after(line, " write `").unwrap();
            let mut want = code(&source);
            let at = want
                .iter()
                .position(|l| l.contains(&old))
                .unwrap_or_else(|| panic!("{name}: no line holds `{old}`"));
            want[at] = want[at].replacen(&old, &new, 1);
            assert_eq!(
                code(&fixed),
                want,
                "{name}: the twin is not the program with `{old}` written `{new}`"
            );
        } else {
            lines += 1;
            for marker in [" write `", " in it, `"] {
                if let Some(span) = span_after(line, marker) {
                    assert!(
                        fixed.lines().any(|l| l.trim() == span),
                        "{name}: the twin holds no line `{span}`:\n{fixed}"
                    );
                }
            }
        }
    }
    assert!(replaced >= 5, "only {replaced} position programs with an in-place help in {}", dir.display());
    assert!(lines >= 1, "no position program with a named line in {}", dir.display());
    assert!(without >= 3, "only {without} position programs with no named code in {}", dir.display());
}
