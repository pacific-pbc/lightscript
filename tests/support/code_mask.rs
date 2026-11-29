//! LightScript source with everything that is not code blanked, for the
//! tests that read `.lsc` text line by line: string
//! literals of every form (`"..."`, `f'...'` with its `${...}`,
//! `char'x'`, `raw'...'`, `raw#'...'#`), `#` and `//` comments, `###`
//! block comments, `'''` docstrings and a `#!` header. Each blanked byte
//! becomes a space and each line break stays, so lines, byte columns and
//! byte offsets are the source's. It follows compiler/lsc2/lexer.lsc's
//! rules for where each starts and ends, and panics, naming the line, on
//! what that lexer refuses or what this reader can't follow (an unclosed
//! literal, docstring or block comment, a plain `'...'`, the old `r'`/`c'`
//! spellings), rather than guess. It accepts some forms the lexer refuses,
//! because a file holding one also fails to compile, so no test reads it
//! for long: a `#!` line anywhere (read as a comment), a line break inside
//! an interpolation's `${...}`, a raw literal that runs past its line
//! without its quote ending that line, a multi-line literal whose closer
//! is not alone on its line, and text after a docstring's closing `'''`
//! (blanked with it). A multi-line raw literal (`raw'`, `raw#'`, ... ending
//! its line) is valid, and is blanked over its lines to its first closer,
//! `'` and its hashes, as the lexer reads it. `mask_comments`
//! reads the same way and blanks comments and docstrings alone, keeping
//! literals.
#![allow(dead_code)]

/// `text` with every literal, comment and docstring blanked (see above).
pub fn mask_code(text: &str) -> String {
    mask(text, true)
}

/// `text` with every comment and docstring blanked, its literals kept
/// (read the same way, so a `#` or `'''` inside one is no comment), for a
/// reader that needs a literal's text.
pub fn mask_comments(text: &str) -> String {
    mask(text, false)
}

fn mask(text: &str, literals: bool) -> String {
    let mut masker = Masker { bytes: text.as_bytes(), out: text.as_bytes().to_vec(), text, literals };
    masker.code(0, false);
    String::from_utf8(masker.out).expect("blanking whole literals, comments and docstrings keeps UTF-8")
}

struct Masker<'a> {
    text: &'a str,
    bytes: &'a [u8],
    out: Vec<u8>,
    /// Whether literals are blanked too.
    literals: bool,
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

impl Masker<'_> {
    /// `line N: <the line>` for byte `at`.
    fn place(&self, at: usize) -> String {
        let at = at.min(self.text.len());
        let line = self.text[..at].matches('\n').count() + 1;
        let start = self.text[..at].rfind('\n').map_or(0, |n| n + 1);
        let end = self.text[at..].find('\n').map_or(self.text.len(), |n| at + n);
        format!("line {line}: {:?}", &self.text[start..end])
    }

    fn blank(&mut self, from: usize, to: usize) {
        for b in &mut self.out[from..to] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }

    fn line_end(&self, at: usize) -> usize {
        self.bytes[at..].iter().position(|&b| b == b'\n').map_or(self.bytes.len(), |n| at + n)
    }

    /// Code from `at`: to the end of the text, or with `in_braces`, to the
    /// `}` that closes an interpolation's `${`, whose index it returns.
    fn code(&mut self, mut at: usize, in_braces: bool) -> usize {
        let opened = at;
        let mut depth = 0usize;
        let mut first = !in_braces;
        while at < self.bytes.len() {
            let b = self.bytes[at];
            if b == b'\n' {
                first = !in_braces;
                at += 1;
                continue;
            }
            if b == b' ' {
                at += 1;
                continue;
            }
            if first {
                first = false;
                let line_end = self.line_end(at);
                if self.text[at..line_end].trim_end() == "###" {
                    at = self.block_comment(at, line_end);
                    continue;
                }
                if self.bytes[at..].starts_with(b"'''") {
                    at = self.docstring(at);
                    continue;
                }
            }
            // Inside an interpolation's `${...}` the lexer reads no comment.
            if !in_braces && (b == b'#' || (b == b'/' && self.bytes.get(at + 1) == Some(&b'/'))) {
                let end = self.line_end(at);
                self.blank(at, end);
                at = end;
                continue;
            }
            if in_braces && b == b'{' {
                depth += 1;
            } else if in_braces && b == b'}' {
                if depth == 0 {
                    return at;
                }
                depth -= 1;
            }
            if b == b'"' {
                at = self.escaped(at, at + 1, b'"', false);
                continue;
            }
            if b == b'\'' {
                panic!("code_mask: a plain `'...'` is reserved (the lexer refuses it) at {}", self.place(at));
            }
            if is_word(b) {
                let start = at;
                while at < self.bytes.len() && is_word(self.bytes[at]) {
                    at += 1;
                }
                let word = &self.text[start..at];
                let hashes = self.bytes[at..].iter().take_while(|&&h| h == b'#').count();
                let quote_now = self.bytes.get(at) == Some(&b'\'');
                let quote_after_hashes = self.bytes.get(at + hashes) == Some(&b'\'');
                match word {
                    "raw" if quote_after_hashes => at = self.raw(start, at + hashes + 1, hashes),
                    "f" if quote_now => at = self.escaped(start, at + 1, b'\'', true),
                    "char" if quote_now => at = self.escaped(start, at + 1, b'\'', false),
                    "r" | "c" if quote_now || (word == "r" && quote_after_hashes) => panic!(
                        "code_mask: the old `{word}'` spelling (the lexer refuses it) at {}",
                        self.place(start)
                    ),
                    _ => {}
                }
                continue;
            }
            at += 1;
        }
        assert!(
            !in_braces,
            "code_mask: an interpolation's `${{` that no `}}` closes at {}",
            self.place(opened.saturating_sub(2))
        );
        at
    }

    /// A `###` block comment from the line at `at` to the next `###` line.
    fn block_comment(&mut self, at: usize, line_end: usize) -> usize {
        let mut next = line_end;
        while next < self.bytes.len() {
            let start = next + 1;
            let end = self.line_end(start.min(self.bytes.len()));
            if start <= self.bytes.len() && self.text[start..end].trim() == "###" {
                self.blank(at, end);
                return end;
            }
            next = end;
        }
        panic!("code_mask: a `###` block comment that no `###` line closes at {}", self.place(at));
    }

    /// A `'''` docstring from `at` to its closing `'''` and that line's end.
    fn docstring(&mut self, at: usize) -> usize {
        let close = self.text[at + 3..]
            .find("'''")
            .map(|n| at + 3 + n)
            .unwrap_or_else(|| panic!("code_mask: a `'''` that no `'''` closes at {}", self.place(at)));
        let end = self.line_end(close + 3);
        self.blank(at, end);
        end
    }

    /// A raw literal from `start` (its prefix): its text from `body` to a
    /// `'` and `hashes` `#` signs, with no escapes.
    fn raw(&mut self, start: usize, body: usize, hashes: usize) -> usize {
        let mut at = body;
        while at < self.bytes.len() {
            if self.bytes[at] == b'\''
                && self.bytes[at + 1..].iter().take(hashes).filter(|&&h| h == b'#').count() == hashes
            {
                let end = at + 1 + hashes;
                if self.literals {
                    self.blank(start, end);
                }
                return end;
            }
            at += 1;
        }
        panic!("code_mask: a raw literal that nothing closes at {}", self.place(start));
    }

    /// An escaped literal from `start` (its prefix or quote): its text from
    /// `body` to an unescaped `mark`, with `${...}` read as code where it
    /// `interpolates`.
    fn escaped(&mut self, start: usize, body: usize, mark: u8, interpolates: bool) -> usize {
        let mut at = body;
        while at < self.bytes.len() {
            let b = self.bytes[at];
            if b == b'\\' {
                at += 2;
            } else if b == mark {
                if self.literals {
                    self.blank(start, at + 1);
                }
                return at + 1;
            } else if interpolates && b == b'$' && self.bytes.get(at + 1) == Some(&b'{') {
                at = self.code(at + 2, true) + 1;
            } else {
                at += 1;
            }
        }
        panic!("code_mask: a literal that nothing closes at {}", self.place(start));
    }
}

#[test]
fn code_mask_blanks_literals_comments_and_docstrings() {
    let text = "#!/usr/bin/env -S lsc run\n'''\nDocs: fn h():\n'''\nfn f(a: str = \"x//y #z:\", b: str = raw#'q':'#) -> str: # c\n  s = f'${g(\"}\")} it\\'s'\n  t = char'\\''\n###\nfn h():\n###\n  \"\nfn h():\n\"\n";
    let masked = mask_code(text);
    assert_eq!(masked.len(), text.len());
    assert_eq!(masked.lines().count(), text.lines().count());
    let lines: Vec<&str> = masked.lines().collect();
    assert_eq!(lines[0].trim(), "");
    assert!(lines[1..4].iter().all(|l| l.trim().is_empty()), "{masked}");
    let want = format!("fn f(a: str = {}, b: str = {}) -> str:", " ".repeat(10), " ".repeat(10));
    assert_eq!(lines[4].trim_end(), want);
    assert_eq!(lines[5].trim_end(), "  s =");
    assert_eq!(lines[6].trim_end(), "  t =");
    assert!(lines[7..10].iter().all(|l| l.trim().is_empty()), "{masked}");
    assert!(lines[10..13].iter().all(|l| l.trim().is_empty()), "{masked}");
}

#[test]
fn mask_comments_keeps_literals() {
    let text = "# c\nfn f():\n  s = \"a # b '''\" # c\n  '''\n  not docs\n  '''\n";
    let masked = mask_comments(text);
    assert_eq!(masked.len(), text.len());
    let lines: Vec<&str> = masked.lines().collect();
    assert_eq!(lines[0].trim(), "");
    assert_eq!(lines[2].trim_end(), "  s = \"a # b '''\"");
    assert!(lines[3..6].iter().all(|l| l.trim().is_empty()), "{masked}");
}

#[test]
#[should_panic(expected = "a literal that nothing closes at line 2")]
fn code_mask_refuses_an_unclosed_literal() {
    mask_code("fn f():\n  s = \"open\n");
}

#[test]
#[should_panic(expected = "a plain `'...'` is reserved")]
fn code_mask_refuses_a_plain_quote() {
    mask_code("fn f():\n  s = 'x'\n");
}

#[test]
#[should_panic(expected = "a `'''` that no `'''` closes")]
fn code_mask_refuses_an_unclosed_docstring() {
    mask_code("'''\nDocs.\nfn f():\n");
}

/// A multi-line raw literal of each hash count is blank over its lines to
/// its first closer, `'` and its hashes: a `'` with too few hashes, a `#`,
/// `//`, `'''` or `fn` inside it are its text.
#[test]
fn code_mask_blanks_a_multi_line_raw_literal() {
    // Its text holds a `'` and `'''`, and with two hashes a `'#` too, none
    // of them its closer.
    for (hashes, inner) in [("#", "it's"), ("##", "it's '#")] {
        let text = format!(
            "fn f():\n  s = raw{hashes}'\n    # not a comment // {inner}\n'''\nfn h():\n    '{hashes}\n  t = 1\n"
        );
        let masked = mask_code(&text);
        let lines: Vec<&str> = masked.lines().collect();
        assert_eq!(lines.len(), 7, "{text}");
        assert_eq!(lines[1].trim_end(), "  s =", "{text}");
        assert!(lines[2..6].iter().all(|l| l.trim().is_empty()), "{masked}");
        assert_eq!(lines[6], "  t = 1", "{text}");
    }
    let text = "fn f():\n  s = raw'\n    # not a comment // still text\nfn h():\n    '\n  t = 1\n";
    let masked = mask_code(text);
    let lines: Vec<&str> = masked.lines().collect();
    assert_eq!(lines[1].trim_end(), "  s =");
    assert!(lines[2..5].iter().all(|l| l.trim().is_empty()), "{masked}");
    assert_eq!(lines[5], "  t = 1");
}

/// `#` and `//` inside an interpolation are code, not a comment.
#[test]
fn code_mask_reads_no_comment_in_an_interpolation() {
    let masked = mask_code("fn f():\n  s = f'${n // 2} #${m}'\n  t = 1\n");
    let lines: Vec<&str> = masked.lines().collect();
    assert_eq!(lines[1].trim_end(), "  s =");
    assert_eq!(lines[2], "  t = 1");
}

#[test]
#[should_panic(expected = "an interpolation's `${` that no `}` closes at line 2: \"  s = f'${g(1)\"")]
fn code_mask_names_the_line_of_an_unclosed_interpolation() {
    mask_code("fn f():\n  s = f'${g(1)\n");
}
