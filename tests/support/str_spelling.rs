//! The string type's two spellings, for the tests that compare `.lsc` source
//! text or `lsc` output with text they expect: `lsc fix --str` renames the
//! type `String` to `str`, so a test that quotes a declaration compares both
//! sides through `str_spelling` and passes before and after the rewrite.
#![allow(dead_code)]

// The test binary loads tests/support/code_mask.rs once, as `code_mask`,
// beside this module.
use crate::code_mask;

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `text` with each whole-word `String` spelled `str`: `-> List<String>:`
/// becomes `-> List<str>:`, while `toString` and `StringBuilder` stay.
pub fn str_spelling(text: &str) -> String {
    replace_word(text, "String", "str")
}

/// `text` with each whole-word `str` spelled `String`, the spelling before
/// the flag day: `-> List<str>:` becomes `-> List<String>:`, while `strip`
/// and `to_str` stay. A test that needs source in the old spelling, to give
/// `lsc fix --str` something to rewrite, makes it with this.
pub fn string_spelling(text: &str) -> String {
    replace_word(text, "str", "String")
}

/// `json`, Catalog dump text, with `str_spelling` applied to the string
/// values of its `"type"` and `"returns"` keys alone, the type text the
/// dump copies from the source; docs and everything else stay as written.
pub fn str_spelling_of_types(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut rest = json;
    loop {
        let next = ["\"type\": \"", "\"returns\": \""]
            .iter()
            .filter_map(|key| rest.find(key).map(|at| (at, key.len())))
            .min();
        let Some((at, key_len)) = next else { break };
        let value_start = at + key_len;
        // The JSON string's end: the first `"` no `\` escapes.
        let bytes = &rest.as_bytes()[value_start..];
        let mut end = 0;
        while end < bytes.len() && bytes[end] != b'"' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        let value_len = end.min(bytes.len());
        out.push_str(&rest[..value_start]);
        out.push_str(&str_spelling(&rest[value_start..value_start + value_len]));
        rest = &rest[value_start + value_len..];
    }
    out.push_str(rest);
    out
}

#[test]
fn str_spelling_of_types_respells_type_values_only() {
    let json = r#"{"name": "s", "type": "List<String>", "doc": {"summary": "A String."}, "returns": "String | null"}"#;
    assert_eq!(
        str_spelling_of_types(json),
        r#"{"name": "s", "type": "List<str>", "doc": {"summary": "A String."}, "returns": "str | null"}"#
    );
    // An escaped quote in a value does not end it, and a key quoted inside
    // another string is no key.
    let json = r#"{"type": "Tag<\"x\"> | String", "doc": "see \"type\": \"String\""}"#;
    assert_eq!(
        str_spelling_of_types(json),
        r#"{"type": "Tag<\"x\"> | str", "doc": "see \"type\": \"String\""}"#
    );
}

/// Where `head`, a source line or lines such as `"fn f() -> String:\n"`,
/// first appears in `text`, in either spelling of the string type: the
/// byte range of the first match of `head` as written, else of it with
/// `String` spelled `str`, else with `str` spelled `String`. A match counts
/// only where it starts a line of code (after the line's indent, at a byte
/// `code_mask::mask_code` leaves as code), so a head quoted in a comment, a
/// docstring, a literal or mid-line matches nothing; the head may run on
/// into a literal, as `fn v() -> str:\n  "` does.
pub fn find_head(text: &str, head: &str) -> Option<(usize, usize)> {
    let masked = code_mask::mask_code(text);
    let starts_code_line = |at: usize| {
        let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
        text[line_start..at].trim().is_empty() && masked.as_bytes()[at] != b' '
    };
    [head.to_string(), str_spelling(head), string_spelling(head)].iter().find_map(|spelled| {
        text.match_indices(spelled.as_str())
            .map(|(at, _)| at)
            .find(|&at| starts_code_line(at))
            .map(|at| (at, at + spelled.len()))
    })
}

/// The index of the first line of `text` that is a top-level head: one of
/// `heads`, read on `code_mask::mask_code`'s lines (so a comment, a
/// docstring or a literal holds none, and a trailing `#` or `//` comment
/// is no part of the line), starting at column 0 (so an indented method of
/// the same text is skipped and the search goes on), its end trimmed (so
/// trailing white space and a CRLF don't count), and compared through
/// `str_spelling` on both sides (so either spelling of the string type, or
/// a mix of both, matches).
pub fn top_level_head_line(text: &str, heads: &[String]) -> Option<usize> {
    let wanted: Vec<String> = heads.iter().map(|head| str_spelling(head.trim_end())).collect();
    code_mask::mask_code(text)
        .lines()
        .position(|line| !line.starts_with([' ', '\t']) && wanted.contains(&str_spelling(line.trim_end())))
}

#[test]
fn top_level_head_line_reads_code_lines_at_column_0() {
    let heads = ["fn hosts() -> List<String>:".to_string()];
    // An indented method first: skipped, and the search goes on.
    let text = "service S:\n  fn hosts() -> List<str>:\n    [\"m\"]\nfn hosts() -> List<str>:\n  [\"a\"]\n";
    assert_eq!(top_level_head_line(text, &heads), Some(3));
    assert_eq!(top_level_head_line("struct S:\n  fn hosts() -> List<str>:\n", &heads), None);
    // A trailing comment, trailing white space, a CRLF, a mixed spelling.
    for line in [
        "fn hosts() -> List<str>: # the hosts",
        "fn hosts() -> List<String>: // the hosts",
        "fn hosts() -> List<str>:   ",
        "fn hosts() -> List<str>:\r",
    ] {
        assert_eq!(top_level_head_line(&format!("# x\n{line}\n  1\n"), &heads), Some(1), "{line:?}");
    }
    let mixed = ["pub fn dir(n: String) -> String:".to_string()];
    assert_eq!(top_level_head_line("pub fn dir(n: str) -> String:\n  n\n", &mixed), Some(0));
    // A head in a comment or a docstring is none.
    assert_eq!(
        top_level_head_line("# fn hosts() -> List<str>:\n'''\nfn hosts() -> List<str>:\n'''\n", &heads),
        None
    );
}

#[test]
fn find_head_finds_either_spelling() {
    let text = "x\nfn f() -> str:\n  1\n";
    assert_eq!(find_head(text, "fn f() -> String:\n"), Some((2, 17)));
    assert_eq!(find_head("fn f() -> String:\n", "fn f() -> str:\n"), Some((0, 18)));
    assert_eq!(find_head(text, "fn g() -> String:\n"), None);
    // A docstring that quotes the head is skipped; offsets are the text's.
    let text = "'''\nfn f() -> str:\n'''\nfn f() -> str:\n  1\n";
    assert_eq!(find_head(text, "fn f() -> String:\n"), Some((23, 38)));
    // A head in a comment, a literal or mid-line is skipped too.
    let text = "# fn f() -> str:\nx = \"fn f() -> str:\"\ny = 1 # fn f() -> str:\nfn f() -> str:\n  1\n";
    let at = text.rfind("fn f").unwrap();
    assert_eq!(find_head(text, "fn f() -> String:\n"), Some((at, at + 15)));
    // A head that runs on into a literal is found at its code line.
    assert_eq!(find_head("fn v() -> str:\n  \"1\"\n", "fn v() -> String:\n  \""), Some((0, 18)));
}

/// `text` with each whole word `old` replaced by `new`.
fn replace_word(text: &str, old: &str, new: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = text[at..].find(old) {
        let start = at + found;
        let end = start + old.len();
        let whole = (start == 0 || !is_word_byte(bytes[start - 1]))
            && (end == bytes.len() || !is_word_byte(bytes[end]));
        out.push_str(&text[at..start]);
        out.push_str(if whole { new } else { old });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

#[test]
fn string_spelling_renames_whole_words_only() {
    assert_eq!(string_spelling("fn f(s: str) -> List<str>:"), "fn f(s: String) -> List<String>:");
    assert_eq!(string_spelling("fn f(s: String):"), "fn f(s: String):");
    assert_eq!(string_spelling("strip to_str str_x xstr str"), "strip to_str str_x xstr String");
}

#[test]
fn str_spelling_renames_whole_words_only() {
    assert_eq!(str_spelling("fn f(s: String) -> List<String>:"), "fn f(s: str) -> List<str>:");
    assert_eq!(str_spelling("fn f(s: str) -> List<str>:"), "fn f(s: str) -> List<str>:");
    assert_eq!(
        str_spelling("toString StringBuilder String_x xString"),
        "toString StringBuilder String_x xString"
    );
    assert_eq!(str_spelling("String"), "str");
    assert_eq!(str_spelling("é String é"), "é str é");
}
