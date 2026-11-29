//! A module in a folder of a lib/ package (lib/sqlite/api) resolves a bare
//! import to its package's own module (lib/sqlite/value) or to lib/'s
//! (lib/json), and refuses one both hold (compiler/lsc2/modules.lsc,
//! `nestedLibImport` in loadPackagesWith, and link's `importTarget`). The
//! carried library takes the own-package case in every build of
//! lsc/sqlite; these run all three over a fixture given as
//! `--dep lsc=<dir>`, which the same rule serves.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn workspace(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("nested-lib-import").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

// lib/p is a package whose modules are folders: p/sub imports p/own by its
// bare name, and top, which only lib/ holds; p/both and both exist at both
// levels.
fn fixture(dir: &Path) {
    write(&dir.join("full/p/own/own.lsc"), "pub fn n() -> int:\n  1\n");
    write(&dir.join("full/top/top.lsc"), "pub fn n() -> int:\n  2\n");
    write(
        &dir.join("full/p/sub/sub.lsc"),
        "import own\nimport top\n\npub fn n() -> int:\n  own.n().add(top.n(), saturate)\n",
    );
    write(&dir.join("full/p/both/both.lsc"), "pub fn n() -> int:\n  3\n");
    write(&dir.join("full/both/both.lsc"), "pub fn n() -> int:\n  4\n");
    write(&dir.join("full/p/twice/twice.lsc"), "import both\n\npub fn n() -> int:\n  both.n()\n");
    // A top file of the package, which resolves as every lib/ package's
    // top files do: `import both` names lib/both, with no error.
    write(&dir.join("full/p/p.lsc"), "import both\n\npub fn n() -> int:\n  both.n()\n");
}

#[test]
fn a_nested_module_names_its_package_module_and_lib_s_own() {
    let dir = workspace("own-and-top");
    fixture(&dir);
    write(&dir.join("main.lsc"), "import lsc/p/sub\n\nfn main():\n  print(sub.n())\n");
    let out = lsc(&dir, &["run", "--dev", "--dep", "lsc=full", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "3\n");
}

#[test]
fn a_name_both_levels_hold_is_an_error_naming_both() {
    let dir = workspace("both");
    fixture(&dir);
    write(&dir.join("main.lsc"), "import lsc/p/twice\n\nfn main():\n  print(twice.n())\n");
    let out = lsc(&dir, &["check", "--dev", "--dep", "lsc=full", "main.lsc"]);
    assert!(!out.status.success());
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains(": error: `import both` in lib/p/twice names both lib/p/both and lib/both"),
        "{stderr}"
    );
    assert!(stderr.contains("twice.lsc:1:"), "the error names the import's place: {stderr}");
}

#[test]
fn a_package_top_file_names_lib_s_own_module_as_before() {
    let dir = workspace("top-file");
    fixture(&dir);
    // lib/p/both is loaded too, so link could pick it for p.lsc's import
    // if its guard did not hold that rule to modules in a folder.
    write(
        &dir.join("main.lsc"),
        "import lsc/p\nimport lsc/p/both\n\nfn main():\n  print(p.n())\n  print(both.n())\n",
    );
    let out = lsc(&dir, &["run", "--dev", "--dep", "lsc=full", "main.lsc"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "4\n3\n");
}
