//! The literal spellings of Oct 10 2026: `char'x'`, `raw'...'` and
//! `f'...'`, since a spelling for something that is not very common is
//! better explicit. The old spellings, `c'x'`, `r'...'` and a plain
//! `"..."` that interpolates, are compile errors, and `lsc fmt` rewrites
//! them. A rewrite must keep the value: the rewritten program prints the
//! same bytes. The checks that the old spellings, lexed by the Rust lsc's
//! library, gave the same IR and JS as the rewrite went with its sources.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const OLD: &str = include_str!("fmt/old-literals.in.lsc");
const NEW: &str = include_str!("fmt/old-literals.out.lsc");

/// What `OLD` prints: `c'('` + `c'\u{20AC}'` + `c'\''` + `c'"'` is
/// 40 + 8364 + 39 + 34, `c'}'` is 125, and the last two lines hold a tab, a
/// backslash and a U+0007.
const PRINTED: &str = "8477\n\\${name}a'bx'#y\nhello Zoë, it's \"Zoë\"\nnested inner Zoë 125 } plain\n\
                       tab\tZoë\\ ${kept} \u{7}\nno interpolation: it's \"kept\" ${name}\n";

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("literal-spellings").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

#[test]
fn the_rewrite_prints_the_same_bytes_on_node() {
    if !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let dir = workspace("node", &[("new.lsc", NEW)]);
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "--main", "new.lsc", "-o", "new.mjs"]);
    assert!(build.status.success(), "{}", stderr(&build));
    let run = Command::new("node").arg(dir.join("new.mjs")).output().unwrap();
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8(run.stdout).unwrap(), PRINTED);
}

#[test]
fn fmt_write_rewrites_old_spellings_in_one_file() {
    let dir = workspace("one-file", &[("main.lsc", OLD)]);
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), NEW);
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), PRINTED);
}

#[test]
fn fmt_write_rewrites_old_spellings_across_the_files_of_a_program() {
    let dir = workspace(
        "program",
        &[
            ("lib/a.lsc", "fn label(code: int) -> str:\n  \"code ${code} \" + r'C:\\raw'\n"),
            ("main.lsc", "fn main[log]():\n  print(\"${label(c'a')}!\")\n"),
        ],
    );
    let output = lsc(&dir, &["check", "--dev", "lib", "main.lsc"]);
    assert!(!output.status.success(), "the old spellings are errors");
    let output = lsc(&dir, &["fmt", "--write", "lib", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        std::fs::read_to_string(dir.join("lib/a.lsc")).unwrap(),
        "fn label(code: int) -> str:\n  f'code ${code} ' + raw'C:\\raw'\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  print(f'${label(char'a')}!')\n"
    );
    let output = lsc(&dir, &["run", "--dev", "lib", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"code 97 C:\\raw!\n");
}

#[test]
fn fmt_write_rewrites_old_spellings_in_a_file_with_imports() {
    let dir = workspace(
        "imports",
        &[
            ("labels/types.lsc", "pub fn label(code: int) -> str:\n  f'code ${code}'\n"),
            (
                "main.lsc",
                "import labels\n\nfn main[log]():\n  print(\"${labels.label(c'a')} \" + r#'it's'#)\n",
            ),
        ],
    );
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "import labels\n\nfn main[log]():\n  print(f'${labels.label(char'a')} ' + raw#'it's'#)\n"
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"code 97 it's\n");
}

/// `lsc fmt --write main.lsc` rewrites main.lsc even when a module it imports
/// still uses the old spellings (a review nit). The import is not being
/// formatted, so it keeps its text, and a build then names it.
#[test]
fn fmt_write_rewrites_a_file_whose_import_still_uses_old_spellings() {
    let labels = "pub fn label(code: int) -> str:\n  \"code ${code} \" + r'x'\n";
    let dir = workspace(
        "old-import",
        &[
            ("labels/types.lsc", labels),
            ("main.lsc", "import labels\n\nfn main[log]():\n  print(labels.label(c'a'))\n"),
        ],
    );
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "import labels\n\nfn main[log]():\n  print(labels.label(char'a'))\n"
    );
    assert_eq!(std::fs::read_to_string(dir.join("labels/types.lsc")).unwrap(), labels);
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("labels/types.lsc:2:9: error"), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("`lsc fmt --write <file>` rewrites every old interpolating"),
        "{}",
        stderr(&output)
    );
    // As the error leads: `lsc fmt --write` rewrites the file in place.
    let output = lsc(&dir, &["fmt", "--write", "labels/types.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        std::fs::read_to_string(dir.join("labels/types.lsc")).unwrap(),
        "pub fn label(code: int) -> str:\n  f'code ${code} ' + raw'x'\n"
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"code 97 x\n");
}

/// `lsc fmt` keeps the text of an interpolated expression that it would
/// break over lines, here an `if` in the last `else`. The literals in that
/// text still get their new spellings, a nested interpolating string too.
#[test]
fn old_spellings_inside_an_interpolated_expression_kept_as_written_are_rewritten() {
    let source = "fn main[log]():\n  x = 2\n  print(\"${if x < 1: c'a' else: if x < 3: r'b'.length() + \"${x}\".length() else: c'z'}\")\n";
    let dir = workspace("interpolated", &[("main.lsc", source)]);
    let output = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "fn main[log]():\n  x = 2\n  print(f'${if x < 1: char'a' else: if x < 3: raw'b'.length() + f'${x}'.length() else: char'z'}')\n"
    );
}
