//! Where `lsc fix`'s imports step adds no import and its link stands for
//! the pass's (compiler/lsc2/fix_imports.lsc, `fxStandsForPass`), the pass
//! takes that link rather than linking again, and its `LSC_FIX_TIMINGS`
//! line says so: `root: pass: link: as the imports step's: <n> ms`
//! (fix_sources.lsc, `fxFixLinked`). `LSC_FIX_SAME_LINK=check`, for tests
//! alone, links again anyway and stands aside with an `internal:` line
//! where the two links differ (`fxSameLinkedRoot`). A fix that adds an
//! import, or of a program with no default in any module, links on its
//! own, as before: with no default the imports step's renaming link makes
//! defaults passes the pass's own link does not (modules.lsc,
//! `any_defaults`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fix(dir: &PathBuf, check_only: bool, same_link: bool) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(dir).arg("fix");
    if check_only {
        command.arg("--check");
    }
    command
        .arg("app/")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_TIMINGS", "on");
    if same_link {
        command.env("LSC_FIX_SAME_LINK", "check");
    } else {
        command.env_remove("LSC_FIX_SAME_LINK");
    }
    command.output().unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_one_link")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

const TAKEN: &str = "lsc fix: timing: root: pass: link: as the imports step's: ";

/// A program of three modules whose struct has a field with a default,
/// already clean, so its fix adds nothing.
fn clean_program(dir: &Path) {
    std::fs::create_dir_all(dir.join("app/shapes")).unwrap();
    std::fs::create_dir_all(dir.join("app/words")).unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        "import shapes\n\nfn main():\n  print(shapes.label(shapes.Box(w: 2, h: 3)))\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/shapes/box.lsc"),
        "import words\n\npub struct Box:\n  w: int\n  h: int = 1\n\npub fn label(b: Box) -> str:\n  f'${words.name()} ${b.w}x${b.h}'\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/shapes/area.lsc"),
        "pub fn area(b: Box) -> int:\n  b.w.mul(b.h, saturate)\n",
    )
    .unwrap();
    std::fs::write(dir.join("app/words/words.lsc"), "pub fn name() -> str:\n  \"box\"\n").unwrap();
}

#[test]
fn lsc_fix_takes_the_imports_link_and_the_two_links_agree() {
    let dir = workspace("taken");
    clean_program(&dir);
    let checked = fix(&dir, true, true);
    let said = String::from_utf8_lossy(&checked.stderr).to_string();
    assert!(checked.status.success(), "{said}");
    assert!(said.lines().any(|l| l.starts_with(TAKEN) && l.ends_with(" ms")), "no taken link in:\n{said}");
    assert!(!said.contains("internal:"), "{said}");
    // The plain run takes it too, and says the same.
    let plain = fix(&dir, true, false);
    let plain_said = String::from_utf8_lossy(&plain.stderr).to_string();
    assert!(plain.status.success(), "{plain_said}");
    assert!(plain_said.lines().any(|l| l.starts_with(TAKEN)), "no taken link in:\n{plain_said}");
}

#[test]
fn lsc_fix_links_on_its_own_where_the_imports_step_adds_an_import() {
    let dir = workspace("added");
    clean_program(&dir);
    // area.lsc uses `words` that only box.lsc imports: the imports step
    // adds the import, so its link does not stand for the pass's.
    std::fs::write(
        dir.join("app/shapes/area.lsc"),
        "pub fn area(b: Box) -> str:\n  f'${words.name()} ${b.w.mul(b.h, saturate)}'\n",
    )
    .unwrap();
    let fixed = fix(&dir, false, true);
    let said = String::from_utf8_lossy(&fixed.stderr).to_string();
    assert!(fixed.status.success(), "{said}");
    assert!(!said.lines().any(|l| l.starts_with(TAKEN)), "a taken link in:\n{said}");
    assert!(
        said.lines().any(|l| l.starts_with("lsc fix: timing: root: pass: link: ") && l.ends_with(" ms")),
        "no pass link in:\n{said}"
    );
    assert!(!said.contains("internal:"), "{said}");
    let area = std::fs::read_to_string(dir.join("app/shapes/area.lsc")).unwrap();
    assert!(area.starts_with("import words\n"), "{area}");
}

#[test]
fn lsc_fix_links_on_its_own_where_no_module_has_a_default() {
    let dir = workspace("plain");
    clean_program(&dir);
    std::fs::write(
        dir.join("app/shapes/box.lsc"),
        "import words\n\npub struct Box:\n  w: int\n  h: int\n\npub fn label(b: Box) -> str:\n  f'${words.name()} ${b.w}x${b.h}'\n",
    )
    .unwrap();
    let checked = fix(&dir, true, true);
    let said = String::from_utf8_lossy(&checked.stderr).to_string();
    assert!(checked.status.success(), "{said}");
    assert!(!said.lines().any(|l| l.starts_with(TAKEN)), "a taken link in:\n{said}");
    assert!(!said.contains("internal:"), "{said}");
}
