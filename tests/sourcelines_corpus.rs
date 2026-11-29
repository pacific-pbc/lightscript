//! The Rust twin of `lsc/sourcelines` reads the corpus that
//! lib/sourcelines/tests/main.lsc reads: the same source lines, the
//! same expected kept/blanked flags, end mode, open line and code text.

#[path = "support/code_lines.rs"]
mod code_lines;

const CORPUS: &str = include_str!("../lib/sourcelines/tests/corpus.txt");

#[test]
fn the_twin_passes_the_corpus() {
    let cases = code_lines::parse_corpus(CORPUS).unwrap();
    assert!(cases.len() >= 50, "the corpus lost its cases");
    for case in &cases {
        let name = &case.name;
        let text = case.lines.join("\n");
        let got: String = code_lines::code_lines(&text)
            .iter()
            .map(|line| if line.is_empty() { '.' } else { 'K' })
            .collect();
        assert_eq!(got, case.flags, "{name:?}: codeLines flags");
        assert_eq!(code_lines::end_mode(&text), case.mode, "{name:?}: endMode");
        let at = code_lines::open_line(&text);
        if case.mode == "code" {
            assert_eq!(at, None, "{name:?}: openLine of a source that ends in code");
        }
        if let Some(want) = case.open {
            assert_eq!(at, Some(want), "{name:?}: openLine");
        }
        if let Some(code) = &case.code {
            assert_eq!(code.len(), case.lines.len(), "{name:?}: code lines");
            assert_eq!(code_lines::code_text(&text), code.join("\n"), "{name:?}: codeText");
        }
        // Each line's entry mode is what reading the lines before it ends in.
        let modes = code_lines::entry_modes(&text);
        assert_eq!(modes.len(), case.lines.len(), "{name:?}: entryModes");
        for (k, mode) in modes.iter().enumerate().skip(1) {
            let prefix = case.lines[..k].join("\n");
            assert_eq!(*mode, code_lines::end_mode(&prefix), "{name:?}: line {} entry mode", k + 1);
        }
    }
}

/// A malformed corpus is refused, as lib/sourcelines/tests/main.lsc refuses it.
#[test]
fn the_parser_refuses_a_malformed_corpus() {
    for bad in [
        "=== a\nx\n=== b\ny\n--- K code",
        "--- K code",
        "=== a\nx\n--- K",
        "=== a\nx\n--- K code extra",
        "=== a\nx\n--- K code\nstray",
        "=== a\nx\n--- K code\nopen x",
        "=== a\nx",
    ] {
        assert!(code_lines::parse_corpus(bad).is_err(), "took {bad:?}");
    }
    let ok = code_lines::parse_corpus(
        "# header\n=== a\nx\n--- K code\nopen 1\n| x\n\n# note\n=== b\ny\n--- K code",
    )
    .unwrap();
    assert_eq!(ok.len(), 2);
    assert_eq!(ok[0].open, Some(1));
    assert_eq!(ok[0].code, Some(vec!["x".to_string()]));
}
