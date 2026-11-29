//! The VS Code extension in editors/vscode stays in step with the
//! language (editors/README.md):
//!
//! 1. Its JSON files parse (with node, which the node-target tests need
//!    anyway).
//! 2. Every wait and the `!` bubble share one scope, so an editor gives
//!    them one color: `<=` in a binding, `<:=`, `await`, `.await`,
//!    `.then`, `task f()` and `r!` (a design review, Sep 27 2026).
//!
//! Its check that the grammar names every keyword read them from the Rust
//! lsc's src/lexer.rs and went with its sources.

use std::path::Path;
use std::process::Command;

const GRAMMAR: &str = include_str!("../editors/vscode/syntaxes/lightscript.tmLanguage.json");
const WAIT: &str = "keyword.control.wait.lightscript";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_extension_files_are_json() {
    let dir = root().join("editors/vscode");
    for file in ["package.json", "language-configuration.json", "syntaxes/lightscript.tmLanguage.json"] {
        let path = dir.join(file);
        let out = Command::new("node")
            .arg("-e")
            .arg("JSON.parse(require('fs').readFileSync(process.argv[1], 'utf8'))")
            .arg(&path)
            .output()
            .expect("node runs");
        assert!(out.status.success(), "{}: {}", path.display(), String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn every_wait_and_the_bubble_share_one_scope() {
    let wait_rules: Vec<&str> = {
        // Each rule is a `"match"` line near a line that names WAIT: the
        // rule's own "name", or a capture's.
        let lines: Vec<&str> = GRAMMAR.lines().collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(pattern) = line.trim().strip_prefix("\"match\": \"") {
                let rule = lines[i.saturating_sub(1)..(i + 12).min(lines.len())].join("\n");
                let rule = rule.split("\"match\"").take(2).collect::<Vec<_>>().join("\"match\"");
                if rule.contains(WAIT) {
                    out.push(pattern);
                }
            }
        }
        out
    };
    // The spelling each wait or bubble form's pattern holds.
    for form in ["(<=)", "^\\\\s*(<=)", "<:=", "(await|then)", "\\\\bawait\\\\b", "\\\\btask\\\\b", "!(?!=)"]
    {
        assert!(
            wait_rules.iter().any(|p| p.contains(form)),
            "no rule with the scope {WAIT} matches {form}: {wait_rules:#?}"
        );
    }
    // No other scope for them: the comparison `<=` is the operators rule's,
    // and nothing else names a wait scope of its own.
    assert!(
        !GRAMMAR.contains("keyword.control.bubble"),
        "the `!` bubble takes {WAIT}, one color with the waits"
    );
    assert!(!GRAMMAR.contains("keyword.operator.wait"), "a wait takes {WAIT}, not an operator's color");
}
