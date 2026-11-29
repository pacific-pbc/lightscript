//! S1-01: the `IoError` member and `path` of each failure, the prelude's
//! `TimedOutError` and `CancelledError`, `ParseError.message` and `.at`,
//! and `Utf8Error.validUpTo`, native (docs/reference.md, "Optional
//! values, unions and errors"). Each program runs in a fresh directory
//! and its standard output must be the expected text exactly.
//! tests/node_io_error_kind.rs runs the same programs on `--target node`
//! and holds the two to each other. The checker's refusals of `kind`,
//! which the members replaced, are here too.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

#[path = "io_error_kind/programs.rs"]
mod programs;
use programs::{
    BUDGET, BUDGET_EXPECTED, EMPTY_PROGRAMS, EMPTY_PROGRAMS_EXPECTED, EMPTY_REDIRECT,
    EMPTY_REDIRECT_EXPECTED, FILES, NATIVE, NATIVE_EXPECTED, PROCESSES, PROCESSES_EXPECTED, VALUES,
    VALUES_EXPECTED, files_expected,
};
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
use programs::{EMPTY, HANDLES, HANDLES_EXPECTED, WATCH, WATCH_EXPECTED, empty_expected};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test's temporary directory: `d/` with
/// `d/f.txt`, `d/l`, a link to it, and `d/dangle`, a link to the missing
/// `missing-top.txt`, in it, `outside.txt`, and `locked.txt`, which no one
/// may read.
fn tree(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("io_error_kind")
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

/// Whether this process may read a file of mode 000: root may, so there
/// the OS's `permission` cannot be seen.
fn root(dir: &Path) -> bool {
    std::fs::read(dir.join("locked.txt")).is_ok()
}

/// `source` built natively with `--dev` and run in `dir`.
fn run_native(name: &str, source: &str, dir: &Path) -> String {
    run_native_with(name, source, dir, &[])
}

/// `run_native`, built with `flags` too.
fn run_native_with(name: &str, source: &str, dir: &Path, flags: &[&str]) -> String {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let mut args = vec!["build", "--dev"];
    args.extend_from_slice(flags);
    args.extend([src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let out = lsc(&args);
    assert!(out.status.success(), "{name}: build: {}", text(&out.stderr));
    let out = Command::new(&exe).current_dir(dir).env_clear().stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{name}: run: {}{}", text(&out.stdout), text(&out.stderr));
    text(&out.stdout)
}

#[test]
fn file_calls_name_their_kind_and_path() {
    let dir = tree("files");
    assert_eq!(run_native("files", FILES, &dir), files_expected(root(&dir)));
}

#[test]
fn process_and_socket_calls_name_their_kind_and_path() {
    let dir = tree("processes");
    assert_eq!(run_native("processes", PROCESSES, &dir), PROCESSES_EXPECTED);
}

/// The native file handle runs on Linux and Apple Silicon macOS
/// (docs/file-handle.md); Intel macOS refuses it.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn file_handles_name_their_kind_and_path() {
    let dir = tree("handles");
    assert_eq!(run_native("handles", HANDLES, &dir), HANDLES_EXPECTED);
}

/// S1-01: an `fs` call given an empty path fails with "the path is
/// empty", a `NotFoundError`, before it reaches the runtime, with no
/// narrowing and under one, and `fs.exists("")` is `false`
/// (docs/reference.md, "Built-in errors"). It takes `fs.open`, so it runs
/// where the file handle does.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn every_file_call_says_an_empty_path_is_empty() {
    let dir = tree("empty");
    assert_eq!(run_native("empty", EMPTY, &dir), empty_expected());
    assert_eq!(std::fs::read_to_string(dir.join("d/f.txt")).unwrap(), "f", "a call touched d/f.txt");
}

/// S1-01: `proc.start` (each form), `proc.output`, `net.unix` and
/// `listen.unix` given an empty path say so as an `fs` call does, under a
/// narrowing too (docs/reference.md, "Built-in errors").
#[test]
fn programs_and_sockets_say_an_empty_path_is_empty() {
    let dir = tree("empty-programs");
    assert_eq!(run_native("empty-programs", EMPTY_PROGRAMS, &dir), EMPTY_PROGRAMS_EXPECTED);
    let dir = tree("empty-redirect");
    assert_eq!(run_native("empty-redirect", EMPTY_REDIRECT, &dir), EMPTY_REDIRECT_EXPECTED);
}

/// `fs.tryLock`, `fs.realPath`, `fs.readBytes` and an empty path, which
/// node has no parity program for: the locks run on Linux and on macOS on
/// arm64.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn native_only_calls_name_their_kind_and_path() {
    let dir = tree("native");
    assert_eq!(run_native("native", NATIVE, &dir), NATIVE_EXPECTED);
}

/// `fs.watch`, recursive or not: tests/node_io_error_kind.rs holds node to
/// the same text. Linux and macOS on arm64.
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_watch_names_its_kind_and_path() {
    let dir = tree("watch");
    assert_eq!(run_native("watch", WATCH, &dir), WATCH_EXPECTED);
}

/// A file past the memory budget is `tooLarge` for `fs.readTextStrict`, as for
/// `fs.readBytes` (docs/reference.md, "Built-in errors").
#[test]
fn a_read_past_the_memory_budget_is_too_large() {
    let dir = tree("budget");
    let big = std::fs::File::create(dir.join("big.txt")).unwrap();
    big.set_len(32 << 20).unwrap();
    assert_eq!(run_native_with("budget", BUDGET, &dir, &["--memory", "16_mib"]), BUDGET_EXPECTED);
}

#[test]
fn built_in_errors_have_their_fields_and_defaults() {
    let dir = tree("values");
    assert_eq!(run_native("values", VALUES, &dir), VALUES_EXPECTED);
}

/// `lsc check` of `source`: its standard error, which must be a failure.
fn refused(source: &str) -> String {
    let dir = tree("check");
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(!out.status.success(), "accepted:\n{source}");
    text(&out.stderr)
}

/// `kind` is gone: the member's type is the kind.
/// A test
/// of `e.kind` says which member to test, and `lsc fix` writes it.
#[test]
fn a_kind_test_says_which_member_to_test() {
    let io = |body: &str| refused(&format!("fn f(e: IoError) -> bool:\n  {body}\nfn main(): pass\n"));
    let cases = [
        (io("e.kind == \"notFound\""), "help: the member's type is the kind: write `e is NotFoundError`"),
        (io("\"timedOut\" != e.kind"), "help: the member's type is the kind: write `e is not TimedOutError`"),
        (
            io("e.kind == \"notfound\""),
            "\"notfound\" is no kind; the member's type is the kind, as in `e is NotFoundError`",
        ),
        (io("e.kind == \"ENOENT\""), "as in `e is NotFoundError`"),
        (io("e.kind == notFound"), "help: the member's type is the kind: write `e is NotFoundError`"),
        (io("e.kind == \"zzzzzzzzzz\""), "the members are OtherIoError, NotFoundError"),
    ];
    for (error, help) in cases {
        assert!(error.contains("error: `IoError` has no field `kind`"), "{error}");
        assert!(error.contains(help), "want {help:?}:\n{error}");
    }
    let optional =
        refused("fn f(e: IoError | null) -> bool:\n  e?.kind == \"permission\"\nfn main(): pass\n");
    assert!(optional.contains("`IoError` has no field `kind`"), "{optional}");
    let literal = refused("fn main():\n  e = IoError(message: \"m\", kind: \"invalid\")\n");
    assert!(
        literal.contains("an error family has no constructor: `IoError`: build one of its members"),
        "{literal}"
    );
}

/// `lsc fix` writes each `IoError` literal as its member: a `kind:` on a
/// line of its own goes with its line, and a literal below a
/// `json.decode`, whose generated decoders have lines of their own, is
/// found in its function.
#[test]
fn lsc_fix_writes_each_literal_as_its_member() {
    let dir = tree("fix");
    let src = dir.join("fix.lsc");
    let padding: String = (0..40).map(|i| format!("  // line {i}\n")).collect();
    let body = |literal: &str| {
        format!(
            "import lsc/json\n\nstruct Point:\n  x: int\n\nfn read(text: str) -> int:\n  p = json.decode<Point>(text)\n  if p is json.DecodeError: return 0\n  p.x\n\nfn check(path: str) -> int | IoError:\n{padding}  if path == \"\":\n{literal}  0\n\nfn main[log]():\n  _ <= log.out(read(\"{{}}\"))\n  r = check(\"p\")\n  if r is IoError: _ <= log.out(r.message)\n"
        )
    };
    let old = body(
        "    return IoError(\n      message: \"none\"\n      kind: \"notFound\"\n      path: path\n    )\n",
    );
    std::fs::write(&src, old).unwrap();
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let want = body("    return NotFoundError(\n      message: \"none\"\n      path: path\n    )\n");
    assert_eq!(std::fs::read_to_string(&src).unwrap(), want);
}

/// Beside the program's own `error struct NotFoundError`, which takes a
/// built-in name, `lsc fix` first renames the program's
/// struct with every use and then writes the member, so the literal is the
/// built-in `NotFoundError` and the program's struct keeps its own uses.
#[test]
fn lsc_fix_renames_the_programs_member_name_before_writing_the_member() {
    let dir = tree("own-member");
    let src = dir.join("own.lsc");
    let source = "error struct NotFoundError:\n  message: str\n\nfn mine() -> NotFoundError:\n  NotFoundError(message: \"mine\")\n\nfn gone() -> IoError:\n  IoError(message: \"gone\", kind: \"notFound\")\n\nfn main[log]():\n  _ <= log.out(mine().message)\n  _ <= log.out(gone().message)\n";
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let fixed = std::fs::read_to_string(&src).unwrap();
    assert!(fixed.contains("error struct MyNotFoundError:\n"), "{fixed}");
    assert!(
        fixed.contains("fn mine() -> MyNotFoundError:\n  MyNotFoundError(message: \"mine\")\n"),
        "{fixed}"
    );
    assert!(fixed.contains("fn gone() -> IoError:\n  NotFoundError(message: \"gone\")\n"), "{fixed}");
    let run = lsc(&["run", src.to_str().unwrap()]);
    assert_eq!(text(&run.stdout), "mine\ngone\n", "{}", text(&run.stderr));
}

/// Names from other languages: Rust's `ErrorKind` and `e.kind()`, node's
/// `err.code`, an errno name, `p.offset`, `u.valid_up_to`.
#[test]
fn another_languages_spelling_says_what_to_write() {
    let io = |body: &str| refused(&format!("fn f(e: IoError) -> bool:\n  {body}\nfn main(): pass\n"));
    let cases = [
        (
            io("e.code == \"ENOENT\""),
            "`IoError` has the fields `message` and `path`; the member's type is the kind",
        ),
        (io("e.errno == 2"), "test it with `e is NotFoundError`"),
        (io("e.filename == \"x\""), "`e.path` is the path the call was given"),
        (refused("fn f(p: ParseError) -> int:\n  p.offset\nfn main(): pass\n"), "`e.at` is the byte offset"),
        (
            refused("fn f(u: Utf8Error) -> int:\n  u.valid_up_to\nfn main(): pass\n"),
            "`e.validUpTo` counts the valid bytes",
        ),
    ];
    for (error, help) in cases {
        assert!(error.contains(help), "want {help:?}:\n{error}");
    }
    assert!(io("e.code == 2").contains("`lsc doc optional`"));
}

/// A program's own member of `IoError` joins the members `==` compares, so
/// one that holds a `Secret`, which prints as `(secret)` but must not be
/// compared, keeps `IoError` from `==`, and the error names the member and
/// its field. lsc2 refuses such a member's `path` before this, so the test
/// is lsc's alone; tests/errors/error-family-secret-equality.lsc holds both
/// compilers to the rule on a family of the program's own.
#[test]
fn a_member_that_holds_a_secret_keeps_io_error_from_equality() {
    let error = refused(
        "error struct HiddenError impl IoError:\n  message: str\n  path: str | null\n  payload: Secret<Channel<int>>\n\nfn compareFailures(a: IoError, b: IoError) -> bool:\n  a == b\n\nfn main(): pass\n",
    );
    assert!(
        error.contains("error: cannot compare values of type `IoError`: the member `HiddenError` of the error interface `IoError` holds the field `payload`, a `Secret<Channel<int>>`, which `==` cannot compare"),
        "{error}"
    );
}

#[test]
fn other_kinds_are_not_checked() {
    // FileInfo's `kind` and a String field of a struct of the program's
    // own are no `IoError`'s.
    let dir = tree("unchecked");
    let src = dir.join("unchecked.lsc");
    std::fs::write(
        &src,
        "struct Job:\n  kind: str\n\
         fn a(i: FileInfo) -> bool: i.kind == \"dir\"\n\
         fn b(j: Job) -> bool: j.kind == \"notfound\"\n\
         fn main(): pass\n",
    )
    .unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn the_new_prelude_names_are_reserved() {
    for (name, what) in [
        ("TimedOutError", "an error struct with the fields `message: str` and `path: str | null`"),
        ("CancelledError", "an error struct with the field `message: str`"),
    ] {
        let error = refused(&format!("struct {name} {{}}\nfn main(): pass\n"));
        assert!(
            error.contains(&format!(
                ":1:1: error: `{name}` is a built-in name, so your `struct {name}` cannot take it: rename yours\n  help: the built-in `{name}` is {what}\n  help: `lsc fix` renames yours to `My{name}`, with a number after it where that name is taken, and every use of it; a local or a parameter may still take a built-in name (`lsc doc names`)\n"
            )),
            "{name}: {error}"
        );
    }
    // The old names are free again: foundry's `struct TimedOut {}` is its own.
    for name in ["TimedOut", "Cancelled"] {
        let dir = tree("own");
        let src = dir.join("own.lsc");
        std::fs::write(&src, format!("struct {name} {{}}\nfn main(): pass\n")).unwrap();
        let out = lsc(&["check", src.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}

/// `env.get(name)` is a `String | null | IoError`, an
/// `InvalidDataError` for a value that is not UTF-8. `lsc fix` writes each
/// call whose value is used where that error is refused as
/// `env.getRaw(name)?.textLossy()`, which reads the value as `env.get`
/// did: at the error's place, or through the left of a `?:` and an `if`
/// expression's branches within that expression, with a
/// nested call or a `(` in a string in its argument, and two calls on one
/// line. It leaves a call that passes the error up or handles it (`!`,
/// `catch`, a comparison, an `is` or pipe `if` test of its name, a
/// `return`'s value), a `get` of a `Map` named `env` and of a field named
/// `env`, and another name's `get`.
const ENV_GET_OLD: &str = r#"fn mapped(env: Map<str, str>) -> str:
  env.get("A") ?: ""

fn other(myenv: Map<str, str>) -> str:
  myenv.get("A") ?: ""

struct Holder:
  env: Map<str, str>

fn field(h: Holder) -> str:
  h.env.get("A") ?: ""

fn passed[env]() -> str | IoError:
  env.get("LSC_T_HOME")! ?: ""

fn caught[env]() -> str:
  env.get("LSC_T_HOME") catch null ?: "none"

fn tested[env]() -> bool:
  value = env.get("LSC_T_HOME")
  if value is IoError: return false
  value != null

fn shown(s: str | null) -> str:
  s ?: "null"

fn main[env, log]():
  home: str = env.get("LSC_T_HOME") ?: ""
  pair = ["LSC_T_A"]
  a: str = env.get(pair.get(0) ?: "") ?: "unset"
  b: str = env.get("a(b") ?: "none"
  _ <= log.out(home + a + b + two(true) + two(false))
  _ <= log.out(shown(env.get("LSC_T_F")))
  m = Map<str, str>()
  _ <= log.out(mapped(m) + other(m) + field(Holder(env: m)) + caught())
  _ <= log.out(tested())
  p = passed()
  if p is str: _ <= log.out(p)
  _ <= log.out(branch(""))
  _ <= log.out(readChoice(true))
  _ <= log.out(pipeChoice(true))
  _ <= log.out(compared(true))
  r = returnPass()
  if r is str: _ <= log.out("[" + r + "]")
  _ <= log.out(piped(true))

fn two[env](b: bool) -> str:
  if b: env.get("LSC_T_C") ?: "c" else: env.get("LSC_T_D") ?: "d"

fn branch[env](e: str) -> str:
  if e != "": e else: env.get("LSC_T_H") ?: "h2"

fn readChoice[env](first: bool) -> str:
  value = env.get("LSC_T_STRICT")
  if value is IoError: return "invalid"
  if value is str:
    if first: value else: env.get("LSC_T_OLD") ?: ""
  else:
    "invalid"

fn pipeChoice[env](first: bool) -> str:
  value = env.get("LSC_T_STRICT2")
  if value:
    | is str:
      chosen: str = if first: value else: env.get("LSC_T_OLD2") ?: ""
      chosen
    | is IoError: "invalid"
    | else: "invalid"

fn compared[env](first: bool) -> str:
  if first: (env.get("LSC_T_S3") == "\u{fffd}").text() else: env.get("LSC_T_OLD3") ?: ""

fn returnPass[env]() -> str | IoError:
  home: str = env.get("LSC_T_A2") ?: return env.get("LSC_T_B2") ?: ""
  home

fn piped[env](first: bool) -> str:
  if value := env.get("LSC_T_P"):
    | is str:
      chosen: str = if first: value else: env.get("LSC_T_OLD4") ?: ""
      chosen
    | is IoError: "invalid"
    | else: "invalid"
"#;

/// Calls `lsc fix` leaves with their errors, as the value reaches the
/// refused place through more than the left of a `?:` and `if` branches
/// within one expression: a `:=` binding, a name
/// bound twice, a receiver, a `for` variable that shares an earlier
/// binding's name, a name returned, a name one use passes up whole
/// (`showValue`) and another takes with `?:`; and a service field named
/// `env`, which is no capability.
const ENV_GET_LEFT: &str = r#"fn walrused[env]() -> int:
  if v := env.get("LSC_T_E"):
    return v.length()
  0

fn arms[env](b: bool) -> str:
  if b:
    value = env.get("LSC_T_I") ?: "i"
    value
  else:
    value = env.get("LSC_T_J") ?: "j"
    value

fn nulled[env]() -> str:
  value = env.get("LSC_T_K")
  if value is null: return "k"
  value.trim()

fn looped[env](items: List<str | IoError>) -> str:
  if items.length() > 9:
    s = env.get("LSC_T_L") ?: ""
    _ = s
  let out = ""
  for s in items:
    t: str = s
    now out = out + t
  out

fn returned[env]() -> str:
  x = env.get("LSC_T_G") ?: "g"
  return x

fn showValue(v: str | null | IoError) -> str:
  if v is IoError: "bad" else: v ?: "none"

fn strictly[env](strict: bool) -> str:
  v = env.get("LSC_T_V")
  if strict: showValue(v) else: v ?: ""

service Cfg:
  let env: Map<str, str | IoError> = Map<str, str | IoError>()

  fn read[env]() -> str:
    env.get("A") ?: ""

fn main[env, log]():
  _ <= log.out(arms(true) + nulled() + looped([]))
  _ <= log.out(walrused())
  _ <= log.out(returned() + strictly(true))
  c = Cfg()
  r <= c.read()
  _ <= log.out(r)
"#;

#[test]
fn lsc_fix_reads_an_env_get_that_fails_to_check_as_before() {
    let dir = tree("env-get");
    let src = dir.join("main.lsc");
    std::fs::write(&src, ENV_GET_OLD).unwrap();
    let check = lsc(&["check", src.to_str().unwrap()]);
    assert!(!check.status.success(), "the old program checks");
    let stderr = text(&check.stderr);
    assert!(
        stderr.contains(":28:37: error: expected `str`, found `IoError | str`\n")
            && stderr.contains("\n  help: `env.get` gives an `InvalidDataError` for a value that is not UTF-8: `env.getRaw(name)?.textLossy()` reads it as before, with U+FFFD, and `lsc fix` writes that\n"),
        "{stderr}"
    );
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let want = ENV_GET_OLD
        .replace("home: str = env.get(\"LSC_T_HOME\")", "home: str = env.getRaw(\"LSC_T_HOME\")?.textLossy()")
        .replace("env.get(pair.get(0) ?: \"\")", "env.getRaw(pair.get(0) ?: \"\")?.textLossy()")
        .replace("env.get(\"a(b\")", "env.getRaw(\"a(b\")?.textLossy()")
        .replace("env.get(\"LSC_T_C\")", "env.getRaw(\"LSC_T_C\")?.textLossy()")
        .replace("env.get(\"LSC_T_D\")", "env.getRaw(\"LSC_T_D\")?.textLossy()")
        .replace("env.get(\"LSC_T_F\")", "env.getRaw(\"LSC_T_F\")?.textLossy()")
        .replace("env.get(\"LSC_T_H\")", "env.getRaw(\"LSC_T_H\")?.textLossy()")
        .replace("env.get(\"LSC_T_OLD\")", "env.getRaw(\"LSC_T_OLD\")?.textLossy()")
        .replace("env.get(\"LSC_T_OLD2\")", "env.getRaw(\"LSC_T_OLD2\")?.textLossy()")
        .replace("env.get(\"LSC_T_OLD3\")", "env.getRaw(\"LSC_T_OLD3\")?.textLossy()")
        .replace("env.get(\"LSC_T_OLD4\")", "env.getRaw(\"LSC_T_OLD4\")?.textLossy()")
        .replace("env.get(\"LSC_T_A2\")", "env.getRaw(\"LSC_T_A2\")?.textLossy()");
    assert_eq!(std::fs::read_to_string(&src).unwrap(), want);
    for kept in [
        "  env.get(\"A\") ?: \"\"\n",
        "  myenv.get(\"A\") ?: \"\"\n",
        "  h.env.get(\"A\") ?: \"\"\n",
        "  env.get(\"LSC_T_HOME\")! ?: \"\"\n",
        "  env.get(\"LSC_T_HOME\") catch null ?: \"none\"\n",
        "  value = env.get(\"LSC_T_HOME\")\n",
        // Tested `is IoError` before `is String`: its error is handled.
        // With the `is String` test alone it is
        // an error of its own (`lsc_fix_reads_an_env_get_only_an_is_test_takes_as_before`).
        "  value = env.get(\"LSC_T_STRICT\")\n",
        // A pipe `if value:` with an `is IoError` arm handles the error,
        // and a comparison consumes the union (a review at
        // 4bb445ad). Without that arm, `else` took the error as it took
        // `null`, which dropped the value: an error of its own since
        // a later review (`lsc_fix_reads_an_env_get_only_an_is_test_takes_as_before`).
        "  value = env.get(\"LSC_T_STRICT2\")\n",
        "(env.get(\"LSC_T_S3\") == \"\\u{fffd}\").text()",
        // A `return`'s value goes to the function's result, which passes
        // the error up, and a `:=` subject of a pipe `if` with an `is
        // IoError` arm is tested (a later review, at b47715f3).
        "?: return env.get(\"LSC_T_B2\") ?: \"\"\n",
        "  if value := env.get(\"LSC_T_P\"):\n",
    ] {
        assert!(want.contains(kept), "{kept}");
    }
    let again = lsc(&["fix", "--check", src.to_str().unwrap()]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let exe = dir.join("main");
    let built = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&exe)
        .current_dir(&dir)
        .env_clear()
        .env("LSC_T_HOME", "h")
        .env("LSC_T_A", "a")
        .env("a(b", "x")
        .env("LSC_T_C", "C")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        text(&run.stdout),
        "haxCd\nnull\nh\ntrue\nh\nh2\ninvalid\ninvalid\nfalse\n[]\ninvalid\n",
        "{}",
        text(&run.stderr)
    );
    // The reads the fix kept still refuse bytes that are not UTF-8: each
    // guarded one takes its `invalid` arm, where U+FFFD text would show.
    use std::os::unix::ffi::OsStrExt;
    let bad = std::ffi::OsStr::from_bytes(b"a\xffb");
    let run = Command::new(&exe)
        .current_dir(&dir)
        .env_clear()
        .env("LSC_T_STRICT", bad)
        .env("LSC_T_STRICT2", bad)
        .env("LSC_T_P", bad)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        text(&run.stdout),
        "unsetnonecd\nnull\nnone\nfalse\n\nh2\ninvalid\ninvalid\nfalse\n[]\ninvalid\n",
        "{}",
        text(&run.stderr)
    );
}

#[test]
fn lsc_fix_leaves_an_env_get_it_cannot_trace() {
    let dir = tree("env-get-left");
    let src = dir.join("main.lsc");
    std::fs::write(&src, ENV_GET_LEFT).unwrap();
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(!out.status.success(), "`lsc fix` succeeded:\n{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(!stderr.contains("and `lsc fix` writes that"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&src).unwrap(), ENV_GET_LEFT);
}

/// A value that is not UTF-8 reads with U+FFFD after `lsc fix`, as it did
/// before `env.get` could give an `IoError`, where the unfixed `env.get` gives the error.
#[test]
fn an_env_get_lsc_fix_wrote_reads_bad_bytes_with_u_fffd() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tree("env-get-lossy");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn main[env, log]():\n  v: str = env.get(\"LSC_T_BAD\") ?: \"unset\"\n  _ <= log.out(v)\n",
    )
    .unwrap();
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&src).unwrap(),
        "fn main[env, log]():\n  v: str = env.getRaw(\"LSC_T_BAD\")?.textLossy() ?: \"unset\"\n  _ <= log.out(v)\n"
    );
    let exe = dir.join("main");
    let built = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&exe)
        .env_clear()
        .env("LSC_T_BAD", std::ffi::OsStr::from_bytes(b"a\xffb"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(text(&run.stdout), "a\u{fffd}b\n", "{}", text(&run.stderr));
}

/// `lsc fix` leaves an `env.get` it cannot rewrite as the same read: in a
/// program built for node, by a `// targets:` line or by `--target node`,
/// where `env.getRaw` reads the environment the process started with and
/// `env.get` node's copy; in a library, a
/// program with no `main`, which a node build may take; and where the
/// refused member is `null`, not the error (a place that takes the
/// `IoError`). Each keeps its error, without the help line that says `lsc
/// fix` writes it, and the file is as it was.
#[test]
fn lsc_fix_leaves_an_env_get_it_cannot_read_as_before() {
    let plain = "fn main[env, log]():\n  home: str = env.get(\"HOME\") ?: \"\"\n  _ <= log.out(home)\n";
    let marked = format!("// targets: node\n{plain}");
    let cases: [(&str, &str, &[&str], &str); 4] = [
        ("targets-line", &marked, &[], "expected `str`, found `IoError | str`"),
        ("target-flag", plain, &["--target", "node"], "expected `str`, found `IoError | str`"),
        (
            "library",
            "pub fn home[env]() -> str:\n  env.get(\"HOME\") ?: \"\"\n",
            &[],
            "expected `str`, found `IoError | str`",
        ),
        (
            "passes-up",
            "fn up[env](c: bool) -> str | IoError:\n  if c: env.get(\"A\") else: \"x\"\n\nfn main[env, log]():\n  r = up(true)\n  if r is str: _ <= log.out(r)\n",
            &[],
            "found `IoError | str | null`",
        ),
    ];
    for (name, source, flags, error) in cases {
        let dir = tree(&format!("env-get-{name}"));
        let src = dir.join("main.lsc");
        std::fs::write(&src, source).unwrap();
        let mut args = vec!["fix"];
        args.extend_from_slice(flags);
        args.push(src.to_str().unwrap());
        let out = lsc(&args);
        assert!(!out.status.success(), "{name}: `lsc fix` succeeded:\n{}", text(&out.stderr));
        let stderr = text(&out.stderr);
        assert!(stderr.contains(error), "{name}: {stderr}");
        assert!(!stderr.contains("and `lsc fix` writes that"), "{name}: {stderr}");
        assert_eq!(std::fs::read_to_string(&src).unwrap(), source, "{name}");
    }
}

/// An `env.get` whose `IoError` reaches only `is String` or `is null`
/// tests compiles unchanged after that change and reads a value that is not
/// UTF-8 as not a `String`, where it read it with U+FFFD: the check
/// refuses it, and `lsc fix` writes it as `env.getRaw(name)?.textLossy()`,
/// which reads it as before (compiler/lsc2/typer_env_gets.lsc). The
/// shapes: a binding tested `is String`, a call tested in the condition
/// itself, `is null`, the left of a `?:` then `is String`, a head's `:=`,
/// `is not String`, a pass-through loop that forwards each value, as
/// real token-file reading sites did, and, added after a review, a pipe `if` with no `IoError` arm (on a name
/// and on a head's `:=`), a `let` binding and an `if` expression's
/// branch. A call
/// whose error another place takes is left as it is: tested `is IoError`
/// first, passed up with `!`, read as unset with `catch null`, a pipe `if`
/// with an `IoError` arm, or with `is String` and `is null` arms before
/// `else`, which then takes only the error, and `get` of a `Map` named
/// `env`.
const ENV_GET_DROPS: &str = r#"fn bound[env]() -> str:
  value = env.get("LSC_T_D1")
  if value is str: "[" + value + "]" else: "unset"

fn direct[env]() -> str:
  if env.get("LSC_T_D2") is str: "set" else: "unset"

fn nulled[env]() -> str:
  value = env.get("LSC_T_D3")
  if value is null: "unset" else: "set"

fn defaulted[env]() -> str:
  value = env.get("LSC_T_D4") ?: "none"
  if value is str: "[" + value + "]" else: "invalid"

fn walrused[env]() -> str:
  if value := env.get("LSC_T_D5"):
    if value is str: return "[" + value + "]"
  "unset"

fn negated[env]() -> str:
  value = env.get("LSC_T_D8")
  if value is not str: "unset" else: "[" + value + "]"

fn piped[env]() -> str:
  value = env.get("LSC_T_D9")
  if value:
    | is str: "[" + value + "]"
    | else: "unset"

fn pipedHead[env]() -> str:
  if value := env.get("LSC_T_D10"):
    | is str: "[" + value + "]"
    | else: "unset"

fn letBound[env]() -> str:
  let value = env.get("LSC_T_D11")
  if value is str: "[" + value + "]" else: "unset"

fn branched[env](first: bool) -> str:
  value = if first: env.get("LSC_T_D12") else: null
  if value is str: "[" + value + "]" else: "unset"

fn forwarded[env]() -> List<str>:
  mut out: List<str> = []
  for name in ["LSC_T_D6", "LSC_T_D7"]:
    value = env.get(name)
    if value is str and value != "": now out.push(name + "=" + value)
  out

fn handled[env]() -> str:
  value = env.get("LSC_T_H1")
  if value is IoError: return "invalid"
  if value is str: "[" + value + "]" else: "unset"

fn passedUp[env]() -> str | IoError:
  value = env.get("LSC_T_H2")!
  if value is str: return value
  "unset"

fn caught[env]() -> str:
  value = env.get("LSC_T_H3") catch null
  if value is str: value else: "unset"

fn matched[env]() -> str:
  value = env.get("LSC_T_H4")
  if value:
    | is str: value
    | is IoError: "invalid"
    | else: "unset"

fn covered[env]() -> str:
  value = env.get("LSC_T_H5")
  if value:
    | is str: value
    | is null: "unset"
    | else: "invalid"

fn mappedErrors(env: Map<str, str | IoError>) -> str:
  value = env.get("A")
  if value is str: value else: "unset"

fn main[env, log]():
  _ <= log.out(f'${bound()} ${direct()} ${nulled()} ${defaulted()} ${walrused()} ${negated()}')
  _ <= log.out(forwarded().join(","))
  _ <= log.out(f'${piped()} ${pipedHead()} ${letBound()} ${branched(true)}')
  _ <= log.out(f'${handled()} ${caught()} ${matched()} ${mappedErrors(Map<str, str | IoError>())} ${covered()}')
  p = passedUp()
  _ <= log.out(if p is str: p else: "error")
"#;

#[test]
fn lsc_fix_reads_an_env_get_only_an_is_test_takes_as_before() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tree("env-get-drops");
    let src = dir.join("main.lsc");
    std::fs::write(&src, ENV_GET_DROPS).unwrap();
    let check = lsc(&["check", src.to_str().unwrap()]);
    assert!(!check.status.success(), "the program that drops the error checks");
    let stderr = text(&check.stderr);
    assert!(
        stderr.contains(":2:14: error: this `env.get`'s `IoError` reaches only `is str` or `is null` tests, so a value that is not UTF-8, which `env.get` read with U+FFFD, would be dropped as not a `str` (a pipe `if`'s `else` arm that also takes `null` counts as such a test)\n")
            && stderr.contains("\n  help: `env.get` gives an `InvalidDataError` for a value that is not UTF-8: `env.getRaw(name)?.textLossy()` reads it as before, with U+FFFD, and `lsc fix` writes that\n")
            && stderr.contains("\n  help: or keep the new read and say so: pass the error up with `env.get(name)!`, read it as unset with `env.get(name) catch null`, or test `is IoError` first\n"),
        "{stderr}"
    );
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let mut want = ENV_GET_DROPS.to_string();
    for name in [
        "\"LSC_T_D1\"",
        "\"LSC_T_D2\"",
        "\"LSC_T_D3\"",
        "\"LSC_T_D4\"",
        "\"LSC_T_D5\"",
        "\"LSC_T_D8\"",
        "\"LSC_T_D9\"",
        "\"LSC_T_D10\"",
        "\"LSC_T_D11\"",
        "\"LSC_T_D12\"",
        "name",
    ] {
        want = want.replace(&format!("env.get({name})"), &format!("env.getRaw({name})?.textLossy()"));
    }
    assert_eq!(std::fs::read_to_string(&src).unwrap(), want);
    for kept in [
        "  value = env.get(\"LSC_T_H1\")\n",
        "  value = env.get(\"LSC_T_H2\")!\n",
        "  value = env.get(\"LSC_T_H3\") catch null\n",
        "  value = env.get(\"LSC_T_H4\")\n",
        "  value = env.get(\"LSC_T_H5\")\n",
        "  value = env.get(\"A\")\n",
    ] {
        assert!(want.contains(kept), "{kept}");
    }
    let again = lsc(&["fix", "--check", src.to_str().unwrap()]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    let exe = dir.join("main");
    let built = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&exe).current_dir(&dir).env_clear().stdin(Stdio::null()).output().unwrap();
    assert_eq!(
        text(&run.stdout),
        "unset unset unset [none] unset unset\n\nunset unset unset unset\nunset unset unset unset unset\nunset\n",
        "{}",
        text(&run.stderr)
    );
    // Each rewritten read gives a value that is not UTF-8 on with U+FFFD,
    // byte for byte as `env.get` read it before that change; the reads that
    // handle the error keep the new read.
    let bad = std::ffi::OsStr::from_bytes(b"a\xffb");
    let mut command = Command::new(&exe);
    command.current_dir(&dir).env_clear().stdin(Stdio::null());
    for name in (1..=12).map(|i| format!("LSC_T_D{i}")).chain((1..=5).map(|i| format!("LSC_T_H{i}"))) {
        command.env(name, bad);
    }
    let run = command.output().unwrap();
    assert_eq!(
        run.stdout,
        "[a\u{fffd}b] set set [a\u{fffd}b] [a\u{fffd}b] [a\u{fffd}b]\nLSC_T_D6=a\u{fffd}b,LSC_T_D7=a\u{fffd}b\n[a\u{fffd}b] [a\u{fffd}b] [a\u{fffd}b] [a\u{fffd}b]\ninvalid unset invalid unset invalid\nerror\n"
            .as_bytes(),
        "{}",
        text(&run.stderr)
    );
}

/// The check refuses such a call in a library too, a program with no
/// `main`, which a node build may take, where `env.getRaw` is not the same
/// read: without the help that says `lsc fix` writes it, and `lsc fix`
/// leaves it.
#[test]
fn an_env_get_only_an_is_test_takes_in_a_library_keeps_its_error() {
    let dir = tree("env-get-drops-library");
    let src = dir.join("main.lsc");
    let source =
        "pub fn token[env]() -> str:\n  value = env.get(\"GH_TOKEN\")\n  if value is str: value else: \"\"\n";
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(!out.status.success(), "`lsc fix` succeeded:\n{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("reaches only `is str` or `is null` tests"), "{stderr}");
    assert!(!stderr.contains("and `lsc fix` writes that"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&src).unwrap(), source);
}

/// A function that binds a name `env` of its own anywhere, as a closure's
/// parameter, is one `lsc fix` leaves (fix_io_errors.lsc, `fxHoldsEnv`),
/// so the check's error there leaves out the help that says `lsc fix`
/// writes the read: the check and the fix agree
/// on which functions qualify.
#[test]
fn an_env_get_in_a_function_that_binds_env_keeps_its_error_without_the_fix_help() {
    let dir = tree("env-get-drops-binds-env");
    let src = dir.join("main.lsc");
    let source = "fn main[env, log]():\n  value = env.get(\"LSC_T_X\")\n  names = [\"a\"].map(env => env + \"!\")\n  if value is str: _ <= log.out(value + names.join(\",\"))\n";
    std::fs::write(&src, source).unwrap();
    let check = lsc(&["check", src.to_str().unwrap()]);
    let stderr = text(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(stderr.contains("reaches only `is str` or `is null` tests"), "{stderr}");
    assert!(!stderr.contains("and `lsc fix` writes that"), "{stderr}");
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(!out.status.success(), "`lsc fix` succeeded:\n{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), source);
    // The error at a use as text, in such a function, leaves it out too.
    let used = "fn main[env, log]():\n  names = [\"a\"].map(env => env + \"!\")\n  home: str = env.get(\"HOME\") ?: \"\"\n  _ <= log.out(home + names.join(\",\"))\n";
    std::fs::write(&src, used).unwrap();
    let check = lsc(&["check", src.to_str().unwrap()]);
    let stderr = text(&check.stderr);
    assert!(!check.status.success(), "{stderr}");
    assert!(stderr.contains("found `IoError"), "{stderr}");
    assert!(!stderr.contains("and `lsc fix` writes that"), "{stderr}");
}

/// `env-get-lossy`'s round names its rule on the line it wrote, and
/// another rule's edit after it keeps its own.
#[test]
fn lsc_fix_names_env_get_lossy_on_its_edit() {
    let dir = tree("env-get-log");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn twice[env](b: bool) -> str:\n  if b: env.get(\"LSC_T_C\") ?: \"c\" else: env.get(\"LSC_T_D\") ?: \"d\"\n\nfn later(): ...\n\nfn main[env, log]():\n  later()\n  _ <= log.out(twice(true))\n",
    )
    .unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "main.lsc"])
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap();
    let said = text(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        edit_heads(&said, "main.lsc"),
        [
            "main.lsc:2: `if b: env.get(\"LSC_T_C\") ?: \"c\" else: env.get(\"LSC_T_D\") ?: \"d\"` -> `if b: env.getRaw(\"LSC_T_C\")?.textLossy() ?: \"c\" else: env.getRaw(\"LSC_T_D\")?.textLossy() ?: \"d\"`  [env-get-lossy]",
            "main.lsc:4: `fn later(): ...` -> `fn later(): pass`  [pass-statement]",
        ],
        "{said}"
    );
}
