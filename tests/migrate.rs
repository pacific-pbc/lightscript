//! `lsc migrate`: each migration runs once, only for code older than its release, prints every edit
//! as before and after, and is recorded in lightscript.migrated.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A project folder: it holds `.git`, so that lsc looks for no record
/// above it.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("migrate").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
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

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

const NEW_JOIN: &str = "fn join(xs: List<str>, sep: str) -> str: sep\nfn main[log]():\n  words = [\"a\"]\n  _ <= log.out(join(words, \",\"))\n";

#[test]
fn record_marks_every_migration_done_and_keeps_ids_it_does_not_know() {
    let dir =
        project("record", &[("lightscript.migrated", "lsc = \"old\"\ndone = [\n  \"a-newer-rule\",\n]\n")]);
    let out = lsc(&dir, &["migrate", "--record"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let record = read(&dir, "lightscript.migrated");
    assert!(
        record.contains(
            "\"json-error-path\",\n  \"negative-from\",\n  \"task-groups\",\n  \"loops-go-on\",\n  \"must-handle-drops\",\n  \"builtin-methods-win\",\n  \"log-random-waits\",\n  \"io-error-names\",\n  \"port-prints\",\n  \"ui-open-each-render\",\n  \"openapi-components\",\n  \"f-string-braces\",\n  \"a-newer-rule\",\n]"
        ),
        "{record}"
    );
    assert!(!lsc(&dir, &["migrate", "--record", "x.lsc"]).status.success());
}

#[test]
fn list_names_each_rule_with_its_release() {
    let out = lsc(Path::new("."), &["migrate", "--list"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success());
    assert!(
        stdout.contains("proc-self-pid            a0b8e0ce (2026-11-05)    fix (lsc fix too)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wait-on-error            808155de (2026-11-05)    migration, opt-in"),
        "{stdout}"
    );
    assert!(stdout.contains("io-error-names           573ee473 (2026-11-07)    note: "), "{stdout}");
    assert!(stdout.contains("port-prints              cf510e93 (2026-11-07)    note: "), "{stdout}");
}

/// A project with nothing in it is not recorded: the record would claim
/// migrations that never ran.
#[test]
fn an_empty_project_is_not_recorded() {
    let dir = project("empty", &[("notes.txt", "no code here\n")]);
    let out = lsc(&dir, &["migrate"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("found no program or package"), "{stderr}");
    assert!(!dir.join("lightscript.migrated").exists());
}

/// `--wait-on-error` is a migration like the others: a record that lists
/// it done refuses it, even with an older `--from`.
#[test]
fn the_record_counts_for_wait_on_error_with_from() {
    let dir = project("wait-recorded", &[("main.lsc", NEW_JOIN)]);
    assert!(lsc(&dir, &["migrate", "--record"]).status.success());
    let out = lsc(&dir, &["migrate", "--from", "lsc-0672d078", "--wait-on-error", "main.lsc"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("--wait-on-error is a migration from before"), "{stderr}");
}
