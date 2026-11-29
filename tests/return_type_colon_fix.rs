//! A result annotation's colon is diagnosed at the header, even when
//! ordinary parsing would fail two lines later. Repair changes that one
//! token; valid inline bindings and unrelated errors are not candidates.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("return-type-colon-fix").join(format!(
        "{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, source) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).args(args);
    // Exercise the developer default, not CI's disabled automatic fix.
    for name in [
        "CI",
        "JENKINS_URL",
        "TF_BUILD",
        "TEAMCITY_VERSION",
        "LSC_FIX",
        "USER",
        "MAC_CI_SANDBOX",
        "PICK_HOST",
        "LSC_RESERVED_HOST",
        "LSC_STRICT_RUNNER",
        "LSC_FIX_VERIFY",
    ] {
        command.env_remove(name);
    }
    command.output().unwrap()
}
fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr)
}
fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

const BEFORE: &str =
    "fn shout(s: str): str:\n  s.upper()\n\nfn main[log]():\n  _ <= log.out(shout(\"hello\"))\n";
const AFTER: &str =
    "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[log]():\n  _ <= log.out(shout(\"hello\"))\n";
const DEP: &str = "pub fn shout(s: str): str:\n  head = s.upper()\n  words = head.fields()\n  head\n";
const APP: &str = "import util\n\nfn main[log]():\n  _ <= log.out(util.shout(\"hello\"))\n";

#[test]
fn check_and_no_fix_diagnose_the_header_without_writing() {
    for args in [vec!["check", "--no-fix", "main.lsc"], vec!["build", "--no-fix", "main.lsc"]] {
        let dir = workspace("diagnostic", &[("main.lsc", BEFORE)]);
        let out = lsc(&dir, &args);
        assert!(!out.status.success(), "{}", said(&out));
        assert!(
            said(&out).contains("a function's return type follows `->`: write `-> str:`"),
            "{}",
            said(&out)
        );
        assert!(said(&out).contains("main.lsc:1:17"), "{}", said(&out));
        assert!(said(&out).contains("lsc fix"), "{}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), BEFORE);
    }
}

#[test]
fn explicit_fix_dry_check_write_and_idempotence() {
    let dir = workspace("explicit", &[("main.lsc", BEFORE)]);
    let dry = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert_eq!(dry.status.code(), Some(3), "{}", said(&dry));
    assert!(said(&dry).contains("return-type-colon"), "{}", said(&dry));
    assert_eq!(read(&dir, "main.lsc"), BEFORE);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", said(&fixed));
    assert!(said(&fixed).contains("return-type-colon at 1 place"), "{}", said(&fixed));
    assert_eq!(read(&dir, "main.lsc"), AFTER);
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "{}", said(&again));
    assert!(!said(&again).contains("return-type-colon at"), "{}", said(&again));
    assert_eq!(read(&dir, "main.lsc"), AFTER);
    let out = lsc(&dir, &["run", "main.lsc"]);
    assert!(out.status.success(), "{}", said(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "HELLO\n");
}

#[test]
fn auto_repair_checks_a_standalone_source_and_reports_the_rule() {
    let dir = workspace("auto", &[("main.lsc", BEFORE)]);
    let checked = lsc(&dir, &["check", "main.lsc"]);
    assert_eq!(checked.status.code(), Some(3), "{}", said(&checked));
    assert!(said(&checked).contains("return-type-colon"), "{}", said(&checked));
    assert_eq!(read(&dir, "main.lsc"), AFTER);
    let again = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
    assert!(again.status.success(), "{}", said(&again));
}

#[test]
fn explicit_repair_includes_declared_local_dependencies_and_the_automatic_one_gives_the_hint() {
    let files = [
        ("app/main.lsc", APP),
        ("app/deps.lsc", "[Dep(name: \"util\", path: \"../util\")]\n"),
        ("util/util.lsc", DEP),
    ];
    // Explicit `lsc fix` repairs the declared dependency.
    let dir = workspace("dependency", &files);
    let app = dir.join("app");
    let out = lsc(&app, &["fix", "."]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let checked = lsc(&app, &["check", "--no-fix", "."]);
    assert!(checked.status.success(), "{}", said(&checked));
    assert!(said(&out).contains("return-type-colon"), "{}", said(&out));
    assert_eq!(read(&dir, "app/main.lsc"), APP);
    assert_eq!(read(&dir, "util/util.lsc"), DEP.replacen("): str:", ") -> str:", 1));
    let again = lsc(&app, &["fix", "--check", "."]);
    assert!(again.status.success(), "{}", said(&again));
    // The automatic repair writes only the program's folder: the dependency's
    // error stands with the hint, and the hinted command repairs it.
    let dir = workspace("dependency-auto", &files);
    let app = dir.join("app");
    let out = lsc(&app, &["check", "."]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(said(&out).contains("run `lsc fix ../util`"), "{}", said(&out));
    assert_eq!(read(&dir, "util/util.lsc"), DEP);
    let hinted = lsc(&app, &["fix", "../util"]);
    assert!(hinted.status.success(), "{}", said(&hinted));
    assert_eq!(read(&dir, "util/util.lsc"), DEP.replacen("): str:", ") -> str:", 1));
    let after = lsc(&app, &["check", "--no-fix", "."]);
    assert!(after.status.success(), "{}", said(&after));
}

#[test]
fn no_fix_keeps_a_declared_dependency_unchanged() {
    let dir = workspace(
        "dependency-off",
        &[
            ("app/main.lsc", APP),
            ("app/deps.lsc", "[Dep(name: \"util\", path: \"../util\")]\n"),
            ("util/util.lsc", DEP),
        ],
    );
    let out = lsc(&dir.join("app"), &["check", "--no-fix", "."]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("a function's return type follows"), "{}", said(&out));
    assert_eq!(read(&dir, "util/util.lsc"), DEP);
}

#[test]
fn valid_inline_bindings_and_unrelated_later_errors_are_untouched() {
    for prefix in [
        "fn f(): x: int = 1\n",
        "fn f(): x:\n  int = 1\n",
        "fn exit(code: int in 0..255): return proc.exit(code)\n",
    ] {
        let source = format!("{prefix}\nfn broken(\n");
        let dir = workspace("negative", &[("main.lsc", &source)]);
        let out = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!out.status.success(), "{}", said(&out));
        assert!(!said(&out).contains("return-type-colon"), "{}", said(&out));
        assert_eq!(read(&dir, "main.lsc"), source);
    }
}
