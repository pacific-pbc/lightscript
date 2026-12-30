//! The friction log's small stdlib batch (docs/upgrading/2026-11.md, "Next
//! release"): `s.repeat(n)` and `xs.repeat(n)`, the character-safe
//! `charCount()`, `takeChars(n)`, `sliceChars(from, to)`, `lastChar()` and
//! `takeBytes(n)` (stdlib items 19 and 20), `fs.setModifiedMs` and `fs.touch` (item 21),
//! `env.cpuCount()` (item 12), `proc.alive(pid)` (item 17), `fs.makeFifo`
//! (runtime item 7), `lsc build --stamp` and `build.get` (item 18),
//! `lsc/css`'s `quote` (runtime item 9) and `FileInfo.modifiedMs` (docs item
//! 7). Each program runs natively and on node, plain and under
//! `tests/golden_node.rs`'s poisoned prelude, in a fresh directory of its
//! own, with umask 077 and an empty environment; node's standard output,
//! standard error and exit status must match native's byte for byte, and
//! native's must be what each test pins. `fs.makeFifo` is native only: the
//! node target refuses it at compile time.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[macro_use]
#[path = "support/kind_of.rs"]
mod kind_of;

use ci::node_available;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test binary's temporary directory, never
/// reused: no test removes anything it did not create.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("friction_small")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The real path: on macOS the temporary directory can sit under a
    // symbolic link (`/var` is `/private/var`), which the tree must not.
    dir.canonicalize().unwrap()
}

fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The script with the poisoned prelude after its runtime-ready marker,
/// and `PROC_GATES` when it grants `main` `proc`, as golden_node.rs's
/// `write_poisoned` adds them: node's own child-process code calls
/// built-ins that the prelude takes from the program.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let proc = js.lines().any(|l| l.starts_with("$grantRoots([") && l.contains("\"proc\""));
    let gates = if proc { golden_const("PROC_GATES") } else { String::new() };
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{gates}\n{after}", golden_const("POISON_PRELUDE")))
        .unwrap();
    out
}

/// A program built three ways: native, node, and node under the poisoned
/// prelude. Neither build may warn.
struct Built {
    native: PathBuf,
    node: PathBuf,
    poisoned: PathBuf,
}

fn source_file(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    src
}

fn build(name: &str, source: &str) -> Built {
    let src = source_file(name, source);
    let native = src.with_extension("");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: native build warns: {}", text(&out.stderr));
    let node = src.with_extension("mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("warning"), "{name}: node build warns: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    Built { native, node, poisoned }
}

/// Runs `program` with `root` as its last argument and working directory,
/// under umask 077, with an empty environment; fails after 60 seconds.
fn run(program: &[&Path], root: &Path) -> Output {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("umask 077; exec \"$@\"")
        .arg("sh")
        .args(program)
        .arg(root)
        .env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 60 seconds");
        }
    }
}

/// Runs `b` natively, on node and on node poisoned, each in a fresh tree
/// that `fixture` makes; every run must match native's, whose standard
/// output must be `expected`, line by line, with status 0. `check` then
/// inspects each tree after its run.
fn same_with(name: &str, b: &Built, fixture: impl Fn(&Path), expected: &[&str], check: impl Fn(&Path, &str)) {
    let node = node();
    let mut native_out: Option<Output> = None;
    for (label, program) in [
        ("native", vec![b.native.as_path()]),
        ("node", vec![node.as_path(), b.node.as_path()]),
        ("poisoned", vec![node.as_path(), b.poisoned.as_path()]),
    ] {
        let root = fresh(&format!("{name}-{label}"));
        fixture(&root);
        let out = run(&program, &root);
        check(&root, label);
        match &native_out {
            None => {
                assert_eq!(
                    text(&out.stdout).lines().collect::<Vec<_>>(),
                    expected,
                    "{name}: native standard output (stderr: {})",
                    text(&out.stderr)
                );
                assert!(out.status.success(), "{name}: native {:?}: {}", out.status, text(&out.stderr));
                native_out = Some(out);
            }
            Some(native) => {
                assert_eq!(
                    text(&out.stdout),
                    text(&native.stdout),
                    "{name}: {label}: standard output (stderr: {})",
                    text(&out.stderr)
                );
                assert_eq!(text(&out.stderr), text(&native.stderr), "{name}: {label}: standard error");
                assert_eq!(out.status.code(), native.status.code(), "{name}: {label}: exit status");
                assert_eq!(out.status.signal(), native.status.signal(), "{name}: {label}: signal");
            }
        }
    }
}

fn same(name: &str, b: &Built, expected: &[&str]) {
    same_with(name, b, |_| {}, expected, |_, _| {});
}

/// `lsc check --dev` of `source`: its exit status and standard error.
fn check(name: &str, source: &str) -> (bool, String) {
    let src = source_file(name, source);
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

/// `source` must fail `lsc check` with each of `wanted` in its message.
fn refused(name: &str, source: &str, wanted: &[&str]) {
    let (ok, stderr) = check(name, source);
    assert!(!ok, "{name}: checks:\n{source}");
    for w in wanted {
        assert!(stderr.contains(w), "{name}: wanted {w:?} in:\n{stderr}");
    }
}

/// Stdlib item 19 and 20's repro: `"-".repeat(n)` for a rule, and a title
/// cut to a number of characters without cutting one in half. Each counts
/// code points, as `chars()` and `codePoints()` do.
#[test]
fn repeat_and_the_character_methods_match_native() {
    if !node_available() {
        return;
    }
    let source = "fn main[log]():
  print(\"-\".repeat(3))
  print(\"ab\".repeat(0) == \"\")
  print(\"ab\".repeat(-2) == \"\")
  print(\"\".repeat(5) == \"\")
  print(\"x\".repeat(120).length())
  print(\"héllo\".length())
  print(\"héllo\".charCount())
  print(\"😀a\".charCount())
  print(\"\".charCount())
  title = \"Ünïcödé title that goes on\"
  print(title.takeChars(7))
  print(title.takeChars(100) == title)
  print(title.takeChars(0) == \"\")
  print(title.takeChars(-3) == \"\")
  print(\"a😀bé\".sliceChars(1, 3))
  print(\"a😀bé\".sliceChars(3, 1) == \"\")
  print(\"a😀bé\".sliceChars(-5, 2))
  print(\"a😀bé\".sliceChars(2, 99))
  print(\"a😀bé\".lastChar() ?: \"none\")
  print(\"abc\".lastChar() ?: \"none\")
  print(\"\".lastChar() ?: \"none\")
  print(\"x😀\".lastChar() ?: \"none\")
  print(\"ab😀\".charCount())
  print([1, 2].repeat(3))
  print([0].repeat(0))
  empty: List<str> = []
  print(empty.repeat(1000000))
  print([\"a\"].repeat(-1))
  print([[1], [2]].repeat(2))
";
    let b = build("strings", source);
    same(
        "strings",
        &b,
        &[
            "---",
            "true",
            "true",
            "true",
            "120",
            "6",
            "5",
            "2",
            "0",
            "Ünïcödé",
            "true",
            "true",
            "true",
            "😀b",
            "true",
            "a😀",
            "bé",
            "é",
            "c",
            "none",
            "😀",
            "3",
            "[1, 2, 1, 2, 1, 2]",
            "[]",
            "[]",
            "[]",
            "[[1], [2], [1], [2]]",
        ],
    );
}

/// A negative count gives "" and [] on both targets, however
/// far below 0: "abc" by -2^62 is a product that wraps to 2^62, which the
/// native stop took for a result past the longest String, while node gave
/// "". The count comes from the arguments, so that no constant folds it.
#[test]
fn a_hugely_negative_repeat_count_is_empty_on_native_and_node() {
    if !node_available() {
        return;
    }
    let source = "fn main[log, args]():
  n = args.list().length()
  print(\"abc\".repeat(-4611686018427387904 + n).length())
  print(\"abc\".repeat(-9223372036854775807 + n).length())
  print([1, 2, 3].repeat(-4611686018427387904 + n).length())
  print(\"abc\".repeat(-1 + n).length())
";
    let b = build("negative-repeat", source);
    same("negative-repeat", &b, &["0", "0", "0", "0"]);
}

/// A result past the longest String or List stops the program, as `a + b`
/// past it does: with SIGKILL, as every stop of the runtime's, on both
/// targets, after one line on standard error that names the cause
/// (natively through `lsc.stop_line`; on node as the node target's runtime
/// error). The count comes from the arguments, so that no constant folds
/// it.
#[test]
fn repeat_past_the_longest_string_stops_the_program() {
    for (name, call, line) in [
        (
            "long-string",
            "\"ab\".repeat(1073741824 + n).length()",
            "String.repeat: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-string-count",
            "\"\u{e9}\".repeat(2147483648 + n).length()",
            "String.repeat: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-list",
            "[1, 2].repeat(1073741824 + n).length()",
            "List.repeat: the result would be longer than 2147483647 elements",
        ),
        (
            "long-concat",
            "(\"ab\".repeat(1073741823) + \"abc\").length()",
            "String +: the result would be longer than 2147483647 bytes",
        ),
    ] {
        let source = format!(
            "fn main[log, args]():
  n = args.list().length()
  log(\"start\")
  log({call}.text())
"
        );
        let root = fresh(name);
        if name == "long-concat" {
            // `a + b`'s own stop, which `repeat`'s matches: native only, as
            // node's longest String is far shorter than native's.
            let src = source_file(name, &source);
            let native = src.with_extension("");
            let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
            assert!(out.status.success(), "{name}: {}", text(&out.stderr));
            let out = run(&[native.as_path()], &root);
            assert_eq!((text(&out.stdout).as_str(), out.status.signal()), ("start\n", Some(9)), "{name}");
            assert_eq!(text(&out.stderr), format!("lsc: {line}\n"), "{name}: names the cause");
            continue;
        }
        let b = build(name, &source);
        let out = run(&[b.native.as_path()], &root);
        assert_eq!(text(&out.stdout), "start\n", "{name}: native");
        assert_eq!(out.status.signal(), Some(9), "{name}: native stops with SIGKILL: {}", text(&out.stderr));
        assert_eq!(text(&out.stderr), format!("lsc: {line}\n"), "{name}: native names the cause");
        if !node_available() {
            continue;
        }
        let node = node();
        for script in [&b.node, &b.poisoned] {
            let out = run(&[node.as_path(), script.as_path()], &root);
            assert_eq!(text(&out.stdout), "start\n", "{name}: node");
            assert_eq!(out.status.signal(), Some(9), "{name}: node: {}", text(&out.stderr));
            let wanted = format!("runtime error on the node target: {line}");
            assert!(text(&out.stderr).contains(&wanted), "{name}: {}", text(&out.stderr));
        }
    }
}

/// An interpolation whose pieces total past the longest String, 2^31 - 1
/// bytes, stops the program, as `a + b` past it does ("long-concat"
/// above): with SIGKILL, and nothing on standard output after the last
/// line that fits. Before, its total had no check: the result's word holds
/// the length in 32 bits, so a 2^31-byte result was a String past
/// the limit (main printed its length, 2147483648), and one of 2^32 bytes
/// or more a shifted, shortened String (compiler/lsc/lower_strings.lsc, `joined`). At the
/// boundary, exactly 2^31 - 1 bytes, it still builds. Native only, as
/// node's longest String is far shorter. The count comes from the
/// arguments, so that no constant folds it.
#[test]
fn an_interpolation_past_the_longest_string_stops_the_program() {
    let name = "long-interpolation";
    let source = "fn main[log, args]():
  // 0, from the arguments, so that no constant folds the counts.
  z = if args.list().length() > 1000000: 1 else: 0
  half = \"ab\".repeat(536870912 + z)
  short = \"a\".repeat(1073741823 + z)
  within = f'${half}${short}'
  log(within.length().text())
  over = f'${half}${half}'
  log(over.length().text())
";
    let root = fresh(name);
    let src = source_file(name, source);
    let native = src.with_extension("");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    let out = run(&[native.as_path()], &root);
    assert_eq!(
        (text(&out.stdout).as_str(), out.status.signal()),
        ("2147483647\n", Some(9)),
        "{name}: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stderr),
        "lsc: String interpolation: the result would be longer than 2147483647 bytes\n",
        "{name}: names the cause"
    );
}

/// A push past the longest List or `Bytes`, 2^31 - 1, stops the program
/// with one line, as `reserve` past it does. Before, plain `push` had no
/// check: the list went past the limit, and from 2^32 on `grow` read a
/// shortened length (compiler/lsc/lower_lists.lsc, `growInLine`). At the
/// boundary, the push that makes 2^31 - 1, it still works. Each case is a
/// program of its own; the counts come from the arguments, so that no
/// constant folds them. Native only, as node's limits are its own.
#[test]
fn a_push_past_the_longest_list_stops_the_program() {
    for (name, setup, line) in [
        (
            "long-push-list",
            "mut xs = [uint8(0)].repeat(2147483646 + z)",
            "List.push: the list would be longer than 2147483647 elements",
        ),
        (
            "long-push-bytes",
            "mut xs = \"a\".repeat(2147483646 + z).bytes()",
            "Bytes.push: the bytes would be longer than 2147483647 bytes",
        ),
    ] {
        let source = format!(
            "fn main[log, args]():
  // 0, from the arguments, so that no constant folds the counts.
  z = if args.list().length() > 1000000: 1 else: 0
  {setup}
  now xs.push(uint8(1))
  log(xs.length().text())
  now xs.push(uint8(2))
  log(xs.length().text())
"
        );
        let root = fresh(name);
        let src = source_file(name, &source);
        let native = src.with_extension("");
        let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        let out = run(&[native.as_path()], &root);
        assert_eq!(text(&out.stdout), "2147483647\n", "{name}: {}", text(&out.stderr));
        assert_eq!(out.status.signal(), Some(9), "{name}: stops with SIGKILL: {}", text(&out.stderr));
        assert_eq!(text(&out.stderr), format!("lsc: {line}\n"), "{name}: names the cause");
    }
}
/// A value's printed form past the longest String, 2^31 - 1 bytes, stops
/// the program with one line that names the cause, as `repeat` past it
/// does: `debugText` and `print` build the form in a text whose length is a
/// 32-bit word, and before, the grow went past the limit with no error: a
/// form longer than the longest String and, from 2^32 bytes on, a wrapped
/// length (compiler/lsc/lower_show.lsc, `showBytes`). At the boundary, `["` and `"]` around
/// 2^31 - 5 bytes, exactly 2^31 - 1, it still builds. Native only, as
/// node's longest String is far shorter. The counts come from the
/// arguments, so that no constant folds them.
#[test]
fn a_printed_form_past_the_longest_string_stops_the_program() {
    let name = "long-form";
    let source = "fn main[log, args]():
  // 0, from the arguments, so that no constant folds the counts.
  z = if args.list().length() > 1000000: 1 else: 0
  edge = \"a\".repeat(2147483643 + z)
  log(debugText([edge]).length().text())
  half = \"ab\".repeat(536870912 + z)
  log(debugText([half, half]).length().text())
";
    let root = fresh(name);
    let src = source_file(name, source);
    let native = src.with_extension("");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    let out = run(&[native.as_path()], &root);
    assert_eq!(
        (text(&out.stdout).as_str(), out.status.signal()),
        ("2147483647\n", Some(9)),
        "{name}: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stderr),
        "lsc: print: the form would be longer than 2147483647 bytes\n",
        "{name}: names the cause"
    );
}

/// `now xs.reserve(n)` for room past the longest List stops the program
/// natively, as `repeat` past it does: with SIGKILL, after one line on
/// standard error that names the cause (compiler/lsc/lower_lists.lsc,
/// `listReserve`). On node the call only runs `n`, and the program goes
/// on with its list as it was. The count comes
/// from the arguments, so that no constant folds it.
#[test]
fn a_reserve_past_the_longest_list_stops_the_program() {
    let name = "long-reserve";
    let source = "fn main[log, args]():
  n = args.list().length()
  mut xs = [1]
  log(\"start\")
  now xs.reserve(2147483647 + n)
  log(xs.length().text())
";
    let root = fresh(name);
    let b = build(name, source);
    let out = run(&[b.native.as_path()], &root);
    assert_eq!(text(&out.stdout), "start\n", "{name}: native");
    assert_eq!(out.status.signal(), Some(9), "{name}: native stops with SIGKILL: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        "lsc: List.reserve: the list would be longer than 2147483647 elements\n",
        "{name}: native names the cause"
    );
    if !node_available() {
        return;
    }
    let out = run(&[node().as_path(), b.node.as_path()], &root);
    assert_eq!(text(&out.stdout), "start\n1\n", "{name}: node goes on: {}", text(&out.stderr));
}

/// An append in place past the longest String stops the program before
/// it allocates or copies, as `a + b`'s "long-concat" above does: with
/// SIGKILL, and nothing on standard output after the length of the last
/// append that fits, and `a + b`'s line. Its inline check is held: `now s
/// = s + "a"` makes `s` exactly 2^31 - 1 bytes long through `appendRest`'s
/// growth (compiler/lsc/lower_strings.lsc, `appendRestOps`), which leaves
/// room past it, so the next `+` would take `appendedInPlace`'s inline fast
/// path but for its own check, which stops with `a + b`'s line before any
/// call of `appendRest`; the helper's own check is
/// a backstop no caller reaches past the limit. Native only, as node's
/// longest String is far shorter than native's.
#[test]
fn an_append_in_place_past_the_longest_string_stops_the_program() {
    let source = "fn main[log]():
  let s = \"ab\".repeat(1073741823)
  now s = s + \"a\"
  log(\"start\")
  log(s.length().text())
  now s = s + \"abc\"
  log(s.length().text())
";
    let name = "long-append";
    let root = fresh(name);
    let src = source_file(name, source);
    let native = src.with_extension("");
    let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    let out = run(&[native.as_path()], &root);
    assert_eq!(
        (text(&out.stdout).as_str(), out.status.signal()),
        ("start\n2147483647\n", Some(9)),
        "{name}: {}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stderr),
        "lsc: String +: the result would be longer than 2147483647 bytes\n",
        "{name}: names the cause"
    );
}

/// The other results past the longest String, `Bytes` or List stop the
/// program with one line that names the cause, as `a + b`'s does:
/// a chain of appends that takes its place (`now s = s + "b" + "c"`,
/// compiler/lsc/lower_strings.lsc, `appendedChain`), `Bytes`' `+` and its
/// append in place (`now xs = xs + ys`, `appendedInPlace`),
/// `xs.join(sep)` and `xs.concat(ys)`. Before, each stopped with SIGKILL
/// and no line. Each case is a program of its own, which prints `start`
/// and then the length of a result one past the limit; the counts come
/// from the arguments, so that no constant folds them. Native only, as
/// node's limits are its own.
#[test]
fn other_results_past_the_limit_name_their_cause() {
    for (name, setup, result, line) in [
        (
            "long-chain",
            "let s = \"ab\".repeat(1073741823 + z)",
            "now s = s + \"b\" + \"c\"\n  log(s.length().text())",
            "String +: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-bytes-plus",
            "xs = \"a\".repeat(2147483646 + z).bytes()",
            "log((xs + \"ab\".bytes()).length().text())",
            "Bytes +: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-bytes-append",
            "let xs = \"a\".repeat(2147483646 + z).bytes()",
            "now xs = xs + \"ab\".bytes()\n  log(xs.length().text())",
            "Bytes +: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-join",
            "half = \"ab\".repeat(536870912 + z)",
            "log([half, half].join(\"\").length().text())",
            "List.join: the result would be longer than 2147483647 bytes",
        ),
        (
            "long-list-concat",
            "xs = [uint8(0)].repeat(2147483646 + z)",
            "log(xs.concat([uint8(1), uint8(2)]).length().text())",
            "List.concat: the list would be longer than 2147483647 elements",
        ),
    ] {
        let source = format!(
            "fn main[log, args]():
  // 0, from the arguments, so that no constant folds the counts.
  z = if args.list().length() > 1000000: 1 else: 0
  {setup}
  log(\"start\")
  {result}
"
        );
        let root = fresh(name);
        let src = source_file(name, &source);
        let native = src.with_extension("");
        let out = lsc(&["build", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        let out = run(&[native.as_path()], &root);
        assert_eq!(text(&out.stdout), "start\n", "{name}: {}", text(&out.stderr));
        assert_eq!(out.status.signal(), Some(9), "{name}: stops with SIGKILL: {}", text(&out.stderr));
        assert_eq!(text(&out.stderr), format!("lsc: {line}\n"), "{name}: names the cause");
    }
}

/// A program's own functions of the new names, as lib/sha1's test has a
/// `repeat`: a built-in method wins (src/check/own_methods.rs), so
/// `"ab".repeat(2)` beside a `fn repeat` that takes the String is an
/// error, and the plain call `repeat("ab", 2)` calls the function. One
/// that does not take the receiver leaves the method to the String, and a
/// `fn lastChar` of a List is the method call of a List, which has none.
#[test]
fn a_programs_own_function_keeps_the_new_names() {
    let own = "fn repeat(s: str, n: int) -> str:
  \"own \" + s + n.text()

";
    refused(
        "own-repeat-method",
        &format!("{own}fn main[log]():\n  print(\"ab\".repeat(2))\n"),
        &["built-in method `repeat`, not your function `repeat`"],
    );
    if !node_available() {
        return;
    }
    let source = format!(
        "{own}fn lastChar(xs: List<int>) -> int:
  xs.length()

fn main[log]():
  print(repeat(\"ab\", 2))
  print(repeat(\"c\", 1))
  print(\"xyz\".lastChar() ?: \"none\")
  print([7, 8].lastChar())
  print([1].repeat(2))
"
    );
    let b = build("own", &source);
    same("own", &b, &["own ab2", "own c1", "z", "2", "[1, 1]"]);
}

#[test]
fn the_new_methods_take_ints_and_say_how() {
    refused("repeat-text", "fn main[log]():\n  print(\"-\".repeat(\"3\"))\n", &["expected `int`"]);
    refused(
        "take-chars-arity",
        "fn main[log]():\n  print(\"abc\".takeChars())\n",
        &["`takeChars` takes 1 argument", "to keep from the start", "`lsc doc strings`"],
    );
    refused(
        "char-count-arity",
        "fn main[log]():\n  print(\"abc\".charCount(1))\n",
        &["`s.charCount()` takes no argument"],
    );
    // `lastChar` is `str | null`: the null must be handled.
    refused(
        "last-char-null",
        "fn main[log]():\n  s: str = \"abc\".lastChar()\n  print(s)\n",
        &["str | null"],
    );
}

/// Stdlib items 12 and 17: `env.cpuCount()` is at least 1, and
/// `proc.alive(pid)` is kill(2) with signal 0, EPERM (pid 1, another
/// user's) counting as alive; a pid outside 1..2147483647 is no process,
/// never a process group. A child is alive while it runs, and not once
/// it is killed and waited.
#[test]
fn cpu_count_and_alive_match_native() {
    if !node_available() {
        return;
    }
    let source = "fn main[env, proc, log]() -> null | IoError:
  log(f'cpus: ${env.cpuCount() >= 1}')
  log(f'self: ${proc.alive(proc.selfPid())}')
  log(f'init: ${proc.alive(1)}')
  for pid in [0, -1, -2147483648, 2147483648, 9223372036854775807]:
    log(f'${pid}: ${proc.alive(pid)}')
  started <= proc.start(\"/bin/sleep\", args: [\"30\"])
  p = started!
  log(f'child: ${proc.alive(p.pid)}')
  now p.kill(force: true)
  status <= p.wait()
  log(f'waited: ${proc.alive(p.pid)}')
  null
";
    let b = build("host", source);
    same(
        "host",
        &b,
        &[
            "cpus: true",
            "self: true",
            "init: true",
            "0: false",
            "-1: false",
            "-2147483648: false",
            "2147483648: false",
            "9223372036854775807: false",
            "child: true",
            "waited: false",
        ],
    );
}

/// A child of the program's that has ended reads alive until it is reaped,
/// as a zombie does. A loop that sleeps between checks ends on both
/// targets: natively the runtime reaps it on its tick; on node the first
/// check marks it as `p.tryWait()` does, so node's event loop runs at the
/// next sleep and reaps it (a review found node reading the zombie alive
/// for good). Its status still comes from `p.wait()`.
#[test]
fn alive_turns_false_once_a_child_ends() {
    if !node_available() {
        return;
    }
    let source = "fn main[proc, clock, log]() -> null | IoError:
  started <= proc.start(\"/bin/sh\", args: [\"-c\", \"exit 3\"])
  p = started!
  let n = 0
  while proc.alive(p.pid) and n < 500:
    <= clock.sleepMs(10)
    now n = n + 1
  log(f'ended: ${not proc.alive(p.pid)}')
  code <= p.wait()
  log(f'status: ${code!}')
  log(f'after wait: ${proc.alive(p.pid)}')
  null
";
    let b = build("alive-ends", source);
    same("alive-ends", &b, &["ended: true", "status: 3", "after wait: false"]);
}

/// The count is the CPUs this process may use: on Linux the CPU affinity
/// lowered to the cgroup CPU quota, as Rust's own
/// `std::thread::available_parallelism` counts them, natively and on node
/// alike, under a quota too.
#[test]
fn cpu_count_is_rusts_available_parallelism() {
    if !node_available() {
        return;
    }
    let b = build("cpus", "fn main[env, log]():\n  log(env.cpuCount().text())\n");
    same_with(
        "cpus",
        &b,
        |_| {},
        &[&std::thread::available_parallelism().unwrap().get().to_string()],
        |_, _| {},
    );
}

/// Stdlib item 12 under a cgroup CPU quota: in a transient systemd scope
/// with `CPUQuota=` (cgroup v2's `cpu.max`), the count is the quota in
/// whole CPUs, rounded down and at least 1, and with `taskset` the
/// smaller of the quota and the affinity; native, node and node poisoned
/// alike. Linux only, and only where `systemd-run --user --scope` can
/// start a scope (a user session with the `cpu` controller delegated).
#[test]
fn cpu_count_follows_the_cgroup_quota() {
    if !cfg!(target_os = "linux") || !node_available() {
        return;
    }
    let scope = |quota: &str, program: &[&Path]| -> Option<Output> {
        let out = Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "-p", &format!("CPUQuota={quota}"), "--"])
            .args(program)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        out.status.success().then_some(out)
    };
    // The scope's own `cpu.max`, read from inside it (each scope is a new
    // cgroup), which exists only where the user manager has the `cpu`
    // controller and cgroup v2 is mounted.
    let read_max = "group=$(sed -n 's/^0:://p' /proc/self/cgroup); cat \"/sys/fs/cgroup$group/cpu.max\"";
    let probe = scope("200%", &[Path::new("/bin/sh"), Path::new("-c"), Path::new(read_max)]);
    let Some(probe) = probe else {
        eprintln!("`systemd-run --user --scope` cannot start a scope with a readable cpu.max here; skipped");
        return;
    };
    let held = text(&probe.stdout);
    if !held.starts_with("200000 ") {
        eprintln!("a scope's cpu.max is {held:?}, not the quota: no `cpu` controller here; skipped");
        return;
    }
    let online = std::thread::available_parallelism().unwrap().get();
    let b = build("cpus-quota", "fn main[env, log]():\n  log(env.cpuCount().text())\n");
    let node = node();
    let mut cases = vec![("200%", None, 2.min(online)), ("50%", None, 1), ("350%", None, 3.min(online))];
    if Path::new("/usr/bin/taskset").exists() {
        cases.push(("300%", Some("0"), 1));
    }
    for (quota, cpus, wanted) in cases {
        for (label, program) in [
            ("native", vec![b.native.as_path()]),
            ("node", vec![node.as_path(), b.node.as_path()]),
            ("poisoned", vec![node.as_path(), b.poisoned.as_path()]),
        ] {
            let mut full: Vec<&Path> = Vec::new();
            if let Some(list) = cpus {
                full.extend([Path::new("/usr/bin/taskset"), Path::new("-c"), Path::new(list)]);
            }
            full.extend(program.iter().copied());
            let out =
                scope(quota, &full).unwrap_or_else(|| panic!("{label} under {quota}: the scope failed"));
            assert_eq!(
                text(&out.stdout),
                format!("{wanted}\n"),
                "{label} under CPUQuota={quota}, cpus {cpus:?}"
            );
        }
    }
}

/// The tree the times program works in, under `root`: `f.txt`; `link`, a
/// link to it; `dangling`, a link to nothing; `jail/` with `a.txt` and
/// `out`, a link to `outside/`, which holds `secret.txt`. `jail/a.txt` and
/// `outside/secret.txt` were modified at 1577836800 (2020).
fn times_tree(root: &Path) {
    std::fs::create_dir_all(root.join("jail")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::write(root.join("f.txt"), "hello").unwrap();
    std::os::unix::fs::symlink("f.txt", root.join("link")).unwrap();
    std::os::unix::fs::symlink("nowhere", root.join("dangling")).unwrap();
    std::fs::write(root.join("jail/a.txt"), "a").unwrap();
    std::fs::write(root.join("outside/secret.txt"), "s").unwrap();
    std::os::unix::fs::symlink("../outside", root.join("jail/out")).unwrap();
    for name in ["jail/a.txt", "outside/secret.txt"] {
        let file = std::fs::File::options().write(true).open(root.join(name)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_577_836_800)).unwrap();
    }
}

/// Stdlib item 21's repro: a test that sets a file's modified time, and a
/// `touch`. `fs.setModifiedMs` never follows a link at the path, keeps the
/// access time and refuses a time outside 0..2^33 seconds with an
/// `IoError` of kind `invalid`; `fs.touch` makes an empty file where
/// nothing is (a dangling link's target is not made) and sets what is
/// there to now. A narrowed `fs` refuses a path outside it, and one through
/// a link that leads out, as every write does.
#[test]
fn set_modified_and_touch_match_native() {
    if !node_available() {
        return;
    }
    let source = concat!(
        "fn rootOf[args]() -> str:
  let root = \"\"
  for a in args.list():
    now root = a
  root

fn rel(root: str, path: str) -> str:
  if path.startsWith(root + \"/\"): path.slice(root.length() + 1, path.length()) ?: path else: path

fn done(root: str, r: null | IoError) -> str:
  if r:
    | is IoError: r.message + \" \" + kindOf(r) + \" \" + rel(root, r.path ?: \"(no path)\")
    | else: \"ok\"

fn set[fs, log](label: str, root: str, path: str, ms: int):
  r <= fs.setModifiedMs(path, ms)
  log(label + \": \" + done(root, r))

fn touched[fs, log](label: str, root: str, path: str):
  r <= fs.touch(path)
  log(label + \": \" + done(root, r))

fn shown[fs.read, log](root: str, path: str, follow: bool):
  got <= fs.info(path, follow: follow)
  if got:
    | is IoError: log(\"  \" + done(root, got))
    | else: log(f'  ${rel(root, path)} ${got.kind} ${got.modifiedMs} ${got.modified}')

fn jailed[fs, log](root: str):
  jail = root + \"/jail\"
  <= set(\"jail inside\", root, jail + \"/a.txt\", 7000)
  <= set(\"jail outside\", root, root + \"/outside/secret.txt\", 7000)
  <= set(\"jail through a link out\", root, jail + \"/out/secret.txt\", 7000)
  <= set(\"jail the link out itself\", root, jail + \"/out\", 7000)
  <= touched(\"jail new\", root, jail + \"/new.txt\")
  <= touched(\"jail new through a link out\", root, jail + \"/out/new.txt\")

fn main[fs, args, log, clock]():
  root = rootOf()
  f = root + \"/f.txt\"
  <= set(\"set\", root, f, 1793668402938)
  <= shown(root, f, false)
  <= set(\"negative\", root, f, -1)
  <= set(\"past the range\", root, f, 8589934592000)
  <= set(\"the last\", root, f, 8589934591999)
  <= shown(root, f, false)
  <= set(\"zero\", root, f, 0)
  <= shown(root, f, false)
  <= set(\"missing\", root, root + \"/none/x\", 5)
  <= set(\"link\", root, root + \"/link\", 123456)
  <= shown(root, root + \"/link\", false)
  <= shown(root, root + \"/link\", true)
  before = clock.nowMs()
  <= touched(\"touch new\", root, root + \"/t.txt\")
  after = clock.nowMs()
  got <= fs.info(root + \"/t.txt\")
  if got is FileInfo:
    log(f'  t.txt ${got.kind} ${got.size} ${before <= got.modifiedMs and got.modifiedMs <= after}')
  <= set(\"back\", root, f, 5000)
  <= touched(\"touch existing\", root, f)
  again <= fs.info(f)
  if again is FileInfo: log(f'  f.txt ${again.size} now: ${again.modifiedMs >= before}')
  <= set(\"back again\", root, f, 5000)
  <= touched(\"touch a link\", root, root + \"/link\")
  link <= fs.info(root + \"/link\")
  if link is FileInfo: log(f'  link ${link.kind} now: ${link.modifiedMs >= before}')
  <= shown(root, f, false)
  <= touched(\"touch a dangling link\", root, root + \"/dangling\")
  dangling <= fs.info(root + \"/dangling\")
  if dangling is FileInfo: log(f'  dangling ${dangling.kind} now: ${dangling.modifiedMs >= before}')
  <= touched(\"touch a directory\", root, root + \"/jail\")
  dir <= fs.info(root + \"/jail\")
  if dir is FileInfo: log(f'  jail ${dir.kind} now: ${dir.modifiedMs >= before}')
  <= touched(\"touch in a missing directory\", root, root + \"/none/x\")
  <= jailed[fs.under(root + \"/jail\"), log](root)
  <= shown(root, root + \"/jail/a.txt\", false)
  <= shown(root, root + \"/outside/secret.txt\", false)
",
        kind_of!()
    );
    let b = build("times", source);
    let expected = [
        "set: ok",
        "  f.txt file 1793668402938 1793668402",
        "negative: the time must be in 0..8589934591999 milliseconds invalid f.txt",
        "past the range: the time must be in 0..8589934591999 milliseconds invalid f.txt",
        "the last: ok",
        "  f.txt file 8589934591999 8589934591",
        "zero: ok",
        "  f.txt file 0 0",
        "missing: not found notFound none/x",
        "link: ok",
        "  link link 123456 123",
        "  link file 0 0",
        "touch new: ok",
        "  t.txt file 0 true",
        "back: ok",
        "touch existing: ok",
        "  f.txt 5 now: true",
        "back again: ok",
        "touch a link: ok",
        "  link link now: true",
        "  f.txt file 5000 5",
        "touch a dangling link: ok",
        "  dangling link now: true",
        "touch a directory: ok",
        "  jail dir now: true",
        "touch in a missing directory: not found notFound none/x",
        "jail inside: ok",
        "jail outside: permission denied sandbox outside/secret.txt",
        "jail through a link out: permission denied sandbox jail/out/secret.txt",
        "jail the link out itself: ok",
        "jail new: ok",
        "jail new through a link out: permission denied sandbox jail/out/new.txt",
        "  jail/a.txt file 7000 7",
        "  outside/secret.txt file 1577836800000 1577836800",
    ];
    same_with("times", &b, times_tree, &expected, |root, label| {
        // What each run left: the file's last time, exact to the
        // nanosecond natively; node passes a time to the system as a float
        // of seconds, so there it is exact to the millisecond.
        let f = std::fs::symlink_metadata(root.join("f.txt")).unwrap();
        assert_eq!(f.mtime() * 1000 + f.mtime_nsec() / 1_000_000, 5000, "{label}: f.txt");
        if label == "native" {
            assert_eq!((f.mtime(), f.mtime_nsec()), (5, 0), "{label}: f.txt");
        }
        let t = std::fs::symlink_metadata(root.join("t.txt")).unwrap();
        assert!(t.is_file() && t.len() == 0, "{label}: t.txt");
        assert_eq!(t.permissions().mode() & 0o777, 0o600, "{label}: t.txt is 0o666 less the umask");
        assert!(!root.join("nowhere").exists(), "{label}: touching a dangling link made its target");
        assert!(root.join("jail/new.txt").is_file(), "{label}: jail/new.txt");
        assert!(!root.join("outside/new.txt").exists(), "{label}: a narrowed touch wrote outside");
        let secret = std::fs::metadata(root.join("outside/secret.txt")).unwrap();
        assert_eq!(secret.mtime(), 1_577_836_800, "{label}: a narrowed set changed outside/secret.txt");
    });
}

/// `fs.setModifiedMs` keeps the access time: natively to the nanosecond,
/// on node to the microsecond, through the float that node passes on, and
/// one before 1970 too, which node would read as "now" were it passed as a
/// negative number (`$fsTimeArg`).
#[test]
fn set_modified_keeps_the_access_time() {
    if !node_available() {
        return;
    }
    let source = "fn main[fs, args, log]():
  let root = \"\"
  for a in args.list():
    now root = a
  r <= fs.setModifiedMs(root + \"/f.txt\", 1700000000123)
  log(if r is IoError: r.message else: \"ok\")
  old <= fs.setModifiedMs(root + \"/old.txt\", 1700000000123)
  log(if old is IoError: old.message else: \"ok\")
";
    let b = build("atime", source);
    let fixture = |root: &Path| {
        for (name, accessed) in [
            ("f.txt", UNIX_EPOCH + Duration::new(1_600_000_000, 456_789_000)),
            ("old.txt", UNIX_EPOCH - Duration::from_secs(10)),
        ] {
            let path = root.join(name);
            std::fs::write(&path, "x").unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            let times = std::fs::FileTimes::new()
                .set_accessed(accessed)
                .set_modified(UNIX_EPOCH + Duration::from_secs(1));
            file.set_times(times).unwrap();
        }
    };
    let held = fresh("atime-probe");
    fixture(&held);
    let pre_1970 = std::fs::metadata(held.join("old.txt")).unwrap().atime() == -10;
    same_with("atime", &b, fixture, &["ok", "ok"], |root, label| {
        let m = std::fs::metadata(root.join("f.txt")).unwrap();
        assert_eq!(m.atime(), 1_600_000_000, "{label}: access time");
        assert_eq!(m.atime_nsec() / 1000, 456_789, "{label}: access time");
        assert_eq!(m.mtime() * 1000 + m.mtime_nsec() / 1_000_000, 1_700_000_000_123, "{label}: modified");
        let m = std::fs::metadata(root.join("old.txt")).unwrap();
        if pre_1970 {
            assert_eq!((m.atime(), m.atime_nsec()), (-10, 0), "{label}: an access time before 1970");
        }
        assert_eq!(m.mtime() * 1000 + m.mtime_nsec() / 1_000_000, 1_700_000_000_123, "{label}: modified");
    });
}

/// `FileInfo.modifiedMs` is `modifiedNs` rounded down to the millisecond,
/// before 1970 too, and a literal that leaves it out derives it from the
/// `modifiedNs` it gives. Its range holds `clock.nowMs()`'s, so their
/// difference needs no check.
#[test]
fn modified_ms_rounds_down() {
    if !node_available() {
        return;
    }
    let source = "fn main[fs, args, log, clock]():
  let root = \"\"
  for a in args.list():
    now root = a
  for name in [\"a\", \"b\", \"c\"]:
    r <= fs.info(root + \"/\" + name)
    if r is FileInfo: log(f'${name} ${r.modified} ${r.modifiedMs} ${r.modifiedNs}')
    if r is FileInfo and clock.nowMs() - r.modifiedMs > 10000: log(f'${name} is old')
  fake = FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 3, modified: 5, device: 1, inode: 2, rootOwned: false, modifiedNs: 5000000000, uid: 1000, gid: 1000, links: 1, changedNs: 0)
  log(f'fake ${fake.modifiedMs} ${fake.modifiedNs}')
  nanos = FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 3, modified: -2, device: 1, inode: 2, rootOwned: false, modifiedNs: -1500000001, uid: 1000, gid: 1000, links: 1, changedNs: 0)
  log(f'nanos ${nanos.modifiedMs}')
  far = FileInfo(kind: \"file\", mode: 0o644, mine: true, size: 3, modified: 9223372036, device: 1, inode: 2, rootOwned: false, modifiedNs: 9223372036854775807, uid: 1000, gid: 1000, links: 1, changedNs: 0)
  log(f'far ${far.modifiedMs}')
";
    let b = build("modified-ms", source);
    let fixture = |root: &Path| {
        for (name, time) in [
            ("a", UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789)),
            ("b", UNIX_EPOCH - Duration::from_millis(1_500)),
            ("c", UNIX_EPOCH - Duration::new(0, 1_000)),
        ] {
            std::fs::write(root.join(name), name).unwrap();
            std::fs::File::options().write(true).open(root.join(name)).unwrap().set_modified(time).unwrap();
        }
    };
    let held = fresh("modified-ms-probe");
    fixture(&held);
    if std::fs::metadata(held.join("c")).unwrap().mtime_nsec() != 999_999_000 {
        eprintln!("the file system does not hold a time before 1970 to the microsecond; skipped");
        return;
    }
    same_with(
        "modified-ms",
        &b,
        fixture,
        &[
            "a 1700000000 1700000000123 1700000000123456789",
            "a is old",
            "b -2 -1500 -1500000000",
            "b is old",
            "c -1 -1 -1000",
            "c is old",
            "fake 5000 5000000000",
            "nanos -1501",
            "far 9223372036854",
        ],
        |_, _| {},
    );
}

/// A path that ends in `/` names a directory, for `fs.touch` and
/// `fs.setModifiedMs`: what is there must be a directory, by lstat, else
/// the call is `not found` (and `touch` makes no file named without the
/// slash) or `not a directory`, a link to a directory included. Both set
/// times as numbers, never `UTIME_NOW`, so both need the user to own the
/// file: touching `/dev/null` is refused where touch(1) would not be.
#[test]
fn a_trailing_slash_names_a_directory() {
    if !node_available() {
        return;
    }
    let source = concat!(
        "fn show(label: str, r: null | IoError) -> str:
  label + \": \" + (if r is IoError: r.message + \" (\" + kindOf(r) + \")\" else: \"ok\")

fn main[fs, args, log]():
  let root = \"\"
  for a in args.list():
    now root = a
  for name in [\"new\", \"file\", \"sub\", \"link\", \"flink\"]:
    r <= fs.touch(root + \"/\" + name + \"/\")
    log(show(\"touch \" + name + \"/\", r))
  for name in [\"new2\", \"file\", \"sub\"]:
    r <= fs.setModifiedMs(root + \"/\" + name + \"/\", 1700000000123)
    log(show(\"set \" + name + \"/\", r))
  plain <= fs.touch(root + \"/plain\")
  log(show(\"touch plain\", plain))
  owned <= fs.touch(\"/dev/null\")
  log(show(\"touch /dev/null\", owned))
",
        kind_of!()
    );
    let b = build("slash", source);
    let fixture = |root: &Path| {
        std::fs::create_dir(root.join("sub")).unwrap();
        std::os::unix::fs::symlink("sub", root.join("link")).unwrap();
        std::fs::write(root.join("file"), "x").unwrap();
        std::os::unix::fs::symlink("file", root.join("flink")).unwrap();
    };
    let ours = std::fs::metadata(fresh("slash-owner")).unwrap().uid();
    if ours == 0 || std::fs::metadata("/dev/null").map(|m| m.uid()).ok() == Some(ours) {
        eprintln!("this user owns /dev/null; skipped");
        return;
    }
    same_with(
        "slash",
        &b,
        fixture,
        &[
            "touch new/: not found (notFound)",
            "touch file/: not a directory (notDir)",
            "touch sub/: ok",
            "touch link/: not a directory (notDir)",
            "touch flink/: not a directory (notDir)",
            "set new2/: not found (notFound)",
            "set file/: not a directory (notDir)",
            "set sub/: ok",
            "touch plain: ok",
            "touch /dev/null: permission denied (permission)",
        ],
        |root, label| {
            assert!(
                !root.join("new").exists() && !root.join("new2").exists(),
                "{label}: a slashed path made a file"
            );
            assert!(root.join("plain").is_file(), "{label}: touch made no file");
            let m = std::fs::metadata(root.join("sub")).unwrap();
            assert_eq!(
                m.mtime() * 1000 + m.mtime_nsec() / 1_000_000,
                1_700_000_000_123,
                "{label}: sub's time"
            );
        },
    );
}

/// Stdlib item 20, seen again: a byte budget, as a log line's, kept
/// without cutting a character. `takeBytes(n)` is the longest start of at
/// most `n` UTF-8 bytes that ends on a character's boundary.
#[test]
fn take_bytes_keeps_whole_characters() {
    if !node_available() {
        return;
    }
    let source = "fn main[log]():
  s = \"h\u{e9}llo w\u{f6}rld\"
  for n in [-5, 0, 1, 2, 3, 4, 100, 9223372036854775807]:
    log(f'${n}: [${s.takeBytes(n)}]')
  for n in [1, 2, 4, 5, 6]:
    log(f'emoji ${n}: [${\"a\u{1f600}b\".takeBytes(n)}]')
  log(f'empty: [${\"\".takeBytes(3)}]')
";
    let b = build("take-bytes", source);
    same(
        "take-bytes",
        &b,
        &[
            "-5: []",
            "0: []",
            "1: [h]",
            "2: [h]",
            "3: [h\u{e9}]",
            "4: [h\u{e9}l]",
            "100: [h\u{e9}llo w\u{f6}rld]",
            "9223372036854775807: [h\u{e9}llo w\u{f6}rld]",
            "emoji 1: [a]",
            "emoji 2: [a]",
            "emoji 4: [a]",
            "emoji 5: [a\u{1f600}]",
            "emoji 6: [a\u{1f600}b]",
            "empty: []",
        ],
    );
    refused(
        "take-bytes-arity",
        "fn main[log]():\n  print(\"abc\".takeBytes())\n",
        &["`takeBytes` takes 1 argument", "`lsc doc strings`"],
    );
    refused("truncate-bytes", "fn main[log]():\n  print(\"abc\".truncateBytes(2))\n", &["takeBytes(n)"]);
}

/// Runtime item 7's repro: a FIFO that gates a reader, natively. The mode
/// is 0o666 less the umask, or exactly `mode:`; a FIFO already there is
/// `already exists`; a narrowed `fs` refuses one outside it.
#[test]
fn make_fifo_gates_a_reader_natively() {
    let source = concat!(
        "// targets: native, node
fn main[fs, args, log, proc, task]() -> null | IoError:
  let root = \"\"
  for a in args.list():
    now root = a
  p = root + \"/gate\"
  made <= fs.makeFifo(p)
  log(if made is IoError: made.message else: \"made\")
  info <= fs.info(p)
  log(info!.kind + \" \" + info!.mode.text(radix: 8))
  again <= fs.makeFifo(p)
  if again is IoError: log(again.message + \" \" + kindOf(again))
  exact <= fs.makeFifo(root + \"/exact\", mode: 0o640)
  log(if exact is IoError: exact.message else: \"exact\")
  defaulted <= fs.makeFifo(root + \"/null-mode\", mode: null)
  log(if defaulted is IoError: defaulted.message else: \"null mode\")
  outside <= fifoIn[fs.under(root + \"/jail\")](root + \"/escape\")
  if outside is IoError: log(outside.message + \" \" + kindOf(outside))
  reader = task proc.output(\"/bin/cat\", args: [p], timeout_ms: 20000)
  wrote <= fs.writeText(p, \"released\\n\")
  out <= reader
  log(f'${wrote == null} ${out!.stdout.textLossy().trim()}')
  null

fn fifoIn[fs](path: str) -> null | IoError:
  r <= fs.makeFifo(path)
  r
",
        kind_of!()
    );
    let src = source_file("fifo", source);
    let native = src.with_extension("");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "fifo: native build: {}", text(&out.stderr));
    // A native check warns that node refuses it, as for any node gap, since
    // the program names node among its targets (friction log, toolchain 6).
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    assert!(out.status.success(), "fifo: check: {}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("`fs.makeFifo` is native only: node has no mkfifo call"),
        "{}",
        text(&out.stderr)
    );
    let root = fresh("fifo-native");
    std::fs::create_dir(root.join("jail")).unwrap();
    let out = run(&[native.as_path()], &root);
    assert_eq!(
        text(&out.stdout).lines().collect::<Vec<_>>(),
        [
            "made",
            "pipe 600",
            "already exists exists",
            "exact",
            "null mode",
            "permission denied sandbox",
            "true released"
        ],
        "stderr: {}",
        text(&out.stderr)
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    for (name, mode) in [("gate", 0o600), ("exact", 0o640), ("null-mode", 0o600)] {
        let m = std::fs::symlink_metadata(root.join(name)).unwrap();
        assert!(m.file_type().is_fifo(), "{name} is a FIFO");
        assert_eq!(m.permissions().mode() & 0o7777, mode, "{name}'s mode");
    }
    assert!(!root.join("escape").exists(), "a narrowed makeFifo wrote outside");
    // Node has no mkfifo: the node target refuses the call, and says what
    // to do instead.
    if node_available() {
        let out = lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", "/dev/null"]);
        assert!(!out.status.success());
        let stderr = text(&out.stderr);
        assert!(stderr.contains("`fs.makeFifo` is native only: node has no mkfifo call"), "{stderr}");
        assert!(stderr.contains("node has no mkfifo call"), "{stderr}");
    }
}

/// `fs.makeFifo(...)` is always the `fs` capability's call, as N23 makes
/// the other `fs` operations that take options: on a local `fs` of the
/// program's own with a method named `makeFifo`, it is an error that says
/// to rename the local (docs/upgrading/2026-11.md, N23).
#[test]
fn a_local_fs_cannot_call_its_own_make_fifo() {
    let source = "struct Pipes:
  n: str

  fn makeFifo(self, a: str) -> str: a + self.n

fn show(fs: Pipes) -> str:
  fs.makeFifo(\"pipe \")

fn main[log]():
  print(show(Pipes(n: \"made\")))
";
    let src = source_file("local-fs", source);
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(!out.status.success());
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains(
            "error: `fs.makeFifo(...)` is the `fs` capability's call, but `fs` here is a local `Pipes`"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("help: rename the local, as `files`"), "{stderr}");
}

#[test]
fn the_new_operations_are_typed_and_named() {
    refused("set-modified-float", "fn main[fs]():\n  <= fs.setModifiedMs(\"f\", 1.5)\n", &["expected `int`"]);
    refused(
        "set-modified-needs-write",
        "fn main[fs.read]():\n  <= fs.setModifiedMs(\"f\", 1)\n",
        &["`fs.setModifiedMs` needs `fs.write`"],
    );
    refused("touch-arity", "fn main[fs]():\n  <= fs.touch()\n", &["`fs.touch`"]);
    refused("fifo-mode-text", "fn main[fs]():\n  <= fs.makeFifo(\"p\", mode: \"rw\")\n", &["mode"]);
    refused(
        "fifo-perm-label",
        "fn main[fs]():\n  <= fs.makeFifo(\"p\", perm: 0o600)\n",
        &["the label is `mode:`"],
    );
    refused("alive-needs-proc", "fn main[log]():\n  print(proc.alive(1))\n", &["`proc.alive` needs `proc`"]);
    refused("alive-text", "fn main[proc]():\n  b = proc.alive(\"1\")\n", &["expected `int`"]);
    refused(
        "cpu-count-needs-env",
        "fn main[log]():\n  print(env.cpuCount())\n",
        &["`env.cpuCount` needs `env.host`"],
    );
    // Other languages' names say what to write here.
    refused(
        "utimes",
        "fn main[fs]():\n  <= fs.utimes(\"f\", 1, 2)\n",
        &["unknown capability operation `fs.utimes`", "fs.setModifiedMs(path, ms)", "fs.touch(path)"],
    );
    refused("mkfifo", "fn main[fs]():\n  <= fs.mkfifo(\"p\")\n", &["fs.makeFifo(path)"]);
    refused("nproc", "fn main[env]():\n  n = env.nproc()\n", &["env.cpuCount()"]);
    // `env.cpuCount()` is an `int in 1..2147483647`: no check is needed
    // to divide by it.
    let (ok, stderr) = check("cpu-divides", "fn main[env, log]():\n  log((1000 / env.cpuCount()).text())\n");
    assert!(ok, "{stderr}");
}

#[test]
fn stamps_are_checked() {
    let src = source_file("stamp-errors", "fn main[log]():\n  log(build.get(\"commit\") ?: \"none\")\n");
    let path = src.to_str().unwrap();
    for (args, wanted) in [
        (vec!["check", "--stamp", "1x=y", path], "`1x` is not a stamp name"),
        (vec!["check", "--stamp", "a b=y", path], "`a b` is not a stamp name"),
        (vec!["run", "--stamp", "a=1", "--stamp", "a=2", path], "the stamp `a` is given twice"),
        (vec!["build", "--stamp", "commit", path], "`--stamp` needs name=value"),
        (vec!["fmt", "--stamp", "a=b", path], "`--stamp` works only with check, build and run"),
    ] {
        let out = lsc(&args);
        assert!(!out.status.success(), "{args:?}");
        assert!(text(&out.stderr).contains(wanted), "{args:?}: {}", text(&out.stderr));
    }
    // A stamp's value may hold `=` and spaces.
    let out = lsc(&["run", "--stamp", "commit=a=b c", path]);
    assert_eq!(text(&out.stdout), "a=b c\n", "{}", text(&out.stderr));
    refused(
        "stamp-name-variable",
        "fn main[log]():\n  key = \"commit\"\n  log(build.get(key) ?: \"none\")\n",
        &["`build.get` takes the stamp's name as a string literal", "`lsc doc commands`"],
    );
    refused(
        "stamp-unknown",
        "fn main[log]():\n  log(build.gte(\"commit\") ?: \"none\")\n",
        &["unknown operation `build.gte`"],
    );
    refused(
        "stamp-bad-name",
        "fn main[log]():\n  log(build.get(\"9\") ?: \"none\")\n",
        &["`9` is not a stamp name"],
    );
    // The value is `str | null`, stamped or not: a program checks the
    // same either way.
    refused("stamp-null", "fn main[log]():\n  s: str = build.get(\"commit\")\n  log(s)\n", &["str | null"]);
    // A local `build` is the program's own.
    let (ok, stderr) = check(
        "stamp-local",
        "struct B:\n  n: int\n\n  fn get(self, k: str) -> str: k + self.n.text()\n\nfn main[log]():\n  build = B(n: 1)\n  log(build.get(\"x\"))\n",
    );
    assert!(ok, "{stderr}");
}

/// The build namespace is each module's own. A root item named
/// `build` leaves `build.get` alone in the modules the root imports; a
/// module with a `build` of its own hides the namespace there, and says where.
#[test]
fn a_root_build_leaves_the_stamps_of_other_modules() {
    let dir = fresh("stamp-root-build");
    std::fs::create_dir_all(dir.join("version")).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "import version\n\nfn build() -> int:\n  1\n\nfn main[log]():\n  log(version.commit())\n  log(build().text())\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("version").join("version.lsc"),
        "pub fn commit() -> str:\n  build.get(\"commit\") ?: \"dev\"\n",
    )
    .unwrap();
    let main = dir.join("main.lsc");
    let main = main.to_str().unwrap();
    let out = lsc(&["run", "--stamp", "commit=abc", main]);
    assert_eq!(text(&out.stdout), "abc\n1\n", "{}", text(&out.stderr));
    let out = lsc(&["run", main]);
    assert_eq!(text(&out.stdout), "dev\n1\n", "{}", text(&out.stderr));

    // A module's own type named `build` keeps the namespace, as on main.
    std::fs::write(
        dir.join("version").join("version.lsc"),
        "type build = Map<str, str>\n\npub fn commit() -> str:\n  build.get(\"commit\") ?: \"dev\"\n",
    )
    .unwrap();
    let out = lsc(&["run", "--stamp", "commit=abc", main]);
    assert_eq!(text(&out.stdout), "abc\n1\n", "{}", text(&out.stderr));

    // A module's own free `fn get` does not take `build.get`: the call is
    // the namespace's, never `get(build, ...)`.
    std::fs::write(
        dir.join("version").join("version.lsc"),
        "fn get(m: int, k: str) -> str:\n  k\n\npub fn commit() -> str:\n  build.get(\"commit\") ?: \"dev\"\n",
    )
    .unwrap();
    let out = lsc(&["run", "--stamp", "commit=abc", main]);
    assert_eq!(text(&out.stdout), "abc\n1\n", "{}", text(&out.stderr));

    // A module with a `build` of its own hides the namespace there.
    std::fs::write(
        dir.join("version").join("version.lsc"),
        "pub fn commit() -> str:\n  build.get(\"commit\") ?: \"dev\"\n\nfn build() -> int:\n  2\n",
    )
    .unwrap();
    let out = lsc(&["check", main]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("version.lsc:2:3: error: `build` is defined at "), "{err}");
    assert!(err.contains("version.lsc:4, which hides the build namespace"), "{err}");
}

/// Runtime item 9's repro: a String put inside CSS, in a `<style>` element
/// or a `style="..."` attribute, with `lsc/css`'s `quote`.
#[test]
fn css_quote_matches_native() {
    if !node_available() {
        return;
    }
    let source = "import lsc/css

fn main[log]():
  log(css.quote(\"plain\"))
  log(css.quote(\"a\\\"b'c\\\\d<e>f&g\\nh\\u{0}i\\u{7f}j é\"))
  log(css.quote(\"\"))
  log(css.quote(\"</style><script>\"))
";
    let b = build("css", source);
    same(
        "css",
        &b,
        &[
            "\"plain\"",
            "\"a\\22 b\\27 c\\\\d\\3c e\\3e f\\26 g\\a h\u{fffd}i\\7f j é\"",
            "\"\"",
            "\"\\3c /style\\3e \\3c script\\3e \"",
        ],
    );
}

/// UTF-8 bytes and Unicode scalar indexes have separate direct reads.
#[test]
fn direct_string_index_reads_match_native() {
    if !node_available() {
        return;
    }
    let b = build("string-at", include_str!("compiler_lsc_checked_heap/string-at.lsc"));
    same("string-at", &b, &vec!["true"; 23]);
}

#[test]
fn direct_string_index_reads_are_typed_and_immutable() {
    for method in ["byteAt", "charAt"] {
        refused(
            &format!("{method}-arg-type"),
            &format!("fn main():\n  _ = \"abc\".{method}(\"one\")\n"),
            &["int"],
        );
        refused(
            &format!("{method}-missing-arg"),
            &format!("fn main():\n  _ = \"abc\".{method}()\n"),
            &["takes 1 argument"],
        );
        refused(
            &format!("{method}-extra-arg"),
            &format!("fn main():\n  _ = \"abc\".{method}(0, 1)\n"),
            &["takes 1 argument"],
        );
        refused(
            &format!("{method}-pure"),
            &format!("fn main():\n  let s = \"abc\"\n  now s.{method}(0)\n"),
            &["does not change"],
        );
    }
    refused(
        "byteAt-is-optional",
        "fn f(s: str) -> uint8:\n  s.byteAt(0)\n\nfn main():\n  _ = f(\"a\")\n",
        &["null"],
    );
    refused(
        "charAt-is-optional",
        "fn f(s: str) -> str:\n  s.charAt(0)\n\nfn main():\n  _ = f(\"a\")\n",
        &["null"],
    );
}

#[test]
fn direct_string_index_names_keep_own_functions_explicit() {
    for (method, result, value) in [("byteAt", "uint8", "7"), ("charAt", "str", "\"own\"")] {
        let own = format!("fn {method}(s: str, i: int) -> {result}:\n  {value}\n\n");
        refused(
            &format!("own-{method}-method"),
            &format!("{own}fn main():\n  _ = \"abc\".{method}(0)\n"),
            &[&format!("built-in method `{method}`, not your function `{method}`")],
        );
        let (ok, diagnostics) =
            check(&format!("own-{method}-plain"), &format!("{own}fn main():\n  _ = {method}(\"abc\", 0)\n"));
        assert!(ok, "{method}: plain call failed: {diagnostics}");
    }
}
