//! `lsc fix --prod` on a program that prints from a function that holds no
//! `log` (toe-stub survey of Nov 21 2026, "smaller ones": 57 sessions on
//! "print is for dev builds"): each `print` becomes `_ <= log.out(...)`, and
//! the held-capability repair (fix_held.lsc) then adds `log` to that
//! function and each caller up the chain, so the program builds for prod.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    workspace_of(name, &[("main.lsc", source)])
}

/// A fresh directory holding `files`, each a path and its text.
fn workspace_of(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("prod-log")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, body).unwrap();
    }
    dir
}

/// `print` in `main` and in a function `main` calls: `lsc fix --prod`
/// writes each as `log.out`, gives both functions `log`, and the program
/// builds for prod and prints what it printed before.
#[test]
fn lsc_fix_prod_adds_log_up_the_chain() {
    let source =
        "fn greet(name: str):\n  print(\"hi \" + name)\n\nfn main():\n  print(\"start\")\n  greet(\"a\")\n";
    let dir = workspace("chain", source);
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("held-capability at 2 places"), "{}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn greet[log](name: str):\n  _ <= log.out(\"hi \" + name)\n\nfn main[log]():\n  _ <= log.out(\"start\")\n  await greet(\"a\")\n"
    );
    let exe = dir.join("main");
    let build = lsc(&dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(text(&out.stdout), "start\nhi a\n");
}

/// `main` alone, printing: `lsc fix --prod` lists `log` in it (this case
/// was dev_prod's refusal before the held-capability repair).
#[test]
fn lsc_fix_prod_lists_log_in_main() {
    let dir = workspace("main-only", "fn main():\n  print(1)\n");
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  _ <= log.out(1)\n"
    );
}

/// A program of two modules, whose imported function prints: the
/// multi-file path lists `log` there and in `main` too, and the program
/// builds for prod.
#[test]
fn lsc_fix_prod_lists_log_across_modules() {
    let dir = workspace_of(
        "modules",
        &[
            ("main.lsc", "import util\n\nfn main():\n  util.show(1)\n"),
            ("util/util.lsc", "pub fn show(n: int):\n  print(n)\n"),
        ],
    );
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let util = std::fs::read_to_string(dir.join("util/util.lsc")).unwrap();
    assert!(util.contains("pub fn show[log](n: int):"), "{util}");
    assert!(util.contains("_ <= log.out(n)"), "{util}");
    let main = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(main.contains("fn main[log]():"), "{main}");
    let exe = dir.join("main");
    let build = lsc(&dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(text(&out.stdout), "1\n");
}

/// With a function set aside for another error there is no second pass,
/// so the missing `log` ends the fix and nothing is written, as before.
#[test]
fn lsc_fix_prod_with_a_function_set_aside_stops_at_log() {
    let source = "fn broken() -> int:\n  missing_name\n\nfn main():\n  print(1)\n";
    let dir = workspace("set-aside", source);
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(
        text(&fix.stderr).contains("`log.out` needs `log`; `main` does not hold it"),
        "{}",
        text(&fix.stderr)
    );
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// One module with an item of a built-in name goes the sources path
/// unlinked (fix.lsc, `fxRunLone`; fix_sources.lsc, `fxFixUnlinked`):
/// `lsc fix --prod` renames the item and lists `log` there too.
#[test]
fn lsc_fix_prod_lists_log_on_the_unlinked_sources_path() {
    let dir = workspace(
        "unlinked",
        "struct Watch:\n  path: str\n\nfn main():\n  w = Watch(path: \"x\")\n  print(w.path)\n",
    );
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("fn main[log]():"), "{fixed}");
    assert!(fixed.contains("_ <= log.out(w.path)"), "{fixed}");
    assert!(!fixed.contains("struct Watch:"), "{fixed}");
}

/// Two modules with a function set aside: the linked path has no second
/// pass, so a missing `log` that the check meets first ends the fix,
/// rendered as on main (`fxRendered`: `util.show`, not `util::show`), and
/// nothing is written. The printing function is the imported module's,
/// and `main` does not call it, so no missing wait comes first.
#[test]
fn lsc_fix_prod_across_modules_with_a_function_set_aside_stops_at_log() {
    let main = "import util\n\nfn broken() -> int:\n  missing_name\n\nfn main():\n  _ = util.two()\n";
    let util = "pub fn two() -> int:\n  2\n\npub fn show(n: int):\n  print(n)\n";
    let dir = workspace_of("modules-set-aside", &[("main.lsc", main), ("util/util.lsc", util)]);
    let fix = lsc(&dir, &["fix", "--prod", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(
        text(&fix.stderr)
            .contains("util/util.lsc:5:11: error: `log.out` needs `log`; `util.show` does not hold it"),
        "{}",
        text(&fix.stderr)
    );
    assert!(!text(&fix.stderr).contains("util::show"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main);
    assert_eq!(std::fs::read_to_string(dir.join("util/util.lsc")).unwrap(), util);
}
