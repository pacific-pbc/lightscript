//! A LightScript comment's two spellings, for the tests that read `.lsc`
//! text: `#` and `//` each
//! start a comment to the end of the line, so a test that reads `// expect:`
//! reads `# expect:` the same, and the flag day's rewrite of one to the
//! other changes no test's input. A `###` line (a block comment's
//! delimiter) and a `#!` line are comments that name no directive: their
//! bodies, `##` and `!...`, match no key.
#![allow(dead_code)]

/// `line` after the comment marker it starts with, `//` or `#`, or `None`.
/// Leading white space counts: trim first where an indented comment counts.
pub fn comment_body(line: &str) -> Option<&str> {
    line.strip_prefix("//").or_else(|| line.strip_prefix('#'))
}

/// Whether `line` starts with a comment marker, `//` or `#`.
pub fn is_comment(line: &str) -> bool {
    comment_body(line).is_some()
}

/// The rest of a directive line: `directive("# expect: 3", " expect: ")` is
/// `Some("3")`, as `"// expect: 3".strip_prefix("// expect: ")` is.
pub fn directive<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    comment_body(line)?.strip_prefix(key)
}

/// `line` up to its comment, as `line.split("//").next()` cut it before:
/// at the first `//`, or at the first `#` at the line's start or after white
/// space, where `lsc fmt` puts an end-of-line comment, so the hashes of
/// `raw#'...'#` cut nothing.
pub fn before_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    for (at, &b) in bytes.iter().enumerate() {
        if b == b'/' && bytes.get(at + 1) == Some(&b'/') {
            return &line[..at];
        }
        if b == b'#' && (at == 0 || bytes[at - 1] == b' ' || bytes[at - 1] == b'\t') {
            return &line[..at];
        }
    }
    line
}
