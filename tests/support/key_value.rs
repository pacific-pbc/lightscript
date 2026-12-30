//! The value after `key=` in a test program's output, for the tests that
//! read `key=value` lines or fields (`grep -l 'support/key_value.rs'
//! tests/*.rs` lists them). `key_value` takes the parts to look in: a
//! program's lines (`text.lines()`), or one line's fields
//! (`line.split(' ')`, `line.split_whitespace()` or `state.split('|')`);
//! `field` and `fields` look in a program's lines as the tests collect
//! them.
#![allow(dead_code)]

/// The value after `key=` on the first of `parts` that starts with `key=`.
pub fn key_value<'a>(parts: impl IntoIterator<Item = &'a str>, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    parts.into_iter().find_map(|part| part.strip_prefix(prefix.as_str()))
}

/// The value after `key=` on `lines`' first line that starts with `key=`;
/// panics, naming the key and the lines, where none does.
pub fn field<'a>(lines: &'a [String], key: &str) -> &'a str {
    key_value(lines.iter().map(String::as_str), key).unwrap_or_else(|| panic!("no {key}= in {lines:?}"))
}

/// Each value after `key=` on `lines`' lines that start with `key=`, in
/// order.
pub fn fields<'a>(lines: &'a [String], key: &str) -> Vec<&'a str> {
    let prefix = format!("{key}=");
    lines.iter().filter_map(|line| line.strip_prefix(prefix.as_str())).collect()
}
