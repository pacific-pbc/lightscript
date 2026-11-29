//! An unknown type that a package of the `lsc` library declares `pub` gets one
//! more help line naming the package and both ways to write it
//! (compiler/lsc2/driver.lsc, `withLibTypeHelp`). `RegexError` was told only
//! "did you mean `TreeError`?", with or without `import lsc/regex` (release
//! lsc f93b3957; a survey of Nov 16 to 22 2026). The line is added,
//! never in place of a did-you-mean, which may be the program's own name.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

/// A fresh folder (its `.git` makes it a project root) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("unknown-type-lib-help")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

/// `lsc check`'s stderr for `text`.
fn checked(name: &str, text: &str) -> String {
    let directory = project(name, text);
    checked_in(&directory, &["main.lsc"])
}

/// `lsc check <paths>`'s stderr in `directory`.
fn checked_in(directory: &PathBuf, paths: &[&str]) -> String {
    let output = Command::new(lsc_test_compiler::path())
        .arg("check")
        .args(paths)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn program(head: &str, ty: &str) -> String {
    format!("{head}fn f(x: {ty}) -> int:\n  1\n\nfn main[log]():\n  _ <= log.out(\"x\")\n")
}

const REGEX_HELP: &str = "  help: `lsc/regex` declares a `pub` type `RegexError`: if you mean it, with `import lsc/regex` write `regex.RegexError`, or import it by name: `import lsc/regex.{RegexError}`";

#[test]
fn a_library_type_with_no_import_names_its_package_after_any_guess() {
    let said = checked("no-import", &program("", "RegexError"));
    let lines: Vec<&str> = said.lines().collect();
    assert!(lines.first().is_some_and(|l| l.ends_with("error: unknown type `RegexError`")), "{said}");
    // The guess, where there is one, stays first; the package line follows.
    let at = lines.iter().position(|l| *l == REGEX_HELP);
    assert!(at.is_some(), "{said}");
    assert!(lines[1..at.unwrap()].iter().all(|l| l.starts_with("  help: did you mean")), "{said}");
}

#[test]
fn a_library_type_written_bare_after_its_import_names_its_package() {
    let said = checked("bare", &program("import lsc/regex\n\n", "RegexError"));
    assert!(said.contains(REGEX_HELP), "{said}");
}

#[test]
fn both_ways_the_help_names_check() {
    for (name, head, ty) in [
        ("qualified", "import lsc/regex\n\n", "regex.RegexError"),
        ("by-name", "import lsc/regex.{RegexError}\n\n", "RegexError"),
    ] {
        let said = checked(name, &program(head, ty));
        assert!(!said.contains("error:"), "{name}: {said}");
    }
}

#[test]
fn a_type_several_packages_declare_names_each_and_guesses_none() {
    // lib/plist and lib/toml each declare `pub type Value`, among others.
    let said = checked("several", &program("", "Value"));
    let help = said.lines().find(|l| l.contains("each declare a `pub` type `Value`")).unwrap_or("");
    assert!(help.starts_with("  help: `lsc/"), "{said}");
    assert!(help.contains("`lsc/plist`") && help.contains("`lsc/toml`"), "{said}");
    assert!(help.contains(": if you mean one, import its package and write its name first, as `"), "{said}");
}

/// A program's own near name keeps its did-you-mean: `Config` is also a
/// `pub` type of `lsc/tls_client`, which the line after it names as a
/// possibility.
#[test]
fn a_program_s_own_near_name_keeps_its_guess_first() {
    let said = checked("own", &program("struct AppConfig:\n  n: int\n\n", "Config"));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.get(1).copied(), Some("  help: did you mean `AppConfig`?"), "{said}");
    assert!(
        lines.get(2).is_some_and(
            |l| l.starts_with("  help: `lsc/tls_client` declares a `pub` type `Config`: if you mean it")
        ),
        "{said}"
    );
}

#[test]
fn a_type_no_library_package_declares_or_with_its_own_help_gets_none() {
    // No package declares `ProcessError`.
    let none = checked("none", &program("", "ProcessError"));
    assert!(none.contains("error: unknown type `ProcessError`"), "{none}");
    assert!(!none.contains("lsc/"), "{none}");
    // `Cancelled` is also lsc/jobs's, but its renamed-built-in help stands alone.
    let renamed = checked("renamed", &program("", "Cancelled"));
    assert!(renamed.contains("help: the built-in `Cancelled` is now `CancelledError`"), "{renamed}");
    assert!(!renamed.contains("lsc/jobs"), "{renamed}");
}

/// One file of a folder, checked alone, whose type a sibling declares: the
/// one-file help answers it, and no library line goes in, even where a guess
/// comes first and a library declares the name too.
#[test]
fn the_one_file_help_stands_alone_after_a_guess() {
    let directory = project("alone", "struct AppConfig:\n  n: int\n\nfn f(x: Config) -> int:\n  1\n");
    std::fs::write(
        directory.join("b.lsc"),
        "struct Config:\n  n: int\n\nfn main[log]():\n  _ <= log.out(\"x\")\n",
    )
    .unwrap();
    let said = checked_in(&directory, &["main.lsc"]);
    assert!(said.contains("error: unknown type `Config`"), "{said}");
    // The guess comes first, as the case the review named needs.
    assert!(said.contains("help: did you mean `AppConfig`?"), "{said}");
    assert!(said.contains("which this check left out"), "{said}");
    assert!(!said.contains("lsc/"), "{said}");
}

/// A check of several sources gets the line too.
#[test]
fn a_check_of_several_sources_names_the_package() {
    let directory = project("several-sources", &program("", "RegexError"));
    std::fs::write(directory.join("other.lsc"), "fn g() -> int:\n  2\n").unwrap();
    let said = checked_in(&directory, &["main.lsc", "other.lsc"]);
    assert!(said.contains(REGEX_HELP), "{said}");
}
