//! lsc/regex's `compile` and `compileBacktracking` keep what they return,
//! by the pattern's text, on the JS targets. A program prints on node what it prints natively,
//! where each call compiles: for a pattern compiled again and again, for
//! more patterns than the keep holds, for an invalid pattern, for a kept
//! struct a caller then changes, for a backtracking regex given another
//! step budget, and for a pattern too long to keep. The keep stays inside
//! its weight bound, holds no string a pattern was cut from, and a host
//! given a kept regex by a library's export cannot change it. lib/regex's
//! cases pass through `lsc/regex` on node as natively too.
//!
//! The whole file skips cleanly when `node` is not on PATH, except on CI.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if !found {
        eprintln!("skipping: node is not installed");
    }
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_regex_kept")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `source` as main.lsc, built natively with `lsc build`, run, and its
/// standard output.
fn run_native(name: &str, source: &str) -> String {
    let dir = workspace(&format!("{name}-native"), &[("main.lsc", source)]);
    let built = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "main"]);
    assert!(built.status.success(), "{name}: native build:\n{}", text(&built.stderr));
    let out = Command::new(dir.join("main")).output().unwrap();
    assert!(out.status.success(), "{name}: native run:\n{}", text(&out.stderr));
    text(&out.stdout)
}

/// `source` as main.lsc, built with `lsc build --target node --main`: the
/// script's path.
fn build_node(name: &str, source: &str) -> PathBuf {
    let dir = workspace(name, &[("main.lsc", source)]);
    let built = lsc(&dir, &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(built.status.success(), "{name}: build:\n{}", text(&built.stderr));
    dir.join("main.mjs")
}

/// `script` run under node, and its standard output.
fn run_node(script: &Path) -> String {
    let out = Command::new("node").arg(script).output().unwrap();
    assert!(out.status.success(), "{}: run:\n{}", script.display(), text(&out.stderr));
    text(&out.stdout)
}

/// `tests/golden_node.rs`'s poisoned prelude, put after the runtime-ready
/// marker, as tests/l2_regex.rs does: the keep's maps call the `Map`
/// methods the runtime took at load, never the ones a program replaced.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

/// Each case the keep meets. `grown` changes the kept struct's `names`
/// through a `mut` binding of its own, twice; the struct the next call
/// gets must not hold those names. 300 patterns are more than the 256 the
/// keep holds, so `k0(x|y)` is compiled again. A 4,200-unit pattern is
/// past the 4,096 UTF-16 units a kept pattern may have.
const EDGES: &str = r#"import lsc/regex

fn shown(r: regex.Regex | regex.RegexError, text: str) -> str:
  if r is regex.RegexError: return f'error at ${r.at}: ${r.message}'
  found = r.findAll(text).length()
  f'${r.pattern.length()} ${r.groupCount()} ${found} ${r.split(text).join("|")}'

fn grown(p: str) -> int | regex.RegexError:
  mut own = regex.compile(p)!
  now own.names.push("extra")
  now own.names.push("more")
  own.names.length()

fn main[log]():
  for text in ["xaab ab b aaa", "xaab ab b aaa", "bab"]:
    _ <= log.out(shown(regex.compile("(a+)(b*)"), text))
  let i = 0
  let matched = 0
  while i < 300:
    r = regex.compile(f'k${i}(x|y)')
    if r is regex.Regex and r.matches(f'..k${i}y'): now matched = matched.add(1, saturate)
    now i = i + 1
  _ <= log.out(f'matched ${matched}')
  _ <= log.out(shown(regex.compile("k0(x|y)"), "k0x k0y k1x"))
  _ <= log.out(shown(regex.compile("k299(x|y)"), "k299x"))
  for p in ["(a", "a{2,1}", "(a", "[a-"]:
    _ <= log.out(shown(regex.compile(p), "a"))
  for p in ["(q)(r)", "(q)(r)"]:
    n = grown(p) catch -1
    _ <= log.out(f'grown ${n}')
  kept = regex.compile("(q)(r)")
  if kept is regex.Regex: _ <= log.out(f'kept ${kept.names.length()} ${kept.groupCount()}')
  b = regex.compileBacktracking(raw'(a)\1')
  if b is regex.BacktrackRegex: _ <= log.out(f'steps ${b.max_steps} ${b.withMaxSteps(5).max_steps}')
  c = regex.compileBacktracking(raw'(a)\1')
  if c is regex.BacktrackRegex: _ <= log.out(f'steps again ${c.max_steps}')
  let long = "a"
  while long.length() < 4200:
    now long = long + "b"
  for text in [long + " " + long, long]:
    _ <= log.out(shown(regex.compile(long), text))
"#;

/// A program build starts each of the two functions with the lookup and
/// runs its body only on a miss, on a copy of the pattern, and a program
/// without lsc/regex carries none of the keep.
#[test]
fn a_program_keeps_what_regex_compile_returns() {
    let script = build_node("lines", EDGES);
    let module = std::fs::read_to_string(&script).unwrap();
    for (function, slot, kind) in [
        ("$f_lsc_mregex_mcompile(", 0, "lsc::regex::Regex"),
        ("$f_lsc_mregex_mcompileBacktracking(", 1, "lsc::regex::BacktrackRegex"),
    ] {
        let start = module.find(&format!("function {function}")).unwrap_or_else(|| panic!("no {function}"));
        let lines: Vec<&str> = module[start..].lines().skip(1).take(4).map(str::trim).collect();
        assert_eq!(
            lines,
            [
                format!("const $kept = $keepGet({slot}, $v_pattern);").as_str(),
                "if ($kept !== undefined) return $kept;",
                "$v_pattern = $keepFlat($v_pattern);",
                format!("return $keepPut({slot}, $v_pattern, \"{kind}\", (() => {{").as_str(),
            ],
            "{function}"
        );
    }
    assert!(
        module.contains("function $keepGet(")
            && module.contains("function $keepPut(")
            && module.contains("function $keepFlat(")
    );
    let plain = build_node("plain", "fn main[log]():\n  _ <= log.out(\"hi\")\n");
    let plain = std::fs::read_to_string(&plain).unwrap();
    assert!(!plain.contains("$keepGet") && !plain.contains("$keptMaps"), "a program without regex keeps");
}

/// Each case in `EDGES` prints on node, plain and under the poisoned
/// prelude, what it prints natively.
#[test]
fn kept_regexes_behave_as_native_ones_do() {
    let native = run_native("edges", EDGES);
    let lines: Vec<&str> = native.lines().collect();
    assert_eq!(lines.len(), 17, "{native}");
    assert_eq!(lines[3], "matched 300", "{native}");
    assert_eq!(lines[10], lines[11], "{native}");
    assert!(lines[10].starts_with("grown "), "{native}");
    assert!(lines[15].starts_with("4200 "), "{native}");
    if !node_available() {
        return;
    }
    let script = build_node("edges", EDGES);
    for script in [script.clone(), poisoned(&script)] {
        let node = run_node(&script);
        for (i, (want, got)) in native.lines().zip(node.lines()).enumerate() {
            assert_eq!(want, got, "{}: line {} differs", script.display(), i + 1);
        }
        assert_eq!(native, node, "{}", script.display());
    }
}

/// Ten 17-byte patterns, each about 12,000 instructions compiled: more
/// than the keep's weight bound holds at once, so it drops the ones used
/// longest ago, and `k0` is compiled again. `(?:a{1000}){45}x`, 16 bytes
/// and about 45,000 instructions, weighs more than one entry may, and is
/// not kept.
const HEAVY: &str = r#"import lsc/regex

fn main[log]():
  let i = 0
  while i < 10:
    r = regex.compile("(?:a{1000}){12}k" + i.text())
    if r is regex.Regex: _ <= log.out(f'${i} ${r.pattern.length()} ${r.matches("k")}')
    now i = i + 1
  again = regex.compile("(?:a{1000}){12}k0")
  if again is regex.Regex: _ <= log.out(f'again ${again.matches("a")}')
  big = regex.compile("(?:a{1000}){45}x")
  if big is regex.Regex: _ <= log.out(f'big ${big.matches("x")}')
"#;

/// What the keep holds when the program exits, written to standard error
/// by a line added after the module: its weight, the sum of its entries'
/// weights, and how many entries each map holds.
const EXIT_PROBE: &str = "\nprocess.on(\"exit\", () => {\n  let sum = 0;\n  const sizes = [];\n  for (const m of $keptMaps) {\n    sizes.push(m.size);\n    m.forEach((e) => {\n      sum += e.w;\n    });\n  }\n  process.stderr.write(`kept ${$keptWeight} ${sum} ${sizes.join(\" \")}\\n`);\n});\n";

/// Heavy patterns print on node what they print natively, and the keep
/// never weighs more than its bound: it holds some of them, not all, and
/// its count of what it holds is the sum of its entries'.
#[test]
fn the_keep_holds_no_more_than_its_weight_bound() {
    let native = run_native("heavy", HEAVY);
    assert_eq!(native.lines().count(), 12, "{native}");
    if !node_available() {
        return;
    }
    let script = build_node("heavy", HEAVY);
    let mut module = std::fs::read_to_string(&script).unwrap();
    module.push_str(EXIT_PROBE);
    std::fs::write(&script, module).unwrap();
    let out = Command::new("node").arg(&script).output().unwrap();
    assert!(out.status.success(), "heavy: run:\n{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), native);
    let stderr = text(&out.stderr);
    let line = stderr.lines().find_map(|l| l.strip_prefix("kept ")).unwrap_or_else(|| panic!("{stderr}"));
    let words: Vec<u64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
    let [weight, sum, compiled, backtracking] = words[..] else { panic!("{line}") };
    eprintln!("the keep at exit: weight {weight}, {compiled} and {backtracking} entries");
    assert_eq!(weight, sum, "{line}");
    assert!(weight > 0 && weight <= 524_288, "{line}");
    assert!((1..10).contains(&compiled), "{line}");
    assert_eq!(backtracking, 0, "{line}");
}

/// Four 32-unit patterns, each cut from the front of a string of about
/// 8 MiB, compiled by both functions, then compiled again, each cut from
/// a new string: four misses and four hits a function. On V8 each piece
/// points into its whole string, so a keep that held the caller's piece,
/// or the group name `a_long_group_name` (17 units) cut from it, would
/// hold up to eight of the strings, 64 MiB. Four other strings of more
/// than 64 units are cut last, so that the runtime's records of the
/// strings it cut last (`$unitIndex`, compiler/lsc2/carried/jsgen-runtime-strings.js) hold
/// none of the 8 MiB ones, which would hide a hit's pin.
const CUT: &str = r#"import lsc/regex

fn cut(which: int in 0..4, tag: int in 0..8) -> str:
  big = "(?<a_long_group_name>a+)b*|c{2}" + which.text() + "x".repeat(8388608 + tag) + tag.text()
  big.slice(0, 32) ?: ""

fn main[log]():
  let found = 0
  let round = 0
  while round < 8:
    which = if round < 4: round else: round - 4
    p = cut(which, round)
    r = regex.compile(p)
    if r is regex.Regex and r.matches("aab"): now found = found.add(1, saturate)
    b = regex.compileBacktracking(p)
    if b is regex.BacktrackRegex and (b.matches("aab") catch false):
      now found = found.add(1, saturate)
    now round = round + 1
  let others = 0
  let k = 0
  while k < 4:
    s = "z".repeat(100 + k)
    if s.slice(0, 1) is str: now others = others.add(1, saturate)
    now k = k + 1
  _ <= log.out(f'found ${found}, ${others} others cut')
"#;

/// Lines added after the module, which write to standard error when the
/// program exits. `held`: what only the keep holds alive, the heap after a
/// full collection less the heap after the maps are emptied and collected
/// again, then how many entries each map held. `cut`: what a 40-unit
/// piece of an 8 MiB string holds alive, as it is and as `$keepFlat`
/// copies it, each made in a frame of its own so that no stale register
/// holds the string. The second needs no `Map`, which on node 26.4
/// already swaps a key for a copy of its own. `map`: what such a piece
/// holds alive as a `Map`'s key, which says whether `held` can see a pin
/// on this node at all.
const HELD_PROBE: &str = r#"
const $probeMake = (keep) => {
  const big = "y".repeat(8388608) + "z";
  big.codePointAt(0);
  return keep(big.slice(0, 40));
};
const $probeHeld = (keep) => {
  globalThis.gc();
  const base = process.memoryUsage().heapUsed;
  const kept = $probeMake(keep);
  globalThis.gc();
  return `${process.memoryUsage().heapUsed - base} ${kept.length}`;
};
process.on("exit", () => {
  globalThis.gc();
  const before = process.memoryUsage().heapUsed;
  const sizes = [];
  for (const m of $keptMaps) {
    sizes.push(m.size);
    m.clear();
  }
  globalThis.gc();
  process.stderr.write(`held ${before - process.memoryUsage().heapUsed} ${sizes.join(" ")}\n`);
  process.stderr.write(`cut ${$probeHeld((s) => s)} ${$probeHeld($keepFlat)}\n`);
  const m = new Map();
  process.stderr.write(`map ${$probeHeld((s) => (m.set(s, 1), ""))}\n`);
});
"#;

/// A kept pattern holds alive only the keep's own copy of it, whether it
/// was cut from a longer string on a miss or on a hit: what the keep holds
/// is well under one of the 8 MiB strings the patterns were cut from.
/// Without the copy (`$keepFlat`) node 22 held 33.6 MB here. Node 26.4's
/// V8 swaps a string used as a `Map` key for a copy of its own, which the
/// keep's first lookup does, so there this holds with or without the copy;
/// the test says so when no node it finds keeps a key's parent alive (no
/// /opt/node-22*), since then `held` could not have failed.
#[test]
fn the_keep_holds_no_string_a_pattern_was_cut_from() {
    let native = run_native("cut", CUT);
    assert_eq!(native, "found 16, 4 others cut\n");
    if !node_available() {
        return;
    }
    let script = build_node("cut", CUT);
    let mut module = std::fs::read_to_string(&script).unwrap();
    assert!(module.len() < 4 << 20, "the 8 MiB strings are made at run time, not in the module");
    module.push_str(HELD_PROBE);
    std::fs::write(&script, module).unwrap();
    let mut pins = 0;
    for node in nodes() {
        let out = Command::new(&node).arg("--expose-gc").arg(&script).output().unwrap();
        let on = node.display();
        assert!(out.status.success(), "cut on {on}: run:\n{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), native, "on {on}");
        let stderr = text(&out.stderr);
        let line = stderr.lines().find_map(|l| l.strip_prefix("held ")).unwrap_or_else(|| panic!("{stderr}"));
        let words: Vec<i64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
        let [held, compiled, backtracking] = words[..] else { panic!("{line}") };
        eprintln!("{on}: the keep at exit: {held} bytes held, {compiled} and {backtracking} entries");
        assert_eq!((compiled, backtracking), (4, 4), "on {on}: {line}");
        assert!(
            held < 1 << 20,
            "on {on}, the keep holds {held} bytes, so it holds a string a pattern was cut from"
        );
        let line = stderr.lines().find_map(|l| l.strip_prefix("cut ")).unwrap_or_else(|| panic!("{stderr}"));
        let words: Vec<i64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
        let [piece, piece_len, copy, copy_len] = words[..] else { panic!("{line}") };
        eprintln!("{on}: a 40-unit piece of an 8 MiB string holds {piece} bytes, `$keepFlat`'s copy {copy}");
        assert_eq!((piece_len, copy_len), (40, 40), "on {on}: {line}");
        // The probe sees a pin: the piece as it is holds its string.
        assert!(piece > 4 << 20, "on {on}, a piece holds only {piece} bytes, so the probe cannot see a pin");
        assert!(
            copy < 1 << 20,
            "on {on}, `$keepFlat`'s copy holds {copy} bytes, so it points into the string it was cut from"
        );
        let line = stderr.lines().find_map(|l| l.strip_prefix("map ")).unwrap_or_else(|| panic!("{stderr}"));
        let keyed: i64 = line.split(' ').next().unwrap().parse().unwrap();
        eprintln!("{on}: such a piece as a `Map` key holds {keyed} bytes");
        if keyed > 4 << 20 {
            pins += 1;
        }
    }
    if pins == 0 {
        eprintln!(
            "note: no node here keeps a `Map` key's parent string alive (node 22 does), so the keep's \
             `held` check could not have failed; `$keepFlat`'s own check above still ran"
        );
    }
}

/// `node` on PATH, then each node a build host installs under /opt (as
/// /opt/node-22.23.3/bin/node): node 26.4's V8 swaps a string used as a
/// `Map` key for a copy of its own, which hides a pin that node 22's
/// shows.
fn nodes() -> Vec<PathBuf> {
    let mut found = vec![PathBuf::from("node")];
    let Ok(entries) = std::fs::read_dir("/opt") else {
        return found;
    };
    let mut more: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("node-"))
        .map(|e| e.path().join("bin").join("node"))
        .filter(|p| p.is_file())
        .collect();
    more.sort();
    found.extend(more);
    found
}

/// A library that hands a kept regex to its host, in a page build, which
/// may export another package's struct (a lone build may not). A
/// synchronous export copies the lists in its result, so the host
/// changes only its copy; the keep also freezes each list it keeps, so a
/// route that handed out its own struct uncopied would throw. Either way
/// the library's next compile of the pattern is unchanged. `seen` is what
/// that next compile gives: its group count, its program's length, its
/// class count, and whether it finds `text`. An asynchronous export and a
/// JS method's argument send their lists out as frozen copies
/// (`value_out`), which tests/node_boundary.rs covers.
const KEPT_OUT: &str = r#"import lsc/regex

pub fn compiled(p: str) -> regex.Regex | regex.RegexError:
  regex.compile(p)

pub fn seen(p: str, text: str) -> str:
  r = regex.compile(p)
  if r is regex.Regex:
    found = if r.matches(text): "found" else: "missed"
    return f'${r.names.length()} ${r.program.length()} ${r.classes.length()} ${found}'
  "error"
"#;

/// The host: it tries to add names, to cut a program down to its last
/// instruction, to empty a class's ranges (a list inside a list), and to
/// hang a property on a list, and prints what each try threw and whether
/// the library's next compiles give what they gave before.
const KEPT_OUT_HOST: &str = r#"import * as lib from "./out/kept.mjs";
const cases = [["(a)(b)", "ab"], ["^a+$", "bbb"], ["[ac]x", "ax"]];
const seen = () => cases.map(([p, t]) => lib.seen(p, t)).join(", ");
const before = seen();
const out = [];
const tried = (f) => {
  try {
    f();
    out.push("changed");
  } catch (e) {
    out.push(e.constructor.name);
  }
};
const r = lib.compiled("(a)(b)");
tried(() => r.names.push("x", "y"));
const p = lib.compiled("^a+$");
tried(() => p.program.splice(0, p.program.length - 1));
const c = lib.compiled("[ac]x");
out.push(c.classes.length > 0 ? "classes" : "no classes");
tried(() => {
  c.classes[0].ranges.length = 0;
});
tried(() => {
  r.names.extra = new Array(1000);
});
const after = seen();
out.push(after === before ? "same" : `differs: ${before} | ${after}`);
console.log(out.join(" "));
"#;

/// Host code given a kept regex cannot change what the library compiles
/// next. Each change reaches only the host's copy, or would throw
/// on the keep's frozen lists; either way the library's next compiles give
/// what they gave before. Without the freeze, before the copy, this printed
/// the changes and `differs: <before> | <after>`.
#[test]
fn a_host_cannot_change_a_kept_regex() {
    if !node_available() {
        return;
    }
    let dir = workspace("out", &[("kept/kept.lsc", KEPT_OUT), ("host.mjs", KEPT_OUT_HOST)]);
    let built = lsc(&dir, &["build", "--target", "node", "--page", "out", "kept"]);
    assert!(built.status.success(), "out: build:\n{}", text(&built.stderr));
    let out = run_node(&dir.join("host.mjs"));
    // Each try throws (a frozen list) or changes the host's own copy (the export copies
    // a synchronous export's lists), list by list; what must hold is
    // that the library's next compiles give what they gave before.
    let words: Vec<&str> = out.split_whitespace().collect();
    let held = words.len() == 6
        && words[2] == "classes"
        && words[5] == "same"
        && [0, 1, 3, 4].iter().all(|&i| matches!(words[i], "TypeError" | "changed"));
    assert!(held, "the host changed what the library compiles next: {out}");
}

/// lib/regex's cases program, importing `lsc/regex` rather than its own
/// path package (which tests/l2_regex.rs runs), so each pattern it
/// compiles twice comes from the keep: every case passes on node.
#[test]
fn the_regex_cases_pass_through_the_keep_on_node() {
    if !node_available() {
        return;
    }
    let cases = include_str!("../lib/regex/tests/main.lsc");
    let source = cases.strip_prefix("import regex\n").expect("the cases program starts with `import regex`");
    let source = format!("import lsc/regex\n{source}");
    let script = build_node("cases", &source);
    let module = std::fs::read_to_string(&script).unwrap();
    assert!(module.contains("$keepGet(0, $v_pattern)"), "the cases program does not keep");
    let output = run_node(&script);
    // How many cases there are is tests/l2_regex.rs's to check; here node,
    // through the keep, passes the cases native passes, by kind. The lines
    // after those two time the engine.
    let native = run_native("cases", &source);
    let counts = |out: &str| out.lines().take(2).map(str::to_string).collect::<Vec<_>>();
    assert!(output.starts_with("regex cases passed: "), "{output}");
    assert_eq!(counts(&output), counts(&native), "node through the keep, against native");
}
