//! `lsc fix`'s `carried-imports` rule (compiler/lsc/fix_missing_import.lsc,
//! `fxCarriedImports`): a bare `import json`, which `lsc check` answers with
//! "lsc carries the package `lsc/json`: write `import lsc/json`", is written
//! `import lsc/json`. It writes nothing where the file's project names the
//! package itself: a folder or file `json`, an `lsc/` folder, a declared
//! dependency or a `--dep`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh project root (it holds `.git`) with `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("carried-import")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

fn main_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("main.lsc")).unwrap()
}

const SOURCE: &str = "import json\n\nfn main[log]():\n  log(json.quote(\"a\"))\n";
const MODULE: &str = "pub fn quote(s: str) -> str:\n  s\n";

/// `import json` becomes `import lsc/json`, the program runs, and a second
/// fix changes nothing.
#[test]
fn lsc_fix_writes_lsc_slash_for_a_carried_package() {
    let dir = workspace("plain", SOURCE);
    assert!(!lsc(&dir, &["check", "main.lsc"]).status.success());
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("carried-imports"), "{said}");
    let fixed = SOURCE.replacen("import json", "import lsc/json", 1);
    assert_eq!(main_text(&dir), fixed);
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), "\"a\"\n", "{}", text(&run.stderr));
    let again = lsc(&dir, &["fix", "main.lsc"]);
    assert!(again.status.success(), "{}{}", text(&again.stdout), text(&again.stderr));
    assert_eq!(main_text(&dir), fixed);
}

/// An `as` alias and a trailing comment stay on the line, and a string's
/// own `import json` line is no import.
#[test]
fn lsc_fix_keeps_the_alias_and_comment_and_leaves_a_string() {
    let source =
        "import json as j // data\n\nfn main():\n  t = \"\nimport json\n  \"\n  print(j.quote(t.trim()))\n";
    let dir = workspace("alias", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    let after = main_text(&dir);
    assert!(after.starts_with("import lsc/json as j // data\n"), "{after}");
    assert!(after.contains("\nimport json\n  \""), "{after}");
}

/// Runs `lsc fix` on a project where `source` imports a name the project
/// owns: no edit is written and the file is as it was; with `succeeds`, the
/// fix also succeeds (the project's own module is the one that links).
fn left_alone_with(name: &str, source: &str, prepare: impl Fn(&Path), args: &[&str], succeeds: bool) {
    let dir = workspace(name, source);
    prepare(&dir);
    let fix = lsc(&dir, &[&["fix"], args, &["main.lsc"]].concat());
    let said = text(&fix.stdout) + &text(&fix.stderr);
    if succeeds {
        assert!(fix.status.success(), "{name}: {said}");
    }
    assert!(!said.contains("carried-imports"), "{name}: {said}");
    assert_eq!(main_text(&dir), source, "{name}: {said}");
}

fn left_alone(name: &str, prepare: impl Fn(&Path), args: &[&str], succeeds: bool) {
    left_alone_with(name, SOURCE, prepare, args, succeeds);
}

/// A folder `json/` beside the file is the project's module.
#[test]
fn lsc_fix_leaves_import_json_where_a_folder_json_is_there() {
    left_alone(
        "folder",
        |d| {
            std::fs::create_dir_all(d.join("json")).unwrap();
            std::fs::write(d.join("json/part.lsc"), MODULE).unwrap();
        },
        &[],
        true,
    );
}

/// A file `json.lsc`, and a folder `json/` in a folder above the file but
/// below `.git`, are the project's too.
#[test]
fn lsc_fix_leaves_import_json_for_a_module_file_or_a_folder_above() {
    left_alone("file", |d| std::fs::write(d.join("json.lsc"), MODULE).unwrap(), &[], false);
    let dir = workspace("above", "");
    std::fs::create_dir_all(dir.join("json")).unwrap();
    std::fs::write(dir.join("json/part.lsc"), MODULE).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), SOURCE).unwrap();
    let fix = lsc(&dir, &["fix", "app/main.lsc"]);
    assert!(!text(&fix.stderr).contains("carried-imports"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), SOURCE);
}

/// A dependency `json` that deps.lsc or package.lsc declares, or a `--dep
/// json=dir`, is the project's.
#[test]
fn lsc_fix_leaves_import_json_for_a_declared_dependency() {
    left_alone(
        "deps",
        |d| {
            std::fs::create_dir_all(d.join("lib")).unwrap();
            std::fs::write(d.join("lib/json.lsc"), MODULE).unwrap();
            std::fs::write(d.join("deps.lsc"), "[Dep(name: \"json\", path: \"lib\")]\n").unwrap();
        },
        &[],
        false,
    );
    left_alone(
        "manifest",
        |d| {
            std::fs::create_dir_all(d.join("lib")).unwrap();
            std::fs::write(d.join("lib/json.lsc"), MODULE).unwrap();
            std::fs::write(
                d.join("package.lsc"),
                "Package(name: \"app\", deps: [Dep(name: \"json\", path: \"lib\")])\n",
            )
            .unwrap();
        },
        &[],
        false,
    );
    left_alone(
        "flag",
        |d| {
            std::fs::create_dir_all(d.join("elsewhere")).unwrap();
            std::fs::write(d.join("elsewhere/json.lsc"), MODULE).unwrap();
        },
        &["--dep", "json=elsewhere"],
        false,
    );
}

/// An `lsc/` folder in the project changes what `import lsc/json` names, so
/// no import is written.
#[test]
fn lsc_fix_leaves_import_json_where_the_project_has_an_lsc_folder() {
    left_alone("lsc-folder", |d| std::fs::create_dir_all(d.join("lsc")).unwrap(), &[], false);
}

/// A project root under the system's temporary folder, out of reach of any
/// `.git`, with `json/` in it and the source one folder down as `util/x.lsc`;
/// `git` puts a `.git` in the root.
fn nested_project(name: &str, git: bool) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("lsc-carried-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("json")).unwrap();
    std::fs::write(dir.join("json/part.lsc"), MODULE).unwrap();
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/x.lsc"), SOURCE).unwrap();
    if git {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
    }
    dir
}

/// With no `.git` in reach the project's extent is unclear: a `json/` folder
/// in the root still stops the edit in a module file a folder down. The same
/// layout with a `.git` at the root does too, so the walk is what differs.
#[test]
fn lsc_fix_leaves_import_json_in_a_project_with_no_git_folder() {
    for git in [false, true] {
        let dir = nested_project("no-git", git);
        let fix = lsc(&dir, &["fix", "util/x.lsc"]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        assert!(!said.contains("carried-imports"), "git {git}: {said}");
        assert_eq!(std::fs::read_to_string(dir.join("util/x.lsc")).unwrap(), SOURCE, "git {git}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A manifest that names `lsc` or an `lsc/...` row turns the carried
/// packages off, so `import json` is no `lsc/json` there.
#[test]
fn lsc_fix_leaves_import_json_where_a_manifest_turns_the_carried_packages_off() {
    for row in ["lsc/regex", "lsc"] {
        let dir = workspace("manifest-lsc", SOURCE);
        std::fs::write(
            dir.join("package.lsc"),
            format!("Package(name: \"app\", deps: [Dep(name: \"{row}\", path: \"lib\")])\n"),
        )
        .unwrap();
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!text(&fix.stderr).contains("carried-imports"), "{row}: {}", text(&fix.stderr));
        assert_eq!(main_text(&dir), SOURCE, "{row}");
    }
}

/// A longer path, `import json/x`, is no bare package import: it stays.
#[test]
fn lsc_fix_leaves_a_longer_import_path() {
    let source = "import json/x\n\nfn main[log]():\n  log(x.quote(\"a\"))\n";
    let dir = workspace("longer", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("carried-imports"), "{}", text(&fix.stderr));
    assert_eq!(main_text(&dir), source);
}
