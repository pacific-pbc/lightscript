//! `lsc fix --rule package-only` (the package-visibility decision): a `pub`
//! item that only its package's modules use is written `pub(package)`;
//! one another package names, or a `pub` item names in what it exports,
//! stays `pub`; with no list of the workspace's uses the rule edits
//! nothing; the package scan writes the uses it reads.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("package-only").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    // The workspace is a repo of its own, so the search for a list stops here
    // and finds none of the checkout this test runs in.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(args).env("LSC_FIX", "off").env("LSC_SERVER", "off");
    for (k, v) in env {
        command.env(k, v);
    }
    command.output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

/// The program: `app` takes the package `lib` from the folder beside it.
/// `lib/lib.lsc` is that package's root module and `lib/inner/i.lsc` a
/// sibling of it.
const MAIN: &str = "import lib
import lib/inner as inner

fn main[log]():
  print(lib.api())
  print(inner.used_by_app())
  print(inner.make_hook().n)
";

const LIB: &str = "import inner

fn hook_n(h: inner.Hook) -> int in 0..10: h.n

pub fn api() -> int in 0..100:
  inner.used_by_sibling() + inner.listed() + hook_n(inner.make_hook()) + inner.local_count(inner.make_local())
";

/// `used_by_sibling` only `lib.lsc` uses: narrowed. `used_by_app` the app
/// uses: stays `pub`. `unused` nobody uses: stays `pub`. `listed` only
/// `lib.lsc` uses here, but the list says another program's package names
/// it: stays `pub`. `Local` and `make_local`, used by `lib.lsc` only, go
/// together; `Hook` is named by `make_hook`, which the app uses, so it
/// stays `pub` with it, though `lib.lsc` uses it too.
const INNER: &str = "pub fn used_by_sibling() -> int in 0..10: 1

pub fn used_by_app() -> int: 2

pub fn unused() -> int: 3

pub fn listed() -> int in 0..10: 4

pub struct Local:
  n: int in 0..10

pub fn make_local() -> Local: Local(n: 5)

pub fn local_count(l: Local) -> int in 0..10: l.n

pub struct Hook:
  n: int in 0..10

pub fn make_hook() -> Hook: Hook(n: 1)
";

const LIST: &str = "# the workspace's uses of other packages' items
lib/inner\tlisted\tother:tools/x
";

fn files(list: Option<&str>) -> Vec<(&'static str, String)> {
    let mut out = vec![
        ("app/main.lsc", MAIN.to_string()),
        ("lib/lib.lsc", LIB.to_string()),
        ("lib/inner/i.lsc", INNER.to_string()),
    ];
    if let Some(list) = list {
        out.push(("lightscript.package-uses", list.to_string()));
    }
    out
}

fn make(name: &str, list: Option<&str>) -> PathBuf {
    let owned = files(list);
    let borrowed: Vec<(&str, &str)> = owned.iter().map(|(p, t)| (*p, t.as_str())).collect();
    workspace(name, &borrowed)
}

fn fix(dir: &Path, env: &[(&str, &str)]) -> Output {
    lsc(dir, env, &["fix", "--rule", "package-only", "--dep", "lib=lib", "app/main.lsc"])
}

#[test]
fn the_items_only_siblings_use_are_narrowed() {
    let dir = make("narrow", Some(LIST));
    let output = fix(&dir, &[]);
    let err = stderr(&output);
    assert!(err.contains("package-only"), "{err}");
    let want = INNER
        .replace("pub fn used_by_sibling", "pub(package) fn used_by_sibling")
        .replace("pub struct Local", "pub(package) struct Local")
        .replace("pub fn make_local", "pub(package) fn make_local")
        .replace("pub fn local_count", "pub(package) fn local_count");
    assert_eq!(read(&dir, "lib/inner/i.lsc"), want, "{err}");
    assert_eq!(read(&dir, "lib/lib.lsc"), files(None)[1].1);
    // A second run changes nothing, and the program still builds.
    let again =
        lsc(&dir, &[], &["fix", "--check", "--rule", "package-only", "--dep", "lib=lib", "app/main.lsc"]);
    assert_ne!(again.status.code(), Some(3), "a second fix would change a file: {}", stderr(&again));
    let check = lsc(&dir, &[], &["check", "--dev", "app", "--dep", "lib=lib"]);
    assert!(check.status.success(), "{}", stderr(&check));
}

/// `--rule package-only` runs in the ordinary fix: a mode that makes only its
/// own rewrite, `--saturate` and `--errors-only` would each drop it without a
/// word, so `lsc fix` refuses the mix and writes nothing.
#[test]
fn the_rule_does_not_mix_with_a_mode_that_would_drop_it() {
    let modes = ["--docstrings", "--str", "--flag-catch", "--fluent", "--saturate", "--errors-only"];
    for (n, &mode) in modes.iter().enumerate() {
        let dir = make(&format!("mix-{n}"), Some(LIST));
        // Either order of the flags before the sources.
        let args: Vec<&str> = if n % 2 == 0 {
            vec!["fix", mode, "--rule", "package-only", "--dep", "lib=lib", "app/main.lsc"]
        } else {
            vec!["fix", "--rule", "package-only", mode, "--dep", "lib=lib", "app/main.lsc"]
        };
        let output = lsc(&dir, &[], &args);
        let err = stderr(&output);
        assert!(!output.status.success(), "{mode}: {err}");
        assert!(
            err.contains(
                "`--rule package-only` narrows `pub` items in an ordinary fix and does not mix with"
            ),
            "{mode}: {err}"
        );
        assert_eq!(read(&dir, "lib/inner/i.lsc"), INNER, "{mode}: {err}");
    }
}

/// What the rule did to the workspace's `inner` module: it ran and wrote
/// (the run said `package-only` and the file changed), or it did not write.
fn narrowed(dir: &Path, output: &Output) -> bool {
    let wrote = read(dir, "lib/inner/i.lsc") != INNER;
    assert_eq!(wrote, stderr(output).contains("package-only at"), "{}", stderr(output));
    wrote
}

#[test]
fn with_no_list_the_rule_edits_nothing() {
    // The control: the same workspace with a list narrows, so a run with none
    // that edits nothing is the list's absence and not a rule that never ran.
    let control = make("no-list-control", Some(LIST));
    let ran = fix(&control, &[]);
    assert!(narrowed(&control, &ran));
    let dir = make("no-list", None);
    let output = fix(&dir, &[]);
    assert!(!narrowed(&dir, &output));
}

/// A `keep` line of the list leaves the items under its folder `pub`, where
/// the same list without it narrows them.
#[test]
fn a_keep_line_leaves_a_folders_items_pub() {
    let control = make("keep-control", Some(LIST));
    let ran = fix(&control, &[]);
    assert!(narrowed(&control, &ran));
    let dir = make("keep", Some(&format!("{LIST}keep\tlib/inner\n")));
    let output = fix(&dir, &[]);
    assert!(!narrowed(&dir, &output));
}

/// `lsc fix --rule package-only main.lsc`, where `main.lsc` alone errors on a
/// struct its folder declares, fixes the folder instead, and the rule still
/// runs there.
#[test]
fn the_folder_fallback_keeps_the_rule() {
    let files: [(&str, &str); 5] = [
        (
            "main.lsc",
            "import lib\n\nfn thing(x: Thing) -> int in 0..5: x.n\n\nfn main[log](): print(lib.api())\n",
        ),
        ("types.lsc", "struct Thing:\n  n: int in 0..5\n"),
        ("lib/lib.lsc", LIB_ALONE),
        ("lib/inner/i.lsc", INNER_ALONE),
        ("lightscript.package-uses", "# the list\n"),
    ];
    let dir = workspace("fallback", &files);
    let output = lsc(&dir, &[], &["fix", "--rule", "package-only", "main.lsc"]);
    let text = read(&dir, "lib/inner/i.lsc");
    assert!(stderr(&output).contains("needs its folder"), "{}", stderr(&output));
    assert!(text.contains("pub(package) fn used_by_sibling"), "{text}\n{}", stderr(&output));
}

const LIB_ALONE: &str =
    "import lib/inner as inner\n\npub fn api() -> int in 0..10: inner.used_by_sibling()\n";
const INNER_ALONE: &str = "pub fn used_by_sibling() -> int in 0..10: 1\n";

/// A plain `lsc fix` never narrows, list or no list: an owner who wrote `pub`
/// back keeps it, and an item the list names stays `pub` through the rule.
#[test]
fn a_plain_fix_narrows_nothing_and_a_listed_item_stays_pub() {
    let dir = make("plain", Some(LIST));
    lsc(&dir, &[], &["fix", "--dep", "lib=lib", "app/main.lsc"]);
    assert_eq!(read(&dir, "lib/inner/i.lsc"), INNER);
    fix(&dir, &[]);
    let once = read(&dir, "lib/inner/i.lsc");
    assert!(once.contains("pub fn listed()"), "{once}");
    fix(&dir, &[]);
    assert_eq!(read(&dir, "lib/inner/i.lsc"), once);
    // The owner writes `pub` back on a narrowed item and lists it: a later
    // run of the rule leaves it.
    std::fs::write(
        dir.join("lib/inner/i.lsc"),
        once.replace("pub(package) fn used_by_sibling", "pub fn used_by_sibling"),
    )
    .unwrap();
    std::fs::write(
        dir.join("lightscript.package-uses"),
        format!("{LIST}lib/inner\tused_by_sibling\tother:x\n"),
    )
    .unwrap();
    fix(&dir, &[]);
    assert!(read(&dir, "lib/inner/i.lsc").contains("pub fn used_by_sibling"));
}

#[test]
fn the_switch_off_narrows_nothing() {
    let control = make("off-control", Some(LIST));
    let ran = fix(&control, &[]);
    assert!(narrowed(&control, &ran));
    let dir = make("off", Some(LIST));
    let output = fix(&dir, &[("LSC_PACKAGE_ONLY", "off")]);
    assert!(!narrowed(&dir, &output));
}

/// A new sibling use of an item with no mark is written `pub(package)`, and
/// `pub` where a `pub` item names it.
#[test]
fn pub_between_modules_writes_the_package_mark() {
    let inner = "fn helper() -> int in 0..10: 1

struct Hold:
  n: int in 0..10

pub fn make_hold() -> Hold: Hold(n: 1)
";
    let lib = "import inner

fn hold_n(h: inner.Hold) -> int in 0..10: h.n

pub fn api() -> int in 0..100: inner.helper() + hold_n(inner.make_hold())
";
    let dir = workspace(
        "between",
        &[
            ("app/main.lsc", "import lib\n\nfn main[log](): print(lib.api())\n"),
            ("lib/lib.lsc", lib),
            ("lib/inner/i.lsc", inner),
        ],
    );
    lsc(&dir, &[], &["fix", "--dep", "lib=lib", "app/main.lsc"]);
    let want = inner.replace("fn helper", "pub(package) fn helper");
    assert_eq!(read(&dir, "lib/inner/i.lsc"), want.replace("struct Hold", "pub struct Hold"));
    let off = workspace(
        "between-off",
        &[
            ("app/main.lsc", "import lib\n\nfn main[log](): print(lib.api())\n"),
            ("lib/lib.lsc", lib),
            ("lib/inner/i.lsc", inner),
        ],
    );
    lsc(&off, &[("LSC_PACKAGE_ONLY", "off")], &["fix", "--dep", "lib=lib", "app/main.lsc"]);
    assert_eq!(
        read(&off, "lib/inner/i.lsc"),
        inner.replace("fn helper", "pub fn helper").replace("struct Hold", "pub struct Hold")
    );
}

/// The scan writes the program's uses of another package's items (here
/// `used_by_app`, named by the app) and what the rule would do, and edits
/// nothing.
#[test]
fn the_scan_writes_the_cross_package_uses() {
    let dir = make("scan", Some(LIST));
    let scan = dir.join("scan.txt");
    let output = fix(&dir, &[("LSC_PACKAGE_SCAN", scan.to_str().unwrap())]);
    let err = stderr(&output);
    let text = std::fs::read_to_string(&scan).unwrap_or_else(|e| panic!("{e}: {err}"));
    let inner = dir.join("lib/inner").canonicalize().unwrap();
    let inner = inner.to_str().unwrap();
    assert!(text.contains(&format!("use\t{inner}\tused_by_app\t")), "{text}");
    assert!(text.contains(&format!("use\t{inner}\tmake_hook\t")), "{text}");
    assert!(!text.contains("used_by_sibling\t") || text.contains("narrow"), "{text}");
    assert!(text.contains(&format!("narrow\t{inner}\tused_by_sibling")), "{text}");
    assert!(text.contains(&format!("keep-foreign\t{inner}\tlisted")), "{text}");
    assert!(text.contains(&format!("keep-reach\t{inner}\tHook")), "{text}");
    assert_eq!(read(&dir, "lib/inner/i.lsc"), INNER);
}

/// Shared `fxCollectUses` also captures free-function UFCS method calls
/// through a receiver type's module: `--rule package-only` keeps such a
/// cross-package callee `pub`, and `LSC_PACKAGE_SCAN` records it.
#[test]
fn the_rule_and_scan_preserve_cross_package_ufcs_method_calls() {
    let inner = "\
pub struct Handle:
  n: int in 0..10

pub fn make_handle() -> Handle:
  Handle(n: 1)

pub fn score(self: Handle) -> int in 0..10:
  self.n

pub fn sibling_only() -> int in 0..10:
  2
";
    let lib = "\
import inner

pub fn lib_api() -> int in 0..10:
  inner.sibling_only()
";
    let app = "\
import lib
import lib/inner as inner

fn main[log]():
  h = inner.make_handle()
  log(h.score() + lib.lib_api())
";
    let dir = workspace(
        "ufcs-shared",
        &[
            ("app/main.lsc", app),
            ("lib/lib.lsc", lib),
            ("lib/inner/i.lsc", inner),
            ("lightscript.package-uses", ""),
        ],
    );
    let scan = dir.join("scan.txt");
    let scan_out = lsc(
        &dir,
        &[("LSC_PACKAGE_SCAN", scan.to_str().unwrap())],
        &["fix", "--rule", "package-only", "--dep", "lib=lib", "app/main.lsc"],
    );
    let scan_err = stderr(&scan_out);
    let scan_text = std::fs::read_to_string(&scan).unwrap_or_else(|e| panic!("{e}: {scan_err}"));
    let inner_dir = dir.join("lib/inner").canonicalize().unwrap();
    let inner_dir = inner_dir.to_str().unwrap();
    assert!(
        scan_text.contains(&format!("use\t{inner_dir}\tscore\t")),
        "expected UFCS cross-package callee `score` in scan:\n{scan_text}"
    );
    assert!(
        scan_text.contains(&format!("narrow\t{inner_dir}\tsibling_only")),
        "expected `sibling_only` to narrow:\n{scan_text}"
    );

    let applied = lsc(&dir, &[], &["fix", "--rule", "package-only", "--dep", "lib=lib", "app/main.lsc"]);
    assert!(applied.status.success(), "fix failed:\n{}", stderr(&applied));
    let after = read(&dir, "lib/inner/i.lsc");
    assert!(after.contains("pub fn score(self: Handle)"), "UFCS callee was wrongly narrowed:\n{after}");
    assert!(after.contains("pub(package) fn sibling_only()"), "{after}");

    let check = lsc(&dir, &[], &["check", "--dep", "lib=lib", "app/main.lsc"]);
    assert!(check.status.success(), "app check failed after package-only:\n{}", stderr(&check));
}
