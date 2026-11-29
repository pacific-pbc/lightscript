// A port of bench/compile-speed/go/jsonbench/main.go, itself a port of
// lib/json/tests/benchmark/main.lsc with lib/json's tape parser,
// Doc.items/keys/text and JsonWriter (objectStart, key, raw, end, text).
// The same algorithm as the Go and LightScript programs, in safe Rust with
// std only. Every slice of the source starts and ends at an ASCII byte (a
// quote, a bracket, a backslash, a digit or a literal), so slicing a &str
// there is always on a character boundary.
use std::fmt;
use std::time::Instant;

#[derive(Debug)]
struct JsonError {
    at: usize,
    message: String,
}

impl JsonError {
    fn new(at: usize, message: &str) -> JsonError {
        JsonError { at, message: message.to_string() }
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.message)
    }
}

#[derive(Clone, Copy)]
struct Node {
    tag: u8,
    start: usize,
    end: usize,
    next: usize,
    count: usize,
    key_start: usize,
    key_end: usize,
}

#[derive(Clone, Copy)]
struct Frame {
    node: usize,
    object: bool,
    state: u8,
    count: usize,
}

struct Doc<'a> {
    source: &'a str,
    nodes: Vec<Node>,
}

fn json_byte(b: &[u8], at: usize) -> u8 {
    if at >= b.len() { 0 } else { b[at] }
}

fn json_space(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 13
}

fn json_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

fn skip_space(b: &[u8], mut at: usize) -> usize {
    while at < b.len() && json_space(json_byte(b, at)) {
        at += 1;
    }
    at
}

fn hex4(b: &[u8], start: usize) -> Result<u32, JsonError> {
    let mut v: u32 = 0;
    for i in 0..4 {
        let c = json_byte(b, start + i);
        let d = match c {
            b'0'..=b'9' => c - 48,
            b'A'..=b'F' => c - 55,
            b'a'..=b'f' => c - 87,
            _ => {
                return Err(JsonError::new(start + i, "expected four hexadecimal digits after `\\u`"));
            }
        };
        v = v * 16 + d as u32;
    }
    Ok(v)
}

fn scan_string(b: &[u8], start: usize) -> Result<usize, JsonError> {
    let mut at = start + 1;
    while at < b.len() {
        let c = json_byte(b, at);
        if c == 34 {
            return Ok(at + 1);
        }
        if c < 32 {
            return Err(JsonError::new(at, "unescaped control character in string"));
        }
        if c == 92 {
            let escape_at = at;
            at += 1;
            if at >= b.len() {
                return Err(JsonError::new(at, "unterminated string"));
            }
            let e = json_byte(b, at);
            if e == 117 {
                let code = hex4(b, at + 1)?;
                at += 5;
                if (55296..=56319).contains(&code) {
                    if json_byte(b, at) != 92 || json_byte(b, at + 1) != 117 {
                        return Err(JsonError::new(escape_at, "high surrogate needs a low surrogate"));
                    }
                    let low = hex4(b, at + 2)?;
                    if !(56320..=57343).contains(&low) {
                        return Err(JsonError::new(at, "expected a low surrogate"));
                    }
                    at += 6;
                } else if (56320..=57343).contains(&code) {
                    return Err(JsonError::new(escape_at, "lone low surrogate"));
                }
                continue;
            }
            if !matches!(e, 34 | 92 | 47 | 98 | 102 | 110 | 114 | 116) {
                return Err(JsonError::new(at, "invalid string escape"));
            }
        }
        at += 1;
    }
    Err(JsonError::new(at, "unterminated string"))
}

fn scan_number(b: &[u8], mut at: usize) -> Result<usize, JsonError> {
    if json_byte(b, at) == 45 {
        at += 1;
    }
    let c = json_byte(b, at);
    if !json_digit(c) {
        return Err(JsonError::new(at, "expected a digit"));
    }
    if c == 48 {
        at += 1;
        if json_digit(json_byte(b, at)) {
            return Err(JsonError::new(at, "leading zero in number"));
        }
    } else {
        while at < b.len() && json_digit(json_byte(b, at)) {
            at += 1;
        }
    }
    if json_byte(b, at) == 46 {
        at += 1;
        if !json_digit(json_byte(b, at)) {
            return Err(JsonError::new(at, "expected a digit after decimal point"));
        }
        while at < b.len() && json_digit(json_byte(b, at)) {
            at += 1;
        }
    }
    let e = json_byte(b, at);
    if e == 69 || e == 101 {
        at += 1;
        let s = json_byte(b, at);
        if s == 43 || s == 45 {
            at += 1;
        }
        if !json_digit(json_byte(b, at)) {
            return Err(JsonError::new(at, "expected an exponent digit"));
        }
        while at < b.len() && json_digit(json_byte(b, at)) {
            at += 1;
        }
    }
    Ok(at)
}

fn parse(text: &str) -> Result<Doc<'_>, JsonError> {
    let b = text.as_bytes();
    let mut nodes: Vec<Node> = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    let mut at = skip_space(b, 0);
    let mut need_value = true;
    let (mut key_start, mut key_end) = (0, 0);
    loop {
        if need_value {
            let start = at;
            let c = json_byte(b, at);
            let tag;
            if c == 34 {
                tag = 3;
                at = scan_string(b, at)?;
            } else if c == 91 || c == 123 {
                if frames.len() >= 512 {
                    return Err(JsonError::new(at, "nesting depth exceeds 512"));
                }
                tag = if c == 91 { 4 } else { 5 };
                at += 1;
            } else if c == 45 || json_digit(c) {
                tag = 2;
                at = scan_number(b, at)?;
            } else {
                let lit: &[u8] = match c {
                    110 => b"null",
                    116 => b"true",
                    102 => b"false",
                    _ => return Err(JsonError::new(at, "expected a JSON value")),
                };
                for (i, expected) in lit.iter().enumerate() {
                    let p = at + i;
                    if p >= b.len() || json_byte(b, p) != *expected {
                        return Err(JsonError::new(p, "invalid JSON literal"));
                    }
                }
                tag = if c == 110 { 0 } else { 1 };
                at += lit.len();
            }
            let index = nodes.len();
            nodes.push(Node { tag, start, end: at, next: index + 1, count: 0, key_start, key_end });
            (key_start, key_end) = (0, 0);
            if let Some(p) = frames.last_mut() {
                p.state = 1;
                p.count += 1;
            }
            if tag == 4 || tag == 5 {
                frames.push(Frame { node: index, object: tag == 5, state: 0, count: 0 });
            }
            need_value = false;
        } else {
            at = skip_space(b, at);
            let Some(f) = frames.pop() else {
                if at != b.len() {
                    return Err(JsonError::new(at, "unexpected text after JSON value"));
                }
                return Ok(Doc { source: text, nodes });
            };
            let close = if f.object { 125 } else { 93 };
            let c = json_byte(b, at);
            if c == close && f.state != 2 {
                at += 1;
                let next = nodes.len();
                if let Some(nd) = nodes.get_mut(f.node) {
                    nd.end = at;
                    nd.next = next;
                    nd.count = f.count;
                }
                continue;
            }
            if f.state == 1 {
                if c != 44 {
                    if f.object {
                        return Err(JsonError::new(at, "expected `,` or `}` after an object value"));
                    }
                    return Err(JsonError::new(at, "expected `,` or `]` after a list item"));
                }
                at += 1;
                frames.push(Frame { state: 2, ..f });
                continue;
            }
            if f.object {
                if c != 34 {
                    return Err(JsonError::new(at, "expected an object key string"));
                }
                key_start = at;
                key_end = scan_string(b, at)?;
                at = skip_space(b, key_end);
                if json_byte(b, at) != 58 {
                    return Err(JsonError::new(at, "expected `:` after an object key"));
                }
                at = skip_space(b, at + 1);
            }
            frames.push(f);
            need_value = true;
        }
    }
}

// Whether `text` is one JSON value, with only whitespace around it, that
// opens no more than `limit` containers one inside another: exactly when
// `parse` accepts it within `raw`'s depth limit. lib/json's jsonRawFits:
// parse's steps with the same scanners and no tape, so `raw` parses only a
// text this rejects, for its error.
fn raw_fits(text: &str, limit: usize) -> bool {
    let b = text.as_bytes();
    // Whether each open container is an object, the innermost last.
    let mut objects: Vec<bool> = Vec::new();
    let mut state = 0u8;
    let mut at = skip_space(b, 0);
    let mut need_value = true;
    loop {
        if need_value {
            let c = json_byte(b, at);
            if c == 91 || c == 123 {
                if objects.len() >= limit {
                    return false;
                }
                objects.push(c == 123);
                state = 0;
                at += 1;
            } else {
                let end = if c == 34 {
                    scan_string(b, at)
                } else if c == 45 || json_digit(c) {
                    scan_number(b, at)
                } else {
                    let lit: &[u8] = match c {
                        110 => b"null",
                        116 => b"true",
                        102 => b"false",
                        _ => return false,
                    };
                    if !b[at..].starts_with(lit) {
                        return false;
                    }
                    Ok(at + lit.len())
                };
                match end {
                    Ok(end) => at = end,
                    Err(_) => return false,
                }
                state = 1;
            }
            need_value = false;
        } else {
            at = skip_space(b, at);
            let Some(&object) = objects.last() else {
                return at == b.len();
            };
            let close = if object { 125 } else { 93 };
            let c = json_byte(b, at);
            if c == close && state != 2 {
                at += 1;
                objects.pop();
                state = 1;
                continue;
            }
            if state == 1 {
                if c != 44 {
                    return false;
                }
                at += 1;
                state = 2;
                continue;
            }
            if object {
                if c != 34 {
                    return false;
                }
                match scan_string(b, at) {
                    Ok(end) => at = skip_space(b, end),
                    Err(_) => return false,
                }
                if json_byte(b, at) != 58 {
                    return false;
                }
                at = skip_space(b, at + 1);
            }
            need_value = true;
        }
    }
}

fn push_scalar(output: &mut String, code: u32) {
    if code > 0x10FFFF {
        return;
    }
    output.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
}

fn decode(source: &str, start: usize, end: usize) -> String {
    let b = source.as_bytes();
    let mut at = start + 1;
    let limit = end - 1;
    let mut segment = at;
    let mut output = String::new();
    while at < limit {
        if json_byte(b, at) != 92 {
            at += 1;
            continue;
        }
        output.push_str(&source[segment..at]);
        let e = json_byte(b, at + 1);
        at += 2;
        if e == 117 {
            let Ok(code) = hex4(b, at) else {
                return String::new();
            };
            at += 4;
            let mut s = code;
            if (55296..=56319).contains(&code) {
                let Ok(low) = hex4(b, at + 2) else {
                    return String::new();
                };
                s = (code - 55296) * 1024 + (low - 56320) + 65536;
                at += 6;
            }
            push_scalar(&mut output, s);
        } else {
            match e {
                34 => output.push('"'),
                92 => output.push('\\'),
                47 => output.push('/'),
                98 => output.push('\u{8}'),
                102 => output.push('\u{c}'),
                110 => output.push('\n'),
                114 => output.push('\r'),
                116 => output.push('\t'),
                _ => {}
            }
        }
        segment = at;
    }
    output.push_str(&source[segment..limit]);
    output
}

impl Doc<'_> {
    fn root(&self) -> usize {
        0
    }

    fn kind(&self, i: usize) -> &'static str {
        match self.nodes.get(i).map(|n| n.tag) {
            Some(0) => "null",
            Some(1) => "bool",
            Some(2) => "number",
            Some(3) => "string",
            Some(4) => "list",
            Some(5) => "object",
            _ => "invalid",
        }
    }

    fn text(&self, i: Option<usize>) -> &str {
        match i.and_then(|i| self.nodes.get(i)) {
            Some(n) => &self.source[n.start..n.end],
            None => "",
        }
    }

    fn items(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(n) = self.nodes.get(i) else {
            return out;
        };
        if n.tag != 4 && n.tag != 5 {
            return out;
        }
        let mut c = i + 1;
        while c < n.next {
            out.push(c);
            c = self.nodes[c].next;
        }
        out
    }

    fn keys(&self, i: usize) -> Vec<String> {
        let mut out = Vec::new();
        let Some(n) = self.nodes.get(i) else {
            return out;
        };
        if n.tag != 5 {
            return out;
        }
        let mut c = i + 1;
        while c < n.next {
            let it = self.nodes[c];
            out.push(decode(self.source, it.key_start, it.key_end));
            c = it.next;
        }
        out
    }
}

fn quote(s: &str) -> String {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut out = String::from("\"");
    let mut start = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        if b < 32 || b == 34 || b == 92 {
            out.push_str(&s[start..i]);
            match b {
                34 => out.push_str("\\\""),
                92 => out.push_str("\\\\"),
                8 => out.push_str("\\b"),
                12 => out.push_str("\\f"),
                10 => out.push_str("\\n"),
                13 => out.push_str("\\r"),
                9 => out.push_str("\\t"),
                _ => {
                    out.push_str(if b < 16 { "\\u000" } else { "\\u001" });
                    out.push(HEX[(b % 16) as usize] as char);
                }
            }
            start = i + 1;
        }
    }
    out.push_str(&s[start..]);
    out.push('"');
    out
}

#[derive(Default)]
struct Writer {
    output: String,
    states: Vec<u8>,
    started: bool,
    failure: Option<JsonError>,
}

impl Writer {
    fn fail(&mut self, m: &str) {
        if self.failure.is_none() {
            self.failure = Some(JsonError::new(self.output.len(), m));
        }
    }

    fn set_state(&mut self, s: u8) {
        if let Some(last) = self.states.last_mut() {
            *last = s;
        }
    }

    fn value(&mut self) -> bool {
        if self.failure.is_some() {
            return false;
        }
        let Some(&s) = self.states.last() else {
            if self.started {
                self.fail("expected exactly one top-level value");
                return false;
            }
            self.started = true;
            return true;
        };
        if s == 2 || s == 3 {
            self.fail("expected an object key before a value");
            return false;
        }
        if s == 0 {
            self.set_state(1);
        }
        if s == 1 {
            self.output.push(',');
        }
        if s == 4 {
            self.set_state(3);
        }
        true
    }

    fn object_start(&mut self) {
        if self.failure.is_some() {
            return;
        }
        if self.states.len() >= 512 {
            self.fail("JSON nesting exceeds 512");
            return;
        }
        if !self.value() {
            return;
        }
        self.output.push('{');
        self.states.push(2);
    }

    fn end(&mut self) {
        if self.failure.is_some() {
            return;
        }
        let Some(&s) = self.states.last() else {
            self.fail("cannot end: no container is open");
            return;
        };
        if s == 4 {
            self.fail("expected a value after the object key");
            return;
        }
        self.output.push(if s < 2 { ']' } else { '}' });
        self.states.pop();
    }

    fn key(&mut self, k: &str) {
        if self.failure.is_some() {
            return;
        }
        let s = self.states.last().copied();
        if s != Some(2) && s != Some(3) {
            self.fail("expected an object ready for a key");
            return;
        }
        if s == Some(3) {
            self.output.push(',');
        }
        self.output.push_str(&quote(k));
        self.output.push(':');
        self.set_state(4);
    }

    fn raw(&mut self, text: &str) {
        if self.failure.is_some() {
            return;
        }
        let remaining = 512 - self.states.len();
        // A text that fits is checked by a scan that builds no tape; any
        // other takes the parse below, which names what is wrong.
        if raw_fits(text, remaining) {
            if self.value() {
                self.output.push_str(text);
            }
            return;
        }
        let parsed = match parse(text) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.fail(&format!("invalid raw JSON at byte {}: {}", err.at, err.message));
                return;
            }
        };
        let mut ends: Vec<usize> = Vec::new();
        let mut index = 0;
        for n in &parsed.nodes {
            if n.tag == 4 || n.tag == 5 {
                if ends.len() >= remaining {
                    self.fail("JSON nesting exceeds 512");
                    return;
                }
                ends.push(n.next);
            }
            index += 1;
            while ends.last() == Some(&index) {
                ends.pop();
            }
        }
        if self.value() {
            self.output.push_str(text);
        }
    }

    fn text(self) -> Result<String, JsonError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        if !self.states.is_empty() {
            return Err(JsonError::new(self.output.len(), "cannot finish: a container is still open"));
        }
        if !self.started {
            return Err(JsonError::new(0, "expected one JSON value"));
        }
        Ok(self.output)
    }
}

fn copy_object(d: &Doc) -> Result<String, JsonError> {
    let mut w = Writer::default();
    w.object_start();
    let children = d.items(d.root());
    for (index, k) in d.keys(d.root()).iter().enumerate() {
        w.key(k);
        w.raw(d.text(children.get(index).copied()));
    }
    w.end();
    w.text()
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        return Err("expected input path and output path".into());
    }
    let source = std::fs::read_to_string(&args[1])?;
    let lines: Vec<&str> = source.split('\n').collect();
    let mut count = 0;
    let started = Instant::now();
    for line in &lines {
        if !line.is_empty() {
            let d = parse(line).map_err(|e| e.to_string())?;
            if d.kind(d.root()) != "object" {
                return Err("expected object".into());
            }
            count += 1;
        }
    }
    let parse_ms = started.elapsed().as_millis();
    let write_started = Instant::now();
    let mut output = String::new();
    for line in &lines {
        if !line.is_empty() {
            let d = parse(line).map_err(|e| e.to_string())?;
            let chunk = copy_object(&d).map_err(|e| e.to_string())?;
            output.push_str(&chunk);
            output.push('\n');
        }
    }
    let write_ms = write_started.elapsed().as_millis();
    std::fs::write(&args[2], output)?;
    println!("bytes={}", source.len());
    println!("lines={count}");
    println!("parse_ms={parse_ms}");
    println!("parse_write_ms={write_ms}");
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

// `raw_fits` must accept exactly what `parse` accepts within the depth
// limit, as lib/json/rawfits.test.lsc checks for `jsonRawFits`. `cargo test
// --bin jsonbench` runs these.
#[cfg(test)]
mod tests {
    use super::*;

    fn nesting(depth: usize) -> String {
        "[".repeat(depth) + &"]".repeat(depth)
    }

    #[test]
    fn accepts_each_text_parse_accepts() {
        for text in [
            " 1 ",
            "\"a\\\"b\"",
            "true",
            "false",
            "null",
            "-12.5e+3",
            "2.5",
            "0",
            "[]",
            "{}",
            " [ [1, 2] , {\"ok\" : true, \"nil\":null} ] ",
            "{\"a\\\"b\":1}",
            "{\"id\":7,\"nested\":[[1,2],{\"ok\":true,\"nil\":null}],\"small\":1e-7}",
        ] {
            assert!(parse(text).is_ok(), "parse rejects {text}");
            assert!(raw_fits(text, 512), "not accepted: {text}");
        }
    }

    #[test]
    fn rejects_each_text_parse_rejects() {
        for text in ["tru", "1 2", "\"a", "01", "[1,]", "{\"a\":[1]]", "[{\"a\":1}}", "{\"a\\x\":1}", ""] {
            assert!(parse(text).is_err(), "parse accepts {text}");
            assert!(!raw_fits(text, 512), "accepted: {text}");
        }
    }

    #[test]
    fn holds_containers_to_the_limit() {
        assert!(raw_fits(&nesting(3), 3));
        assert!(!raw_fits(&nesting(4), 3));
        assert!(raw_fits(&nesting(512), 512));
        assert!(!raw_fits(&nesting(513), 512));
    }
}
