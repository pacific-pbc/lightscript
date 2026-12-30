//! Every lib/ package a native program can import is fix-clean (all but
//! lib/page, a `--target dom` package): `lsc fix --check` on a program that
//! only imports each of them proposes no edit to a lib file
//! (Nov 25 2026). Release lsc-776c9de6 shipped lib/flags/describe.lsc with two
//! `is json.JsonError` tests that a newer rule drops, so every `lsc fix` that
//! reached lsc/flags (a failed build runs one by itself) stopped with "lsc
//! does not support a dependency's file that `lsc fix` would rewrite in
//! memory without writing it: lsc/flags/describe.lsc": a tuning replay
//! lost 8 builds on it, across 186 programs. A user can't edit a carried lib
//! file, so the stdlib must be fix-clean at every merge.
//!
//! The imports come from lib/test_every_package_lowers.lsc, and this test
//! fails until every lib/ folder but lib/page (a `--target dom` package) has
//! an import there, so a new package is checked here too with no list of
//! its own to keep. When the user's view, `lsc_fix_proposes_no_edit_to_a_lib_file`,
//! fails, the refusal names the first
//! lib file `lsc fix` wanted to rewrite; the lib author's view,
//! `a_lib_authors_fix_proposes_no_edit_to_a_lib_file`, names each file and
//! rule.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// The `import lsc/...` lines of lib/test_every_package_lowers.lsc, as written
/// there (`import lsc/log as logs` included). Every folder of lib/ but
/// lib/page, a `--target dom` package a native build can't import, must
/// have one (`import lsc/<folder>` or `import lsc/<folder>/<module>`, as
/// `lsc/sqlite/api`): that file's own check compares lib/'s folders with
/// its `accountedFor()` list, not with its imports, so this checks the
/// imports itself.
fn every_package_import() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let at = root.join("lib/test_every_package_lowers.lsc");
    let text = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("read {}: {e}", at.display()));
    let imports: Vec<String> =
        text.lines().filter(|line| line.starts_with("import lsc/")).map(str::to_string).collect();
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(root.join("lib")).unwrap() {
        let entry = entry.unwrap();
        // `Path::is_dir` follows a symlink, as lib/test_every_package_lowers.lsc's
        // `fs.list` does, so both scans count the same folders.
        if !entry.path().is_dir() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().into_owned();
        if folder == "page" {
            continue;
        }
        let named = imports.iter().any(|line| {
            let path = line["import ".len()..].split_whitespace().next().unwrap_or("");
            path == format!("lsc/{folder}") || path.starts_with(&format!("lsc/{folder}/"))
        });
        if !named {
            missing.push(folder);
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "lib/ folders with no `import lsc/<folder>` in {}: {missing:?}; add one there, so this test checks them too",
        at.display()
    );
    imports
}

#[test]
fn lsc_fix_proposes_no_edit_to_a_lib_file() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-fix-clean")
        .join(format!("every-package-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let imports = every_package_import();
    let source = format!("{}\n\nfn main() -> int in 0..255:\n  0\n", imports.join("\n"));
    std::fs::write(dir.join("main.lsc"), &source).unwrap();

    let out = Command::new(lsc_test_compiler::path())
        .env("LSC_FRONT_DOOR", "off")
        .current_dir(&dir)
        .args(["fix", "--check", "main.lsc"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    // Under LSC_FRONT_DOOR=off the stand-aside line is on standard output
    // (compiler/lsc/fix.lsc, "stands aside"); scan both streams.
    let refused: Vec<&str> = stdout
        .lines()
        .chain(stderr.lines())
        .filter(|line| line.contains("would rewrite in memory without writing it"))
        .collect();
    assert!(
        refused.is_empty(),
        "`lsc fix` wants to edit a lib file, which no user can write; fix that file in lib/ \
         (the rule shows when its package is fixed on its own):\n{}",
        refused.join("\n")
    );
    assert!(
        out.status.success(),
        "`lsc fix --check` on a program importing every lib/ package ({} imports) failed:\nstdout:\n{stdout}\nstderr:\n{stderr}",
        imports.len()
    );
}

/// The lib author's view: with `LSC_FIX_CARRIED=report` `lsc fix` treats lsc's
/// carried modules as written, so the rules see each lib file as its author's
/// own `lsc fix` does, and each carried file they would change gets a line "lsc
/// fix: carried lib file <file>: <rule> (<n> edits)". Over every native lib
/// package there must be none, and the run is clean (the last ones were
/// cleaned). A failure names each file and rule to fix in lib/.
#[test]
fn a_lib_authors_fix_proposes_no_edit_to_a_lib_file() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-fix-clean")
        .join(format!("every-package-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let imports = every_package_import();
    let source = format!("{}\n\nfn main() -> int in 0..255:\n  0\n", imports.join("\n"));
    std::fs::write(dir.join("main.lsc"), &source).unwrap();

    let out = Command::new(lsc_test_compiler::path())
        .env("LSC_FRONT_DOOR", "off")
        .env("LSC_FIX_CARRIED", "report")
        .current_dir(&dir)
        .args(["fix", "--check", "main.lsc"])
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let carried: Vec<&str> =
        said.lines().filter(|line| line.contains("lsc fix: carried lib file ")).collect();
    assert!(
        carried.is_empty(),
        "a lib author's `lsc fix` would change these lib files; fix each in lib/ by its rule:\n{}",
        carried.join("\n")
    );
    assert!(
        out.status.success(),
        "`LSC_FIX_CARRIED=report lsc fix --check` over every native lib package failed:\n{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
