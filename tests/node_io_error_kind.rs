//! S1-01 on `--target node`: the `IoError` member and `.path`, `TimedOutError`,
//! `CancelledError`, `ParseError` and `Utf8Error` give what native gives. Each
//! program of tests/io_error_kind/programs.rs runs natively, on node, and
//! on node under tests/golden_node.rs's poisoned prelude, each in a fresh
//! copy of the same tree; standard output, standard error and the exit
//! status must match byte for byte, and the output must be the expected
//! text.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "io_error_kind/programs.rs"]
mod programs;
use programs::{
    EMPTY, EMPTY_PROGRAMS, EMPTY_PROGRAMS_EXPECTED, FILES, HANDLES, HANDLES_EXPECTED, PROCESSES,
    PROCESSES_EXPECTED, VALUES, VALUES_EXPECTED, WATCH, WATCH_EXPECTED, empty_expected, files_expected,
};

/// node's own executable, as node names it: each run clears the
/// environment, `PATH` included, and a version manager's `node` on `PATH`
/// is a shim that needs it.
fn node() -> PathBuf {
    let out = Command::new("node").args(["-p", "process.execPath"]).output().unwrap();
    assert!(out.status.success(), "node -p process.execPath: {}", text(&out.stderr));
    PathBuf::from(text(&out.stdout).trim())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory: `d/f.txt`, `d/l` (a link to it), `d/dangle` (a link
/// to the missing `missing-top.txt`), `outside.txt`, and
/// `locked.txt`, mode 000.
fn tree(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_io_error_kind")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("d")).unwrap();
    std::fs::write(dir.join("d/f.txt"), "f").unwrap();
    std::os::unix::fs::symlink("f.txt", dir.join("d/l")).unwrap();
    std::os::unix::fs::symlink("../missing-top.txt", dir.join("d/dangle")).unwrap();
    std::fs::write(dir.join("outside.txt"), "o").unwrap();
    let locked = dir.join("locked.txt");
    std::fs::write(&locked, "l").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    dir.canonicalize().unwrap()
}

fn root(dir: &Path) -> bool {
    std::fs::read(dir.join("locked.txt")).is_ok()
}

/// A raw string constant of tests/golden_node.rs, so that this test
/// poisons exactly the built-ins that one does.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The poisoned copy of `script`, as tests/golden_node.rs's
/// `write_poisoned` makes it: the prelude, then `NET_UNPOISON` for a
/// program that grants `net` or `listen` and `PROC_GATES` for one that
/// grants `proc`.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let grants =
        |name: &str| js.lines().any(|l| l.starts_with("$grantRoots([") && l.contains(&format!("\"{name}\"")));
    let unpoison =
        if grants("net") || grants("listen") { golden_const("NET_UNPOISON") } else { String::new() };
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    // Node's own `FSWatcher` constructor calls `Function.prototype.call`, as
    // its `ChildProcess` code does: a program that watches gets the gates.
    let gates = if grants("proc") || after.contains("$fsOpWatch(") {
        golden_const("PROC_GATES")
    } else {
        String::new()
    };
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{unpoison}\n{gates}\n{after}")).unwrap();
    out
}

fn run(mut cmd: Command, cwd: &Path) -> Output {
    cmd.env_clear().current_dir(cwd).stdin(Stdio::null()).output().unwrap()
}

/// `source` natively, on node and on poisoned node, each in its own copy
/// of the tree: the three agree, and the output is `expected(root)`.
fn parity(name: &str, source: &str, expected: impl Fn(bool) -> String) {
    compare(name, source, expected, true);
}

/// `parity`, or with `native` false, node and poisoned node alone, each
/// held to `expected(root)` with an empty standard error and status 0.
fn compare(name: &str, source: &str, expected: impl Fn(bool) -> String, native: bool) {
    if !node_available() {
        return;
    }
    let build = tree(&format!("{name}-build"));
    let src = build.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let script = build.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    if name == "files" {
        let emitted = std::fs::read_to_string(&script).unwrap();
        for decl in [
            "const $ioMemberOfKind = $ObjectFreeze({",
            "const $ioKindTexts = $ObjectFreeze([",
            "const $ioKindByText = (() => {",
            "const $errnoWords = $ObjectFreeze({",
        ] {
            assert!(emitted.contains(decl), "{name}: emitted JS module missing compiler-generated `{decl}`");
        }
    }
    let poisoned = poisoned(&script);
    let native_dir = tree(&format!("{name}-native"));
    let want = expected(root(&native_dir));
    let (stdout, stderr, status) = if native {
        let exe = build.join(name);
        let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
        let out = run(Command::new(&exe), &native_dir);
        assert_eq!(text(&out.stdout), want, "{name}: native: {}", text(&out.stderr));
        (text(&out.stdout), text(&out.stderr), out.status.code())
    } else {
        (want, String::new(), Some(0))
    };
    for script in [&script, &poisoned] {
        let dir = tree(&format!("{name}-node"));
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let out = run(cmd, &dir);
        assert_eq!(text(&out.stdout), stdout, "{name}: {}: stdout", script.display());
        assert_eq!(text(&out.stderr), stderr, "{name}: {}: stderr", script.display());
        assert_eq!(out.status.code(), status, "{name}: {}: status", script.display());
    }
}

#[test]
fn file_calls_name_the_kind_and_path_native_does() {
    parity("files", FILES, files_expected);
}

#[test]
fn process_and_socket_calls_name_the_kind_and_path_native_does() {
    parity("processes", PROCESSES, |_| PROCESSES_EXPECTED.to_string());
}

/// `fs.open` and a handle's methods: native's file handle runs on Linux
/// only so far, so on macOS node is held to the expected text alone.
#[test]
fn file_handles_name_the_kind_and_path_native_does() {
    compare("handles", HANDLES, |_| HANDLES_EXPECTED.to_string(), cfg!(target_os = "linux"));
}

/// S1-01: each `fs` call given an empty path says so on node as natively,
/// before it starts, under a narrowing too (tests/io_error_kind.rs). Native
/// runs it where its file handle does.
#[test]
fn every_file_call_says_an_empty_path_is_empty_as_native_does() {
    let native = cfg!(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")));
    compare("empty", EMPTY, |_| empty_expected(), native);
}

/// S1-01: `proc.start`, `proc.output`, `net.unix` and `listen.unix` given
/// an empty path say so on node as natively, under a narrowing too.
#[test]
fn programs_and_sockets_say_an_empty_path_is_empty_as_native_does() {
    parity("empty-programs", EMPTY_PROGRAMS, |_| EMPTY_PROGRAMS_EXPECTED.to_string());
}

/// Stdlib S2-02: `fs.watch` on node fails as native's does, with no
/// narrowing and under one. Native runs it where it watches.
#[test]
fn a_watch_names_the_kind_and_path_native_does() {
    let native = cfg!(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")));
    compare("watch", WATCH, |_| WATCH_EXPECTED.to_string(), native);
}

#[test]
fn built_in_errors_have_native_fields_and_defaults() {
    parity("values", VALUES, |_| VALUES_EXPECTED.to_string());
}
