//! End-to-end CLI tests for opt-in `lsc fix --tighten-exports`
//! (compiler/lsc/fix_tighten_exports.lsc).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off")
        .env_remove("LSC_PACKAGE_USES")
        .env_remove("LSC_PACKAGE_ONLY")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .output()
        .unwrap()
}

fn lsc_with_uses(dir: &Path, args: &[&str], uses_path: &Path) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off")
        .env("LSC_PACKAGE_USES", uses_path)
        .env_remove("LSC_PACKAGE_ONLY")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .output()
        .unwrap()
}

fn lsc_env(dir: &Path, args: &[&str], env_key: &str, env_val: &str) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off")
        .env_remove("LSC_PACKAGE_USES")
        .env_remove("LSC_PACKAGE_ONLY")
        .env_remove("LSC_TIGHTEN_EXPORTS")
        .env(env_key, env_val)
        .output()
        .unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_tighten_exports")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Create a `.git` marker so `fxFindUses` stops inside this temp workspace
    // and never walks up into the real repository.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn tighten_exports_refuses_without_package_uses_file() {
    let dir = workspace("missing-uses");
    let src = "pub(package) fn unusedPkg() -> int:\n  1\n\npub fn main():\n  pass\n";
    std::fs::write(dir.join("app.lsc"), src).unwrap();

    let out = lsc(&dir, &["fix", "--tighten-exports", "--check", "app.lsc"]);
    assert!(!out.status.success(), "expected refusal without lightscript.package-uses:\n{}", said(&out));
    assert!(said(&out).contains("lightscript.package-uses"), "{}", said(&out));
    assert_eq!(std::fs::read_to_string(dir.join("app.lsc")).unwrap(), src);
}

#[test]
fn tighten_exports_demotes_unused_and_keeps_cross_dir_callers_methods_generics_and_sig_types() {
    let dir = workspace("cross-dir-pkg-only");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("lightscript.package-uses"), "").unwrap();

    // `sub/` has two files in the same directory: `sub/api.lsc` and `sub/peer.lsc`.
    // Same-directory calls from `peer.lsc` to `api.lsc` do NOT require exports.
    let api_src = "\
pub(package) struct Inner:
  v: int

pub(package) struct Basket:
  inner: Inner

pub(package) fn makeBasket(n: int) -> Basket:
  Basket(inner: Inner(v: n))

// Called from root ONLY via receiver method syntax `b.total()`!
pub(package) fn total(self: Basket) -> int:
  self.inner.v

// Generic cross-directory function + generic UFCS method!
pub fn wrapId<T>(x: T) -> T:
  x

pub(package) fn mapWith<T>(self: Basket, x: T) -> T:
  x

pub(package) fn usedInSameDirOnly() -> int:
  7

pub(package) struct UnusedStruct:
  x: int

pub(package) const UNUSED_CONST = 99

pub fn unusedPublic() -> int:
  11
";
    let peer_src = "\
fn internalCaller() -> int:
  usedInSameDirOnly()
";
    let main_src = "\
import sub

fn main():
  b = sub.makeBasket(5)
  _ = b.total()
  _ = sub.wrapId(7)
  _ = b.mapWith(\"ok\")
";
    std::fs::write(dir.join("sub/api.lsc"), api_src).unwrap();
    std::fs::write(dir.join("sub/peer.lsc"), peer_src).unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();

    // Plain `lsc fix --check` never tightens exports (opt-in only).
    let plain = lsc(&dir, &["fix", "--check", "."]);
    assert!(plain.status.success(), "plain lsc fix should leave exports alone:\n{}", said(&plain));

    // `--check` demotes unused `pub(package)` (`usedInSameDirOnly`, `UnusedStruct`,
    // `UNUSED_CONST`) and unused `pub` (`unusedPublic`), keeps cross-directory
    // `makeBasket`, `total` (UFCS method), `Basket` (return type), `Inner`
    // (transitive field type), and narrows generic cross-dir `wrapId` and
    // generic UFCS `mapWith` to `pub(package)`.
    let dry = lsc(&dir, &["fix", "--tighten-exports", "--check", "."]);
    assert_eq!(dry.status.code(), Some(3), "expected exit 3 from --check:\n{}", said(&dry));
    let dry_text = said(&dry);
    assert!(
        dry_text.contains("sub: 10 -> 6 exported (-4, 1 narrowed to pub(package))"),
        "expected per-directory summary for sub:\n{dry_text}"
    );
    assert!(
        dry_text.contains("lsc fix --tighten-exports: 5 would be tightened (4 private, 1 pub(package))"),
        "expected final count:\n{dry_text}"
    );
    // `--check` wrote nothing.
    assert_eq!(std::fs::read_to_string(dir.join("sub/api.lsc")).unwrap(), api_src);

    // Apply `--tighten-exports --exit-changed`.
    let apply = lsc(&dir, &["fix", "--tighten-exports", "--exit-changed", "."]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3 with --exit-changed:\n{}", said(&apply));
    let apply_text = said(&apply);
    assert!(
        apply_text.contains("lsc fix --tighten-exports: 5 tightened (4 private, 1 pub(package))"),
        "{apply_text}"
    );

    let updated = std::fs::read_to_string(dir.join("sub/api.lsc")).unwrap();
    assert!(updated.contains("pub(package) struct Inner:"), "{updated}");
    assert!(updated.contains("pub(package) struct Basket:"), "{updated}");
    assert!(updated.contains("pub(package) fn makeBasket(n: int) -> Basket:"), "{updated}");
    assert!(updated.contains("pub(package) fn total(self: Basket) -> int:"), "{updated}");
    assert!(updated.contains("pub(package) fn wrapId<T>(x: T) -> T:"), "{updated}");
    assert!(updated.contains("pub(package) fn mapWith<T>(self: Basket, x: T) -> T:"), "{updated}");
    assert!(updated.contains("\nfn usedInSameDirOnly() -> int:\n"), "{updated}");
    assert!(updated.contains("\nstruct UnusedStruct:\n"), "{updated}");
    assert!(updated.contains("\nconst UNUSED_CONST = 99\n"), "{updated}");
    assert!(updated.contains("\nfn unusedPublic() -> int:\n"), "{updated}");

    // Program still checks cleanly and stays formatted.
    let check = lsc(&dir, &["check", "."]);
    assert!(check.status.success(), "program failed to check after tightening:\n{}", said(&check));
    let fmt = lsc(&dir, &["fmt", "--check", "sub/api.lsc"]);
    assert!(fmt.status.success(), "rewritten file failed lsc fmt --check:\n{}", said(&fmt));

    // Idempotent on second run: 0 edits, exit 0.
    let second = lsc(&dir, &["fix", "--tighten-exports", "--check", "."]);
    assert!(second.status.success(), "second --check should exit 0:\n{}", said(&second));
    assert!(
        said(&second).contains("lsc fix --tighten-exports: 0 would be tightened (0 private, 0 pub(package))"),
        "{}",
        said(&second)
    );
    let second_apply = lsc(&dir, &["fix", "--tighten-exports", "--exit-changed", "."]);
    assert!(second_apply.status.success(), "second apply should exit 0:\n{}", said(&second_apply));
}

#[test]
fn tighten_exports_honors_foreign_keep_exports_lsc_and_include_kept() {
    let dir = workspace("uses-list-kept");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::create_dir_all(dir.join("curated")).unwrap();

    let sub_src = "\
pub struct ForeignRet:
  id: int

pub fn foreignApi() -> ForeignRet:
  ForeignRet(id: 1)

pub struct SiblingRet:
  n: int

pub fn siblingApi() -> SiblingRet:
  SiblingRet(n: 2)

pub fn deadPub() -> int:
  3

pub fn testOnlyHelper() -> int:
  4
";
    let lib_src = "\
pub fn publicLibraryApi() -> int:
  42

pub fn unusedLibHelper() -> int:
  7
";
    // `curated/` contains `exports.lsc`, so it is skipped by default and
    // tightened only with `--include-kept`.
    let curated_src = "\
pub fn curatedUsed() -> int:
  10

pub fn curatedUnused() -> int:
  20
";
    let main_src = "\
import sub
import lib
import curated

fn main():
  _ = sub.siblingApi()
  _ = lib.publicLibraryApi()
  _ = curated.curatedUsed()
";
    // Root `.test.lsc` calls `sub.testOnlyHelper()`, so tightening MUST keep it exported!
    let main_test_src = "\
import sub

describe \"root tests\":
  it \"uses sub.testOnlyHelper\":
    _ = sub.testOnlyHelper()
";
    let uses_src = "\
sub\tforeignApi\tother-repo:app
lib\tpublicLibraryApi\tother-repo:app
keep\tlib
";
    std::fs::write(dir.join("sub/sub.lsc"), sub_src).unwrap();
    std::fs::write(dir.join("lib/lib.lsc"), lib_src).unwrap();
    std::fs::write(dir.join("curated/curated.lsc"), curated_src).unwrap();
    std::fs::write(dir.join("curated/exports.lsc"), "// curated public surface marker\n").unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();
    std::fs::write(dir.join("main.test.lsc"), main_test_src).unwrap();
    let uses_file = dir.join("lightscript.package-uses");
    std::fs::write(&uses_file, uses_src).unwrap();

    // Default run skips both `lib` (`keep`) and `curated` (`exports.lsc`)!
    let apply = lsc(&dir, &["fix", "--tighten-exports", "--exit-changed", "."]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3:\n{}", said(&apply));
    let out = said(&apply);
    assert!(
        out.contains("sub: 6 -> 5 exported (-1, 3 narrowed to pub(package))"),
        "expected sub summary with 1 removed and 3 narrowed:\n{out}"
    );
    assert!(out.contains("lib: 2 -> 2 exported (-0)"), "expected lib skipped:\n{out}");
    assert!(out.contains("curated: 2 -> 2 exported (-0)"), "expected curated skipped:\n{out}");
    assert!(out.contains("skipped 2 kept directories"), "expected skipped note:\n{out}");
    assert!(out.contains("lsc fix --tighten-exports: 4 tightened (1 private, 3 pub(package))"), "{out}");

    let sub_after = std::fs::read_to_string(dir.join("sub/sub.lsc")).unwrap();
    assert!(sub_after.contains("pub fn foreignApi() -> ForeignRet:"), "{sub_after}");
    assert!(sub_after.contains("pub struct ForeignRet:"), "{sub_after}");
    assert!(sub_after.contains("pub(package) fn siblingApi() -> SiblingRet:"), "{sub_after}");
    assert!(sub_after.contains("pub(package) struct SiblingRet:"), "{sub_after}");
    assert!(sub_after.contains("pub(package) fn testOnlyHelper() -> int:"), "{sub_after}");
    assert!(sub_after.contains("\nfn deadPub() -> int:\n"), "{sub_after}");
    assert_eq!(std::fs::read_to_string(dir.join("lib/lib.lsc")).unwrap(), lib_src);
    assert_eq!(std::fs::read_to_string(dir.join("curated/curated.lsc")).unwrap(), curated_src);

    // Passing `--include-kept` tightens `lib` and `curated` too while STILL
    // keeping `lib.publicLibraryApi` (`foreign`) as `pub` and `curated.curatedUsed`
    // as `pub(package)`!
    let inc = lsc(&dir, &["fix", "--tighten-exports", "--include-kept", "--exit-changed", "."]);
    assert_eq!(inc.status.code(), Some(3), "expected exit 3 with --include-kept:\n{}", said(&inc));
    let lib_after = std::fs::read_to_string(dir.join("lib/lib.lsc")).unwrap();
    assert!(lib_after.contains("pub fn publicLibraryApi() -> int:"), "{lib_after}");
    assert!(lib_after.contains("\nfn unusedLibHelper() -> int:\n"), "{lib_after}");
    let curated_after = std::fs::read_to_string(dir.join("curated/curated.lsc")).unwrap();
    assert!(curated_after.contains("pub(package) fn curatedUsed() -> int:"), "{curated_after}");
    assert!(curated_after.contains("\nfn curatedUnused() -> int:\n"), "{curated_after}");

    // Both `lsc check .` and `lsc test .` pass after tightening!
    let check = lsc(&dir, &["check", "."]);
    assert!(check.status.success(), "check failed:\n{}", said(&check));
    let test = lsc(&dir, &["test", "."]);
    assert!(test.status.success(), "test failed (testOnlyHelper broken?):\n{}", said(&test));

    // Explicit `LSC_PACKAGE_USES` to a missing file fails cleanly.
    let bad_env =
        lsc_with_uses(&dir, &["fix", "--tighten-exports", "--check", "."], &dir.join("no-such-uses-file"));
    assert!(!bad_env.status.success(), "missing LSC_PACKAGE_USES should fail:\n{}", said(&bad_env));
    assert!(said(&bad_env).contains("LSC_PACKAGE_USES"), "{}", said(&bad_env));
}

#[test]
fn tighten_exports_preserves_sibling_program_and_subfolder_test_callers() {
    let dir = workspace("sibling-programs-and-subtests");
    std::fs::create_dir_all(dir.join("pkg/e2e")).unwrap();
    std::fs::create_dir_all(dir.join("pkg/sub/helper")).unwrap();
    std::fs::write(dir.join("lightscript.package-uses"), "").unwrap();
    std::fs::write(dir.join("pkg/deps.lsc"), "[]\n").unwrap();

    // `pkg/e2e/run.lsc` exports `setup` (used by `app1.lsc`), `git` (used ONLY
    // by sibling program `app2.lsc`!), and `trulyUnused` (used by nobody).
    let e2e_src = "\
pub fn setup() -> int:
  1

pub fn git() -> str:
  \"ok\"

pub fn trulyUnused() -> int:
  99
";
    // `pkg/sub/helper/h.lsc` exports `base` (used by `sub.lsc`), `ping` (used
    // ONLY by `pkg/sub/sub.test.lsc`!), and `deadHelper` (used by nobody).
    let helper_src = "\
pub fn base() -> int:
  5

pub fn ping() -> int:
  7

pub fn deadHelper() -> int:
  13
";
    let app1_src = "\
import e2e
import sub
import sub/helper as helper

fn main():
  _ = e2e.setup()
  _ = sub.work()
  _ = helper.base()
";
    // Sibling program in the same package (`pkg/app2.lsc`), NOT loaded when
    // tightening `pkg/app1.lsc`, calling `e2e.git()` inside an `f'...'` string!
    let app2_src = "\
import e2e

fn main():
  _ = f'git=${e2e.git()}'
";
    let sub_src = "\
pub fn work() -> int:
  2
";
    // Sub-folder test file (`pkg/sub/sub.test.lsc`), NOT loaded when checking
    // `pkg/app1.lsc`, calling `helper.ping()`!
    let sub_test_src = "\
import helper

describe \"sub tests\":
  it \"calls child folder helper.ping\":
    _ = helper.ping()
";
    std::fs::write(dir.join("pkg/e2e/run.lsc"), e2e_src).unwrap();
    std::fs::write(dir.join("pkg/sub/helper/h.lsc"), helper_src).unwrap();
    std::fs::write(dir.join("pkg/app1.lsc"), app1_src).unwrap();
    std::fs::write(dir.join("pkg/app2.lsc"), app2_src).unwrap();
    std::fs::write(dir.join("pkg/sub/sub.lsc"), sub_src).unwrap();
    std::fs::write(dir.join("pkg/sub/sub.test.lsc"), sub_test_src).unwrap();

    // Tighten only `pkg/app1.lsc`!
    let apply = lsc(&dir, &["fix", "--tighten-exports", "--exit-changed", "pkg/app1.lsc"]);
    assert_eq!(apply.status.code(), Some(3), "expected exit 3:\n{}", said(&apply));

    let e2e_after = std::fs::read_to_string(dir.join("pkg/e2e/run.lsc")).unwrap();
    assert!(e2e_after.contains("pub(package) fn setup() -> int:"), "{e2e_after}");
    assert!(e2e_after.contains("pub(package) fn git() -> str:"), "sibling program caller lost:\n{e2e_after}");
    assert!(e2e_after.contains("\nfn trulyUnused() -> int:\n"), "unused item not demoted:\n{e2e_after}");

    let helper_after = std::fs::read_to_string(dir.join("pkg/sub/helper/h.lsc")).unwrap();
    assert!(helper_after.contains("pub(package) fn base() -> int:"), "{helper_after}");
    assert!(
        helper_after.contains("pub(package) fn ping() -> int:"),
        "sub-folder test caller lost:\n{helper_after}"
    );
    assert!(
        helper_after.contains("\nfn deadHelper() -> int:\n"),
        "unused helper not demoted:\n{helper_after}"
    );

    // ALL THREE checks must stay green: `app1.lsc`, sibling `app2.lsc`, AND `lsc test pkg/sub`!
    let check1 = lsc(&dir, &["check", "pkg/app1.lsc"]);
    assert!(check1.status.success(), "app1 check failed:\n{}", said(&check1));
    let check2 = lsc(&dir, &["check", "pkg/app2.lsc"]);
    assert!(check2.status.success(), "sibling app2 check failed:\n{}", said(&check2));
    let sub_test = lsc(&dir, &["test", "pkg/sub"]);
    assert!(sub_test.status.success(), "sub-folder test failed:\n{}", said(&sub_test));
}

#[test]
fn tighten_exports_with_package_only_off_demotes_unused_and_keeps_sibling_pub() {
    let dir = workspace("package-only-off");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("lightscript.package-uses"), "").unwrap();

    let sub_src = "\
pub fn usedByRoot() -> int:
  1

pub fn unusedPub() -> int:
  2

pub(package) fn unusedPkg() -> int:
  3
";
    let main_src = "\
import sub

fn main():
  _ = sub.usedByRoot()
";
    std::fs::write(dir.join("sub/sub.lsc"), sub_src).unwrap();
    std::fs::write(dir.join("main.lsc"), main_src).unwrap();

    // With `LSC_PACKAGE_ONLY=off`, unused items still demote to private, while
    // sibling-called `pub` items stay `pub` instead of writing `pub(package)`.
    let apply =
        lsc_env(&dir, &["fix", "--tighten-exports", "--exit-changed", "."], "LSC_PACKAGE_ONLY", "off");
    assert_eq!(apply.status.code(), Some(3), "expected exit 3:\n{}", said(&apply));

    let sub_after = std::fs::read_to_string(dir.join("sub/sub.lsc")).unwrap();
    assert!(sub_after.contains("pub fn usedByRoot() -> int:"), "{sub_after}");
    assert!(!sub_after.contains("pub(package) fn usedByRoot"), "{sub_after}");
    assert!(sub_after.contains("\nfn unusedPub() -> int:\n"), "{sub_after}");
    assert!(sub_after.contains("\nfn unusedPkg() -> int:\n"), "{sub_after}");

    let check = lsc(&dir, &["check", "."]);
    assert!(check.status.success(), "check failed:\n{}", said(&check));
}

#[test]
fn tighten_exports_flag_validation_and_kill_switch() {
    let dir = workspace("flags-and-kill-switch");
    std::fs::write(dir.join("lightscript.package-uses"), "").unwrap();
    let src = "pub(package) fn unusedPkg() -> int:\n  1\n\npub fn main():\n  pass\n";
    std::fs::write(dir.join("app.lsc"), src).unwrap();

    // `--include-kept` without `--tighten-exports` is refused cleanly.
    let bad_flag = lsc(&dir, &["fix", "--include-kept", "app.lsc"]);
    assert!(!bad_flag.status.success(), "expected refusal:\n{}", said(&bad_flag));
    assert!(said(&bad_flag).contains("--tighten-exports"), "{}", said(&bad_flag));

    // `--tighten-exports` does not mix with other `lsc fix` modes.
    for other in [
        "--prod",
        "--fmt",
        "--fluent",
        "--flag-catch",
        "--hand-json",
        "--docstrings",
        "--str",
        "--waits",
        "--inline-contracts",
        "--generic-bounds",
        "--saturate",
        "--errors-only",
        "--prod-prints",
        "--automatic",
    ] {
        let out = lsc(&dir, &["fix", "--tighten-exports", other, "app.lsc"]);
        assert!(!out.status.success(), "expected refusal for --tighten-exports + {other}:\n{}", said(&out));
        assert!(
            said(&out).contains("does not mix with another mode"),
            "expected refusal text for --tighten-exports + {other}:\n{}",
            said(&out)
        );
    }

    let pkg = lsc(&dir, &["fix", "--tighten-exports", "--rule", "package-only", "app.lsc"]);
    assert!(!pkg.status.success(), "expected refusal with --rule package-only:\n{}", said(&pkg));
    assert!(said(&pkg).contains("does not mix with another mode"), "{}", said(&pkg));

    // `LSC_TIGHTEN_EXPORTS=off` makes `--tighten-exports` a clean no-op (exit 0, no edits).
    let off = lsc_env(&dir, &["fix", "--tighten-exports", "app.lsc"], "LSC_TIGHTEN_EXPORTS", "off");
    assert!(off.status.success(), "expected exit 0 with LSC_TIGHTEN_EXPORTS=off:\n{}", said(&off));
    assert!(said(&off).contains("LSC_TIGHTEN_EXPORTS=off"), "{}", said(&off));
    assert_eq!(std::fs::read_to_string(dir.join("app.lsc")).unwrap(), src);

    // Invalid switch value is refused loudly by `lscSwitchesRefusal`.
    let bad = lsc_env(&dir, &["fix", "--tighten-exports", "app.lsc"], "LSC_TIGHTEN_EXPORTS", "bogus");
    assert!(!bad.status.success(), "expected refusal for bogus value:\n{}", said(&bad));
    assert!(said(&bad).contains("LSC_TIGHTEN_EXPORTS"), "{}", said(&bad));
    assert_eq!(std::fs::read_to_string(dir.join("app.lsc")).unwrap(), src);

    // Explicit `LSC_TIGHTEN_EXPORTS=on` tightens normally.
    let on = lsc_env(
        &dir,
        &["fix", "--tighten-exports", "--exit-changed", "app.lsc"],
        "LSC_TIGHTEN_EXPORTS",
        "on",
    );
    assert_eq!(on.status.code(), Some(3), "expected exit 3:\n{}", said(&on));
    let after = std::fs::read_to_string(dir.join("app.lsc")).unwrap();
    assert!(after.contains("fn unusedPkg() -> int:"), "{after}");
    assert!(!after.contains("pub(package) fn unusedPkg"), "{after}");
    assert!(after.contains("pub fn main():"), "{after}");
}
