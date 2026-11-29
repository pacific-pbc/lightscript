//! Multiline strings (Oct 10 2026: strings should be
//! multiline-friendly, and strip indentation by default). The lexer decides
//! each value, so the native and the node targets print the same bytes, and
//! `lsc fmt` keeps the text. Its IR comparisons (a `\r\n` source, a deeper
//! copy) went with the Rust lsc's sources.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Already formatted: `lsc fmt` gives it back unchanged.
const PROGRAM: &str = r#"// The first example, then each string form.
fn main[log]():
  name = "Zoë"
  greeting = "
    hello world
      this is my text
    i hope you like it!
  "
  print(greeting)
  // An interpolated value keeps its own line breaks and spaces.
  indented = "  two\n    lines"
  print(f'
      [${indented}]
        it\'s ${name}, ${name.length()} bytes
    ')
  print(raw#'
    .items[] | select(.name == 'x') \n stays
    '#)
  // Escapes are read after the indentation is stripped.
  print("
    \ttab\u{20}space\nbreak

    after a blank line
  ")
  print("
  " == "")
  print(raw'
        least
      indented
          last
      ')
"#;

const PRINTED: &str = "hello world\n  this is my text\ni hope you like it!\n[  two\n    lines]\n  it's Zoë, 4 bytes\n\
                       .items[] | select(.name == 'x') \\n stays\n\ttab space\nbreak\n\nafter a blank line\ntrue\n\
                       \x20 least\nindented\n    last\n";

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("multiline-strings").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        std::fs::write(dir.join(path), text).unwrap();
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
fn native_prints_each_multiline_value() {
    let dir = workspace("native", &[("main.lsc", PROGRAM)]);
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8(run.stdout).unwrap(), PRINTED);
}

#[test]
fn node_prints_the_same_bytes() {
    if !node_available() {
        eprintln!("skipping the node run: `node` is not on PATH");
        return;
    }
    let dir = workspace("node", &[("main.lsc", PROGRAM)]);
    let build = lsc(&dir, &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(build.status.success(), "{}", stderr(&build));
    let run = Command::new("node").arg(dir.join("main.mjs")).output().unwrap();
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8(run.stdout).unwrap(), PRINTED);
}

/// `lsc fmt` keeps each multiline string as written, never as a one-line
/// string with `\n` escapes.
#[test]
fn fmt_keeps_multiline_strings() {
    // Each line two columns deeper, string lines too: the same values.
    let deeper = PROGRAM.replace("\n  ", "\n    ");
    let dir = workspace("fmt-write", &[("main.lsc", &deeper)]);
    let output = lsc(&dir, &["fmt", "--write", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), PROGRAM);
}

#[test]
fn errors_name_their_line_and_column() {
    let dir = workspace("errors", &[("main.lsc", "fn main[log]():\n  print(\"\n    hello\n    world\")\n")]);
    let output = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains(
            "main.lsc:4:10: error: the closing `\"` of a multiline string must be alone on its line, \
             after only indentation; write `\\\"` for a `\"` in its text"
        ),
        "{}",
        stderr(&output)
    );
}
