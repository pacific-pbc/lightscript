//! ECMA-426 source maps for node and JS builds (frontend M5;
//! the source-map design; docs/j1-js-backend.md,
//! "Source maps"). `lsc build --target node` writes `<out>.mjs.map` beside
//! the module, and the module's last line names it.
//!
//! The library is built from a directory whose name has a space, a `#` and
//! a `:` into another directory, so the map's `sources` entry is a
//! relative URL with each of them escaped.
//!
//! 1. Node's own `SourceMap` (`node:module`) decodes the map, and each kind
//!    of generated line maps to its `.lsc` line: a statement's first
//!    and later lines, a nested branch, the call after a multi-line `if`,
//!    a `mut` parameter's write-back, an export wrapper, the call after an
//!    `if` inside a closure, the copy of an earlier operand, a function's
//!    closing `}`; and a struct factory is unmapped.
//! 2. Under `node --enable-source-maps`, a stack taken in a JS object's
//!    method that LightScript calls names `lib.lsc` and the calling lines.
//! 3. In headless Chrome, which applies maps to `Error.stack` only in
//!    DevTools, the page takes the same stack; the test reads each
//!    `lib.mjs` frame's generated line and decodes the map itself, so this
//!    checks the map, not DevTools' display. A missing Chrome is fetched,
//!    or fails the test (tests/support/chrome.rs).
//! 4. Neither compiler writes the map over a file the build read, and a
//!    build whose outputs are linked, or that cannot read one back, fails
//!    and says which.
//! 5. A column counts UTF-16 code units, after non-ASCII text on its line,
//!    in a one-file build, a two-file build and a build whose file imports
//!    a module, and lsc2's maps are lsc's.
//! 6. The JSON codecs' lines, which link parses from their own generated
//!    text, are unmapped, and lsc2's maps are lsc's.

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LIBRARY: &str = "pub interface Probe:
  fn stack(self) -> str

error struct Failed:
  message: str

fn probeA(n: int) -> int:
  n.add(1, saturate)

fn probeB(n: int) -> int:
  n.add(2, saturate)

fn h(n: int) -> int | Failed:
  if n == 98: return Failed(message: \"h failed\")
  n

fn consume(a: str, b: int) -> str:
  a

fn add2(a: int, b: int) -> int:
  a.add(b, saturate)

fn bump(mut xs: List<int>):
  now xs.push(1)

pub fn pick(n: int in 0..100) -> int:
  let total = 0
  v = if n > 50:
    probeA(n)
  else:
    probeB(n)
  now total = total.add(v, saturate)
  mut xs = [total]
  bump(mut xs)
  total.add(xs.length(), saturate)

pub fn viaClosure(n: int in 0..100) -> int:
  xs = [n]
  ys = xs.map(k => add2(if k > 50: probeA(k) else: probeB(k), k))
  ys.length()

fn tracedInner(p: Probe, n: int in 0..100) -> str | Failed:
  s = consume(p.stack(), h(n)!)
  s

pub fn traced(p: Probe, n: int in 0..100) -> str:
  r = tracedInner(p, n)
  if r is Failed: return r.message
  r
";

/// The source directory, relative to the test's directory.
const SOURCE_DIR: &str = "src dir#1:x";

/// The map's one `sources` entry, from out/ to the library.
const SOURCE_URL: &str = "../src%20dir%231%3Ax/lib.lsc";

/// The 1-based line of the library that holds `text`.
fn source_line(text: &str) -> u32 {
    let at = LIBRARY
        .lines()
        .position(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no `{text}` in LIBRARY"));
    at as u32 + 1
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

/// A fresh directory of the test's own.
fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("js_source_maps").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds the library into `<dir>/out/lib.mjs`, with its map beside it.
fn build(name: &str) -> PathBuf {
    let dir = fresh(name);
    std::fs::create_dir_all(dir.join(SOURCE_DIR)).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    write(&dir.join(SOURCE_DIR).join("lib.lsc"), LIBRARY);
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--target", "node"])
        .arg(format!("{SOURCE_DIR}/lib.lsc"))
        .args(["-o", "out/lib"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the library did not build:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    dir
}

/// The map's `mappings`, once its other keys are checked: version 3, the
/// module's name, the one source as a relative URL, and no names, in this
/// order.
fn mappings(dir: &Path) -> String {
    let map = std::fs::read_to_string(dir.join("out/lib.mjs.map")).unwrap();
    let head = format!(
        "{{\"version\":3,\"file\":\"lib.mjs\",\"sources\":[\"{SOURCE_URL}\"],\"names\":[],\"mappings\":\""
    );
    assert!(map.starts_with(&head), "the map starts otherwise:\n{}", &map[..map.len().min(300)]);
    assert!(map.ends_with("\"}\n"), "the map ends otherwise");
    map[head.len()..map.len() - 3].to_string()
}

/// The module's lines, and the 0-based index of its ready marker.
fn module_lines(dir: &Path) -> (Vec<String>, usize) {
    let module = std::fs::read_to_string(dir.join("out/lib.mjs")).unwrap();
    assert!(module.ends_with("\n//# sourceMappingURL=lib.mjs.map\n"), "the module's last line names no map");
    let lines: Vec<String> = module.lines().map(str::to_string).collect();
    let ready = lines.iter().position(|l| l == "// --- runtime ready ---").expect("a ready marker");
    if let Some(left) = lines.iter().find(|l| l.trim_start().starts_with("//@lsc ")) {
        panic!("a marker is left in the module: {left}");
    }
    (lines, ready)
}

/// Each generated line from the ready marker to the comment line has one
/// segment, at column 0, so a consumer that looks up only on the same line
/// (esbuild, Mozilla's `source-map`) finds it; no other line has one.
#[test]
fn every_generated_line_has_one_segment_at_column_0() {
    let dir = build("segments");
    let mappings = mappings(&dir);
    let (lines, ready) = module_lines(&dir);
    let comment = lines.len() - 1;
    for (i, line) in mappings.split(';').enumerate() {
        let segments: Vec<&str> = line.split(',').filter(|s| !s.is_empty()).collect();
        if i < ready || i >= comment {
            assert!(segments.is_empty(), "line {i}, `{}`, has a segment", lines.get(i).map_or("", |l| l));
            continue;
        }
        assert_eq!(segments.len(), 1, "line {i}, `{}`: {line}", lines[i]);
        assert_eq!(vlq_values(segments[0])[0], 0, "line {i}, `{}`: not at column 0", lines[i]);
    }
    assert!(mappings.split(';').count() > comment, "the mappings stop before the comment line");
}

/// The 0-based index of the first line after the ready marker that holds
/// `text`.
fn generated_line(lines: &[String], ready: usize, text: &str) -> usize {
    ready
        + lines[ready..]
            .iter()
            .position(|l| l.contains(text))
            .unwrap_or_else(|| panic!("no `{text}` in the module"))
}

/// Each probe: the generated line, as text it holds and a line offset from
/// there, and the library's line it must map to (by text it holds), or
/// `None` for an unmapped line.
fn probes() -> Vec<(&'static str, usize, Option<&'static str>)> {
    vec![
        // A function's first line, and a statement's first and later lines.
        ("function $f_pick(", 0, Some("pub fn pick(")),
        ("let $v_v;", 0, Some("v = if n > 50:")),
        ("if (($v_n > 50)) {", 0, Some("v = if n > 50:")),
        // A nested branch, then the enclosing statement's next line.
        ("$v_v = $f_probeA($BigInt($v_n));", 0, Some("    probeA(n)")),
        ("$v_v = $f_probeA($BigInt($v_n));", 1, Some("v = if n > 50:")),
        // The call after a multi-line `if`.
        ("$v_total = ($v_total + $v_v);", 0, Some("now total = total.add(v, saturate)")),
        // A `mut` parameter's write-back, after the body.
        ("$box_xs.v = $v_xs;", 0, Some("fn bump(mut xs")),
        // An export wrapper's check.
        ("\"pick: n\")", 0, Some("pub fn pick(")),
        // The wrapper's `}`, after its `finally`.
        ("$adopting = $up;", 2, Some("pub fn pick(")),
        // The call after an `if` inside a closure.
        ("return $f_add2(", 0, Some("ys = xs.map(")),
        // An earlier operand's copy, before a later operand's `!`.
        ("$v_p.t.m_stack($v_p.v)", 0, Some("s = consume(p.stack(), h(n)!)")),
        // A function's closing `}`.
        ("return $v_s;", 1, Some("fn tracedInner(")),
        // A struct factory and an `export` line are no function's code.
        ("function $make_Failed(", 0, None),
        ("export { $e_pick as pick };", 0, None),
    ]
}

/// Node decodes the map with its own `SourceMap`, and each probe's line
/// maps to its `.lsc` line.
#[test]
fn node_decodes_the_map_to_each_kind_of_lines_lsc_line() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = build("decode");
    mappings(&dir);
    let (lines, ready) = module_lines(&dir);
    let probes = probes();
    let queries: Vec<usize> =
        probes.iter().map(|(text, offset, _)| generated_line(&lines, ready, text) + offset).collect();
    write(
        &dir.join("decode.mjs"),
        &format!(
            r#"import {{ SourceMap }} from "node:module";
import {{ readFileSync }} from "node:fs";
const map = new SourceMap(JSON.parse(readFileSync("out/lib.mjs.map", "utf8")));
for (const line of {queries:?}) {{
  const e = map.findEntry(line, 0);
  console.log(e.originalSource === undefined ? "-" : e.originalSource + ":" + (e.originalLine + 1));
}}
"#
        ),
    );
    let run = Command::new("node").arg("decode.mjs").current_dir(&dir).output().unwrap();
    assert!(run.status.success(), "node failed:\n{}", String::from_utf8_lossy(&run.stderr));
    let got: Vec<String> = String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect();
    let want: Vec<String> = probes
        .iter()
        .map(|(_, _, source)| match source {
            Some(text) => format!("{SOURCE_URL}:{}", source_line(text)),
            None => "-".to_string(),
        })
        .collect();
    for (((text, offset, _), want), got) in probes.iter().zip(&want).zip(&got) {
        assert_eq!(got, want, "the line {offset} after `{text}`");
    }
    assert_eq!(got.len(), want.len());
}

/// The host's call: a stack taken in a JS object's method, which
/// LightScript's `tracedInner` calls as an earlier operand.
const CALL: &str = "m.traced({ stack() { return new Error(\"probe\").stack; } }, 1n)";

/// Under `node --enable-source-maps`, the stack names `lib.lsc` at the
/// statement that called the method and at the one that called that.
#[test]
fn node_maps_a_stack_through_the_map() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = build("stack");
    write(
        &dir.join("host.mjs"),
        &format!("const m = await import(\"./out/lib.mjs\");\nprocess.stdout.write({CALL} + \"\\n\");\n"),
    );
    let run =
        Command::new("node").args(["--enable-source-maps", "host.mjs"]).current_dir(&dir).output().unwrap();
    let stack = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "node failed:\n{}", String::from_utf8_lossy(&run.stderr));
    for text in ["s = consume(p.stack(), h(n)!)", "r = tracedInner(p, n)"] {
        let place = format!("lib.lsc:{}:", source_line(text));
        assert!(stack.contains(&place), "no `{place}` (for `{text}`) in the stack:\n{stack}");
    }
}

/// ECMA-426's base64 VLQ values of one segment.
fn vlq_values(segment: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let (mut value, mut shift) = (0i64, 0);
    for c in segment.bytes() {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not a base64 digit: {c}"),
        } as i64;
        value |= (digit & 31) << shift;
        shift += 5;
        if digit & 32 == 0 {
            out.push(if value & 1 == 1 { -(value >> 1) } else { value >> 1 });
            (value, shift) = (0, 0);
        }
    }
    out
}

/// The source index and 1-based source line of each generated line of
/// `mappings` that has one, as its last segment gives them, decoded here
/// rather than by the code under test. `each` sees every segment's source
/// index and line, in order.
fn decode_with(mappings: &str, mut each: impl FnMut(&str, i64, i64)) -> Vec<Option<(i64, i64)>> {
    let mut lines = Vec::new();
    let (mut source, mut source_line) = (0i64, 0i64);
    for line in mappings.split(';') {
        let mut found = None;
        for segment in line.split(',').filter(|s| !s.is_empty()) {
            let fields = vlq_values(segment);
            if fields.len() >= 4 {
                source += fields[1];
                source_line += fields[2];
                each(segment, source, source_line + 1);
                found = Some((source, source_line + 1));
            }
        }
        lines.push(found);
    }
    lines
}

/// Each generated line's source index and line, by its last segment.
fn decode_places(mappings: &str) -> Vec<Option<(i64, i64)>> {
    decode_with(mappings, |_, _, _| {})
}

/// The 1-based source line of each generated line of a one-source map's
/// `mappings` that has one. Every segment's source index, not only each
/// line's last, must be 0: a segment mapped to another file fails here,
/// not as a match.
fn decode_lines(mappings: &str) -> Vec<Option<i64>> {
    let places = decode_with(mappings, |segment, source, line| {
        assert_eq!(
            source, 0,
            "segment `{segment}` maps to line {line} of source {source}, not the map's one source"
        );
    });
    places.into_iter().map(|place| place.map(|(_, line)| line)).collect()
}

/// `decode_places` keeps each line's source, and `decode_lines` reads a
/// one-source map's lines and refuses any segment of a second source
/// (`ACAA`: source index +1), the last of its line or an earlier one
/// (`ACAA,ADAA` moves to source 1 and back).
#[test]
fn decoding_keeps_the_source() {
    assert_eq!(decode_places("AAAA;;ACEA"), vec![Some((0, 1)), None, Some((1, 3))]);
    assert_eq!(decode_lines("AAAA;;AAEA"), vec![Some(1), None, Some(3)]);
    for other in ["AAAA;ACAA", "AAAA;ACAA,ADAA"] {
        let refused = std::panic::catch_unwind(|| decode_lines(other));
        assert!(refused.is_err(), "decode_lines passed {other}, a segment of a second source");
    }
}

/// The page: the call's stack, as the hex of its UTF-8 bytes
/// (tests/support/chrome.rs, `page_output`).
const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>a stack through a library</title>
<pre id="out">lsc-none</pre>
<script type="module">
const done = (marker, text) => {
  document.getElementById("out").textContent = marker + text + ":lsc-end";
};
try {
  const m = await import("./out/lib.mjs");
  const stack = @CALL@;
  let hex = "";
  for (const b of new TextEncoder().encode(stack)) hex += b.toString(16).padStart(2, "0");
  done("lsc-out:", hex);
} catch (e) {
  done("lsc-error:", String((e && e.stack) || e));
}
</script>
"#;

/// In Chrome, each `lib.mjs` frame of the stack maps, by the map, to the
/// statement that called the method, then the one that called that, then
/// the export.
#[test]
fn a_chrome_stack_maps_to_the_lsc_lines() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the browser source map test is skipped");
        return;
    };
    let dir = build("chrome");
    write(&dir.join("page.html"), &PAGE.replace("@CALL@", CALL));
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = String::from_utf8_lossy(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let stack = String::from_utf8(output).unwrap();
    let decoded = decode_lines(&mappings(&dir));
    // Each `lib.mjs:<line>:<column>` frame's line, mapped where it has a
    // segment.
    let mut mapped = Vec::new();
    for (at, _) in stack.match_indices("lib.mjs:") {
        let rest = &stack[at + "lib.mjs:".len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let line: usize = digits.parse().unwrap_or_else(|_| panic!("no line after `lib.mjs:` in:\n{stack}"));
        if let Some(Some(source)) = decoded.get(line - 1) {
            mapped.push(*source as u32);
        }
    }
    let want: Vec<u32> = ["s = consume(p.stack(), h(n)!)", "r = tracedInner(p, n)", "pub fn traced("]
        .into_iter()
        .map(source_line)
        .collect();
    assert_eq!(mapped, want, "the stack:\n{stack}");
}

/// A page's entry (`--target dom`): `show` writes the text, and
/// `main` calls it.
const PAGE_SOURCE: &str = "fn show[dom](t: str):
  dom.writeText(t)

fn main[dom]():
  show(\"mapped\")
";

/// The forms that build a page's entry, `<out>.mjs` and its map: lsc's,
/// and lsc2's two.
fn page_forms() -> [(&'static str, PathBuf, &'static [&'static str]); 3] {
    let lsc_bound = shared_lsc::lsc().to_path_buf();
    [
        ("lsc", PathBuf::from(lsc_test_compiler::path()), &["build", "--target", "dom"]),
        ("bound-build", lsc_bound.clone(), &["build", "--target", "dom"]),
        ("bound", lsc_bound, &["--target", "dom"]),
    ]
}

/// Builds `PAGE_SOURCE` into `<dir>/<form>/page.mjs` with each of
/// `page_forms`; the directory.
fn build_page(name: &str) -> PathBuf {
    let dir = fresh(name);
    write(&dir.join("page.dom.lsc"), PAGE_SOURCE);
    for (form, compiler, words) in page_forms() {
        std::fs::create_dir_all(dir.join(form)).unwrap();
        let built = Command::new(compiler)
            .current_dir(&dir)
            .args(words)
            .args(["page.dom.lsc", "-o"])
            .arg(format!("{form}/page"))
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{form}: the page did not build:\n{}{}",
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
    }
    dir
}

/// A page's entry writes its map beside it, as a node build does, and its
/// last line names it: lsc2 writes
/// lsc's module and map in both its build forms.
#[test]
fn a_page_writes_its_map_and_names_it() {
    let dir = build_page("page-map");
    let module = std::fs::read_to_string(dir.join("lsc/page.mjs")).unwrap();
    let map = std::fs::read_to_string(dir.join("lsc/page.mjs.map")).unwrap();
    assert!(module.ends_with("\n//# sourceMappingURL=page.mjs.map\n"), "the page's last line names no map");
    let head =
        "{\"version\":3,\"file\":\"page.mjs\",\"sources\":[\"../page.dom.lsc\"],\"names\":[],\"mappings\":\"";
    assert!(map.starts_with(head), "the map starts otherwise:\n{}", &map[..map.len().min(300)]);
    let mappings = &map[head.len()..map.len() - 3];
    let lines: Vec<&str> = module.lines().collect();
    let ready = lines.iter().position(|l| *l == "// --- runtime ready ---").expect("a ready marker");
    let decoded = decode_lines(mappings);
    let at = |text: &str| {
        let line = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no `{text}`"));
        assert!(line > ready, "`{text}` is in the runtime");
        decoded.get(line).copied().flatten()
    };
    assert_eq!(at("$domWriteText($v_t)"), Some(2), "the module:\n{}", lines[ready..].join("\n"));
    assert_eq!(at("$f_show(\"mapped\")"), Some(5), "the module:\n{}", lines[ready..].join("\n"));
    assert!(decoded.iter().take(ready).all(Option::is_none), "a runtime line has a segment");
    for form in ["bound-build", "bound"] {
        assert_eq!(
            std::fs::read_to_string(dir.join(form).join("page.mjs")).unwrap(),
            module,
            "{form}'s page"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(form).join("page.mjs.map")).unwrap(),
            map,
            "{form}'s map"
        );
    }
}

/// The page: a script that runs before the module wraps
/// `Document.prototype.createTextNode`, which the module captures at load,
/// so `dom.writeText`'s call of it writes the stack there, as the hex of
/// its UTF-8 bytes (tests/support/chrome.rs, `page_output`).
const STACK_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>a page's stack</title>
<pre id="out">lsc-none</pre>
<div id="app">the server's text</div>
<script>
const lscMake = Document.prototype.createTextNode;
Document.prototype.createTextNode = function (text) {
  const stack = String(new Error("probe").stack);
  let hex = "";
  for (const b of new TextEncoder().encode(stack)) hex += b.toString(16).padStart(2, "0");
  document.getElementById("out").textContent = "lsc-out:" + hex + ":lsc-end";
  return lscMake.call(this, text);
};
</script>
<script type="module" src="lsc/page.mjs" data-lsc-root="app"></script>
"#;

/// In Chrome, a page's stack resolves through its map to its `.dom.lsc`
/// lines: each `page.mjs` frame with a segment maps, in order, to
/// `dom.writeText(t)` in `show`, then `show("mapped")` in `main`; the
/// runtime's own frames have none.
#[test]
fn a_chrome_page_stack_maps_to_the_dom_lsc_lines() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the page source map test is skipped");
        return;
    };
    let dir = build_page("page-chrome");
    write(&dir.join("page.html"), STACK_PAGE);
    let run = chrome::run_page(&chrome, &dir, "page.html");
    let dom = String::from_utf8_lossy(&run.stdout);
    let output = chrome::page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let stack = String::from_utf8(output).unwrap();
    let map = std::fs::read_to_string(dir.join("lsc/page.mjs.map")).unwrap();
    let head =
        "{\"version\":3,\"file\":\"page.mjs\",\"sources\":[\"../page.dom.lsc\"],\"names\":[],\"mappings\":\"";
    let decoded = decode_lines(&map[head.len()..map.len() - 3]);
    let mut frames = 0;
    let mut mapped = Vec::new();
    for (at, _) in stack.match_indices("page.mjs:") {
        let rest = &stack[at + "page.mjs:".len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let line: usize = digits.parse().unwrap_or_else(|_| panic!("no line after `page.mjs:` in:\n{stack}"));
        frames += 1;
        if let Some(Some(source)) = decoded.get(line - 1) {
            mapped.push(*source);
        }
    }
    assert!(frames >= 3, "the stack has {frames} page.mjs frames:\n{stack}");
    assert_eq!(mapped, [2, 5], "the stack:\n{stack}");
    assert!(dom.contains(">mapped</div>"), "the page did not write its text:\n{dom}");
}

/// A page build whose map would be its source fails, in lsc and in lsc2's
/// two build forms, and leaves the source as it was; so does one whose map
/// is a link to its module.
#[test]
fn no_page_build_writes_its_map_over_a_source_or_its_module() {
    let dir = fresh("page-overwrite");
    let source = "fn main[dom]():\n  dom.writeText(\"x\")\n";
    write(&dir.join("page.dom.lsc"), source);
    std::os::unix::fs::symlink("page.dom.lsc", dir.join("over.mjs.map")).unwrap();
    std::os::unix::fs::symlink("linked.mjs", dir.join("linked.mjs.map")).unwrap();
    for (form, compiler, words) in page_forms() {
        let run = Command::new(&compiler)
            .current_dir(&dir)
            .args(words)
            .args(["page.dom.lsc", "-o", "over"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{form} wrote its map over page.dom.lsc");
        assert!(
            stderr.contains("building page.dom.lsc would overwrite it; pass `-o <out>`"),
            "{form} failed otherwise:\n{stderr}"
        );
        assert_eq!(std::fs::read_to_string(dir.join("page.dom.lsc")).unwrap(), source);
        assert!(!dir.join("over.mjs").exists(), "{form} wrote over.mjs");
        let _ = std::fs::remove_file(dir.join("linked.mjs"));
        let run = Command::new(&compiler)
            .current_dir(&dir)
            .args(words)
            .args(["page.dom.lsc", "-o", "linked"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{form} wrote its map over its module and passed");
        assert!(
            stderr.contains("linked.mjs is not what this build wrote: two of its outputs (`.mjs`, `.mjs.map`, `.d.mts`) are links to one file; remove the link, or build to another `-o`"),
            "{form} failed otherwise:\n{stderr}"
        );
    }
}

/// lsc's and lsc2's two forms of a node build of `lib.lsc` to `out.mjs`.
fn node_builds() -> [(&'static str, Command); 3] {
    let lsc_bound = shared_lsc::lsc();
    [
        ("lsc build", {
            let mut c = Command::new(lsc_test_compiler::path());
            c.args(["build", "--target", "node", "lib.lsc", "-o", "out"]);
            c
        }),
        ("bound build", {
            let mut c = Command::new(lsc_bound);
            c.args(["build", "--target", "node", "lib.lsc", "-o", "out"]);
            c
        }),
        ("lsc --target node", {
            let mut c = Command::new(lsc_bound);
            c.args(["--target", "node", "lib.lsc", "-o", "out"]);
            c
        }),
    ]
}

/// A build whose map would be a file it read fails, in lsc and in lsc2's
/// two build forms, and leaves the file as it was.
#[test]
fn no_build_writes_its_map_over_a_source() {
    let dir = fresh("overwrite");
    write(&dir.join("lib.lsc"), "pub fn one() -> int:\n  1\n");
    std::os::unix::fs::symlink("lib.lsc", dir.join("out.mjs.map")).unwrap();
    for (form, mut command) in node_builds() {
        let run = command.current_dir(&dir).output().unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{form} wrote its map over lib.lsc");
        assert!(
            stderr.contains("building lib.lsc would overwrite it; pass `-o <out>`"),
            "{form} failed otherwise:\n{stderr}"
        );
        assert_eq!(std::fs::read_to_string(dir.join("lib.lsc")).unwrap(), "pub fn one() -> int:\n  1\n");
        assert!(!dir.join("out.mjs").exists(), "{form} wrote out.mjs");
    }
}

/// A build two of whose outputs are one file fails, in lsc and in lsc2's
/// two build forms: here `out.mjs.map` is a link to `out.mjs`, dangling
/// before the build, so the map's write replaces the module.
#[test]
fn a_map_linked_to_its_module_fails_the_build() {
    let dir = fresh("linked");
    write(&dir.join("lib.lsc"), "pub fn one() -> int:\n  1\n");
    std::os::unix::fs::symlink("out.mjs", dir.join("out.mjs.map")).unwrap();
    for (form, mut command) in node_builds() {
        let _ = std::fs::remove_file(dir.join("out.mjs"));
        let run = command.current_dir(&dir).output().unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{form} wrote its map over its module and passed");
        assert!(
            stderr.contains("out.mjs is not what this build wrote: two of its outputs (`.mjs`, `.mjs.map`, `.d.mts`) are links to one file; remove the link, or build to another `-o`"),
            "{form} failed otherwise:\n{stderr}"
        );
    }
}

/// An output the build writes but cannot read back is a read error,
/// not two linked outputs. Here `out.mjs` is write-only (mode 0200), so
/// lsc and lsc2's two build forms each write it, fail to read it back and
/// say so. Skipped where the mode does not stop a read (as root).
#[test]
fn an_output_that_cannot_be_read_back_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh("write-only");
    write(&dir.join("lib.lsc"), "pub fn one() -> int:\n  1\n");
    let out = dir.join("out.mjs");
    write(&out, "");
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o200)).unwrap();
    if std::fs::read(&out).is_ok() {
        eprintln!("skipping: a write-only file reads here");
        return;
    }
    for (form, mut command) in node_builds() {
        let run = command.current_dir(&dir).output().unwrap();
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{form} passed without reading out.mjs back");
        assert!(stderr.contains("cannot read back out.mjs: "), "{form} failed otherwise:\n{stderr}");
        assert!(!stderr.contains("is not what this build wrote"), "{form} blamed a link:\n{stderr}");
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o200, "{form} replaced out.mjs");
    }
}

/// A build of two files: node's `SourceMap` reads each probe's line as its
/// own file, line and column, and lsc2's map of the build is lsc's.
#[test]
fn each_file_of_a_two_file_build_maps_to_itself() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("two-files");
    write(&dir.join("a.lsc"), "pub fn one(n: int) -> int:\n  two(n)\n");
    write(
        &dir.join("b.lsc"),
        "// The second file.\n\nfn two(n: int) -> int:\n  if n > 1:\n    return 3\n  n\n",
    );
    let compilers =
        [(PathBuf::from(lsc_test_compiler::path()), "out"), (shared_lsc::lsc().to_path_buf(), "out2")];
    for (compiler, out) in compilers {
        std::fs::create_dir_all(dir.join(out)).unwrap();
        let built = Command::new(compiler)
            .current_dir(&dir)
            .args(["build", "--target", "node", "a.lsc", "b.lsc", "-o"])
            .arg(format!("{out}/lib"))
            .output()
            .unwrap();
        assert!(built.status.success(), "{out}: {}", String::from_utf8_lossy(&built.stderr));
    }
    let map = std::fs::read_to_string(dir.join("out/lib.mjs.map")).unwrap();
    assert_eq!(map, std::fs::read_to_string(dir.join("out2/lib.mjs.map")).unwrap(), "lsc's map differs");
    assert!(map.contains("\"sources\":[\"../a.lsc\",\"../b.lsc\"]"), "the sources differ:\n{map}");
    let module = std::fs::read_to_string(dir.join("out/lib.mjs")).unwrap();
    let lines: Vec<String> = module.lines().map(str::to_string).collect();
    let ready = lines.iter().position(|l| l == "// --- runtime ready ---").expect("a ready marker");
    // Each probe: text its generated line holds, and the file, 1-based line
    // and 0-based column it maps to: a function's is its `fn`'s, after `pub `.
    let probes = [
        ("function $f_one(", "../a.lsc:1:4"),
        ("function $f_two(", "../b.lsc:3:0"),
        ("if (($v_n > 1n)) {", "../b.lsc:4:2"),
        ("return 3n;", "../b.lsc:5:4"),
    ];
    let queries: Vec<usize> = probes.iter().map(|(text, _)| generated_line(&lines, ready, text)).collect();
    write(
        &dir.join("decode.mjs"),
        &format!(
            r#"import {{ SourceMap }} from "node:module";
import {{ readFileSync }} from "node:fs";
const map = new SourceMap(JSON.parse(readFileSync("out/lib.mjs.map", "utf8")));
for (const line of {queries:?}) {{
  const e = map.findEntry(line, 0);
  console.log(e.originalSource + ":" + (e.originalLine + 1) + ":" + e.originalColumn);
}}
"#
        ),
    );
    let run = Command::new("node").arg("decode.mjs").current_dir(&dir).output().unwrap();
    assert!(run.status.success(), "node failed:\n{}", String::from_utf8_lossy(&run.stderr));
    let got: Vec<String> = String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect();
    let want: Vec<String> = probes.iter().map(|(_, want)| want.to_string()).collect();
    assert_eq!(got, want, "the module:\n{}", lines[ready..].join("\n"));
}

/// A line
/// separator (U+2028) in a comment before a mapped statement, which node and
/// an editor count as a line break and lsc did not, so every later line of
/// the map was one off for them. lsc and lsc2 refuse it at its place; `lsc
/// fix` writes it as `\u{2028}`, and then node's `SourceMap` maps each
/// statement to the line every tool counts, in lsc's map and lsc2's alike.
#[test]
fn a_line_separator_is_refused_and_fixed_before_it_shifts_a_map() {
    if !node_available() {
        eprintln!("skipping: `node` is not on PATH");
        return;
    }
    let dir = fresh("line-separator");
    let source = concat!(
        "// A note\u{2028}that an editor shows on two lines.\n",
        "pub fn one(n: int) -> int:\n  if n > 1:\n    return 3\n  n\n",
    );
    write(&dir.join("a.lsc"), source);
    let compilers =
        [(PathBuf::from(lsc_test_compiler::path()), "out"), (shared_lsc::lsc().to_path_buf(), "out2")];
    let build = |compiler: &Path, out: &str| {
        std::fs::create_dir_all(dir.join(out)).unwrap();
        Command::new(compiler)
            .current_dir(&dir)
            .args(["build", "--target", "node", "a.lsc", "-o"])
            .arg(format!("{out}/lib"))
            .output()
            .unwrap()
    };
    let refused = "a.lsc:1:10: error: a line separator (U+2028) in source text";
    for (compiler, out) in &compilers {
        let built = build(compiler, out);
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(!built.status.success() && stderr.contains(refused), "{out}: {stderr}");
    }
    let fixed =
        Command::new(lsc_test_compiler::path()).current_dir(&dir).args(["fix", "a.lsc"]).output().unwrap();
    assert!(fixed.status.success(), "lsc fix: {}", String::from_utf8_lossy(&fixed.stderr));
    let text = std::fs::read_to_string(dir.join("a.lsc")).unwrap();
    assert!(text.starts_with("// A note\\u{2028}that an editor"), "{text}");
    for (compiler, out) in &compilers {
        let built = build(compiler, out);
        assert!(built.status.success(), "{out}: {}", String::from_utf8_lossy(&built.stderr));
    }
    let map = std::fs::read_to_string(dir.join("out/lib.mjs.map")).unwrap();
    assert_eq!(map, std::fs::read_to_string(dir.join("out2/lib.mjs.map")).unwrap(), "lsc's map differs");
    let module = std::fs::read_to_string(dir.join("out/lib.mjs")).unwrap();
    let lines: Vec<String> = module.lines().map(str::to_string).collect();
    let ready = lines.iter().position(|l| l == "// --- runtime ready ---").expect("a ready marker");
    let probes = [("function $f_one(", 2), ("if (($v_n > 1n)) {", 3), ("return 3n;", 4)];
    let queries: Vec<usize> = probes.iter().map(|(text, _)| generated_line(&lines, ready, text)).collect();
    write(
        &dir.join("decode.mjs"),
        &format!(
            r#"import {{ SourceMap }} from "node:module";
import {{ readFileSync }} from "node:fs";
const map = new SourceMap(JSON.parse(readFileSync("out/lib.mjs.map", "utf8")));
for (const line of {queries:?}) {{
  console.log(map.findEntry(line, 0).originalLine + 1);
}}
"#
        ),
    );
    let run = Command::new("node").arg("decode.mjs").current_dir(&dir).output().unwrap();
    assert!(run.status.success(), "node failed:\n{}", String::from_utf8_lossy(&run.stderr));
    let got: Vec<String> = String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect();
    let want: Vec<String> = probes.iter().map(|(_, line)| line.to_string()).collect();
    assert_eq!(got, want, "the module:\n{}", lines[ready..].join("\n"));
    // And node counts the fixed source's lines as lsc does.
    let counted = text.split(['\n', '\r', '\u{2028}', '\u{2029}']).count();
    assert_eq!(counted, text.split('\n').count(), "{text:?}");
}

/// The second file of `columns_count_utf16_units`: a statement after `é`
/// (2 bytes, 1 UTF-16 unit) on its line, and one after `😀𝔸` (4 bytes and 2
/// units each), past a line of its own that holds `😀`.
const WIDE: &str = "// Text past U+FFFF: 😀.\nfn three(s: str) -> int:\n  if s == \"é\": return 1\n  if s == \"😀𝔸\": return 2\n  0\n";

/// A column counts UTF-16 code units, as ECMA-426, Chrome and node count
/// one, not bytes or chars. In a one-file build, a two-file build
/// and a build whose file imports a module (lsc2 joins its loaded
/// files' texts), node's `SourceMap` reads each `return` at its UTF-16
/// column, and lsc2's map, from both its build forms, is lsc's.
#[test]
fn columns_count_utf16_units() {
    // Without node, only the maps are compared.
    let node = node_available();
    if !node {
        eprintln!("skipping node's reading of the maps: `node` is not on PATH");
    }
    let dir = fresh("utf16-columns");
    let caller = "pub fn one(s: str) -> int:\n  three(s)\n";
    write(&dir.join("lib.lsc"), &format!("{caller}\n{WIDE}"));
    write(&dir.join("a.lsc"), caller);
    write(&dir.join("b.lsc"), WIDE);
    write(&dir.join("imp.lsc"), "import wide\n\npub fn one(s: str) -> int:\n  wide.three(s)\n");
    std::fs::create_dir_all(dir.join("wide")).unwrap();
    write(&dir.join("wide/wide.lsc"), &WIDE.replace("fn three", "pub fn three"));
    // Each build: its sources, and the file, 1-based line and 0-based column
    // of `return 1n;` and of `return 2n;`. Bytes would give 16 and 22, chars
    // 15 and 16.
    let builds: [(&str, &[&str], [&str; 2]); 3] = [
        ("one", &["lib.lsc"], ["../lib.lsc:6:15", "../lib.lsc:7:18"]),
        ("two", &["a.lsc", "b.lsc"], ["../b.lsc:3:15", "../b.lsc:4:18"]),
        ("imported", &["imp.lsc"], ["../wide/wide.lsc:3:15", "../wide/wide.lsc:4:18"]),
    ];
    let lsc_bound = shared_lsc::lsc();
    for (name, files, want) in builds {
        let forms: [(&str, &Path, &[&str]); 3] = [
            ("lsc", Path::new(lsc_test_compiler::path()), &["build", "--target", "node"]),
            ("bound-build", lsc_bound, &["build", "--target", "node"]),
            ("bound", lsc_bound, &["--target", "node"]),
        ];
        for (form, compiler, words) in forms {
            let out = format!("{name}-{form}");
            std::fs::create_dir_all(dir.join(&out)).unwrap();
            let built = Command::new(compiler)
                .current_dir(&dir)
                .args(words)
                .args(files)
                .arg("-o")
                .arg(format!("{out}/lib"))
                .output()
                .unwrap();
            assert!(built.status.success(), "{out}: {}", String::from_utf8_lossy(&built.stderr));
        }
        let map = std::fs::read_to_string(dir.join(format!("{name}-lsc/lib.mjs.map"))).unwrap();
        for form in ["bound-build", "bound"] {
            let other = std::fs::read_to_string(dir.join(format!("{name}-{form}/lib.mjs.map"))).unwrap();
            assert_eq!(map, other, "{name}: {form}'s map differs from lsc's");
        }
        if !node {
            continue;
        }
        let module = std::fs::read_to_string(dir.join(format!("{name}-lsc/lib.mjs"))).unwrap();
        let lines: Vec<String> = module.lines().map(str::to_string).collect();
        let ready = lines.iter().position(|l| l == "// --- runtime ready ---").expect("a ready marker");
        let queries: Vec<usize> =
            ["return 1n;", "return 2n;"].iter().map(|text| generated_line(&lines, ready, text)).collect();
        write(
            &dir.join(format!("{name}.mjs")),
            &format!(
                r#"import {{ SourceMap }} from "node:module";
import {{ readFileSync }} from "node:fs";
const map = new SourceMap(JSON.parse(readFileSync("{name}-lsc/lib.mjs.map", "utf8")));
for (const line of {queries:?}) {{
  const e = map.findEntry(line, 0);
  console.log(e.originalSource + ":" + (e.originalLine + 1) + ":" + e.originalColumn);
}}
"#
            ),
        );
        let run = Command::new("node").arg(format!("{name}.mjs")).current_dir(&dir).output().unwrap();
        assert!(run.status.success(), "node failed:\n{}", String::from_utf8_lossy(&run.stderr));
        let got: Vec<String> = String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect();
        assert_eq!(got, want, "{name}: the module:\n{}", lines[ready..].join("\n"));
    }
}

/// A library whose code calls `json.encode<T>` and `json.decode<T>`, so the
/// linker writes their codecs (compiler/lsc/json_codec.lsc): a struct of
/// ints, a list and a nullable field, and a union, whose decoder tries each
/// member.
const CODECS: &str = "import lsc/json

struct Point:
  x: int
  y: int
  tags: List<int>
  note: str | null

struct Circle:
  r: int

type Shape = Point | Circle

pub fn roundTrip(x: int) -> int:
  text = json.encode<Point>(Point(x: x, y: 2, tags: [x], note: null))
  if text is str:
    p = json.decode<Point>(text)
    if p is Point: return p.x
  shape = json.decode<Shape>(\"{\\\"r\\\": 1}\")
  if shape is Circle: return shape.r
  0
";

/// The JSON codecs are parsed from their own generated text, so their
/// positions are lines of that text, not of the program: each line of every
/// codec function has no mapping, while the library's own function keeps
/// its line, and lsc2's maps, from both its build forms, are lsc's.
#[test]
fn json_codec_lines_are_unmapped() {
    let dir = fresh("codecs");
    write(&dir.join("lib.lsc"), CODECS);
    let lsc_bound = shared_lsc::lsc();
    let forms: [(&str, &Path, &[&str]); 3] = [
        ("lsc", Path::new(lsc_test_compiler::path()), &["build", "--target", "node"]),
        ("bound-build", lsc_bound, &["build", "--target", "node"]),
        ("bound", lsc_bound, &["--target", "node"]),
    ];
    for (form, compiler, words) in forms {
        // Not `lsc/`, which would be the `lsc` package beside the source.
        std::fs::create_dir_all(dir.join(format!("out-{form}"))).unwrap();
        let built = Command::new(compiler)
            .current_dir(&dir)
            .args(words)
            .args(["lib.lsc", "-o"])
            .arg(format!("out-{form}/lib"))
            .output()
            .unwrap();
        assert!(built.status.success(), "{form}: {}", String::from_utf8_lossy(&built.stderr));
    }
    let map = std::fs::read_to_string(dir.join("out-lsc/lib.mjs.map")).unwrap();
    for form in ["bound-build", "bound"] {
        let other = std::fs::read_to_string(dir.join(format!("out-{form}/lib.mjs.map"))).unwrap();
        assert_eq!(map, other, "{form}'s map differs from lsc's");
    }
    // The codecs' functions, by the names `lsc expand` gives them.
    let codecs = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["expand", "lib.lsc", "--target", "wire"])
        .output()
        .unwrap();
    assert!(codecs.status.success(), "lsc expand: {}", String::from_utf8_lossy(&codecs.stderr));
    let names: Vec<String> = String::from_utf8_lossy(&codecs.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("fn ")?.split_once('(').map(|(name, _)| name.to_string()))
        .collect();
    assert!(names.len() >= 6, "too few codecs: {names:?}");
    let module = std::fs::read_to_string(dir.join("out-lsc/lib.mjs")).unwrap();
    let lines: Vec<&str> = module.lines().collect();
    // Source 0 is the library itself; lsc/json's modules follow it.
    assert!(map.contains("\"sources\":[\"../lib.lsc\","), "the map's first source:\n{map}");
    let start = mappings_start(&map);
    let decoded = decode_places(&map[start..map.len() - 3]);
    let mut found = 0;
    for name in &names {
        let call = format!("{name}(");
        // A sure type's fallible encoder that no entry calls (the encode-bridge design:
        // a direct call uses `typedEncodeSure<n>`) is left out of
        // the module as unused, so it has no lines to map.
        let Some(first) = lines.iter().position(|l| l.starts_with("function ") && l.contains(&call)) else {
            let fallible_encoder = name
                .strip_prefix("typedEncode")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            assert!(fallible_encoder, "no function for the codec `{name}` in the module");
            continue;
        };
        found += 1;
        let last = first + lines[first..].iter().position(|l| *l == "}").expect("the codec's `}`");
        for (i, line) in lines.iter().enumerate().take(last + 1).skip(first) {
            assert_eq!(
                decoded.get(i).copied().flatten(),
                None,
                "the codec `{name}`'s line {i}, `{line}`, is mapped"
            );
        }
    }
    assert!(found >= 6, "too few codecs in the module: {found} of {names:?}");
    // The library's own function still maps to its `pub fn` line.
    let own =
        lines.iter().position(|l| l.starts_with("function $f_roundTrip(")).expect("roundTrip's function");
    let want = CODECS.lines().position(|l| l.starts_with("pub fn roundTrip(")).unwrap() as i64 + 1;
    // Its line of lib.lsc, source 0, not that line of another file.
    assert_eq!(decoded.get(own).copied().flatten(), Some((0, want)), "roundTrip's `function` line");
}

/// Where a map's `mappings` string starts.
fn mappings_start(map: &str) -> usize {
    let key = "\"mappings\":\"";
    map.find(key).expect("a mappings key") + key.len()
}
