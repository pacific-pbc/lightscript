//! A light reading of one function of a node module: its selects and
//! branches, each with the text it picks by. tests/l8_tls.rs holds the
//! node code of the key schedule's constant-time functions to no select. It reads generated code
//! and the runtime files, not any JS: string literals and `//` and `/* */` comments are
//! skipped, a template literal is skipped whole (no generated function or
//! bit helper holds one), and a regex literal is not read. Its taint
//! reading of assignments went with tests/node_bits_parity.rs, its only
//! reader, when the Rust lsc's sources were deleted.

/// The runtime helpers (compiler/lsc2/carried/jsgen-runtime.js) that pick their result by an
/// integer's value: the clamps of `saturate`, the range tests of
/// `checked`, and `min`, `max` and `abs`. A call of one is a select.
/// `$roundInt`, `$satInt` and `$checkedInt` round a value to a width by
/// its mode; the code generators emit none of them, so
/// generated code reaches them only through the helpers of
/// `MODE_HELPERS`, which this list does not catch.
pub const SELECTING_HELPERS: [&str; 12] = [
    "$clamp",
    "$clampLo",
    "$clampHi",
    "$inRange",
    "$inRangeNumber",
    "$inRangeBig",
    "$least",
    "$greatest",
    "$magnitude",
    "$roundInt",
    "$satInt",
    "$checkedInt",
];

/// The runtime helpers the code generators call with an overflow mode, a
/// string argument, and that round their result by value under any mode
/// but the ones listed (compiler/lsc2/js_gen.lsc writes `$shiftLeft(a, n,
/// bits, signed, "<mode>", safe)`, `$intPow(x, n, bits, signed, "<mode>",
/// safe)` and `$listSumInt(xs, bits, signed, "<mode>", safe)`): each
/// helper's name, the index of its mode argument, and the modes under
/// which a call is not counted. A call under another mode, or whose mode
/// is not a string literal, is a select. Under a listed mode the call is
/// what its runtime code is, which this reading does not look into.
pub const MODE_HELPERS: [(&str, usize, &[&str]); 3] =
    [("$shiftLeft", 4, &["wrap"]), ("$intPow", 4, &["wrap"]), ("$listSumInt", 3, &["wrap", ""])];

/// The arguments of the call whose parentheses `b` holds from `open` to
/// `close`, each as `code` writes it, trimmed: split at the commas at the
/// call's own depth (`b` is `code` with its literals' text blanked, so a
/// comma in a string does not split).
fn arguments<'a>(code: &'a str, b: &[u8], open: usize, close: usize) -> Vec<&'a str> {
    let mut out = Vec::new();
    let (mut depth, mut from) = (0i32, open + 1);
    for (i, &c) in b.iter().enumerate().take(close).skip(open + 1) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(code[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(code[from..close.min(code.len())].trim());
    out
}

/// Whether `argument`, a call's mode argument, is a string literal whose
/// text is one of `unpicked`.
fn mode_unpicked(argument: &str, unpicked: &[&str]) -> bool {
    let quoted = argument.len() >= 2
        && matches!(argument.as_bytes()[0], b'"' | b'\'')
        && argument.as_bytes()[argument.len() - 1] == argument.as_bytes()[0];
    quoted && unpicked.contains(&&argument[1..argument.len() - 1])
}

/// The code of the function `name` in the node module `js`: from its
/// `function name(` line to the next `}` that starts a line.
pub fn js_function<'a>(js: &'a str, name: &str) -> Option<&'a str> {
    let head = format!("\nfunction {name}(");
    let start = js.find(&head)? + 1;
    let end = js[start..].find("\n}\n").map_or(js.len(), |e| start + e);
    Some(&js[start..end])
}

/// One select or branch of a function.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    /// What makes it: `?` (a conditional operator), `if`, `while`, `for`
    /// (`for await (` too), `do`, `switch`, `&&`, `||`, `??`, or the name
    /// of a helper `selecting`
    /// names or of one `moded` names called under a mode that picks, which
    /// is a select.
    pub kind: String,
    /// The text it picks by: an `if`'s parenthesized condition, a `?`'s
    /// condition, a `do`'s trailing `while` condition, the left operand of
    /// `&&`, `||` or `??`, or a helper's arguments.
    pub condition: String,
}

impl Control {
    /// Whether it is a select rather than a branch: a conditional operator
    /// or a call of a selecting helper.
    pub fn is_select(&self) -> bool {
        self.kind == "?" || self.kind.starts_with('$')
    }
}

/// `code` with each string literal's and comment's text blanked to spaces,
/// so a `?` or an `if` inside one is not read. Positions are kept.
fn blanked(code: &str) -> Vec<u8> {
    let mut b = code.as_bytes().to_vec();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if matches!(c, b'"' | b'\'' | b'`') {
            i += 1;
            while i < b.len() && b[i] != c {
                let step = if b[i] == b'\\' { 2 } else { 1 };
                for k in i..(i + step).min(b.len()) {
                    b[k] = b' ';
                }
                i += step;
            }
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                b[i] = b' ';
                i += 1;
            }
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                b[i] = b' ';
                i += 1;
            }
            for k in i..(i + 2).min(b.len()) {
                b[k] = b' ';
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    b
}

fn word_byte(c: u8) -> bool {
    c == b'$' || c == b'_' || c.is_ascii_alphanumeric()
}

/// The end of the parenthesized text that opens at `open`: the index of
/// its matching `)`.
fn closing(b: &[u8], open: usize) -> usize {
    let mut depth = 0;
    for (i, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    b.len()
}

/// The start of the operand that ends at `end`, read backward at depth 0
/// up to an unmatched opening bracket, a `,`, `;`, `:`, `?`, an assignment
/// `=`, the word `return`, or (when `logical`) an `&&`, `||` or `??`.
fn operand_start(b: &[u8], end: usize, logical: bool) -> usize {
    let mut depth = 0i32;
    let mut i = end;
    while i > 0 {
        let c = b[i - 1];
        match c {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' | b'{' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
            }
            _ if depth > 0 => {}
            b',' | b';' | b':' => return i,
            // `?.` reads a field.
            b'?' if b.get(i) == Some(&b'.') => {}
            b'?' => {
                // `??` is logical; a lone `?` ends a select's operands.
                if b.get(i.wrapping_sub(2)) == Some(&b'?') {
                    if logical {
                        return i;
                    }
                    i -= 1;
                } else {
                    return i;
                }
            }
            b'=' => {
                let before = if i >= 2 { b[i - 2] } else { b' ' };
                let after = b.get(i).copied().unwrap_or(b' ');
                if !matches!(before, b'=' | b'!' | b'<' | b'>') && !matches!(after, b'=' | b'>') {
                    return i;
                }
            }
            b'&' | b'|' if logical && i >= 2 && b[i - 2] == c => return i,
            b'n' if b[..i].ends_with(b"return") && (i < 7 || !word_byte(b[i - 7])) => return i,
            _ => {}
        }
        i -= 1;
    }
    0
}

/// The index of the first byte of `b` from `at` that is not a space, nor,
/// where `lines`, any other white space.
fn after_spaces(b: &[u8], at: usize, lines: bool) -> usize {
    let mut i = at;
    while i < b.len() && (b[i] == b' ' || (lines && b[i].is_ascii_whitespace())) {
        i += 1;
    }
    i
}

/// Whether `b` holds the word `word` at `at`, with no word byte after it.
fn word_at(b: &[u8], at: usize, word: &str) -> bool {
    b[at.min(b.len())..].starts_with(word.as_bytes())
        && !b.get(at + word.len()).is_some_and(|&c| word_byte(c))
}

/// The selects and branches of `code`, a function of a node module, in
/// order. `selecting` names the helpers whose calls are selects, and
/// `moded` those whose calls are selects under a mode it doesn't list
/// (`MODE_HELPERS`). A `do` loop is one branch, `do`, whose condition is
/// its trailing `while`'s, which is not counted again; `for await (` is a
/// `for`.
pub fn js_controls(code: &str, selecting: &[&str], moded: &[(&str, usize, &[&str])]) -> Vec<Control> {
    let b = blanked(code);
    let text = |from: usize, to: usize| String::from_utf8_lossy(&b[from..to]).trim().to_string();
    // The body: what follows the function's first `{`.
    let body = b.iter().position(|&c| c == b'{').map_or(0, |at| at + 1);
    let mut controls = Vec::new();
    // The `while` words that end a `do` loop, by their index.
    let mut do_whiles: Vec<usize> = Vec::new();
    let mut i = body;
    while i < b.len() {
        let c = b[i];
        if c == b'?' {
            if b.get(i + 1) == Some(&b'?') {
                let start = operand_start(&b, i, true);
                controls.push(Control { kind: "??".into(), condition: text(start, i) });
                i += 2;
                continue;
            }
            if b.get(i + 1) == Some(&b'.') {
                i += 2;
                continue;
            }
            // A lone `?`: its next byte may start an operand (`c?$clamp(x):y`).
            let start = operand_start(&b, i, false);
            controls.push(Control { kind: "?".into(), condition: text(start, i) });
            i += 1;
            continue;
        }
        if matches!(c, b'&' | b'|') && b.get(i + 1) == Some(&c) {
            let start = operand_start(&b, i, true);
            controls.push(Control {
                kind: String::from_utf8_lossy(&b[i..i + 2]).into(),
                condition: text(start, i),
            });
            i += 2;
            continue;
        }
        if word_byte(c) {
            let start = i;
            while i < b.len() && word_byte(b[i]) {
                i += 1;
            }
            let word = String::from_utf8_lossy(&b[start..i]).to_string();
            let field = start > 0 && b[start - 1] == b'.';
            if !field && word == "while" && do_whiles.contains(&start) {
                continue;
            }
            let mut open = after_spaces(&b, i, false);
            if !field && word == "do" && b.get(open) == Some(&b'{') {
                let end = closing(&b, open);
                let tail = after_spaces(&b, (end + 1).min(b.len()), true);
                let head = after_spaces(&b, tail + "while".len(), false);
                let condition = if word_at(&b, tail, "while") && b.get(head) == Some(&b'(') {
                    do_whiles.push(tail);
                    text(head + 1, closing(&b, head))
                } else {
                    String::new()
                };
                controls.push(Control { kind: word, condition });
                continue;
            }
            if !field && word == "for" && word_at(&b, open, "await") {
                open = after_spaces(&b, open + "await".len(), false);
            }
            let call = b.get(open) == Some(&b'(');
            let keyword = matches!(word.as_str(), "if" | "while" | "for" | "switch");
            if !field && call && (keyword || selecting.contains(&word.as_str())) {
                let close = closing(&b, open);
                controls.push(Control { kind: word, condition: text(open + 1, close) });
            } else if let Some(&(_, at, unpicked)) =
                moded.iter().find(|(name, _, _)| *name == word.as_str()).filter(|_| !field && call)
            {
                let close = closing(&b, open);
                let mode = arguments(code, &b, open, close).get(at).copied().unwrap_or("");
                if !mode_unpicked(mode, unpicked) {
                    controls.push(Control { kind: word, condition: text(open + 1, close) });
                }
            }
            continue;
        }
        i += 1;
    }
    controls
}
