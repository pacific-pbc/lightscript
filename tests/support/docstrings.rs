//! Which lines of a LightScript source are part of a `'''` docstring, for the tests that read
//! `.lsc` source as lines of code and leave comments out: a docstring's lines are bare
//! text, so a reader that skips `//` lines must skip them too.
//! compiler/lsc2/doc.lsc's `refDocstringMask` reads the same way.
#![allow(dead_code)]

/// For each of `text`'s lines, whether it is part of a `'''` docstring,
/// its opening and closing lines included: a line that starts with `'''`
/// (after white space) opens one, which closes on the first later line
/// that ends with `'''`, or on its own line when that line holds both.
pub fn docstring_mask(text: &str) -> Vec<bool> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if inside {
            out.push(true);
            if trimmed.ends_with("'''") {
                inside = false;
            }
        } else if trimmed.starts_with("'''") {
            out.push(true);
            inside = !(trimmed.len() >= 6 && trimmed.ends_with("'''"));
        } else {
            out.push(false);
        }
    }
    out
}

/// `text`'s lines that are not part of a `'''` docstring, in order.
pub fn lines_outside_docstrings(text: &str) -> Vec<&str> {
    text.lines().zip(docstring_mask(text)).filter(|(_, inside)| !inside).map(|(line, _)| line).collect()
}

/// `text` with each line of a `'''` docstring turned into spaces, its line
/// breaks kept, so a reader that walks the text byte by byte, as a string
/// literal scanner does, sees no docstring and keeps its line numbers.
pub fn blank_docstrings(text: &str) -> String {
    let mask = docstring_mask(text);
    let mut out = String::with_capacity(text.len());
    for (n, piece) in text.split_inclusive('\n').enumerate() {
        if mask.get(n).copied().unwrap_or(false) {
            let body = piece.trim_end_matches('\n');
            out.push_str(&" ".repeat(body.len()));
            out.push_str(&piece[body.len()..]);
        } else {
            out.push_str(piece);
        }
    }
    out
}

#[test]
fn a_docstring_s_lines_are_masked() {
    let text = "'''One.'''\nfn a():\n  '''\n  fn b(): text\n  '''\n  1\n";
    assert_eq!(docstring_mask(text), [true, false, true, true, true, false]);
    assert_eq!(lines_outside_docstrings(text), ["fn a():", "  1"]);
    let blanked = blank_docstrings(text);
    assert_eq!(blanked.len(), text.len());
    assert_eq!(blanked.lines().count(), text.lines().count());
    assert!(!blanked.contains("'''") && blanked.contains("fn a():\n") && blanked.ends_with("  1\n"));
}
