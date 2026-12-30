//! Every edit line `lsc fix` writes to .lightscript/fix.log names the rule
//! that wrote it, a rule's further lines from its one place included: the
//! other quotes `single-quote-strings` rewrites, the uses `keyword-names`
//! renames, the `(` and `)` `operator-parens` writes on the expression's
//! first and last lines, a value `tuple-parens` closes on a later line, the `,`
//! `item-comma` ends the line above with, and the capabilities never used
//! that the fix drops with the waits they made needless, `unused-capability`
//! (the maintainers, on release
//! bd21c7f7's replay: a reader greps the log by tag). The programs are the
//! help fixtures of those rules (tests/help/), and one inline program for
//! `tuple-parens`; the lines are fix.log's, or stderr's where LSC_FIX_LOG is
//! off.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The fix.log edit lines (`main.lsc:N: ...`) of `lsc fix` on a copy of
/// tests/help/`name`.lsc.
fn edit_lines(name: &str) -> Vec<String> {
    let source = std::fs::read_to_string(repo().join("tests/help").join(format!("{name}.lsc"))).unwrap();
    edit_lines_of(name, &source)
}

/// The fix.log edit lines of `lsc fix` on `source` as main.lsc; `lsc fix`
/// must succeed.
fn edit_lines_of(name: &str, source: &str) -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-log-every-line")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let fix = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap();
    assert!(fix.status.success(), "{name}: lsc fix failed:\n{}", String::from_utf8_lossy(&fix.stderr));
    // Where LSC_FIX_LOG is off (as under CI), `lsc fix` prints the same
    // lines on stderr in place of the log.
    let mut log = read(&dir.join(".lightscript/fix.log"));
    if log.is_empty() {
        log = String::from_utf8_lossy(&fix.stderr).into_owned();
    }
    log.lines().filter(|l| l.starts_with("main.lsc:") && l.contains(": `")).map(str::to_string).collect()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn every_edit_line_names_its_rule() {
    let cases = [
        ("single-quote-many-lines", "single-quote-strings", 7),
        ("single-quote-mixed", "single-quote-strings", 1),
        ("single-quote-lines", "single-quote-strings", 1),
        ("keyword-name", "keyword-names", 2),
        ("indent-operator-line", "operator-parens", 2),
        ("indent-plus-line", "operator-parens", 2),
        ("item-line-index", "item-comma", 1),
        ("item-line-long", "item-comma", 1),
        ("capability-chain-covers", "unused-capability", 8),
    ];
    for (name, rule, at_least) in cases {
        let lines = edit_lines(name);
        let tagged: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains(&format!("[{rule}")) || l.contains(&format!(", {rule}")))
            .collect();
        assert!(
            tagged.len() >= at_least,
            "{name}: {} lines name {rule}, want {at_least}:\n{}",
            tagged.len(),
            lines.join("\n")
        );
        for line in &lines {
            assert!(line.ends_with(']'), "{name}: an edit line names no rule: {line}\n{}", lines.join("\n"));
        }
    }
}

/// `tuple-parens` with a value that goes on to a second line: its `)` is
/// on that line, which names the rule too.
#[test]
fn a_tuple_value_over_two_lines_names_its_rule_on_both() {
    let source = "fn main():\n  t = \"x\"\n  head, rest = t + \"y\",\n    t + \"z\"\n  print(head + rest)\n";
    let lines = edit_lines_of("tuple-two-lines", source);
    assert_eq!(lines.len(), 2, "{}", lines.join("\n"));
    for line in &lines {
        assert!(line.ends_with("[tuple-parens]"), "{line}\n{}", lines.join("\n"));
    }
}

/// The head line (`main.lsc:N:`) of each block edit, the lines a rule adds
/// or drops, in fix.log; `lsc fix` must succeed.
fn block_heads_of(name: &str, source: &str) -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-log-every-line")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let fix = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "main.lsc"])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap();
    assert!(fix.status.success(), "{name}: lsc fix failed:\n{}", String::from_utf8_lossy(&fix.stderr));
    let mut log = read(&dir.join(".lightscript/fix.log"));
    if log.is_empty() {
        log = String::from_utf8_lossy(&fix.stderr).into_owned();
    }
    let lines: Vec<&str> = log.lines().collect();
    let mut heads = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let next = lines.get(i + 1).copied().unwrap_or("");
        if l.starts_with("main.lsc:") && (next.starts_with("  +") || next.starts_with("  -")) {
            heads.push(l.to_string());
        }
    }
    heads
}

/// `missing-import` fires at the module's first use but writes the import
/// at the top, and `no-module-imports` drops an import and the blank line
/// after it: each block they write names the rule (a tuning replay
/// reads the log by tag; these were untagged on release b7beb767).
#[test]
fn the_import_rules_name_themselves_on_their_blocks() {
    let cases = [
        ("missing-import-top", "fn main():\n  x = json.parse(\"{}\")\n  print(x)\n", "missing-import"),
        (
            "missing-import-among",
            "import lsc/flags\n\nfn main():\n  x = json.parse(\"{}\")\n  print(x)\n",
            "missing-import",
        ),
        ("no-module-import", "import lsc/zorkle\n\nfn main():\n  print(1)\n", "no-module-imports"),
    ];
    for (name, source, rule) in cases {
        let heads = block_heads_of(name, source);
        assert!(!heads.is_empty(), "{name}: no block edit in the log");
        for head in &heads {
            assert!(
                head.contains(&format!("[{rule}")) || head.contains(&format!(", {rule}")),
                "{name}: a block names no {rule}: {head}\n{}",
                heads.join("\n")
            );
        }
    }
}
