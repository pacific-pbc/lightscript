//! The pure LightScript CSV package, lsc/csv (docs/lib-csv.md), natively
//! and on node, plain and under tests/golden_node.rs's poisoned prelude:
//! its own test program (cases, every refusal, parsers split at every
//! byte, write-then-read property tests, read timeouts), the same program
//! reading generated files of more than one 64 KiB read through stdin, and
//! a script that imports the embedded `lsc/csv` with no manifest. The help
//! for CSV names from other languages is in tests/help/csv-*.lsc.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::fmt::Write as _;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lib-csv")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A package hash covers nested test files, so the test package is copied
/// out of lib/csv, its dependency path is pointed at the library, and it is
/// locked there, as tests/lib_url.rs does.
fn test_package(name: &str) -> PathBuf {
    let directory = scratch(name);
    let library = root().join("lib/csv");
    let manifest = include_str!("../lib/csv/tests/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", library.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/csv/tests/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

/// A constant of `tests/golden_node.rs`, read from that file so that every
/// node test poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

/// The script with the poisoned prelude after its runtime-ready marker,
/// and `PROC_GATES` when it grants `main` `proc`, as golden_node.rs's
/// `write_poisoned` adds them: node's own child-process code calls
/// built-ins that the prelude takes from the program.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let proc = js.lines().any(|l| l.starts_with("$grantRoots([") && l.contains("\"proc\""));
    let gates = if proc { golden_const("PROC_GATES") } else { String::new() };
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{gates}\n{after}", golden_const("POISON_PRELUDE")))
        .unwrap();
    out
}

/// A program built once for each target: the native executable, and
/// node's script plain and poisoned (none when node is missing).
struct Built {
    directory: PathBuf,
    native: PathBuf,
    node: Vec<PathBuf>,
}

fn built(directory: &Path, program: &str) -> Built {
    let native = directory.join("program");
    succeeded(invoke(directory, &["build", program, "-o", native.to_str().unwrap()]));
    let mut node = Vec::new();
    if node_available() {
        let script = directory.join("program.mjs");
        succeeded(invoke(
            directory,
            &["build", "--target", "node", "--main", program, "-o", script.to_str().unwrap()],
        ));
        node = vec![poisoned(&script), script];
    } else {
        eprintln!("skipping the node runs: `node` is not on PATH");
    }
    Built { directory: directory.to_path_buf(), native, node }
}

impl Built {
    /// Runs the program on every target with `arguments` and, when given,
    /// the file `input` as stdin. Every run must succeed, and node's
    /// standard output must be native's byte for byte. Returns native's.
    fn everywhere(&self, arguments: &[&str], input: Option<&Path>) -> String {
        let run = |mut command: Command| {
            command.args(arguments).current_dir(&self.directory);
            command.stdin(match input {
                Some(path) => Stdio::from(File::open(path).unwrap()),
                None => Stdio::null(),
            });
            succeeded(command.output().unwrap())
        };
        let native = run(Command::new(&self.native));
        for script in &self.node {
            let mut command = Command::new("node");
            command.arg(script);
            assert_eq!(run(command), native, "{}: standard output", script.display());
        }
        native
    }
}

/// The hand-written cases and refusals, a Parser given each text split at
/// every byte and a byte at a time, 3,000 random tables written and read
/// back, 3,000 random texts read and rewritten, and `read_timeout_ms`
/// against a child that stops writing.
#[test]
fn csv_cases_and_round_trips_on_native_and_node() {
    let directory = test_package("tests");
    assert_eq!(
        built(&directory, ".").everywhere(&[], None),
        "csv cases passed: 71\n\
         parser splits: 475 passed\n\
         round trips: 3000 passed\n\
         read backs: 1132 texts read and rewritten\n\
         read timeouts passed\n"
    );
}

/// A CSV text of `rows` rows after a header, with a byte-order mark,
/// `\r\n` after each row, and quoted fields with doubled quotes, commas
/// and line breaks of both kinds; row 700's note is 80,500 bytes over
/// 3,500 lines, so a quoted field spans a 64 KiB read whatever else moves.
fn generated(rows: usize) -> String {
    let mut text = String::from("\u{feff}id,name,note,text,empty\r\n");
    for i in 0..rows {
        let note = if i == 700 {
            "a long, \"quoted\" note\n".repeat(3500)
        } else {
            format!("say \"{i}\"\r\nthen, {}", "x".repeat(i % 17))
        };
        write!(text, "{i},name {i},\"{}\",é日本{i},\r\n", note.replace('"', "\"\"")).unwrap();
    }
    text
}

/// `readRows` and `readMaps` on stdin give the rows and Maps that `parse`
/// and `parseMaps` give for the whole file, on both targets, for a file of
/// many 64 KiB reads whose quoted fields cross from one read to the next,
/// and for an empty file.
#[test]
fn the_readers_stream_stdin_as_parse_reads_the_file() {
    let directory = test_package("streams");
    let program = built(&directory, ".");
    let text = generated(3000);
    assert!(text.len() > 4 * 65536, "{} bytes", text.len());
    let file = directory.join("big.csv");
    std::fs::write(&file, &text).unwrap();
    let path = file.to_str().unwrap();
    assert_eq!(
        program.everywhere(&["rows", path], Some(&file)),
        "readRows: 3001 rows, as parse gives them\n"
    );
    assert_eq!(
        program.everywhere(&["maps", path], Some(&file)),
        "readMaps: 3000 maps, as parseMaps gives them\n"
    );
    let empty = directory.join("empty.csv");
    std::fs::write(&empty, "").unwrap();
    assert_eq!(
        program.everywhere(&["rows", empty.to_str().unwrap()], Some(&empty)),
        "readRows: 0 rows, as parse gives them\n"
    );
}

/// After 1,000 good rows, more than one read in, a field with a byte after
/// its closing quote: `readRows` gives every row before it, then the error
/// with its row, column, line and byte offset.
#[test]
fn a_streamed_error_comes_after_every_row_before_it() {
    let directory = test_package("errors");
    let program = built(&directory, ".");
    let good = generated(999);
    let bad = format!("{good}1000,\"ok\"x,c,d,\r\n1001,a,b,c,\r\n");
    let file = directory.join("bad.csv");
    std::fs::write(&file, &bad).unwrap();
    let at = good.len() + "1000,\"ok\"".len();
    let line = good.matches('\n').count() + 1;
    assert_eq!(
        program.everywhere(&["errors", file.to_str().unwrap()], Some(&file)),
        format!(
            "readRows: 1000 rows, then error at {at}: row 1001, column 2 (line {line}): `x` after the quote that ends \
             the field: write the field in quotes and double each quote in it, as `\"say \"\"hi\"\"\"`\n"
        )
    );
}

const SCRIPT: &str = "import lsc/csv

fn main[log]() -> null | ParseError:
  text = \"\\u{feff}name;note\\r\\nada;\\\"likes \\\"\\\"engines\\\"\\\"\\\"\\r\\n\\r\\nbob;\\\"two\\nlines\\\"\"
  mut o = csv.options()
  now o.delimiter = \";\"
  rows = csv.parseWith(text, o)!
  _ <= log.out(rows.length())
  for m in csv.parseMapsWith(text, o)!:
    _ <= log.out((m.get(\"name\") ?: \"\") + \": \" + (m.get(\"note\") ?: \"\"))
  now o.line_end = \"\\n\"
  back = csv.writeWith(rows, o)!
  _ <= log.out(back)
  _ <= log.out(csv.parseWith(back, o)! == rows)
  bad = csv.parse(\"a,b\\n\\\"c\\n\")
  if bad is ParseError: _ <= log.out(bad.at.text() + \": \" + bad.message)
  now o.delimiter = \"::\"
  wrong = csv.writeWith(rows, o)
  if wrong is ParseError: _ <= log.out(wrong.message)
  null
";

/// A prod script imports the embedded package by its name, with no
/// manifest, and gets the same answers on both targets.
#[test]
fn a_script_imports_lsc_csv_on_native_and_node() {
    let directory = scratch("script");
    std::fs::write(directory.join("main.lsc"), SCRIPT).unwrap();
    assert_eq!(
        built(&directory, "main.lsc").everywhere(&[], None),
        "3\n\
         ada: likes \"engines\"\n\
         bob: two\nlines\n\
         name;note\n\
         ada;\"likes \"\"engines\"\"\"\n\
         bob;\"two\nlines\"\n\
         \n\
         true\n\
         4: row 2, column 1: the quoted field has no closing quote: end it with `\"`, and double each quote inside \
         it, as `\"say \"\"hi\"\"\"`\n\
         the delimiter \"::\" is not one ASCII character other than a quote, \"\\r\" and \"\\n\": write one, as \",\", \
         \";\" or \"\\t\"\n"
    );
}
