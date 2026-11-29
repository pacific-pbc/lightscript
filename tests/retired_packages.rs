//! The packages lsc removed (tests/fixtures/retired/; docs/upgrading/2026-11.md,
//! "Next release"): lsc/base64, whose functions were each one call of the
//! base64 builtins of `Bytes`. Its import, and a manifest dependency on a
//! copy of it, are errors that name each replacement, on both targets.
//! `lsc fix` rewrites each call, drops the import and the root manifest's
//! dependency, and the program then prints what it printed with the
//! package.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

/// `args` in `dir`, with `lsc fix`'s log in the project, which
/// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env_remove("LSC_FIX_LOG")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The log of the last `lsc fix` in `dir` that changed something, after its
/// first line, which names the run (src/fix_files/report.rs).
fn log(dir: &Path) -> String {
    let log = std::fs::read_to_string(dir.join(".lightscript/fix.log")).unwrap();
    log.split_once('\n').unwrap().1.to_string()
}

/// The summary's line for the rewrite of lsc/base64's calls, and the end of
/// its last line, which names the log.
const RETIRED: &str = "lsc fix: retired-base64 at 1 place: lsc/base64's calls are the built-ins' (`base64.encode(b)` is `b.base64()`); its import and dependency go\n";
const LOGGED: &str = "; each edit is in .lightscript/fix.log";
const CHECK_ONLY: &str = "; check only, so no files or logs were written";

/// A fresh directory holding `files`: a project of its own, whose `.git`
/// makes it the root `lsc fix` logs in (`.lightscript/fix.log`).
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("retired_packages")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, body) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `lsc run` of `target` in `dir`, natively and on node: each must succeed
/// and print `want`.
fn runs(dir: &Path, target: &str, want: &str) {
    runs_with(dir, &[target], want);
}

/// `runs`, with `args` (flags, then the target) after `lsc run`.
fn runs_with(dir: &Path, args: &[&str], want: &str) {
    let mut runs = vec![[&["run"][..], args].concat()];
    if node_available() {
        runs.push([&["run", "--target", "node"][..], args].concat());
    }
    for args in runs {
        let out = lsc(dir, &args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), want, "{args:?}");
    }
}

/// The help line that maps each item of lsc/base64 to its builtin.
const REPLACED: &str = "  help: `base64.encode(b)` is `b.base64()` and `base64.encodeUrl(b)` is `b.base64Url()`; `base64.decode(s)` is `Bytes.fromBase64(s)` and `base64.decodeUrl(s)` is `Bytes.fromBase64Url(s)`, each `Lenient` form with `lenient: true`; `base64.Base64Error` is `ParseError`, with the same `at` and `message`";

const WHY: &str = "lsc removed lsc/base64, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`";

const TOPIC: &str = "the language reference on this error: `lsc doc bytes`; all topics: `lsc doc`";

/// `import lsc/base64`, plain, with an alias or with braces, is an error at
/// the import that names each builtin, on both targets.
#[test]
fn an_import_of_lsc_base64_names_the_builtins() {
    for (label, import) in [
        ("plain", "import lsc/base64"),
        ("alias", "import lsc/base64 as b64"),
        ("braces", "import lsc/base64.{encode}"),
    ] {
        let dir = workspace(label, &[("main.lsc", &format!("{import}\n\nfn main():\n  print(1)\n"))]);
        for args in
            [&["check", "--dev", "main.lsc"][..], &["check", "--dev", "--target", "node", "main.lsc"][..]]
        {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: accepted");
            assert_eq!(
                after_fix_line(&text(&out.stderr)),
                format!(
                    "main.lsc:1:1: error: `import lsc/base64` names no module: {WHY}\n{REPLACED}\n  help: `lsc fix` rewrites each call and drops the import\n{TOPIC}\n"
                ),
                "{label} {args:?}"
            );
        }
    }
}

/// A copy of lsc/base64 that a manifest depends on, as a vendored lib/base64
/// is, is an error at the dependency: `lsc pkg lock` and every build say
/// so, and say to copy a package of lsc's that depends on it again. A
/// build adds the line that names the topic; `lsc pkg` names none.
#[test]
fn a_dependency_on_a_copy_of_lsc_base64_is_refused() {
    let dir = manifest_workspace("refused");
    let error = format!(
        "app/package.lsc:6:5: error: the dependency `base64` is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`\n{REPLACED}\n  help: `lsc fix` rewrites each call, drops the import and this dependency; then run `lsc pkg lock`. A copy of another of lsc's packages that depends on it: copy it again from the release\n"
    );
    let built = format!("{error}{TOPIC}\n");
    for (args, want) in [
        (&["check", "app"][..], &built),
        (&["check", "--target", "node", "app"][..], &built),
        (&["pkg", "lock", "app"][..], &error),
    ] {
        let out = lsc(&dir, args);
        assert!(!out.status.success(), "{args:?}: accepted");
        assert_eq!(&after_fix_line(&text(&out.stderr)), want, "{args:?}");
    }
}
#[path = "support/fix_first_line.rs"]
mod fix_first_line;
use fix_first_line::after_fix_line;

/// A program of every form of lsc/base64 that `lsc fix` rewrites: each
/// function, as a call in an argument, with an argument that needs
/// parentheses, across lines and in an interpolation, and `Base64Error` as
/// a type, in `is` and as a literal, through an alias.
const CALLS: &str = r#"// lsc/base64 in each form `lsc fix` rewrites.
import lsc/base64 as b64

fn decoded(text: str) -> Bytes | b64.Base64Error:
  b64.decodeLenient(
    text
  )

fn refusal() -> b64.Base64Error:
  b64.Base64Error(at: 1, message: "made")

fn main[log]():
  a = "hi".bytes()
  b = "?".bytes()
  _ <= log.out(b64.encode(a + b))
  _ <= log.out(b64.encodeUrl(Bytes.fromHex("fbff") ?: Bytes()))
  _ <= log.out(f'${b64.encode(a)} ${b64.encodeUrl(b)}')
  url = b64.decodeUrlLenient("aGk")
  if url is Bytes: _ <= log.out(url.hex())
  plain = b64.decode("aGk=")
  if plain is Bytes: _ <= log.out(plain.hex())
  got = decoded(" aGk/\n")
  if got is b64.Base64Error: _ <= log.out(got.message) else: _ <= log.out(got.hex())
  bad = b64.decodeUrl("aGk=")
  if bad is b64.Base64Error: _ <= log.out(f'${bad.at}: ${bad.message}')
  _ <= log.out(refusal().message)
"#;

/// `CALLS` as `lsc fix` writes it.
const CALLS_FIXED: &str = r#"// lsc/base64 in each form `lsc fix` rewrites.

fn decoded(text: str) -> Bytes | ParseError:
  Bytes.fromBase64(
    text, lenient: true
  )

fn refusal() -> ParseError:
  ParseError(at: 1, message: "made")

fn main[log]():
  a = "hi".bytes()
  b = "?".bytes()
  _ <= log.out((a + b).base64())
  _ <= log.out((Bytes.fromHex("fbff") ?: Bytes()).base64Url())
  _ <= log.out(f'${a.base64()} ${b.base64Url()}')
  url = Bytes.fromBase64Url("aGk", lenient: true)
  if url is Bytes: _ <= log.out(url.hex())
  plain = Bytes.fromBase64("aGk=")
  if plain is Bytes: _ <= log.out(plain.hex())
  got = decoded(" aGk/\n")
  if got is ParseError: _ <= log.out(got.message) else: _ <= log.out(got.hex())
  bad = Bytes.fromBase64Url("aGk=")
  if bad is ParseError: _ <= log.out(f'${bad.at}: ${bad.message}')
  _ <= log.out(refusal().message)
"#;

/// What `CALLS` printed with lsc/base64, and prints once fixed.
const CALLS_OUTPUT: &str = "aGk/\n-_8\naGk= Pw\n6869\n6869\n68693f\n3: not a base64url character\nmade\n";

/// `lsc fix --check` names the file and changes nothing; `lsc fix` writes
/// `CALLS_FIXED`, which prints what the program printed with the package,
/// natively and on node.
#[test]
fn lsc_fix_rewrites_each_call_of_lsc_base64() {
    let dir = workspace("calls", &[("main.lsc", CALLS)]);
    let check = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(!check.status.success(), "lsc fix --check: {}", text(&check.stderr));
    // Each edit, at its line in the file as it still is.
    assert_eq!(
        text(&check.stderr),
        "main.lsc: would fix\n\
         main.lsc:2:  [retired-base64]\n\
         \x20 - import lsc/base64 as b64\n\
         main.lsc:4: `fn decoded(text: str) -> Bytes | b64.Base64Error:` -> `fn decoded(text: str) -> Bytes | ParseError:`  [retired-base64]\n\
         main.lsc:5: `b64.decodeLenient(` -> `Bytes.fromBase64(`  [retired-base64]\n\
         main.lsc:6: `text` -> `text, lenient: true`  [retired-base64]\n\
         main.lsc:9: `fn refusal() -> b64.Base64Error:` -> `fn refusal() -> ParseError:`  [retired-base64]\n\
         main.lsc:10: `b64.Base64Error(at: 1, message: \"made\")` -> `ParseError(at: 1, message: \"made\")`  [retired-base64]\n\
         main.lsc:15: `_ <= log.out(b64.encode(a + b))` -> `_ <= log.out((a + b).base64())`  [retired-base64]\n\
         main.lsc:16: `_ <= log.out(b64.encodeUrl(Bytes.fromHex(\"fbff\") ?: Bytes()))` -> `_ <= log.out((Bytes.fromHex(\"fbff\") ?: Bytes()).base64Url())`  [retired-base64]\n\
         main.lsc:17: `_ <= log.out(f'${b64.encode(a)} ${b64.encodeUrl(b)}')` -> `_ <= log.out(f'${a.base64()} ${b.base64Url()}')`  [retired-base64]\n\
         main.lsc:18: `url = b64.decodeUrlLenient(\"aGk\")` -> `url = Bytes.fromBase64Url(\"aGk\", lenient: true)`  [retired-base64]\n\
         main.lsc:20: `plain = b64.decode(\"aGk=\")` -> `plain = Bytes.fromBase64(\"aGk=\")`  [retired-base64]\n\
         main.lsc:23: `if got is b64.Base64Error: _ <= log.out(got.message) else: _ <= log.out(got.hex())` -> `if got is ParseError: _ <= log.out(got.message) else: _ <= log.out(got.hex())`  [retired-base64]\n\
         main.lsc:24: `bad = b64.decodeUrl(\"aGk=\")` -> `bad = Bytes.fromBase64Url(\"aGk=\")`  [retired-base64]\n\
         main.lsc:25: `if bad is b64.Base64Error: _ <= log.out(f'${bad.at}: ${bad.message}')` -> `if bad is ParseError: _ <= log.out(f'${bad.at}: ${bad.message}')`  [retired-base64]\n\
         lsc fix: retired-base64 at 1 place: lsc/base64's calls are the built-ins' (`base64.encode(b)` is `b.base64()`); its import and dependency go\n\
         lsc fix: would make 14 edits in 1 file; check only, so no files or logs were written\n"
    );
    assert!(!dir.join(".lightscript/fix.log").exists());
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), CALLS);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), CALLS_FIXED);
    runs(&dir, "main.lsc", CALLS_OUTPUT);
}

/// With `.{...}`, the names come in bare: a function's call and the type
/// are rewritten all the same, and the import's line goes with the blank
/// line after it; an import whose braces span lines goes with each of its
/// lines.
#[test]
fn lsc_fix_rewrites_names_that_braces_bring_in() {
    let after = "// Braces.\n\nfn first(text: str) -> Bytes | ParseError: Bytes.fromBase64(text)\n\nfn main[log]():\n  back = first(\"aGk\")\n  if back is ParseError: _ <= log.out(back.message)\n";
    for import in
        ["import lsc/base64.{decode, Base64Error}", "import lsc/base64.{\n  decode,\n  Base64Error,\n}"]
    {
        let before = format!(
            "// Braces.\n\n{import}\n\nfn first(text: str) -> Bytes | Base64Error: decode(text)\n\nfn main[log]():\n  back = first(\"aGk\")\n  if back is Base64Error: _ <= log.out(back.message)\n"
        );
        let dir = workspace("braces", &[("main.lsc", &before)]);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{import}: lsc fix: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{import}");
        runs(&dir, "main.lsc", "the length is not a multiple of 4\n");
    }
}

/// A folder's file that uses lsc/base64 that only another file imported:
/// `lsc fix` gives it the import (an import binds only in the file that
/// writes it) and then rewrites its calls too, and neither file keeps the
/// import or a blank first line.
#[test]
fn lsc_fix_rewrites_a_call_in_a_file_that_did_not_import_it() {
    let main = "import lsc/base64\n\nfn main[log]():\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n  _ <= log.out(other())\n";
    let other = "fn other() -> str:\n  base64.encode(\"yo\".bytes())\n";
    let dir = workspace("files", &[("app/main.lsc", main), ("app/other.lsc", other)]);
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        "fn main[log]():\n  _ <= log.out(\"hi\".bytes().base64())\n  _ <= log.out(other())\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("app/other.lsc")).unwrap(),
        "fn other() -> str:\n  \"yo\".bytes().base64()\n"
    );
    runs(&dir, "app", "aGk=\neW8=\n");
}

/// A package that depends on `util` and on a copy of lsc/base64 at its
/// last text, as a vendored lib/base64 is.
fn manifest_workspace(name: &str) -> PathBuf {
    workspace(
        name,
        &[
            ("app/package.lsc", APP_MANIFEST),
            ("app/main.lsc", APP_MAIN),
            ("base64/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
            ("base64/base64.lsc", include_str!("fixtures/retired/base64.lsc")),
            ("util/package.lsc", "Package(name: \"demo/util\", version: \"0.1.0\")\n"),
            ("util/util.lsc", "pub fn shout(s: str) -> str: s + \"!\"\n"),
        ],
    )
}

const APP_MANIFEST: &str = "Package(
  name: \"demo/app\"
  version: \"0.1.0\"
  capabilities: [log]
  deps: [
    Dep(name: \"base64\", path: \"../base64\")
    Dep(name: \"util\", path: \"../util\")
  ]
)
";

const APP_MAIN: &str = "import base64
import util

fn main[log]():
  _ <= log.out(util.shout(base64.encode(\"hi\".bytes())))
  back = base64.decode(\"aGk=\")
  if back is base64.Base64Error: _ <= log.out(back.message) else: _ <= log.out(back.hex())
";

/// `lsc fix` of a package that depends on a copy of lsc/base64 rewrites
/// its calls, then drops the dependency from package.lsc and says to run
/// `lsc pkg lock`; `--check` says it would. The locked package then
/// runs, natively and on node.
#[test]
fn lsc_fix_drops_a_dependency_on_a_copy_of_lsc_base64() {
    let dir = manifest_workspace("dependency");
    let check = lsc(&dir, &["fix", "--check", "app"]);
    assert!(!check.status.success(), "lsc fix --check: {}", text(&check.stderr));
    assert_eq!(
        text(&check.stderr),
        format!(
            "app/main.lsc: would fix\n\
             app/package.lsc: would drop the dependency `base64`\n\
             app/main.lsc:1:  [retired-base64]\n\
             \x20 - import base64\n\
             app/main.lsc:5: `_ <= log.out(util.shout(base64.encode(\"hi\".bytes())))` -> `_ <= log.out(util.shout(\"hi\".bytes().base64()))`  [retired-base64]\n\
             app/main.lsc:6: `back = base64.decode(\"aGk=\")` -> `back = Bytes.fromBase64(\"aGk=\")`  [retired-base64]\n\
             app/main.lsc:7: `if back is base64.Base64Error: _ <= log.out(back.message) else: _ <= log.out(back.hex())` -> `if back is ParseError: _ <= log.out(back.message) else: _ <= log.out(back.hex())`  [retired-base64]\n\
             {RETIRED}lsc fix: would make 4 edits in 1 file{CHECK_ONLY}\n"
        )
    );
    assert!(!dir.join(".lightscript/fix.log").exists());
    assert_eq!(std::fs::read_to_string(dir.join("app/package.lsc")).unwrap(), APP_MANIFEST);
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        text(&fix.stderr),
        format!(
            "lsc fix: dropped the dependency `base64` from app/package.lsc: lsc removed the package; run `lsc pkg lock`\n\
             {RETIRED}lsc fix: made 4 edits in 1 file{LOGGED}\n"
        )
    );
    // As written: the lines below the import's are one up.
    assert_eq!(
        log(&dir),
        format!(
            "app/main.lsc: fixed\n\
             app/main.lsc:1:  [retired-base64]\n\
             \x20 - import base64\n\
             app/main.lsc:4: `_ <= log.out(util.shout(base64.encode(\"hi\".bytes())))` -> `_ <= log.out(util.shout(\"hi\".bytes().base64()))`  [retired-base64]\n\
             app/main.lsc:5: `back = base64.decode(\"aGk=\")` -> `back = Bytes.fromBase64(\"aGk=\")`  [retired-base64]\n\
             app/main.lsc:6: `if back is base64.Base64Error: _ <= log.out(back.message) else: _ <= log.out(back.hex())` -> `if back is ParseError: _ <= log.out(back.message) else: _ <= log.out(back.hex())`  [retired-base64]\n\
             {RETIRED}lsc fix: made 4 edits in 1 file\n"
        )
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("app/package.lsc")).unwrap(),
        APP_MANIFEST.replace("    Dep(name: \"base64\", path: \"../base64\")\n", "")
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        "import util\n\nfn main[log]():\n  _ <= log.out(util.shout(\"hi\".bytes().base64()))\n  back = Bytes.fromBase64(\"aGk=\")\n  if back is ParseError: _ <= log.out(back.message) else: _ <= log.out(back.hex())\n"
    );
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    runs(&dir, "app", "aGk=!\n6869\n");
}

/// A module of the package that its root does not import, which also
/// imports the copy: `lsc fix` of the package rewrites it, with the
/// dependency still there to resolve it, and then drops the dependency
/// (before, it dropped the dependency first, and the
/// module no longer resolved). Where that module has an error that `lsc
/// fix` does not repair, its import stays, and so does the dependency,
/// which the run after the error is fixed drops.
#[test]
fn lsc_fix_drops_a_dependency_once_no_module_imports_it() {
    let extra = |g: &str| {
        format!("import base64\n\npub fn f(b: Bytes) -> str: base64.encode(b)\n\npub fn g() -> int: {g}\n")
    };
    let dir = manifest_workspace("dependency-unreached");
    std::fs::create_dir_all(dir.join("app/extra")).unwrap();
    std::fs::write(dir.join("app/extra/e.lsc"), extra("\"x\"")).unwrap();
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(!fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    // The files it wrote are in the log, though the run failed.
    assert_eq!(
        text(&fix.stderr),
        format!(
            "app/extra/e.lsc:5:20: error: expected `int`, found `str`\nlsc fix: `app/extra` has errors that lsc fix does not repair, so it left the functions that have them as they are; fix the errors above, then run `lsc fix` again\nlsc fix: kept the dependency `base64`: app/extra/e.lsc still imports it; `lsc fix` drops it once no file of the package does\n\
             {RETIRED}lsc fix: made 4 edits in 1 file{LOGGED}\n"
        )
    );
    assert!(log(&dir).starts_with(
        "app/main.lsc: fixed\n\
         app/main.lsc:1:  [retired-base64]\n\
         \x20 - import base64\n\
         app/main.lsc:4: `_ <= log.out(util.shout(base64.encode(\"hi\".bytes())))` -> `_ <= log.out(util.shout(\"hi\".bytes().base64()))`  [retired-base64]\n"
    ));
    assert_eq!(std::fs::read_to_string(dir.join("app/package.lsc")).unwrap(), APP_MANIFEST);
    std::fs::write(dir.join("app/extra/e.lsc"), extra("3")).unwrap();
    let previous_log = log(&dir);
    let check = lsc(&dir, &["fix", "--check", "app"]);
    assert!(!check.status.success(), "lsc fix --check: {}", text(&check.stderr));
    let edit = "app/extra/e.lsc:1:  [retired-base64]\n\
                \x20 - import base64\n\
                \x20 -\n\
                \x20 - pub fn f(b: Bytes) -> str: base64.encode(b)\n\
                \x20 + pub fn f(b: Bytes) -> str: b.base64()\n";
    assert_eq!(
        text(&check.stderr),
        format!(
            "app/extra/e.lsc: would fix\napp/package.lsc: would drop the dependency `base64`\n\
             {edit}{RETIRED}lsc fix: would make 1 edit in 1 file{CHECK_ONLY}\n"
        )
    );
    assert_eq!(log(&dir), previous_log, "a dry run replaced the previous log");
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        text(&fix.stderr),
        format!(
            "lsc fix: dropped the dependency `base64` from app/package.lsc: lsc removed the package; run `lsc pkg lock`\n\
             {RETIRED}lsc fix: made 1 edit in 1 file{LOGGED}\n"
        )
    );
    assert_eq!(log(&dir), format!("app/extra/e.lsc: fixed\n{edit}{RETIRED}lsc fix: made 1 edit in 1 file\n"));
    assert_eq!(
        std::fs::read_to_string(dir.join("app/extra/e.lsc")).unwrap(),
        "pub fn f(b: Bytes) -> str: b.base64()\n\npub fn g() -> int: 3\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("app/package.lsc")).unwrap(),
        APP_MANIFEST.replace("    Dep(name: \"base64\", path: \"../base64\")\n", "")
    );
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    runs(&dir, "app", "aGk=!\n6869\n");
}

/// lib/sha256 calls the built-in `hash` and `hmac`. A program's own
/// `hash` takes a built-in name, which `lsc fix` renames to `myHash` with
/// its use (docs/upgrading/next/builtin-names-reserved.md): the package still gives the digest and the tag.
#[test]
fn lib_sha256_works_beside_a_programs_own_hash() {
    let main = "import lsc/sha256\n\nfn hash(s: str) -> int: s.length()\n\nfn main[log]():\n  _ <= log.out(hash(\"abc\").text())\n  _ <= log.out(sha256.sha256Text(\"abc\"))\n  _ <= log.out(sha256.hmacSha256Hex(\"key\".bytes(), \"The quick brown fox jumps over the lazy dog\".bytes()))\n";
    let dir = workspace("own-hash", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "lsc fix: {}", text(&fixed.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main.replace("hash(", "myHash("));
    runs(
        &dir,
        "main.lsc",
        "3\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\nf7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8\n",
    );
}

/// What `lsc fix` says where lsc/base64's `Base64Error` and `ParseError`
/// would become one type, at `at` in main.lsc.
fn merged_error(at: &str) -> String {
    format!(
        "main.lsc:{at}: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError` here: this type holds both, which would become one type; write it by hand\n  help: after the rewrite, `is ParseError` would hold for a value that was a `Base64Error`, and code that tells the two apart would change what it does\n"
    )
}

/// Programs that tell lsc/base64's `Base64Error` from `ParseError`, which
/// the rewrite would make one type: each prints
/// "bad base64" for a base64 error and "bad number" for a number's with
/// the package. `lsc fix` refuses each at the first place a type holds
/// both, and writes nothing, rather than make a program that compiles and
/// prints "bad base64" twice. So it does for a declared type that holds
/// both, a field's or an alias's, that no expression has.
#[test]
fn lsc_fix_refuses_to_make_base64error_and_parse_error_one_type() {
    const BOTH: &str = "fn both(s: str, n: str) -> int | ParseError | base64.Base64Error:\n  k = int.parse(n)!\n  b = base64.decode(s)!\n  k.add(b.length(), saturate)\n";
    const MAIN: &str = "fn main[log]():\n  _ <= log.out(say(both(\"aGk=\", \"4\")))\n  _ <= log.out(say(both(\"aGk\", \"4\")))\n  _ <= log.out(say(both(\"aGk=\", \"x\")))\n";
    let cases = [
        // Told apart by `is` tests, in order.
        (
            "is",
            format!(
                "import lsc/base64\n\n{BOTH}\nfn say(r: int | ParseError | base64.Base64Error) -> str:\n  if r is base64.Base64Error: return \"bad base64\"\n  if r is ParseError: return \"bad number\"\n  r.text()\n\n{MAIN}"
            ),
            "3:1",
        ),
        // Told apart by pipe cases.
        (
            "pipe",
            format!(
                "import lsc/base64\n\n{BOTH}\nfn say(r: int | ParseError | base64.Base64Error) -> str:\n  if r:\n    | is base64.Base64Error: \"bad base64\"\n    | is ParseError: \"bad number\"\n    | is int: r.text()\n\n{MAIN}"
            ),
            "3:1",
        ),
        // A union that no type names: an `if` expression joins the two.
        (
            "joined",
            "import lsc/base64\n\nfn main[log]():\n  for s in [\"aGk\", \"x\"]:\n    r = if s == \"x\": int.parse(s) else: base64.decode(s)\n    if r is base64.Base64Error: _ <= log.out(\"bad base64\")\n    if r is ParseError: _ <= log.out(\"bad number\")\n".to_string(),
            "5:9",
        ),
        // A generic function given `Base64Error` for its parameter.
        (
            "generic",
            "import lsc/base64\n\nfn say<E>(r: ParseError | E) -> str:\n  if r is ParseError: return \"bad number\"\n  \"bad base64\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(say(r))\n".to_string(),
            "3:1",
        ),
        // A generic struct's method, for a struct of `Base64Error`.
        (
            "method",
            "import lsc/base64\n\nstruct Box<E>:\n  v: ParseError | E\n\n  fn say(self) -> str:\n    v = self.v\n    if v is ParseError: return \"bad number\"\n    \"bad base64\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(Box(v: r).say())\n".to_string(),
            "7:13",
        ),
        // A struct's field that no expression reads: `lsc fix` wrote `ParseError | ParseError | null`.
        (
            "field",
            "import lsc/base64\n\nstruct Out:\n  e: ParseError | base64.Base64Error | null\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(debugText(Out(e: r)))\n".to_string(),
            "4:3",
        ),
        // An alias that nothing names.
        (
            "alias",
            "import lsc/base64\n\ntype Either = ParseError | base64.Base64Error\n\nfn main[log]():\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n".to_string(),
            "3:1",
        ),
    ];
    for (label, source, at) in cases {
        let dir = workspace(label, &[("main.lsc", &source)]);
        for args in [&["fix", "--check", "main.lsc"][..], &["fix", "main.lsc"][..]] {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: {}", text(&out.stderr));
            assert_eq!(text(&out.stderr), merged_error(at), "{label} {args:?}");
            assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{label} {args:?}");
        }
    }
}

/// The summary of the `builtin-names` rule, as docs/upgrading/rules.json
/// and compiler/lsc2/migrate_table.lsc give it.
const BUILTIN_NAMES_SUMMARY: &str = "your top-level item or import that takes a built-in name is renamed with every use: `struct Watch` is `MyWatch`, `fn within` is `myWithin`; lsc/json's `Writer()` is `jsonWriter()` and lsc/path's `within` is `isWithin`";

/// A program's own `ParseError` may not take the built-in name (by
/// design), so it never hides the built-in one: `lsc fix` renames it
/// `MyParseError`, and `Base64Error` written `ParseError` is the built-in's.
/// The program prints what it printed before, natively and on node.
#[test]
fn lsc_fix_renames_a_parse_error_that_the_program_declares() {
    let source = "import lsc/base64\n\nstruct ParseError:\n  line: int\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(r.message) else: _ <= log.out(r.hex())\n  _ <= log.out(ParseError(line: 3).line.text())\n";
    let dir = workspace("hidden", &[("main.lsc", source)]);
    let out = lsc(&dir, &["fix", "main.lsc"]);
    assert!(out.status.success(), "lsc fix: {}", text(&out.stderr));
    // The rename's line, then each rule that made an edit and the count;
    // each edit is in the log.
    assert_eq!(
        text(&out.stderr),
        format!(
            "main.lsc:3:1: lsc fix renamed your `struct ParseError` to `MyParseError`, with its 1 use: `ParseError` is a built-in name\n\
             lsc fix: builtin-names at 1 place: {}\n\
             {RETIRED}lsc fix: made 4 edits in 1 file{LOGGED}\n",
            BUILTIN_NAMES_SUMMARY
        )
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "struct MyParseError:\n  line: int\n\nfn main[log]():\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: _ <= log.out(r.message) else: _ <= log.out(r.hex())\n  _ <= log.out(MyParseError(line: 3).line.text())\n"
    );
    let node = node_available();
    for target in [&[][..], &["--target", "node"][..]] {
        if !target.is_empty() && !node {
            continue;
        }
        let out = lsc(&dir, &[&["run"][..], target, &["main.lsc"]].concat());
        let printed = text(&out.stdout);
        assert_eq!(printed, "the length is not a multiple of 4\n3\n", "{target:?}: {}", text(&out.stderr));
    }
}

/// Where a function of the program's own, named as the built-in method
/// that a rewritten call calls, takes `Bytes` first, the rewritten
/// `x.base64()` would be an error: the built-in method wins, and the call
/// would have been the function's (docs/upgrading/next/builtin-methods-win.md). `lsc fix` refuses at
/// the call and writes nothing: a helper with another result; a wrapper,
/// as a JWT's unpadded base64url, whose body the rewrite would make call
/// itself; a function brought in with `.{...}`; and, for
/// `Bytes.fromBase64(s)`, a parameter named `Bytes` of a type of the
/// program's own with a `fromBase64` method.
#[test]
fn lsc_fix_refuses_a_call_that_the_programs_own_function_would_take() {
    let own = |at: &str, name: &str, method: &str| {
        format!(
            "main.lsc:{at}: error: cannot rewrite this call of lsc/base64's `{name}` as `.{method}()`: the program's own function `{method}` takes its receiver too, so the call would be an error; write it by hand\n  help: a built-in method wins over the program's own function of its name that takes its receiver, and the call is an error (docs/upgrading); rename `{method}`, then run `lsc fix` again\n"
        )
    };
    let cases = [
        (
            "helper",
            vec![(
                "main.lsc",
                "import lsc/base64 as b64\n\nfn base64(b: Bytes) -> str:\n  \"len \" + b.length().text()\n\nfn main[log]():\n  _ <= log.out(b64.encode(\"hello\".bytes()))\n  _ <= log.out(base64(\"hello\".bytes()))\n",
            )],
            "main.lsc",
            own("7:19", "encode", "base64"),
        ),
        (
            "wrapper",
            vec![(
                "main.lsc",
                "import lsc/base64 as b64\n\nfn base64Url(b: Bytes) -> str:\n  s = b64.encodeUrl(b)\n  s.stripSuffix(\"==\") ?: (s.stripSuffix(\"=\") ?: s)\n\nfn main[log]():\n  _ <= log.out(base64Url(\"hi?\".bytes()))\n",
            )],
            "main.lsc",
            own("4:10", "encodeUrl", "base64Url"),
        ),
        (
            "braces",
            vec![
                (
                    "app/main.lsc",
                    "import lsc/base64 as b64\nimport util.{base64Url}\n\nfn main[log]():\n  _ <= log.out(b64.encodeUrl(\"hi?\".bytes()))\n  _ <= log.out(base64Url(\"hi?\".bytes()))\n",
                ),
                ("app/util/u.lsc", "pub fn base64Url(b: Bytes) -> str:\n  \"u:\" + b.hex()\n"),
            ],
            "app",
            "app/main.lsc:5:19: error: cannot rewrite this call of lsc/base64's `encodeUrl` as `.base64Url()`: the program's own function `base64Url` takes its receiver too, so the call would be an error; write it by hand\n  help: a built-in method wins over a function of its name in scope that takes its receiver, and the call is an error (docs/upgrading); import `base64Url`'s module by its name rather than with `.{base64Url}`, or rename `base64Url`, then run `lsc fix` again\n".to_string(),
        ),
        (
            "static",
            vec![(
                "main.lsc",
                "import lsc/base64\n\nstruct Codec:\n  n: int\n\n  fn fromBase64(self, s: str) -> Bytes | base64.Base64Error:\n    \"own\".bytes()\n\nfn dec(Bytes: Codec, s: str) -> str:\n  r = base64.decode(s)\n  if r is base64.Base64Error: r.message else: r.hex()\n\nfn main[log]():\n  _ <= log.out(dec(Codec(n: 1), \"aGk=\"))\n",
            )],
            "main.lsc",
            "main.lsc:10:13: error: cannot rewrite this call of lsc/base64's `decode` as `Bytes.fromBase64(...)`: here `Bytes` is not the built-in type, and the program's own `Codec.fromBase64` would take that call; write it by hand\n".to_string(),
        ),
    ];
    for (label, files, target, want) in cases {
        let dir = workspace(label, &files);
        for args in [&["fix", "--check", target][..], &["fix", target][..]] {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: {}", text(&out.stderr));
            assert_eq!(text(&out.stderr), want, "{label} {args:?}");
            for (path, body) in &files {
                assert_eq!(&std::fs::read_to_string(dir.join(path)).unwrap(), body, "{label} {args:?}");
            }
        }
    }
    // Brought in under its module's name, the function takes no method
    // call, and the fix keeps what the program prints.
    let main = "import lsc/base64 as b64\nimport util\n\nfn main[log]():\n  _ <= log.out(b64.encodeUrl(\"hi?\".bytes()))\n  _ <= log.out(util.base64Url(\"hi?\".bytes()))\n";
    let dir = workspace(
        "module",
        &[
            ("app/main.lsc", main),
            ("app/util/u.lsc", "pub fn base64Url(b: Bytes) -> str:\n  \"u:\" + b.hex()\n"),
        ],
    );
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        "import util\n\nfn main[log]():\n  _ <= log.out(\"hi?\".bytes().base64Url())\n  _ <= log.out(util.base64Url(\"hi?\".bytes()))\n"
    );
    runs(&dir, "app", "aGk_\nu:68693f\n");
}

/// Type tests whose answer the rewrite would change though no type holds
/// both `Base64Error` and `ParseError`: `is
/// ParseError` on a value that may be a `Base64Error`, of a type
/// parameter in a generic function, of a generic struct's field in its
/// method, of a pipe case's subject, and of an interface that it fits;
/// and `is base64.Base64Error` on a value that may be a `ParseError`,
/// which after the rewrite would hold for it. With the package, each test
/// was false for that value. `lsc fix` refuses each at the test and
/// writes nothing. Tests that the rewrite keeps are rewritten, and the
/// program prints what it did.
#[test]
fn lsc_fix_refuses_a_type_test_whose_answer_the_rewrite_would_change() {
    let test = |at: &str, tested: &str, may: &str, ty: &str| {
        let then = if tested == "ParseError" {
            "this test for `ParseError` would then hold for a value that was a `Base64Error`"
        } else {
            "this test for `Base64Error` would then hold for a `ParseError` too"
        };
        format!(
            "main.lsc:{at}: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError`: {then}; write it by hand\n  help: the value tested here may be a `{may}`: its type is `{ty}`\n"
        )
    };
    let failure = "interface Failure:\n  message: str\n\n";
    let cases = [
        (
            "generic",
            "import lsc/base64\n\nfn kind<T>(x: T) -> str:\n  if x is ParseError: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind(r))\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(kind(n))\n".to_string(),
            test("4:8", "ParseError", "Base64Error", "lsc/base64.Base64Error`, in `kind`, where `T` is `lsc/base64.Base64Error"),
        ),
        (
            "method",
            "import lsc/base64\n\nstruct Box<A>:\n  v: A\n\n  fn kind(self) -> str:\n    if self.v is ParseError: return \"parse\"\n    \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(Box(v: r).kind())\n".to_string(),
            test("7:15", "ParseError", "Base64Error", "lsc/base64.Base64Error`, in `Box`, where `A` is `lsc/base64.Base64Error"),
        ),
        (
            "pipe",
            "import lsc/base64\n\nfn label<T>(x: T) -> str:\n  if x:\n    | is ParseError: \"parse\"\n    | else: \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(label(r))\n".to_string(),
            test("5:5", "ParseError", "Base64Error", "lsc/base64.Base64Error`, in `label`, where `T` is `lsc/base64.Base64Error"),
        ),
        (
            "interface",
            format!(
                "import lsc/base64\n\n{failure}fn which(f: Failure) -> str:\n  if f is ParseError: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(which(r as Failure))\n"
            ),
            test("7:8", "ParseError", "Base64Error", "Failure"),
        ),
        (
            "reverse",
            "import lsc/base64\n\nfn isB<T>(x: T) -> str:\n  if x is base64.Base64Error: return \"b64\"\n  \"other\"\n\nfn main[log]():\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(isB(n))\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n".to_string(),
            test("4:8", "Base64Error", "ParseError", "ParseError`, in `isB`, where `T` is `ParseError"),
        ),
        (
            "reverse-interface",
            format!(
                "import lsc/base64\n\n{failure}fn which(f: Failure) -> str:\n  if f is base64.Base64Error: return \"b64\"\n  \"other\"\n\nfn main[log]():\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(which(n as Failure))\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n"
            ),
            test("7:8", "Base64Error", "ParseError", "Failure"),
        ),
    ];
    for (label, source, want) in cases {
        let dir = workspace(label, &[("main.lsc", &source)]);
        for args in [&["fix", "--check", "main.lsc"][..], &["fix", "main.lsc"][..]] {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: {}", text(&out.stderr));
            assert_eq!(text(&out.stderr), want, "{label} {args:?}");
            assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{label} {args:?}");
        }
    }
    // Tests of a union of `Bytes` and a `Base64Error`, and of a number's
    // `ParseError`, beside a generic function given a `Base64Error`.
    let kept = "import lsc/base64\n\nfn same<T>(x: T) -> T:\n  x\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(same(r).message)\n  if r:\n    | is base64.Base64Error: _ <= log.out(\"bad\")\n    | else: _ <= log.out(\"ok\")\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(n.message)\n";
    let dir = workspace("kept", &[("main.lsc", kept)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn same<T>(x: T) -> T:\n  x\n\nfn main[log]():\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: _ <= log.out(same(r).message)\n  if r:\n    | is ParseError: _ <= log.out(\"bad\")\n    | else: _ <= log.out(\"ok\")\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(n.message)\n"
    );
    runs(&dir, "main.lsc", "the length is not a multiple of 4\nbad\ninvalid int\n");
}

/// `lsc fix --check` and `lsc fix` of each of `cases`, a label, main.lsc's
/// text and what `lsc fix` says: each fails, says that, and writes
/// nothing.
fn refused_each(cases: &[(&str, String, String)]) {
    for (label, source, want) in cases {
        let dir = workspace(label, &[("main.lsc", source)]);
        for args in [&["fix", "--check", "main.lsc"][..], &["fix", "main.lsc"][..]] {
            let out = lsc(&dir, args);
            assert!(!out.status.success(), "{label} {args:?}: {}", text(&out.stderr));
            assert_eq!(&text(&out.stderr), want, "{label} {args:?}");
            assert_eq!(&std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{label} {args:?}");
        }
    }
}

/// What `lsc fix` says at a type test at `at` in main.lsc whose answer
/// the rewrite would change: `then`, and the help that the value tested
/// may be a `may`, of the type `ty` (with the instance it is in, if any).
fn changed_test(at: &str, then: &str, may: &str, ty: &str) -> String {
    format!(
        "main.lsc:{at}: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError`: {then}; write it by hand\n  help: the value tested here may be a `{may}`: its type is `{ty}`\n"
    )
}

/// `struct Wrap<E>`, after the import, for the programs below: lines 1 to
/// 5.
const WRAP: &str = "import lsc/base64\n\nstruct Wrap<E>:\n  e: E\n\n";

/// Type tests whose target holds `ParseError` or `Base64Error` below its
/// top, as a type argument, a list's element, a map's value or a tuple's
/// part. The rewrite would change each answer
/// though no type holds both: with the package, a `Wrap<Base64Error>`
/// was not a `Wrap<ParseError>`, and after it, it would be, natively and
/// on node. `lsc fix` refuses each at the test and writes nothing: in a
/// generic function, bounded or not, reached directly or through another
/// generic, of a type parameter alone or in a union with `null`; in a
/// generic struct's method; of a tuple tested for a tuple with a union
/// part; the reverse, a test for `Wrap<base64.Base64Error>` of a
/// `Wrap<ParseError>`; and of an interface value. Where the value's type
/// is known, as `w: Wrap<base64.Base64Error>`, the test was never true,
/// and N24's error stops `lsc fix` before it rewrites anything. Nested tests that the rewrite keeps are rewritten, and the
/// program prints what it did.
#[test]
fn lsc_fix_refuses_a_test_whose_target_holds_either_type_at_any_depth() {
    let then = |tested: &str, was: &str| {
        format!("this test for `{tested}` would then hold for a value that was a `{was}`")
    };
    let main_wrap = "fn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(describe(Wrap(e: r)))\n";
    let cases = [
        (
            "plain",
            format!(
                "{WRAP}fn describe<T>(w: T) -> str:\n  if w is Wrap<ParseError>: return \"parse\"\n  \"base64\"\n\n{main_wrap}"
            ),
            changed_test(
                "7:8",
                &then("Wrap<ParseError>", "Wrap<Base64Error>"),
                "Wrap<Base64Error>",
                "Wrap<lsc/base64.Base64Error>`, in `describe`, where `T` is `Wrap<lsc/base64.Base64Error>",
            ),
        ),
        (
            "bounded",
            format!(
                "{WRAP}fn kind<T: Equal>(x: T) -> str:\n  if x is Wrap<ParseError>: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind(Wrap(e: r)))\n"
            ),
            changed_test(
                "7:8",
                &then("Wrap<ParseError>", "Wrap<Base64Error>"),
                "Wrap<Base64Error>",
                "Wrap<lsc/base64.Base64Error>`, in `kind`, where `T` is `Wrap<lsc/base64.Base64Error>",
            ),
        ),
        (
            "list",
            "import lsc/base64\n\nfn kind<T>(x: T) -> str:\n  if x is List<ParseError>: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind([r]))\n".to_string(),
            changed_test(
                "4:8",
                &then("List<ParseError>", "List<Base64Error>"),
                "List<Base64Error>",
                "List<lsc/base64.Base64Error>`, in `kind`, where `T` is `List<lsc/base64.Base64Error>",
            ),
        ),
        (
            "map",
            "import lsc/base64\n\nfn kind<T>(x: T) -> str:\n  if x is Map<str, ParseError>: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    m: Map<str, base64.Base64Error> = Map(\"a\": r)\n    _ <= log.out(kind(m))\n".to_string(),
            changed_test(
                "4:8",
                &then("Map<str, ParseError>", "Map<str, Base64Error>"),
                "Map<str, Base64Error>",
                "Map<str, lsc/base64.Base64Error>`, in `kind`, where `T` is `Map<str, lsc/base64.Base64Error>",
            ),
        ),
        (
            "tuple",
            "import lsc/base64\n\nfn kind<T>(x: T) -> str:\n  if x is (ParseError | int, str): return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind((r, \"s\")))\n".to_string(),
            changed_test(
                "4:8",
                &then("(ParseError | int, str)", "(Base64Error, str)"),
                "(Base64Error, str)",
                "(lsc/base64.Base64Error, str)`, in `kind`, where `T` is `(lsc/base64.Base64Error, str)",
            ),
        ),
        (
            "nested",
            format!(
                "{WRAP}fn describe<T>(w: T) -> str:\n  if w is Wrap<List<ParseError>>: return \"parse\"\n  \"base64\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(describe(Wrap(e: [r])))\n"
            ),
            changed_test(
                "7:8",
                &then("Wrap<List<ParseError>>", "Wrap<List<Base64Error>>"),
                "Wrap<List<Base64Error>>",
                "Wrap<List<lsc/base64.Base64Error>>`, in `describe`, where `T` is `Wrap<List<lsc/base64.Base64Error>>",
            ),
        ),
        (
            "optional",
            format!(
                "{WRAP}fn describe<T>(w: T | null) -> str:\n  if w is Wrap<ParseError>: return \"parse\"\n  \"other\"\n\n{main_wrap}"
            ),
            changed_test(
                "7:8",
                &then("Wrap<ParseError>", "Wrap<Base64Error>"),
                "Wrap<Base64Error>",
                "Wrap<lsc/base64.Base64Error> | null`, in `describe`, where `T` is `Wrap<lsc/base64.Base64Error>",
            ),
        ),
        (
            "two-generics",
            format!(
                "{WRAP}fn inner<U>(w: U) -> str:\n  if w is Wrap<ParseError>: return \"parse\"\n  \"other\"\n\nfn outer<T>(x: T) -> str:\n  inner(Wrap(e: x))\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(outer(r))\n"
            ),
            changed_test(
                "7:8",
                &then("Wrap<ParseError>", "Wrap<Base64Error>"),
                "Wrap<Base64Error>",
                "Wrap<lsc/base64.Base64Error>`, in `inner`, where `U` is `Wrap<lsc/base64.Base64Error>",
            ),
        ),
        (
            "method",
            "import lsc/base64\n\nstruct Box<A>:\n  v: A\n\n  fn kind(self) -> str:\n    v = self.v\n    if v is List<ParseError>: return \"parse\"\n    \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(Box(v: [r]).kind())\n".to_string(),
            changed_test(
                "8:10",
                &then("List<ParseError>", "List<Base64Error>"),
                "List<Base64Error>",
                "List<lsc/base64.Base64Error>`, in `Box`, where `A` is `List<lsc/base64.Base64Error>",
            ),
        ),
        (
            "reverse",
            format!(
                "{WRAP}fn kind<T>(x: T) -> str:\n  if x is Wrap<base64.Base64Error>: return \"base64\"\n  \"other\"\n\nfn main[log]():\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(kind(Wrap(e: n)))\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind(Wrap(e: r)))\n"
            ),
            changed_test(
                "7:8",
                "this test for `Wrap<Base64Error>` would then hold for a `Wrap<ParseError>` too",
                "Wrap<ParseError>",
                "Wrap<ParseError>`, in `kind`, where `T` is `Wrap<ParseError>",
            ),
        ),
        (
            "interface",
            "import lsc/base64\n\ninterface Named:\n  fn name(self) -> str\n\nstruct Wrap<E> impl Named:\n  e: E\n  fn name(self) -> str: \"wrap\"\n\nfn kind(x: Named) -> str:\n  if x is Wrap<ParseError>: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(kind(Wrap(e: r) as Named))\n".to_string(),
            changed_test("11:8", &then("Wrap<ParseError>", "Wrap<Base64Error>"), "Wrap<Base64Error>", "Named"),
        ),
    ];
    refused_each(&cases);
    // The same test of a value whose type is known: never true before the
    // rewrite, which is N24's error, and `lsc fix` rewrites nothing.
    let known = format!(
        "{WRAP}fn describe(w: Wrap<base64.Base64Error>) -> str:\n  if w is Wrap<ParseError>: return \"parse\"\n  \"base64\"\n\n{main_wrap}"
    );
    let dir = workspace("known", &[("main.lsc", &known)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert!(
        text(&fix.stderr).starts_with("main.lsc:7:8: error: this test is never true: `Wrap<ParseError>` is not a member of `Wrap<lsc/base64.Base64Error>`; delete the test\n"),
        "{}",
        text(&fix.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), known);
    // A list of `Base64Error` tested for one, a union with an `int` tested
    // for its `Wrap<Base64Error>`, a map of a number's errors tested for
    // one, and a `fits` test whose interface wants only `message`.
    let kept = format!(
        "{WRAP}interface Failure:\n  message: str\n\nfn kind<T>(x: T) -> str:\n  if x is List<base64.Base64Error>: return \"list of base64\"\n  if x is Map<str, ParseError>: return \"map of parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    _ <= log.out(kind([r]))\n    w: Wrap<base64.Base64Error> | int = Wrap(e: r)\n    if w is Wrap<base64.Base64Error>: _ <= log.out(\"wrapped \" + w.e.message)\n  n = int.parse(\"x\")\n  if n is ParseError:\n    m: Map<str, ParseError> = Map(\"n\": n)\n    _ <= log.out(kind(m))\n  if r fits Failure: _ <= log.out(\"fits\") else: _ <= log.out(\"does not fit\")\n"
    );
    let dir = workspace("kept-nested", &[("main.lsc", &kept)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        kept.replace("import lsc/base64\n\n", "")
            .replace("base64.Base64Error", "ParseError")
            .replace("base64.decode(\"aGk\")", "Bytes.fromBase64(\"aGk\")")
    );
    runs(&dir, "main.lsc", "list of base64\nwrapped the length is not a multiple of 4\nmap of parse\nfits\n");
}

/// `struct Pair<A, B>`, after the import, for the programs below: lines 1
/// to 6.
const PAIR: &str = "import lsc/base64\n\nstruct Pair<A, B>:\n  a: A\n  b: B\n\n";

/// A program as `lsc fix` at 06fb0f72 wrote it, which it now refuses: the
/// import gone, `base64.Base64Error` as `ParseError` and `base64.decode`
/// as `Bytes.fromBase64`.
fn rewritten(source: &str) -> String {
    source
        .replace("import lsc/base64\n\n", "")
        .replace("base64.Base64Error", "ParseError")
        .replace("base64.decode(", "Bytes.fromBase64(")
}

/// Type tests in a generic instance whose type arguments hold neither
/// type, as an `outer<int>` or a `Box<int>`'s method, of a type built from
/// the type parameter and a `Base64Error`. With
/// the package, a `Pair<int, Base64Error>` was not a
/// `Pair<int, ParseError>`; after the rewrite, it would be. `lsc fix`
/// walked only the instances whose type arguments held one of the types,
/// saw `Pair<T, Base64Error>` with `T` unknown, and rewrote each program,
/// which then printed another line, natively and on node. It now walks
/// every instance and refuses each at the test, writing nothing: a struct
/// built in a generic given an `int` (the review's k1); a `Box<int>`'s
/// method that decodes in its own body (k5); `is not` and a pipe case of a
/// list of tuples (k6); the reverse, a test for
/// `Wrap<(int, base64.Base64Error)>` (k7); a union in a type argument
/// (k8); and a generic given a `ParseError` and an `int`, whose `int`
/// instance alone changes (k11). Each program as `lsc fix` wrote it before
/// prints the changed line on both targets, where with the package it
/// printed "other" (or "not other"). An instance whose answer the rewrite
/// keeps, `outer<String>`, is rewritten.
#[test]
fn lsc_fix_refuses_a_test_in_an_instance_whose_type_arguments_hold_neither_type() {
    let then = |tested: &str, was: &str| {
        format!("this test for `{tested}` would then hold for a value that was a `{was}`")
    };
    let outer = "fn outer<T>(x: T) -> str:\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    p = Pair(a: x, b: r)\n    if p is Pair<int, ParseError>: return \"int and parse\"\n    return \"other\"\n  \"decoded\"\n\n";
    let cases = [
        (
            "k1-struct",
            format!(
                "{PAIR}fn outer<T>(x: T, e: base64.Base64Error) -> str:\n  p = Pair(a: x, b: e)\n  if p is Pair<int, ParseError>: return \"int and parse\"\n  \"other\"\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(outer(1, r))\n"
            ),
            changed_test(
                "9:8",
                &then("Pair<int, ParseError>", "Pair<int in 1..1, Base64Error>"),
                "Pair<int in 1..1, Base64Error>",
                "Pair<int in 1..1, lsc/base64.Base64Error>`, in `outer`, where `T` is `int in 1..1",
            ),
            "int and parse\n",
        ),
        (
            "k5-method",
            "import lsc/base64\n\nstruct Box<T>:\n  v: T\n\n  fn check(self) -> str:\n    r = base64.decode(\"aGk\")\n    if r is base64.Base64Error:\n      p = (self.v, r)\n      if p is (int, ParseError): return \"int and parse\"\n    \"other\"\n\nfn main[log]():\n  _ <= log.out(Box(v: 1).check())\n".to_string(),
            changed_test(
                "10:12",
                &then("(int, ParseError)", "(int, Base64Error)"),
                "(int, Base64Error)",
                "(int, lsc/base64.Base64Error)`, in `Box`, where `T` is `int",
            ),
            "int and parse\n",
        ),
        (
            "k6-not-and-pipe",
            "import lsc/base64\n\nfn outer<T>(x: T) -> str:\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    xs = [(x, r)]\n    a = if xs is not List<(int, ParseError)>: \"not\" else: \"is\"\n    b = if xs:\n      | is List<(int, ParseError)>: \"list of int and parse\"\n      | else: \"other\"\n    return f'${a} ${b}'\n  \"decoded\"\n\nfn main[log]():\n  _ <= log.out(outer(1))\n".to_string(),
            changed_test(
                "7:15",
                &then("List<(int, ParseError)>", "List<(int in 1..1, Base64Error)>"),
                "List<(int in 1..1, Base64Error)>",
                "List<(int in 1..1, lsc/base64.Base64Error)>`, in `outer`, where `T` is `int in 1..1",
            ),
            "is list of int and parse\n",
        ),
        (
            "k7-reverse",
            format!(
                "{WRAP}fn outer<T>(x: T) -> str:\n  n = int.parse(\"x\")\n  if n is ParseError:\n    w = Wrap(e: (x, n))\n    if w is Wrap<(int, base64.Base64Error)>: return \"wrapped base64\"\n  \"other\"\n\nfn main[log]():\n  _ <= log.out(outer(1))\n"
            ),
            changed_test(
                "10:10",
                "this test for `Wrap<(int, Base64Error)>` would then hold for a `Wrap<(int in 1..1, ParseError)>` too",
                "Wrap<(int in 1..1, ParseError)>",
                "Wrap<(int in 1..1, ParseError)>`, in `outer`, where `T` is `int in 1..1",
            ),
            "wrapped base64\n",
        ),
        (
            "k8-union",
            format!(
                "{WRAP}fn inner<U>(w: U) -> str:\n  if w is Wrap<int | ParseError>: return \"wrap of int or parse\"\n  \"other\"\n\nfn outer<T>(x: T) -> str:\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    w: Wrap<T | base64.Base64Error> = Wrap(e: r)\n    return inner(w)\n  \"decoded\"\n\nfn main[log]():\n  _ <= log.out(outer(1))\n"
            ),
            changed_test(
                "7:8",
                &then("Wrap<ParseError | int>", "Wrap<int in 1..1 | Base64Error>"),
                "Wrap<int in 1..1 | Base64Error>",
                "Wrap<int in 1..1 | lsc/base64.Base64Error>`, in `inner`, where `U` is `Wrap<int in 1..1 | lsc/base64.Base64Error>",
            ),
            "wrap of int or parse\n",
        ),
        (
            "k11-two-instances",
            format!(
                "{PAIR}{outer}fn main[log]():\n  n = int.parse(\"x\")\n  if n is ParseError: _ <= log.out(outer(n))\n  _ <= log.out(outer(1))\n"
            ),
            changed_test(
                "11:10",
                &then("Pair<int, ParseError>", "Pair<int in 1..1, Base64Error>"),
                "Pair<int in 1..1, Base64Error>",
                "Pair<int in 1..1, lsc/base64.Base64Error>`, in `outer`, where `T` is `int in 1..1",
            ),
            "other\nint and parse\n",
        ),
    ];
    let refusals: Vec<(&str, String, String)> =
        cases.iter().map(|(label, source, error, _)| (*label, source.clone(), error.clone())).collect();
    refused_each(&refusals);
    for (label, source, _, changed) in &cases {
        let dir = workspace(&format!("{label}-as-written"), &[("main.lsc", &rewritten(source))]);
        runs(&dir, "main.lsc", changed);
    }
    // `outer<String>`: a `Pair<String, Base64Error>` is no
    // `Pair<int, ParseError>`, before the rewrite or after.
    let kept = format!("{PAIR}{outer}fn main[log]():\n  _ <= log.out(outer(\"s\"))\n");
    let dir = workspace("kept-instance", &[("main.lsc", &kept)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), rewritten(&kept));
    runs(&dir, "main.lsc", "other\n");
}

/// Instances that differ only in a range: `outer(1, e)` and `outer(7, e)`
/// build a `Pair<int in 1..1, Base64Error>` and a
/// `Pair<int in 7..7, Base64Error>`, which a test for
/// `Pair<int in 0..5, ParseError>` answers otherwise for
/// the first finding of a review. `lsc fix` told instances apart without their ranges, so it
/// walked whichever came first and skipped the other: with `outer(7, e)`
/// walked first it rewrote the program, which then printed "small and
/// parse" on node where it printed "other". It now refuses in either
/// order. A struct's method that builds a bigger instance of the struct
/// at each step, `fn pair(self) -> Box<(T, T)>`, is refused at the method,
/// where the walk ran on until memory ran out (finding 2), and so is one
/// that grows by one level a step, `fn indexed(self) -> Box<(int, T)>`.
#[test]
fn lsc_fix_tells_instances_apart_by_their_ranges() {
    let outer = "fn outer<T>(x: T, e: base64.Base64Error) -> str:\n  p = Pair(a: x, b: e)\n  if p is Pair<int in 0..5, ParseError>: return \"small and parse\"\n  \"other\"\n\n";
    let main = |first: &str, second: &str| {
        format!(
            "{PAIR}{outer}fn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    _ <= log.out(outer({first}, r))\n    _ <= log.out(outer({second}, r))\n"
        )
    };
    let refused = changed_test(
        "9:8",
        "this test for `Pair<int in 0..5, ParseError>` would then hold for a value that was a `Pair<int in 1..1, Base64Error>`",
        "Pair<int in 1..1, Base64Error>",
        "Pair<int in 1..1, lsc/base64.Base64Error>`, in `outer`, where `T` is `int in 1..1",
    );
    let small_first = main("1", "7");
    refused_each(&[
        ("range-small-first", small_first.clone(), refused.clone()),
        ("range-big-first", main("7", "1"), refused),
    ]);
    if node_available() {
        let dir = workspace("range-as-written", &[("main.lsc", &rewritten(&small_first))]);
        let out = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "small and parse\nother\n");
    }
    let growing = "import lsc/base64\n\nstruct Box<T>:\n  v: T\n\n  fn pair(self) -> Box<(T, T)>:\n    Box(v: (self.v, self.v))\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(r.message)\n".to_string();
    // One level a step, `fn indexed(self) -> Box<(int, T)>`, whose keys
    // grow with the square of the depth.
    let linear = growing
        .replace("pair(self) -> Box<(T, T)>", "indexed(self) -> Box<(int, T)>")
        .replace("(self.v, self.v)", "(1, self.v)");
    let grows = |method: &str| {
        format!(
            "main.lsc:6:3: error: cannot follow the program's generic instances to rewrite a removed package's types; write it by hand\n  help: a type argument of `Box.{method}` grows with each instance that its types make\n"
        )
    };
    refused_each(&[("growing", growing, grows("pair")), ("growing-linear", linear, grows("indexed"))]);
}

/// `fits` tests, which compare the fields and methods of the tested
/// value's type with the target's, where the rewrite would change the
/// answer: a `Base64Error`'s `at` is `int`, and fits an interface whose
/// `at` is `int`, where a `ParseError`'s, `int in 0..2147483647`, does not
/// (with the package it printed "fits", and after the rewrite "does not
/// fit"); a struct whose field the rewrite makes a `ParseError` fits an
/// interface with that field after it, and not before; and so does a
/// struct whose method takes a `Base64Error`. `lsc fix` refuses each at
/// the test and writes nothing.
#[test]
fn lsc_fix_refuses_a_fits_test_whose_answer_the_rewrite_would_change() {
    let compares = |name: &str| {
        format!("  help: the rewrite changes the fields or methods of `{name}`, which this test compares\n")
    };
    let cases = [
        (
            "range",
            "import lsc/base64\n\ninterface HasAt:\n  at: int\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r fits HasAt: _ <= log.out(\"fits\") else: _ <= log.out(\"does not fit\")\n".to_string(),
            changed_test(
                "8:8",
                "this `fits` test for `HasAt` would then fail for a value that was a `Base64Error`",
                "Base64Error",
                "Bytes | lsc/base64.Base64Error",
            ),
        ),
        (
            "field",
            "import lsc/base64\n\nstruct Holder:\n  e: base64.Base64Error\n\ninterface HasE:\n  e: ParseError\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    h: Holder | int = Holder(e: r)\n    if h fits HasE: _ <= log.out(\"fits\") else: _ <= log.out(\"does not fit\")\n".to_string(),
            changed_test(
                "13:10",
                "this `fits` test for `HasE` may then answer otherwise for a `Holder`",
                "Holder",
                "Holder | int",
            ) + &compares("Holder"),
        ),
        (
            "method",
            "import lsc/base64\n\nstruct Reporter:\n  n: int\n\n  fn report(self, e: base64.Base64Error) -> str: e.message\n\ninterface Reports:\n  fn report(self, e: ParseError) -> str\n\nfn kind<T>(x: T) -> str:\n  if x fits Reports: return \"reports\"\n  \"other\"\n\nfn main[log]():\n  _ <= log.out(kind(Reporter(n: 1)))\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n".to_string(),
            changed_test(
                "12:8",
                "this `fits` test for `Reports` may then answer otherwise for a `Reporter`",
                "Reporter",
                "Reporter`, in `kind`, where `T` is `Reporter",
            ) + &compares("Reporter"),
        ),
    ];
    refused_each(&cases);
}

/// Where the rewrite of `Base64Error` as `ParseError` leaves a program
/// that does not check, `lsc fix` names the type it rewrote, or the
/// package, rather than give the rewritten text's error, says how
/// `ParseError` differs, and writes nothing:
/// a literal whose `at` is any `int`, which a `ParseError`'s is not; the
/// typed JSON encoder, which has no `ParseError` form; and, on a line
/// that the rewrite did not touch, an `at` set to -1. A rewritten call on
/// the type's line is named only where the error is in the call's text.
#[test]
fn lsc_fix_names_a_type_whose_rewrite_does_not_check() {
    let differs = "\n  help: a `ParseError`'s `at` is `int in 0..2147483647`, where a `Base64Error`'s was `int`, and a `ParseError` has no JSON form\n";
    let typed = |at: &str| {
        format!(
            "main.lsc:{at}: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError` here: the rewritten program does not check ("
        )
    };
    let cases = [
        (
            "literal",
            "import lsc/base64\n\nfn mk(at: int) -> base64.Base64Error:\n  base64.Base64Error(at: at, message: \"made\")\n\nfn main[log]():\n  _ <= log.out(mk(3).message)\n",
            typed("4:3"),
            "int in 0..2147483647",
        ),
        (
            "json",
            "import lsc/base64\nimport lsc/json\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    t = json.encode<base64.Base64Error>(r)\n    _ <= log.out(if t is str: t else: \"?\")\n",
            typed("7:21"),
            "JSON",
        ),
        // A rewritten call on the same line, which the error is not in.
        (
            "beside a call",
            "import lsc/base64\n\nfn mk(n: int) -> str:\n  e = base64.Base64Error(at: n, message: base64.encode(\"hi\".bytes()))\n  e.message\n\nfn main[log]():\n  _ <= log.out(mk(3))\n",
            typed("4:7"),
            "int in 0..2147483647",
        ),
        (
            "untouched",
            "import lsc/base64\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error:\n    mut e = r\n    now e.at = -1\n    _ <= log.out(e.at.text())\n",
            "main.lsc:7:16: error: cannot rewrite lsc/base64 in this program: the rewritten program does not check here (".to_string(),
            "int in 0..2147483647",
        ),
    ];
    for (label, source, start, about) in cases {
        let dir = workspace(label, &[("main.lsc", source)]);
        for args in [&["fix", "--check", "main.lsc"][..], &["fix", "main.lsc"][..]] {
            let out = lsc(&dir, args);
            let stderr = text(&out.stderr);
            assert!(!out.status.success(), "{label} {args:?}: {stderr}");
            // Between the parentheses is the checker's own message.
            assert!(stderr.starts_with(&start), "{label} {args:?}: {stderr}");
            assert!(stderr.ends_with(&format!("); write it by hand{differs}")), "{label} {args:?}: {stderr}");
            assert!(stderr.contains(about), "{label} {args:?}: {stderr}");
            assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{label} {args:?}");
        }
    }
}

/// An `encode` call with a comma after its argument, on one line and
/// across lines: the comma goes, and each line stays. On one line, the spaces inside the parentheses go too.
#[test]
fn lsc_fix_drops_a_comma_after_encodes_argument() {
    let before = "import lsc/base64\n\nfn main[log]():\n  b = \"hi\".bytes()\n  _ <= log.out(base64.encode(b,))\n  _ <= log.out(base64.encodeUrl(\n    b,\n  ))\n  _ <= log.out(base64.encode( b  ,  ) + base64.encode( b ))\n";
    let after = "fn main[log]():\n  b = \"hi\".bytes()\n  _ <= log.out(b.base64())\n  _ <= log.out((\n    b\n  ).base64Url())\n  _ <= log.out(b.base64() + b.base64())\n";
    let dir = workspace("comma", &[("main.lsc", before)]);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
    runs(&dir, "main.lsc", "aGk=\naGk\naGk=aGk=\n");
}

/// A `--dep` folder that is a copy of lsc/base64 is refused as a
/// manifest's dependency on one is; `lsc fix` with the same `--dep`
/// rewrites the calls and says to leave the flag out.
#[test]
fn a_dep_flag_for_a_copy_of_lsc_base64_is_refused_and_fixed() {
    let main = "import b64\n\nfn main[log]():\n  _ <= log.out(b64.encode(\"hi\".bytes()))\n  r = b64.decode(\"aGk\")\n  if r is b64.Base64Error: _ <= log.out(r.message)\n";
    let dir = workspace(
        "dep-flag",
        &[
            ("main.lsc", main),
            ("copy/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
            ("copy/base64.lsc", include_str!("fixtures/retired/base64.lsc")),
        ],
    );
    // A refusal that is not at a place in a source is an `error:` line
    // (friction log, toolchain 13).
    let refused = format!(
        "error: the dependency `b64` (`--dep b64=copy`) is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`\n{REPLACED}\n  help: `lsc fix --dep b64=copy` with the same files rewrites each call and drops the import; then leave out the `--dep`\n"
    );
    for args in
        [&["check", "--dep", "b64=copy", "main.lsc"][..], &["run", "--dep", "b64=copy", "main.lsc"][..]]
    {
        let out = lsc(&dir, args);
        assert!(!out.status.success(), "{args:?}: accepted");
        assert_eq!(text(&out.stderr), refused, "{args:?}");
    }
    let fix = lsc(&dir, &["fix", "--dep", "b64=copy", "main.lsc"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        text(&fix.stderr),
        format!(
            "lsc fix: `--dep b64=copy` is lsc/base64, which lsc removed: leave out the `--dep`\n\
             {RETIRED}lsc fix: made 4 edits in 1 file{LOGGED}\n"
        )
    );
    assert_eq!(
        log(&dir),
        format!(
            "main.lsc: fixed\n\
             main.lsc:1:  [retired-base64]\n\
             \x20 - import b64\n\
             \x20 -\n\
             main.lsc:2: `_ <= log.out(b64.encode(\"hi\".bytes()))` -> `_ <= log.out(\"hi\".bytes().base64())`  [retired-base64]\n\
             main.lsc:3: `r = b64.decode(\"aGk\")` -> `r = Bytes.fromBase64(\"aGk\")`  [retired-base64]\n\
             main.lsc:4: `if r is b64.Base64Error: _ <= log.out(r.message)` -> `if r is ParseError: _ <= log.out(r.message)`  [retired-base64]\n\
             {RETIRED}lsc fix: made 4 edits in 1 file\n"
        )
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  _ <= log.out(\"hi\".bytes().base64())\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: _ <= log.out(r.message)\n"
    );
    runs(&dir, "main.lsc", "aGk=\nthe length is not a multiple of 4\n");
}

/// A package whose dependency, a copy of an older lib/http, depends on a
/// copy of lsc/base64: lsc fix writes no dependency, so it gives the
/// build's error there, says to copy the package again, and fails.
#[test]
fn lsc_fix_fails_where_a_dependency_depends_on_lsc_base64() {
    let dir = workspace(
        "dependency-of-dependency",
        &[
            (
                "app/package.lsc",
                "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"wrap\", path: \"../wrap\")])\n",
            ),
            ("app/main.lsc", "import wrap\n\nfn main[log]():\n  _ <= log.out(wrap.shown(\"hi\".bytes()))\n"),
            (
                "wrap/package.lsc",
                "Package(\n  name: \"demo/wrap\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"base64\", path: \"../base64\")]\n)\n",
            ),
            ("wrap/wrap.lsc", "import base64\n\npub fn shown(b: Bytes) -> str:\n  base64.encode(b)\n"),
            ("base64/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
            ("base64/base64.lsc", include_str!("fixtures/retired/base64.lsc")),
        ],
    );
    let error = format!(
        "wrap/package.lsc:4:10: error: the dependency `base64` is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`\n{REPLACED}\n  help: `lsc fix` rewrites each call, drops the import and this dependency; then run `lsc pkg lock`. A copy of another of lsc's packages that depends on it: copy it again from the release\n"
    );
    // The dependency's edits, at its lines as they still are: none is written.
    let edits = "wrap/wrap.lsc:1:  [retired-base64]\n  - import base64\n  -\nwrap/wrap.lsc:4: `base64.encode(b)` -> `b.base64()`  [retired-base64]\n";
    let count = "lsc fix: 2 edits in 1 dependency file not written";
    let tail = "lsc fix: a dependency depends on a package lsc removed, and lsc fix writes no dependency: copy it again from the release, then run `lsc pkg lock`\n";
    for (args, first) in [
        (&["fix", "--check", "app"][..], "wrap/wrap.lsc: would fix (dependency; not written)\n"),
        (&["fix", "app"][..], "wrap/wrap.lsc: would fix (dependency; not written)\n"),
    ] {
        let out = lsc(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out.stderr));
        if args.contains(&"--check") {
            assert_eq!(
                text(&out.stderr),
                format!("{first}{error}{tail}{edits}{RETIRED}{count}{CHECK_ONLY}\n"),
                "{args:?}"
            );
            assert!(!dir.join(".lightscript/fix.log").exists());
        } else {
            assert_eq!(
                text(&out.stderr),
                format!("{first}{error}{tail}{RETIRED}{count}{LOGGED}\n"),
                "{args:?}"
            );
            assert_eq!(log(&dir), format!("{first}{edits}{RETIRED}{count}\n"), "{args:?}");
        }
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("wrap/wrap.lsc")).unwrap(),
        "import base64\n\npub fn shown(b: Bytes) -> str:\n  base64.encode(b)\n"
    );
}

/// A `--dep` folder of the user's own whose files import lsc/base64:
/// `lsc fix` of a program that uses it writes no dependency's file, so the
/// program does not build until the folder is fixed. It names each such
/// file, says to run `lsc fix` on it once each program that uses it has no
/// refusal, and fails; with the folder fixed,
/// the program is up to date. A program whose test the folder's rewrite
/// would change is refused, at that test, and nothing is written.
#[test]
fn lsc_fix_fails_where_a_dep_folder_imports_lsc_base64() {
    const U: &str =
        "import lsc/base64\n\npub fn dec(s: str) -> Bytes | base64.Base64Error: base64.decode(s)\n";
    const V: &str = "import lsc/base64.{encode}\n\npub fn enc(b: Bytes) -> str: encode(b)\n";
    let main = "import util\n\nfn main[log]():\n  r = util.dec(\"aGk\")\n  if r is Bytes: _ <= log.out(\"bytes\") else: _ <= log.out(\"refused: \" + r.message)\n";
    let dir = workspace("dep-folder", &[("app/main.lsc", main), ("libs/util/u.lsc", U)]);
    let args = ["--root-only", "--dep", "util=libs/util", "app/main.lsc"];
    let u = "libs/util/u.lsc: would fix (dependency; not written)\n";
    let u_edit = "libs/util/u.lsc:1:  [retired-base64]\n\
                  \x20 - import lsc/base64\n\
                  \x20 -\n\
                  \x20 - pub fn dec(s: str) -> Bytes | base64.Base64Error: base64.decode(s)\n\
                  \x20 + pub fn dec(s: str) -> Bytes | ParseError: Bytes.fromBase64(s)\n";
    let said = format!(
        "{u}lsc fix: libs/util/u.lsc, a dependency's file, imports a package lsc removed, and lsc fix writes no dependency's file: once `lsc fix` of each program that uses it refuses no rewrite, run `lsc fix libs/util/u.lsc`\n\
         {RETIRED}lsc fix: 1 edit in 1 dependency file not written{LOGGED}\n"
    );
    for fix in [&["fix", "--check"][..], &["fix"][..]] {
        let out = lsc(&dir, &[fix, &args].concat());
        assert_eq!(out.status.code(), Some(1), "{fix:?}: {}", text(&out.stderr));
        if fix.contains(&"--check") {
            let expected = said
                .replace(&format!("{RETIRED}lsc fix:"), &format!("{u_edit}{RETIRED}lsc fix:"))
                .replace(LOGGED, CHECK_ONLY);
            assert_eq!(text(&out.stderr), expected, "{fix:?}");
            assert!(!dir.join(".lightscript/fix.log").exists());
        } else {
            assert_eq!(text(&out.stderr), said, "{fix:?}");
            assert_eq!(
                log(&dir),
                format!("{u}{u_edit}{RETIRED}lsc fix: 1 edit in 1 dependency file not written\n")
            );
        }
        assert_eq!(std::fs::read_to_string(dir.join("libs/util/u.lsc")).unwrap(), U, "{fix:?}");
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main, "{fix:?}");
    }
    let out = lsc(&dir, &["fix", "libs/util/u.lsc"]);
    assert!(out.status.success(), "lsc fix libs/util/u.lsc: {}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("libs/util/u.lsc")).unwrap(),
        "pub fn dec(s: str) -> Bytes | ParseError: Bytes.fromBase64(s)\n"
    );
    let out = lsc(&dir, &[&["fix", "--check"][..], &args].concat());
    assert!(out.status.success(), "lsc fix --check: {}", text(&out.stderr));
    runs_with(&dir, &args[1..], "refused: the length is not a multiple of 4\n");

    // Two files of the folder.
    let dir = workspace(
        "dep-folder-two",
        &[("app/main.lsc", main), ("libs/util/u.lsc", U), ("libs/util/v.lsc", V)],
    );
    let out = lsc(&dir, &[&["fix"][..], &args].concat());
    assert!(!out.status.success(), "two files: {}", text(&out.stderr));
    let v = "libs/util/v.lsc: would fix (dependency; not written)\n";
    assert_eq!(
        text(&out.stderr),
        format!(
            "{u}{v}lsc fix: libs/util/u.lsc and libs/util/v.lsc, dependencies' files, import a package lsc removed, and lsc fix writes no dependency's file: once `lsc fix` of each program that uses them refuses no rewrite, run `lsc fix` on each\n\
             {RETIRED}lsc fix: 2 edits in 2 dependency files not written{LOGGED}\n"
        )
    );
    assert_eq!(
        log(&dir),
        format!(
            "{u}{u_edit}{v}libs/util/v.lsc:1:  [retired-base64]\n\
             \x20 - import lsc/base64.{{encode}}\n\
             \x20 -\n\
             \x20 - pub fn enc(b: Bytes) -> str: encode(b)\n\
             \x20 + pub fn enc(b: Bytes) -> str: b.base64()\n\
             {RETIRED}lsc fix: 2 edits in 2 dependency files not written\n"
        )
    );

    // A program whose generic test the folder's `Base64Error` reaches.
    let kind = "import util\n\nfn kind<T>(x: T) -> str:\n  if x is ParseError: return \"parse\"\n  \"other\"\n\nfn main[log]():\n  r = util.dec(\"aGk\")\n  if r is Bytes: _ <= log.out(\"bytes\") else: _ <= log.out(kind(r))\n";
    let dir = workspace("dep-folder-test", &[("app/main.lsc", kind), ("libs/util/u.lsc", U)]);
    let out = lsc(&dir, &[&["fix"][..], &args].concat());
    assert!(!out.status.success(), "refused: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        "app/main.lsc:4:8: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError`: this test for `ParseError` would then hold for a value that was a `Base64Error`; write it by hand\n  help: the value tested here may be a `Base64Error`: its type is `lsc/base64.Base64Error`, in `kind`, where `T` is `lsc/base64.Base64Error`\n"
    );
    assert_eq!(std::fs::read_to_string(dir.join("libs/util/u.lsc")).unwrap(), U);
}

/// A call whose rewrite does not check, here since a parameter named
/// `Bytes` hides the type in `Bytes.fromBase64(s)`: `lsc fix` names the
/// call it wrote, not the text it made, and writes nothing; so it does where a type it rewrote shares the call's line,
/// since the error is in the call's text.
#[test]
fn lsc_fix_names_a_call_whose_rewrite_does_not_check() {
    for (source, at) in [
        (
            "import lsc/base64\n\nfn dec(Bytes: str) -> str:\n  r = base64.decode(Bytes)\n  if r is base64.Base64Error: r.message else: r.hex()\n\nfn main[log]():\n  _ <= log.out(dec(\"aGk=\"))\n",
            "4:13",
        ),
        (
            "import lsc/base64\n\nfn dec(Bytes: str) -> str:\n  r: Bytes | base64.Base64Error = base64.decode(Bytes)\n  if r is base64.Base64Error: r.message else: r.hex()\n\nfn main[log]():\n  _ <= log.out(dec(\"aGk=\"))\n",
            "4:41",
        ),
    ] {
        let dir = workspace("unchecked", &[("main.lsc", source)]);
        let out = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!out.status.success(), "lsc fix: {}", text(&out.stderr));
        assert_eq!(
            text(&out.stderr),
            format!(
                "main.lsc:{at}: error: cannot rewrite this call of lsc/base64's `decode`: the rewritten call does not check (unknown method `fromBase64` for `str`); write it by hand\n"
            )
        );
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
    }
}

/// An import binds only in its own file (N17), so `lsc fix` rewrites
/// `base64.Base64Error`, or a `Base64Error` that `.{...}` brings in, in the
/// file of each import of lsc/base64, and in no other. Each case's program prints the same once fixed, natively and
/// on node.
/// 1. Beside a file that binds `base64` to the program's own module with
///    its own `Base64Error`: that file stays as it was.
/// 2. The same with `.{Base64Error}` in both files.
/// 3. A folder whose two files each import lsc/base64: both are
///    rewritten, each type once.
/// 4. Two files that each import `.{Base64Error}`.
#[test]
fn lsc_fix_rewrites_the_types_of_each_files_own_import() {
    const OWN: &str =
        "pub error struct Base64Error:\n  at: int\n  message: str\n\npub fn tag() -> str: \"mine\"\n";
    // `kind` is generic, so that its test is not N24's: a value of the
    // program's own `Base64Error` is never a `ParseError`.
    const OTHER: &str = "import my/base64\n\nfn kind<T>(e: T) -> str:\n  if e is ParseError: return \"a built-in ParseError\"\n  \"the program's own Base64Error\"\n\nfn describe() -> str:\n  e: base64.Base64Error | int = base64.Base64Error(at: 1, message: base64.tag())\n  kind(e)\n";
    const OTHER_NAMED: &str = "import my/base64.{Base64Error, tag}\n\nfn kind<T>(e: T) -> str:\n  if e is ParseError: return \"a built-in ParseError\"\n  \"the program's own Base64Error\"\n\nfn describe() -> str:\n  e: Base64Error | int = Base64Error(at: 1, message: tag())\n  kind(e)\n";
    const MAIN_AFTER: &str = "fn main[log]():\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: _ <= log.out(r.message)\n  _ <= log.out(describe())\n";
    const LIB_A: &str = "import lsc/base64\n\npub fn go() -> str:\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: return other(r)\n  \"ok\"\n";
    const LIB_B: &str = "// The folder's second file.\nimport lsc/base64\n\nfn other(r: base64.Base64Error) -> str:\n  mut e = r\n  e.at.text()\n";
    let own_module = "the length is not a multiple of 4\nthe program's own Base64Error\n";
    let cases = [
        (
            "own module",
            vec![
                (
                    "app/main.lsc",
                    "import lsc/base64\n\nfn main[log]():\n  r = base64.decode(\"aGk\")\n  if r is base64.Base64Error: _ <= log.out(r.message)\n  _ <= log.out(describe())\n",
                    MAIN_AFTER,
                ),
                ("app/other.lsc", OTHER, OTHER),
                ("app/my/base64/errs.lsc", OWN, OWN),
            ],
            own_module,
        ),
        (
            "own module by name",
            vec![
                (
                    "app/main.lsc",
                    "import lsc/base64.{decode, Base64Error}\n\nfn main[log]():\n  r = decode(\"aGk\")\n  if r is Base64Error: _ <= log.out(r.message)\n  _ <= log.out(describe())\n",
                    MAIN_AFTER,
                ),
                ("app/other.lsc", OTHER_NAMED, OTHER_NAMED),
                ("app/my/base64/errs.lsc", OWN, OWN),
            ],
            own_module,
        ),
        (
            "folder",
            vec![
                (
                    "app/main.lsc",
                    "import lib2\n\nfn main[log]():\n  _ <= log.out(lib2.go())\n",
                    "import lib2\n\nfn main[log]():\n  _ <= log.out(lib2.go())\n",
                ),
                (
                    "app/lib2/a.lsc",
                    LIB_A,
                    "pub fn go() -> str:\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: return other(r)\n  \"ok\"\n",
                ),
                (
                    "app/lib2/b.lsc",
                    LIB_B,
                    "// The folder's second file.\n\nfn other(r: ParseError) -> str:\n  mut e = r\n  e.at.text()\n",
                ),
            ],
            "3\n",
        ),
        (
            "names in two files",
            vec![
                (
                    "app/main.lsc",
                    "import lsc/base64.{decode, Base64Error}\n\nfn main[log]():\n  r = decode(\"aGk\")\n  if r is Base64Error: _ <= log.out(other(r))\n",
                    "fn main[log]():\n  r = Bytes.fromBase64(\"aGk\")\n  if r is ParseError: _ <= log.out(other(r))\n",
                ),
                (
                    "app/other.lsc",
                    "import lsc/base64.{Base64Error}\n\nfn other(e: Base64Error) -> str:\n  f'${e.at}: ${e.message}'\n",
                    "fn other(e: ParseError) -> str:\n  f'${e.at}: ${e.message}'\n",
                ),
            ],
            "3: the length is not a multiple of 4\n",
        ),
    ];
    for (label, files, output) in cases {
        let before: Vec<(&str, &str)> = files.iter().map(|(path, text, _)| (*path, *text)).collect();
        let dir = workspace(label, &before);
        let fix = lsc(&dir, &["fix", "app"]);
        assert!(fix.status.success(), "{label}: lsc fix: {}", text(&fix.stderr));
        for (path, _, after) in &files {
            assert_eq!(&std::fs::read_to_string(dir.join(path)).unwrap(), after, "{label}: {path}");
        }
        runs(&dir, "app", output);
    }
}

/// A module at the path lsc/base64 that is the program's own is not the
/// package lsc removed: `lsc run` builds it as it is (docs/script-mode.md,
/// item 3), and `lsc fix` leaves it, its calls and its types as they are.
/// So it does for the root's own `lsc/` folder,
/// in a lone program and in a package, and for `--dep lsc=dir`; where a
/// package has its own lsc/base64 beside a dependency on a copy of the
/// removed one, only the copy's calls and types are rewritten.
#[test]
fn lsc_fix_leaves_a_programs_own_lsc_base64() {
    const MINE: &str = "pub error struct Base64Error:\n  at: int\n  message: str\n\npub fn encode(b: Bytes) -> str:\n  f'mine: ${b.length()} bytes'\n\npub fn decode(s: str) -> Bytes | Base64Error:\n  Base64Error(at: 0, message: \"mine: \" + s)\n";
    const MAIN: &str = "import lsc/base64\n\nfn main[log]():\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n  r = base64.decode(\"x\")\n  if r is base64.Base64Error: _ <= log.out(r.message)\n";
    let mine = "mine: 2 bytes\nmine: x\n";
    for (label, files, args) in [
        ("folder", vec![("app/main.lsc", MAIN), ("app/lsc/base64/b.lsc", MINE)], vec!["app"]),
        (
            "package",
            vec![
                ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
                ("app/main.lsc", MAIN),
                ("app/lsc/base64/b.lsc", MINE),
            ],
            vec!["app"],
        ),
        (
            "dep flag",
            vec![("main.lsc", MAIN), ("mine/base64/b.lsc", MINE)],
            vec!["--dep", "lsc=mine", "main.lsc"],
        ),
    ] {
        let dir = workspace(label, &files);
        if label == "package" {
            let lock = lsc(&dir, &["pkg", "lock", "app"]);
            assert!(lock.status.success(), "{label}: lsc pkg lock: {}", text(&lock.stderr));
        }
        runs_with(&dir, &args, mine);
        let fix = lsc(&dir, &[&["fix"][..], &args].concat());
        assert!(fix.status.success(), "{label}: lsc fix: {}", text(&fix.stderr));
        for (path, before) in &files {
            assert_eq!(&std::fs::read_to_string(dir.join(path)).unwrap(), before, "{label}: {path}");
        }
        runs_with(&dir, &args, mine);
    }

    // `kind` is generic, so that its test is not N24's.
    let main = "import lsc/base64\nimport b64\n\nfn kind<T>(e: T) -> str:\n  if e is ParseError: return \"a ParseError\"\n  \"the program's own\"\n\nfn main[log]():\n  _ <= log.out(base64.encode(\"hi\".bytes()))\n  _ <= log.out(kind(base64.Base64Error(at: 1, message: \"x\")))\n  r = b64.decode(\"aGk\")\n  if r is b64.Base64Error: _ <= log.out(r.message)\n";
    let dir = workspace(
        "beside a copy",
        &[
            (
                "app/package.lsc",
                "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"b64\", path: \"../copy\")]\n)\n",
            ),
            ("app/main.lsc", main),
            ("app/lsc/base64/b.lsc", MINE),
            ("copy/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
            ("copy/base64.lsc", include_str!("fixtures/retired/base64.lsc")),
        ],
    );
    let fix = lsc(&dir, &["fix", "app"]);
    assert!(fix.status.success(), "lsc fix: {}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(),
        main.replace("import b64\n", "")
            .replace("b64.decode(\"aGk\")", "Bytes.fromBase64(\"aGk\")")
            .replace("r is b64.Base64Error", "r is ParseError")
    );
    assert_eq!(std::fs::read_to_string(dir.join("app/lsc/base64/b.lsc")).unwrap(), MINE);
    let lock = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(lock.status.success(), "lsc pkg lock: {}", text(&lock.stderr));
    runs(&dir, "app", "mine: 2 bytes\nthe program's own\nthe length is not a multiple of 4\n");
}

/// Two copies of lsc/base64 in one program, one by `--dep` and one
/// carried: one rule, `retired-base64`, wrote every edit, and each names
/// it. Only where two different removed packages' rules write one run's
/// rewrite would an edit name none, and lsc has removed only lsc/base64.
#[test]
fn two_copies_of_lsc_base64_name_their_one_rule() {
    let main = "import b64\nimport lsc/base64\n\nfn main[log]():\n  _ <= log.out(b64.encode(\"hi\".bytes()))\n  _ <= log.out(base64.encode(\"yo\".bytes()))\n";
    let dir = workspace(
        "two-copies",
        &[
            ("main.lsc", main),
            ("copy/package.lsc", "Package(name: \"lsc/base64\", version: \"0.1.0\")\n"),
            ("copy/base64.lsc", include_str!("fixtures/retired/base64.lsc")),
        ],
    );
    let fix = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "--dep", "b64=copy", "main.lsc"])
        .env("LSC_FIX_LOG", "off")
        .output()
        .unwrap();
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("lsc fix: retired-base64 at 2 places"), "{said}");
    assert_eq!(
        edit_heads(&said, "main.lsc"),
        [
            "main.lsc:1:  [retired-base64]",
            "main.lsc:3: `_ <= log.out(b64.encode(\"hi\".bytes()))` -> `_ <= log.out(\"hi\".bytes().base64())`  [retired-base64]",
            "main.lsc:4: `_ <= log.out(base64.encode(\"yo\".bytes()))` -> `_ <= log.out(\"yo\".bytes().base64())`  [retired-base64]",
        ],
        "{said}"
    );
}

/// Declared local source folders are writable by default, including all
/// their files. Check prints the exact proposal without a source or log write.
#[test]
fn lsc_fix_repairs_retired_base64_in_declared_local_source_folders() {
    const U: &str =
        "import lsc/base64\n\npub fn dec(s: str) -> Bytes | base64.Base64Error: base64.decode(s)\n";
    const V: &str = "import lsc/base64.{encode}\n\npub fn enc(b: Bytes) -> str: encode(b)\n";
    const FIXED_U: &str = "pub fn dec(s: str) -> Bytes | ParseError: Bytes.fromBase64(s)\n";
    const FIXED_V: &str = "pub fn enc(b: Bytes) -> str: b.base64()\n";
    let main = "import util\n\nfn main[log]():\n  r = util.dec(\"aGk\")\n  if r is Bytes: _ <= log.out(\"bytes\") else: _ <= log.out(\"refused: \" + r.message)\n";
    for two_files in [false, true] {
        let mut given = vec![("app/main.lsc", main), ("libs/util/u.lsc", U)];
        if two_files {
            given.push(("libs/util/v.lsc", V));
        }
        let dir = workspace("dep-folder-local-default", &given);
        let args = ["--dep", "util=libs/util", "app/main.lsc"];
        let check = lsc(&dir, &[&["fix", "--check"][..], &args].concat());
        let said = text(&check.stderr);
        assert_eq!(check.status.code(), Some(3), "{said}");
        assert!(said.contains("libs/util/u.lsc: would fix"), "{said}");
        assert!(said.contains("+ pub fn dec(s: str) -> Bytes | ParseError: Bytes.fromBase64(s)"), "{said}");
        assert!(said.contains(CHECK_ONLY), "{said}");
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
        assert_eq!(std::fs::read_to_string(dir.join("libs/util/u.lsc")).unwrap(), U);
        if two_files {
            assert_eq!(std::fs::read_to_string(dir.join("libs/util/v.lsc")).unwrap(), V);
        }
        assert!(!dir.join(".lightscript").exists(), "dry run made root metadata");
        assert!(!dir.join("libs/util/.lightscript").exists(), "dry run made dependency metadata");
        let fix = lsc(&dir, &[&["fix"][..], &args].concat());
        assert!(fix.status.success(), "{}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
        assert_eq!(std::fs::read_to_string(dir.join("libs/util/u.lsc")).unwrap(), FIXED_U);
        if two_files {
            assert_eq!(std::fs::read_to_string(dir.join("libs/util/v.lsc")).unwrap(), FIXED_V);
        }
        let logged = log(&dir);
        assert!(logged.contains("libs/util/u.lsc: fixed"), "{logged}");
        assert!(logged.contains("[retired-base64]"), "{logged}");
        assert!(!dir.join("libs/util/.lightscript/fix.log").exists());
        let after = lsc(&dir, &[&["fix", "--check"][..], &args].concat());
        assert!(after.status.success(), "{}", text(&after.stderr));
        assert_eq!(log(&dir), logged, "settled dry run changed root log");
        runs_with(&dir, &args, "refused: the length is not a multiple of 4\n");
    }
}
