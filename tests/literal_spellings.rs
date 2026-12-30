//! The literal spellings of Oct 10 2026: `char'x'`, `raw'...'` and
//! `f'...'`, since a spelling for something that is not very common is
//! better explicit. The old spellings, `c'x'`, `r'...'` and a plain
//! `"..."` that contains `${`, are compile errors. `lsc fmt` rewrites the
//! unambiguous ones (`c'x'` and `r'...'`) keeping the value, and refuses
//! plain `"..."` containing `${` rather than guessing `f'...'` over
//! literal `\${`. The checks that the old spellings, lexed by the Rust
//! lsc's library, gave the same IR and JS as the rewrite went with its
//! sources.

#[path = "support/ci.rs"]
mod ci;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

fn lsc_with_env(dir: &Path, args: &[&str], set: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.current_dir(dir).args(args);
    for (k, v) in set {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn the_rewrite_prints_the_same_bytes_on_node() {
    if !node_available() {
        eprintln!("skipping the node run: `node` does not run here");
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
            ("lib/a.lsc", "fn label(code: int) -> str:\n  f'code ${code} ' + r'C:\\raw'\n"),
            ("main.lsc", "fn main[log]():\n  print(f'${label(c'a')}!')\n"),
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
                "import labels\n\nfn main[log]():\n  print(f'${labels.label(c'a')} ' + r#'it's'#)\n",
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
    let labels = "pub fn label(code: int) -> str:\n  f'code ${code} ' + r'x'\n";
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
    assert!(stderr(&output).contains("labels/types.lsc:2:22: error"), "{}", stderr(&output));
    assert!(stderr(&output).contains("run `lsc fmt --write <file>` to rewrite it"), "{}", stderr(&output));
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
/// break over lines, here an `if` in the last `else`. The unambiguous old
/// spellings in that text still get their new spellings.
#[test]
fn old_spellings_inside_an_interpolated_expression_kept_as_written_are_rewritten() {
    let source = "fn main[log]():\n  x = 2\n  print(f'${if x < 1: c'a' else: if x < 3: r'b'.length() + f'${x}'.length() else: c'z'}')\n";
    let dir = workspace("interpolated", &[("main.lsc", source)]);
    let output = lsc(&dir, &["fmt", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "fn main[log]():\n  x = 2\n  print(f'${if x < 1: char'a' else: if x < 3: raw'b'.length() + f'${x}'.length() else: char'z'}')\n"
    );
}

/// Plain `"..."` containing `${` is ambiguous between an old interpolating
/// string and literal shell/template text (`\${`): `lsc fmt`, `lsc fmt
/// --check`, and `lsc fmt --write` must refuse it and leave the file
/// untouched instead of silently turning it into an `f'...'` or altering
/// its bytes.
#[test]
fn fmt_refuses_plain_strings_with_dollar_brace_without_rewriting() {
    let cases = [
        (
            "shell-repro",
            "fn main[log]():\n  a = \"case \\\"${ORIGIN#https://}\\\" in x\"\n  b = \"x ${ORIGIN#https://} y\"\n  c = \"x ${T}op y\"\n  print(a + b + c)\n",
        ),
        ("nested-plain", "fn main[log]():\n  x = \"ok\"\n  print(f'${\"inner ${x}\"}')\n"),
        ("multiline-plain", "fn main[log]():\n  s = \"\n    x ${ORIGIN#https://} y\n    \"\n  print(s)\n"),
    ];
    for (name, source) in cases {
        let dir = workspace(&format!("refuse-{name}"), &[("main.lsc", source)]);
        for args in [
            &["check", "--dev", "--no-fix", "main.lsc"][..],
            &["fmt", "main.lsc"][..],
            &["fmt", "--check", "main.lsc"][..],
            &["fmt", "--write", "main.lsc"][..],
        ] {
            let output = lsc(&dir, args);
            let err = stderr(&output);
            assert!(!output.status.success(), "{name} {args:?}: expected failure");
            assert!(
                err.contains("a plain `\"...\"` does not interpolate: write `f'...'` to interpolate `${...}`, or `\\${` to keep the text"),
                "{name} {args:?}: {err}"
            );
            assert!(!err.contains("lsc fmt --write"), "{name} {args:?}: {err}");
            assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name} {args:?}");
        }
        // Outside CI (`LSC_FIX=on`), `lsc check` and `lsc build` must also
        // refuse these plain strings without promising or running `lsc fix`,
        // leaving the file untouched.
        for args in [&["check", "--dev", "main.lsc"][..], &["build", "--dev", "main.lsc", "-o", "out"][..]] {
            let output = lsc_with_env(&dir, args, &[("LSC_FIX", "on")]);
            let err = stderr(&output);
            assert!(!output.status.success(), "{name} LSC_FIX=on {args:?}: expected failure");
            assert!(
                err.contains("a plain `\"...\"` does not interpolate: write `f'...'` to interpolate `${...}`, or `\\${` to keep the text"),
                "{name} LSC_FIX=on {args:?}: {err}"
            );
            assert!(!err.contains("makes this edit"), "{name} LSC_FIX=on {args:?}: {err}");
            assert!(!err.contains("ran `lsc fix"), "{name} LSC_FIX=on {args:?}: {err}");
            assert_eq!(
                std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
                source,
                "{name} LSC_FIX=on {args:?}"
            );
        }
    }

    let escaped = "fn main[log]():\n  a = \"case \\\"\\${ORIGIN#https://}\\\" in x\"\n  b = \"x \\${ORIGIN#https://} y\"\n  c = \"x \\${T}op y\"\n  print(a + b + c)\n";
    let dir = workspace("escaped-shell", &[("main.lsc", escaped)]);
    let write = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(write.status.success(), "{}", stderr(&write));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), escaped);
    let check = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(
        String::from_utf8(run.stdout).unwrap(),
        "case \"${ORIGIN#https://}\" in xx ${ORIGIN#https://} yx ${T}op y\n"
    );
}
