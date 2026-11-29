//! docs/reference.md's table of lsc's environment switches ("Commands",
//! "Switches") is written from the registry `main` reads them by,
//! compiler/lsc2/lsc_switches.lsc's `lscSwitches`, by
//! tools/switch-docs.lsc, so nobody keeps it by hand.
//!
//! 1. `check` passes on this checkout: the table is what `write` would
//!    write from the registry.
//! 2. Each row's values and unset word are what the lsc built from this
//!    checkout says when it refuses a value the switch does not take, so
//!    the tool's reading of the registry's text is checked against the
//!    registry itself.
//! 3. On a small copy, `check` names a stale row and the command that
//!    writes it again, `write` writes it, and a row the tool cannot read is
//!    refused with its line.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const WRITE: &str = "lsc run tools/switch-docs.lsc -- write";
const OPEN: &str = "<!-- switch-docs: table, written from compiler/lsc2/lsc_switches.lsc by \
                    `lsc run tools/switch-docs.lsc -- write` -->";
const CLOSE: &str = "<!-- /switch-docs: table -->";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("switch-docs")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// tools/switch-docs.lsc, built once per test process (once per binary under `cargo test`;
/// nextest runs each test in its own process).
fn tool_binary() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = scratch("bin");
        let out_path = dir.join("switch-docs");
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .env("HOME", &dir)
            .env("XDG_CACHE_HOME", dir.join(".cache"))
            .args(["build", "tools/switch-docs.lsc", "-o"])
            .arg(&out_path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "lsc build tools/switch-docs.lsc:\n{}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
        out_path
    })
}

/// The tool's `mode` run in `dir`: whether it exited 0, and its standard
/// output and error.
fn tool(dir: &Path, mode: &str) -> (bool, String) {
    let out = Command::new(tool_binary()).current_dir(dir).arg(mode).output().unwrap();
    (out.status.success(), text(&out.stdout) + &text(&out.stderr))
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", path.as_ref().display()))
}

fn write(path: impl AsRef<Path>, contents: &str) {
    let path = path.as_ref();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

#[test]
fn the_switch_table_is_written_from_the_registry() {
    let (ok, out) = tool(&root(), "check");
    assert!(
        ok,
        "docs/reference.md's table of switches is not what compiler/lsc2/lsc_switches.lsc says: \
         run `{WRITE}` and commit it:\n{out}"
    );
}

/// One row of the table: the switch, its values and its unset cell, each
/// with its code marks and `\|` escapes taken off.
struct Row {
    name: String,
    values: Vec<String>,
    unset: String,
}

/// A cell's text: `\|` read as `|`, and one code span's marks taken off.
fn plain(cell: &str) -> String {
    let cell = cell.trim().replace("\\|", "|");
    match cell.strip_prefix('`').and_then(|c| c.strip_suffix('`')) {
        Some(inner) if !inner.contains('`') => inner.to_string(),
        _ => cell,
    }
}

/// The cells of a table line, split at each `|` not written `\|`.
fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.trim().trim_start_matches('|').chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            out.last_mut().unwrap().push_str("\\|");
            chars.next();
        } else if c == '|' {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out.pop();
    out
}

/// The table's rows in docs/reference.md.
fn table_rows() -> Vec<Row> {
    let doc = read(root().join("docs/reference.md"));
    let from = doc.find(OPEN).expect("docs/reference.md's open marker") + OPEN.len();
    let to = from + doc[from..].find(CLOSE).expect("docs/reference.md's close marker");
    doc[from..to]
        .lines()
        .filter(|line| line.starts_with("| `LSC_"))
        .map(|line| {
            let cells = cells(line);
            assert_eq!(cells.len(), 4, "a row of four cells: {line}");
            Row {
                name: plain(&cells[0]),
                values: cells[1].split(", ").map(plain).collect(),
                unset: plain(&cells[2]),
            }
        })
        .collect()
}

/// `values` as lsc's refusal says them: "on or off", "off, verify or on".
fn said(values: &[String]) -> String {
    match values {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} or {last}", head.join(", ")),
    }
}

#[test]
fn each_row_says_what_lsc_refuses_and_takes() {
    let rows = table_rows();
    assert!(!rows.is_empty(), "docs/reference.md's table of switches has no rows");
    let dir = scratch("refusals");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(dir.join("main.lsc"), "fn main():\n  print(1)\n");
    for row in rows {
        let name = &row.name;
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["check", "--dev", "main.lsc"])
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_TIMINGS_LOG", "off")
            .env(name, "not-a-mode")
            .output()
            .unwrap();
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}=not-a-mode: {err}");
        let start = format!("error: {name}=not-a-mode is not a mode of lsc2's ");
        let end = format!(": write {}, or leave it unset for {}\n", said(&row.values), row.unset);
        assert!(
            err.starts_with(&start) && err.ends_with(&end),
            "{name}: docs/reference.md's row says `...{end}`, but lsc says:\n{err}\nrun `{WRITE}`"
        );
    }
}

/// A registry of two switches, one row on one line and one over several.
const REGISTRY: &str = r#"// A registry.

fn lscSwitches() -> List<LscSwitch>:
  on_off = ["on", "off"]
  [
    lscSwitchOf("LSC_A", "a", on_off, "on", "Whether a is on; `off` is the way back.")
    // A comment between rows.
    lscSwitchOf(
      "LSC_B"
      "b",
      ["x", "y|z"]
      "x, or y in CI"
      "Which b: " + "`x` or `y|z`."
    )
  ]

fn after():
  null
"#;

const TABLE: &str = "| Switch | Values | Unset or empty | What it does |
| --- | --- | --- | --- |
| `LSC_A` | `on`, `off` | `on` | Whether a is on; `off` is the way back. |
| `LSC_B` | `x`, `y\\|z` | x, or y in CI | Which b: `x` or `y\\|z`. |
";

/// A small doc with `table` between the markers, as the tool writes it.
fn doc_around(table: &str) -> String {
    format!("# Doc\n\n{OPEN}\n\n{table}\n{CLOSE}\n\nAfter.\n")
}

/// A copy with the registry above and a doc around `table`.
fn small_copy(name: &str, table: &str) -> PathBuf {
    let dir = scratch(name);
    write(dir.join("compiler/lsc2/lsc_switches.lsc"), REGISTRY);
    write(dir.join("docs/reference.md"), &doc_around(table));
    dir
}

#[test]
fn check_names_a_stale_row_and_write_writes_it() {
    let dir = small_copy("current", TABLE);
    let (ok, out) = tool(&dir, "check");
    assert!(ok, "{out}");
    assert!(out.contains("table of 2 switches is current"), "{out}");

    let stale = TABLE.replace("the way back.", "the way out.");
    let dir = small_copy("stale", &stale);
    let (ok, out) = tool(&dir, "check");
    assert!(!ok, "{out}");
    assert!(out.contains("LSC_A's row is not the registry's"), "{out}");
    assert!(!out.contains("LSC_B's row"), "{out}");
    assert!(out.contains(&format!("then run `{WRITE}`")), "{out}");
    assert_eq!(read(dir.join("docs/reference.md")), doc_around(&stale));

    let (ok, out) = tool(&dir, "write");
    assert!(ok, "{out}");
    assert_eq!(read(dir.join("docs/reference.md")), doc_around(TABLE));
    let (ok, out) = tool(&dir, "check");
    assert!(ok, "{out}");
}

#[test]
fn a_row_the_tool_cannot_read_is_refused_with_its_line() {
    for (from, to, says) in [
        (r#""on", "Whether a"#, r#""on", f"Whether a"#, "lsc_switches.lsc:6: `f`"),
        (r#", "on", "Whether a is on; `off` is the way back.")"#, r#", "on")"#, "lsc_switches.lsc:6: a row"),
        ("on_off, \"on\"", "both, \"on\"", "lsc_switches.lsc:6: `both`, which is not a list"),
        ("Whether a is on", "Whether a is ${on}", "lsc_switches.lsc:6: a dollar sign"),
    ] {
        let dir = small_copy("unread", TABLE);
        let registry = dir.join("compiler/lsc2/lsc_switches.lsc");
        assert!(REGISTRY.contains(from), "{from}");
        write(&registry, &REGISTRY.replacen(from, to, 1));
        let (ok, out) = tool(&dir, "write");
        assert!(!ok, "{from}: {out}");
        assert!(out.contains(says), "{from}: {out}");
        assert_eq!(
            read(dir.join("docs/reference.md")),
            doc_around(TABLE),
            "{from}: the doc is left as it was"
        );
    }
}

#[test]
fn a_doc_without_its_markers_is_refused() {
    let dir = small_copy("markers", TABLE);
    write(dir.join("docs/reference.md"), "# Doc\n\nNo table.\n");
    let (ok, out) = tool(&dir, "check");
    assert!(!ok, "{out}");
    assert!(out.contains("docs/reference.md has no line <!-- switch-docs: table"), "{out}");
}
