//! Which lines of a LightScript source are comment or docstring, for the
//! tests that scan `.lsc` text by line: the Rust twin of `lsc/sourcelines`
//! (lib/sourcelines/sourcelines.lsc), line for line. `code_lines`
//! is its `codeLines`: each comment line becomes `""`, every other line
//! stays as it is, and a line of a multiline string is never a comment.
//! Where a line can't be read with certainty, it and every line after it
//! are kept, so a misreading makes a scanner read more, never less.
//! `end_mode`, `open_line`, `entry_modes` and `code_text` follow the lsc
//! functions of the same names. Both twins pass one corpus,
//! lib/sourcelines/tests/corpus.txt (tests/sourcelines_corpus.rs runs this
//! one, lib/sourcelines/tests/main.lsc the other). Unlike `code_mask`, it
//! never panics on a form it can't read: it keeps the lines instead.
#![allow(dead_code)]

/// What `read_lines` gives: the lsc function's five results.
pub struct Reading {
    pub out: Vec<String>,
    pub mode: &'static str,
    pub opened_at: usize,
    pub modes: Vec<&'static str>,
    pub code: Vec<String>,
}

/// `text`'s lines, each comment line `""` (lsc's `codeLines`).
pub fn code_lines(text: &str) -> Vec<String> {
    read_lines(text).out
}

/// `text`'s code alone, strings blanked (lsc's `codeText`).
pub fn code_text(text: &str) -> String {
    read_lines(text).code.join("\n")
}

/// What reading all of `text` ends in: "code", "string", "block", "doc" or
/// "unsure" (lsc's `endMode`).
pub fn end_mode(text: &str) -> &'static str {
    read_lines(text).mode
}

/// The line, from 1, that opened what reading `text` ends in, or `None`
/// when it ends in code (lsc's `openLine`).
pub fn open_line(text: &str) -> Option<usize> {
    let r = read_lines(text);
    if r.mode == "code" { None } else { Some(r.opened_at) }
}

/// The mode each line starts in (lsc's `entryModes`).
pub fn entry_modes(text: &str) -> Vec<&'static str> {
    read_lines(text).modes
}

pub fn read_lines(text: &str) -> Reading {
    let mut out: Vec<String> = Vec::new();
    let mut modes: Vec<&'static str> = Vec::new();
    let mut code: Vec<String> = Vec::new();
    let mut mode: &'static str = "code";
    let mut closer = String::new();
    let mut first = true;
    let mut n = 0usize;
    let mut opened_at = 0usize;
    for line in text.split('\n') {
        modes.push(mode);
        n += 1;
        let b = line.as_bytes();
        let at_top = first;
        first = false;
        if mode == "unsure" {
            out.push(line.to_string());
            code.push(String::new());
            continue;
        }
        let indent = indent_of(b);
        if mode == "block" {
            out.push(String::new());
            code.push(String::new());
            if is_block_mark(b, indent) {
                mode = "code";
            }
            continue;
        }
        if mode == "doc" {
            out.push(String::new());
            code.push(String::new());
            if line.contains("'''") {
                mode = "code";
            }
            continue;
        }
        if mode == "string" {
            if !starts_at(b, indent, &closer) {
                out.push(line.to_string());
                code.push(String::new());
                continue;
            }
            mode = "code";
            let past = indent + closer.len() as i64;
            let (opened, rest) = scan_line(b, past);
            if let Some(opened) = opened {
                mode = if opened.is_empty() { "unsure" } else { "string" };
                closer = opened;
                opened_at = n;
            }
            out.push(line.to_string());
            code.push(if mode == "unsure" {
                String::new()
            } else {
                bytes_text(b, 0, indent) + &" ".repeat((past - indent) as usize) + &rest
            });
            continue;
        }
        if at_top && line.starts_with("#!") {
            out.push(String::new());
            code.push(String::new());
            continue;
        }
        if odd_space_at(b, indent) {
            mode = "unsure";
            opened_at = n;
            out.push(line.to_string());
            code.push(String::new());
            continue;
        }
        if is_block_mark(b, indent) {
            mode = "block";
            opened_at = n;
            out.push(String::new());
            code.push(String::new());
            continue;
        }
        if starts_at(b, indent, "'''") {
            let rest = bytes_text(b, indent + 3, b.len() as i64);
            if !rest.contains("'''") {
                mode = "doc";
                opened_at = n;
            }
            out.push(String::new());
            code.push(String::new());
            continue;
        }
        if starts_at(b, indent, "//") || (starts_at(b, indent, "#") && !starts_at(b, indent, "#!")) {
            out.push(String::new());
            code.push(String::new());
            continue;
        }
        let (opened, rest) = scan_line(b, indent);
        if let Some(opened) = opened {
            mode = if opened.is_empty() { "unsure" } else { "string" };
            closer = opened;
            opened_at = n;
        }
        out.push(line.to_string());
        code.push(if mode == "unsure" { String::new() } else { bytes_text(b, 0, indent) + &rest });
    }
    Reading { out, mode, opened_at, modes, code }
}

/// The bytes `b[from..to]` as text, "" when the range is empty or outside.
fn bytes_text(b: &[u8], from: i64, to: i64) -> String {
    if to <= from || from < 0 || to > b.len() as i64 {
        return String::new();
    }
    String::from_utf8_lossy(&b[from as usize..to as usize]).into_owned()
}

/// The byte of `b` at `i`, or -1 past either end.
fn byte_of(b: &[u8], i: i64) -> i64 {
    if i < 0 || i >= b.len() as i64 { -1 } else { b[i as usize] as i64 }
}

fn is_word_byte(c: i64) -> bool {
    (97..=122).contains(&c) || (65..=90).contains(&c) || (48..=57).contains(&c) || c == 95
}

fn indent_of(b: &[u8]) -> i64 {
    let mut i = 0;
    while byte_of(b, i) == 32 || byte_of(b, i) == 9 {
        i += 1;
    }
    i
}

fn starts_at(b: &[u8], at: i64, text: &str) -> bool {
    let w = text.as_bytes();
    if w.is_empty() {
        return false;
    }
    (0..w.len()).all(|k| byte_of(b, at + k as i64) == w[k] as i64)
}

fn spells(b: &[u8], from: i64, to: i64, word: &str) -> bool {
    to - from == word.len() as i64 && starts_at(b, from, word)
}

/// The size of the White_Space character that ends just before `b[end]`,
/// after `b[from]`, or 0 (compiler/lsc2/lexer.lsc's `spaceBefore`).
fn space_before(b: &[u8], from: i64, end: i64) -> i64 {
    if end <= from {
        return 0;
    }
    let c = byte_of(b, end - 1);
    if c == 32 || (9..=13).contains(&c) {
        return 1;
    }
    if end - 2 >= from && end >= 2 {
        let x = byte_of(b, end - 2);
        if x == 194 && (c == 133 || c == 160) {
            return 2;
        }
    }
    if end < 3 || end - 3 < from {
        return 0;
    }
    let a = byte_of(b, end - 3);
    let x = byte_of(b, end - 2);
    if a == 225 && x == 154 && c == 128 {
        return 3;
    }
    if a == 226 && x == 128 && ((128..=138).contains(&c) || c == 168 || c == 169 || c == 175) {
        return 3;
    }
    if a == 226 && x == 129 && c == 159 {
        return 3;
    }
    if a == 227 && x == 128 && c == 128 {
        return 3;
    }
    0
}

fn is_block_mark(b: &[u8], at: i64) -> bool {
    if !starts_at(b, at, "###") {
        return false;
    }
    let mut end = b.len() as i64;
    while end > at {
        let size = space_before(b, at, end);
        if size == 0 {
            break;
        }
        end -= size;
    }
    end - at == 3
}

fn odd_space_at(b: &[u8], at: i64) -> bool {
    let c = byte_of(b, at);
    if c == 13 {
        return at + 1 < b.len() as i64;
    }
    if (10..=12).contains(&c) {
        return true;
    }
    if c < 128 {
        return false;
    }
    [2, 3].iter().any(|&size| space_before(b, at, at + size) == size)
}

fn text_end(b: &[u8]) -> i64 {
    let n = b.len() as i64;
    if n > 0 && byte_of(b, n - 1) == 13 { n - 1 } else { n }
}

/// What a word before a quote opens: a multiline string's closer, or the
/// index just past a one-line literal (`j` when there is none, -1 when the
/// line can't be read).
enum Literal {
    Closer(String),
    At(i64),
}

fn literal_after(b: &[u8], i: i64, j: i64) -> Literal {
    let n = text_end(b);
    if spells(b, i, j, "raw") || spells(b, i, j, "r") {
        let mut h = 0;
        while byte_of(b, j + h) == 35 {
            h += 1;
        }
        if byte_of(b, j + h) == 39 {
            let body = j + h + 1;
            if body == n {
                if spells(b, i, j, "r") {
                    return Literal::Closer(String::new());
                }
                return Literal::Closer(format!("'{}", "#".repeat(h as usize)));
            }
            return Literal::At(skip_raw(b, body, h));
        }
    }
    if (spells(b, i, j, "f") || spells(b, i, j, "char") || spells(b, i, j, "c")) && byte_of(b, j) == 39 {
        let body = j + 1;
        if body == n {
            if spells(b, i, j, "f") {
                return Literal::Closer("'".to_string());
            }
            return Literal::Closer(String::new());
        }
        return Literal::At(skip_quoted(b, body, 39));
    }
    Literal::At(j)
}

fn skip_quoted(b: &[u8], from: i64, mark: i64) -> i64 {
    let n = b.len() as i64;
    let mut i = from;
    while i < n {
        let c = byte_of(b, i);
        if c == 92 {
            i += 2;
            continue;
        }
        if c == mark {
            return i + 1;
        }
        if mark == 39 && c == 36 && byte_of(b, i + 1) == 123 {
            i = skip_braces(b, i + 2);
            if i < 0 {
                return -1;
            }
            continue;
        }
        i += 1;
    }
    -1
}

fn skip_braces(b: &[u8], from: i64) -> i64 {
    let n = b.len() as i64;
    let mut depth = 1;
    let mut i = from;
    while i < n {
        let c = byte_of(b, i);
        if c == 34 {
            i = skip_quoted(b, i + 1, 34);
            if i < 0 {
                return -1;
            }
            continue;
        }
        if is_word_byte(c) {
            let mut j = i;
            while j < n && is_word_byte(byte_of(b, j)) {
                j += 1;
            }
            match literal_after(b, i, j) {
                Literal::Closer(_) => return -1,
                Literal::At(next) => {
                    if next < 0 {
                        return -1;
                    }
                    i = next;
                }
            }
            continue;
        }
        if c == 39 || c == 35 {
            return -1;
        }
        if c == 47 && byte_of(b, i + 1) == 47 {
            return -1;
        }
        if c == 123 {
            depth += 1;
        }
        if c == 125 {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    -1
}

fn skip_raw(b: &[u8], from: i64, hashes: i64) -> i64 {
    let n = b.len() as i64;
    let mut i = from;
    while i < n {
        if byte_of(b, i) == 39 {
            let mut k = 0;
            while k < hashes && byte_of(b, i + 1 + k) == 35 {
                k += 1;
            }
            if k == hashes {
                return i + 1 + hashes;
            }
        }
        i += 1;
    }
    -1
}

/// lsc's `scanLine`: the closing quote of a multiline string the line
/// opens at its end ("" when it can't be read), and the line's code.
pub fn scan_line(b: &[u8], from: i64) -> (Option<String>, String) {
    let n = text_end(b);
    let mut out: Vec<String> = Vec::new();
    let mut seg = from;
    let mut i = from;
    while i < n {
        let c = byte_of(b, i);
        if c == 34 {
            if i + 1 == n {
                out.push(bytes_text(b, seg, i));
                return (Some("\"".to_string()), out.concat());
            }
            let past = skip_quoted(b, i + 1, 34);
            if past < 0 {
                return (Some(String::new()), String::new());
            }
            out.push(bytes_text(b, seg, i));
            out.push(" ".repeat((past - i) as usize));
            seg = past;
            i = past;
            continue;
        }
        if is_word_byte(c) {
            let mut j = i;
            while j < n && is_word_byte(byte_of(b, j)) {
                j += 1;
            }
            match literal_after(b, i, j) {
                Literal::Closer(opens) => {
                    out.push(bytes_text(b, seg, i));
                    return (Some(opens), out.concat());
                }
                Literal::At(opens) => {
                    if opens < 0 {
                        return (Some(String::new()), String::new());
                    }
                    if opens > j {
                        out.push(bytes_text(b, seg, i));
                        out.push(" ".repeat((opens - i) as usize));
                        seg = opens;
                        i = opens;
                    } else {
                        i = j;
                    }
                }
            }
            continue;
        }
        if c == 39 {
            return (Some(String::new()), String::new());
        }
        if (c == 47 && byte_of(b, i + 1) == 47) || (c == 35 && byte_of(b, i + 1) != 33) {
            out.push(bytes_text(b, seg, i));
            return (None, out.concat());
        }
        i += 1;
    }
    out.push(bytes_text(b, seg, n));
    (None, out.concat())
}

/// One case of lib/sourcelines/tests/corpus.txt.
pub struct Case {
    pub name: String,
    pub lines: Vec<String>,
    pub flags: String,
    pub mode: String,
    /// `openLine`'s answer, where the case gives it.
    pub open: Option<usize>,
    /// `codeText`'s lines, where the case gives them.
    pub code: Option<Vec<String>>,
}

/// The corpus's spelling of the characters a plain text file can't hold.
fn plain(text: &str) -> String {
    text.replace("<CR>", "\r")
        .replace("<NBSP>", "\u{a0}")
        .replace("<FF>", "\u{c}")
        .replace("<TAB>", "\t")
        .replace("<EMSP>", "\u{2003}")
}

/// The cases of the corpus text; the same reading as lib/sourcelines/
/// tests/main.lsc's `parseCorpus`, which refuses what this does: a `===`
/// while a case is open, a `---` with no case or without exactly two
/// fields, an unread end, or after a `---` any line but a blank, a `#`
/// comment, an `open` or a `|`.
pub fn parse_corpus(text: &str) -> Result<Vec<Case>, String> {
    let mut cases: Vec<Case> = Vec::new();
    let mut current: Option<Case> = None;
    // Collecting a case's source, between `===` and `---`.
    let mut building: Option<(String, Vec<String>)> = None;
    for line in text.split('\n') {
        if let Some(name) = line.strip_prefix("=== ") {
            if let Some((open_name, _)) = &building {
                return Err(format!("case {open_name:?} has no --- line"));
            }
            cases.extend(current.take());
            building = Some((name.to_string(), Vec::new()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("--- ") {
            let Some((name, lines)) = building.take() else {
                return Err(format!("a --- line with no === before it: {line}"));
            };
            let parts: Vec<&str> = rest.split(' ').collect();
            if parts.len() != 2 {
                return Err(format!("case {name:?}: the --- line wants flags and a mode"));
            }
            current = Some(Case {
                name,
                lines,
                flags: parts[0].to_string(),
                mode: parts[1].to_string(),
                open: None,
                code: None,
            });
            continue;
        }
        if let Some((_, lines)) = building.as_mut() {
            lines.push(plain(line));
            continue;
        }
        let Some(case) = current.as_mut() else { continue };
        if line.is_empty() || line == "#" || line.starts_with("# ") {
            continue;
        }
        if let Some(n) = line.strip_prefix("open ") {
            case.open = Some(n.parse().map_err(|_| format!("case {:?}: bad open line: {line}", case.name))?);
        } else if line == "|" || line.starts_with("| ") {
            let at = 2.min(line.len());
            case.code.get_or_insert_with(Vec::new).push(plain(&line[at..]));
        } else {
            return Err(format!("case {:?}: unexpected line after its --- line: {line}", case.name));
        }
    }
    if let Some((name, _)) = building {
        return Err(format!("case {name:?} has no --- line"));
    }
    cases.extend(current.take());
    Ok(cases)
}
