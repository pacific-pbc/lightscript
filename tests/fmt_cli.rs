//! Command behavior, including parse-before-write and the check report.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Source(PathBuf);

impl Source {
    fn new(name: &str, text: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fmt-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}-{name}.lsc", std::process::id()));
        std::fs::write(&path, text).unwrap();
        Self(path)
    }

    fn run(&self, flags: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path()).arg("fmt").args(flags).arg(&self.0).output().unwrap()
    }

    fn read(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap()
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).unwrap();
    }
}

/// The first line that differs in `fn main[log](){ print( 1 ) }`, as
/// `lsc fmt --check` says it.
const MESSY_FIRST: &str = "line 1 is `fn main[log](){ print( 1 ) }` where lsc fmt writes `fn main[log]():`";

#[test]
fn print_check_and_write_have_distinct_effects() {
    let original = "fn main[log](){ print( 1 ) }\n";
    let source = Source::new("modes", original);
    let formatted = "fn main[log]():\n  print(1)\n";
    let print = source.run(&[]);
    assert!(print.status.success());
    assert_eq!(String::from_utf8(print.stdout).unwrap(), formatted);
    assert!(print.stderr.is_empty());
    assert_eq!(source.read(), original);

    let check = source.run(&["--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(check.stdout.is_empty());
    assert_eq!(String::from_utf8(check.stderr).unwrap(), not_formatted(&source.0, MESSY_FIRST));
    assert_eq!(source.read(), original);

    let write = source.run(&["--write"]);
    assert!(write.status.success());
    assert!(write.stdout.is_empty() && write.stderr.is_empty());
    assert_eq!(source.read(), formatted);
    let check = source.run(&["--check"]);
    assert!(check.status.success());
    assert!(check.stdout.is_empty() && check.stderr.is_empty());
    assert!(source.run(&["--write"]).status.success());
    assert_eq!(source.read(), formatted);
}

/// One file and several files report an unformatted file with the same line,
/// so a check that fails is never silent.
#[test]
fn check_names_each_unformatted_file() {
    let messy = Source::new("check-messy", "fn main[log](){ print( 1 ) }\n");
    let clean = Source::new("check-clean", "fn main[log]():\n  print(1)\n");
    let check = |sources: &[&Source]| {
        let paths = sources.iter().map(|source| &source.0);
        Command::new(lsc_test_compiler::path()).args(["fmt", "--check"]).args(paths).output().unwrap()
    };
    let line = not_formatted(&messy.0, MESSY_FIRST);

    let one = check(&[&messy]);
    assert_eq!(one.status.code(), Some(1));
    assert!(one.stdout.is_empty());
    assert_eq!(String::from_utf8(one.stderr).unwrap(), line);

    let two = check(&[&messy, &clean]);
    assert_eq!(two.status.code(), Some(1));
    assert!(two.stdout.is_empty());
    assert_eq!(String::from_utf8(two.stderr).unwrap(), line);
}

/// What `lsc fmt --check` writes for a file that is not formatted: the line
/// tools match (tests/fmt_repo.rs, the CI service's fmt gate,
/// the lsc-check tool), then, indented, the first difference and the command
/// that fixes it, so an agent's next turn runs it.
fn not_formatted(path: &std::path::Path, difference: &str) -> String {
    let shown = path.display();
    let word = shell_word(&path.to_string_lossy());
    format!("{shown}: not formatted\n  {difference}; to format it in place: lsc fmt --write {word}\n")
}

/// `path` as one shell word, as lsc's `shellWord` (compiler/lsc/
/// node_tools.lsc) writes it: as it is when every byte is plain, else in
/// single quotes.
fn shell_word(path: &str) -> String {
    let plain =
        !path.is_empty() && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-+@%,:".contains(&b));
    if plain { path.to_string() } else { format!("'{}'", path.replace('\'', "'\\''")) }
}

/// Runs the command a report suggests, from `dir`, with the lsc under test
/// for `lsc`, through the shell, as an agent pastes it.
fn run_suggested(report: &str, dir: &std::path::Path) -> Output {
    let command =
        report.split("; to format it in place: lsc ").nth(1).expect("the report names a command").trim_end();
    Command::new("sh")
        .arg("-c")
        .arg(format!("\"$LSC\" {command}"))
        .env("LSC", lsc_test_compiler::path())
        .current_dir(dir)
        .output()
        .unwrap()
}

/// A path the shell must quote (a space and an apostrophe in its folder),
/// and a file whose name starts with `-`: the report's command, pasted into
/// a shell from where the check ran, formats the file.
#[test]
fn the_suggested_command_works_for_a_quoted_path_and_a_dash_name() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-cli-{}/it's here", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let quoted = dir.join("quoted.lsc");
    std::fs::write(&quoted, "fn main[log](){ print( 1 ) }\n").unwrap();
    let check =
        Command::new(lsc_test_compiler::path()).args(["fmt", "--check"]).arg(&quoted).output().unwrap();
    let report = String::from_utf8(check.stderr).unwrap();
    assert_eq!(report, not_formatted(&quoted, MESSY_FIRST));
    assert!(report.contains("lsc fmt --write '"), "{report}");
    assert!(run_suggested(&report, &dir).status.success(), "{report}");
    assert_eq!(std::fs::read_to_string(&quoted).unwrap(), "fn main[log]():\n  print(1)\n");

    std::fs::write(dir.join("-draft.lsc"), "fn main[log](){ print( 1 ) }\n").unwrap();
    let check = Command::new(lsc_test_compiler::path())
        .args(["fmt", "--check", "./-draft.lsc"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let report = String::from_utf8(check.stderr).unwrap();
    assert!(report.ends_with("; to format it in place: lsc fmt --write ./-draft.lsc\n"), "{report}");
    let ran = run_suggested(&report, &dir);
    assert!(ran.status.success(), "{report}{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("-draft.lsc")).unwrap(), "fn main[log]():\n  print(1)\n");
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

/// `--check` names the first line that differs, as written and as
/// `lsc fmt` writes it: a line in the middle, a long line cut to a window
/// around its difference, and a file whose only difference is how many LF
/// or CRLF line endings it ends with (none, or more than one).
#[test]
fn check_shows_the_first_differing_line_and_the_fix() {
    let long_text = format!("fn main():\n  x = \"{}\"+\"b\"\n", "a".repeat(50));
    let long_difference =
        format!("line 2 is `…{a}\"+\"b\"` where lsc fmt writes `…{a}\" + \"b\"`", a = "a".repeat(29));
    let cases: [(&str, &str, &str); 7] = [
        (
            "middle",
            "fn main[log]():\n  x = 1\n  print(x+1)\n",
            "line 3 is `  print(x+1)` where lsc fmt writes `  print(x + 1)`",
        ),
        ("long", &long_text, &long_difference),
        ("no-newline", "fn main[log]():\n  print(1)", "the file must end in exactly one newline"),
        ("blank-tail", "fn main[log]():\n  print(1)\n\n\n", "the file must end in exactly one newline"),
        ("crlf-two", "fn main[log]():\r\n  print(1)\r\n\r\n", "the file must end in exactly one newline"),
        ("crlf-none", "fn main[log]():\r\n  print(1)", "the file must end in exactly one newline"),
        // One final LF that lsc fmt writes as CRLF is that line's
        // difference, not the count of endings.
        ("crlf-last-lf", "fn main():\r\n  pass\n", "line 2 is `  pass` where lsc fmt writes `  pass\\r`"),
    ];
    for (name, text, difference) in cases {
        let source = Source::new(name, text);
        let check = source.run(&["--check"]);
        assert_eq!(check.status.code(), Some(1), "{name}");
        assert!(check.stdout.is_empty(), "{name}");
        assert_eq!(String::from_utf8(check.stderr).unwrap(), not_formatted(&source.0, difference), "{name}");
        assert_eq!(source.read(), text, "{name}");
        // The command the report names formats the file.
        assert!(source.run(&["--write"]).status.success(), "{name}");
        assert!(source.run(&["--check"]).status.success(), "{name}");
    }
}

/// `--check` names every place the file differs from what `lsc fmt` writes,
/// each on a line indented under the first (Dec 2 2026: one push per
/// misformatted place), the first place's own text as
/// it was; past 20 places it says how many more there are, and the command
/// the report names formats them all. A join of two lines into one (here a
/// list written over two lines) shifts every later line, and names one place.
#[test]
fn check_names_every_place_the_file_differs() {
    let messy = "fn main[log]():\n  x=1\n  y = 2\n  z = [1,\n    2]\n  w = 3\n  print(x+y)\n";
    let source = Source::new("places", messy);
    let check = source.run(&["--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(check.stdout.is_empty());
    let fix = format!("; to format it in place: lsc fmt --write {}", shell_word(&source.0.to_string_lossy()));
    let report = String::from_utf8(check.stderr).unwrap();
    let expected = [
        format!("{}: not formatted", source.0.display()),
        format!("  line 2 is `  x=1` where lsc fmt writes `  x = 1`{fix}"),
        "  line 4 is `  z = [1,` where lsc fmt writes `  z = [1, 2]` (lines 4-5 become 1 line)".to_string(),
        "  line 7 is `  print(x+y)` where lsc fmt writes `  print(x + y)`".to_string(),
    ];
    assert_eq!(report, format!("{}\n", expected.join("\n")));
    assert_eq!(source.read(), messy);
    // The command the report names formats the file, all its places.
    assert!(source.run(&["--write"]).status.success());
    assert!(source.run(&["--check"]).status.success());
    let tidy = "fn main[log]():\n  x = 1\n  y = 2\n  z = [1, 2]\n  w = 3\n  print(x + y)\n";
    assert_eq!(source.read(), tidy);

    // 25 places: the first, 19 more, and a line that counts the other 5.
    let lines = |tidy: bool| -> String {
        let mut text = String::from("fn main[log]():\n");
        for i in 0..25 {
            text += &format!("  x{i}{}\n  y{i} = 1\n", if tidy { " = 1" } else { "=1" });
        }
        text
    };
    let many = Source::new("many-places", &lines(false));
    let check = many.run(&["--check"]);
    assert_eq!(check.status.code(), Some(1));
    let report = String::from_utf8(check.stderr).unwrap();
    let said: Vec<&str> = report.lines().collect();
    assert_eq!(said.len(), 22, "{report}");
    let word = shell_word(&many.0.to_string_lossy());
    let first = "  line 2 is `  x0=1` where lsc fmt writes `  x0 = 1`";
    assert_eq!(said[1], format!("{first}; to format it in place: lsc fmt --write {word}"));
    assert_eq!(said[20], "  line 40 is `  x19=1` where lsc fmt writes `  x19 = 1`");
    assert_eq!(said[21], format!("  and 5 more places; lsc fmt --write {word} fixes them all"));
    assert!(many.run(&["--write"]).status.success());
    assert_eq!(many.read(), lines(true));
    assert!(many.run(&["--check"]).status.success());
}

/// `--check` and `--write` format many files at once, in up to 16 tasks
/// (compiler/lsc/fmt_tool.lsc, `parallelMap`); each line still comes in
/// the files' order, each file gets its own result, a file that doesn't
/// parse stays as it was, and one that can't be read is its own error line
/// and stays as it was (tooling sprint, Nov 15 2026). Each
/// file's text is its own, and the kinds repeat every 4 files over 37, so
/// no run of 3 files that a task takes is like another.
#[test]
fn many_files_keep_their_order_and_their_own_results() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fmt-cli-many");
    std::fs::create_dir_all(&dir).unwrap();
    let kind = |i: usize| i % 4;
    let original = |i: usize| -> Vec<u8> {
        match kind(i) {
            0 => format!("fn main[log](){{ print( {i} ) }}\n").into_bytes(),
            1 => format!("fn main[log]():\n  print({i})\n").into_bytes(),
            2 => format!("// {i}\nfn main( {{\n").into_bytes(),
            _ => [format!("fn main[log](){{ print( {i} ) }} // ").into_bytes(), vec![0xff, b'\n']].concat(),
        }
    };
    let paths: Vec<PathBuf> = (0..37)
        .map(|i| {
            let path = dir.join(format!("{}-many-{i:02}.lsc", std::process::id()));
            std::fs::write(&path, original(i)).unwrap();
            path
        })
        .collect();
    let run = |flag: &str| {
        Command::new(lsc_test_compiler::path()).args(["fmt", flag]).args(&paths).output().unwrap()
    };

    let check = run("--check");
    assert_eq!(check.status.code(), Some(1));
    let stderr = String::from_utf8(check.stderr).unwrap();
    let mut named = Vec::new();
    for line in stderr.lines() {
        // The indented line under each `not formatted` one names its
        // file in its command; it is checked below, after its file's line.
        if line.starts_with(' ') {
            continue;
        }
        let at = paths.iter().position(|path| line.contains(&*path.to_string_lossy()));
        let Some(at) = at else { continue };
        let shown = paths[at].display();
        let wanted = match kind(at) {
            0 => line == format!("{shown}: not formatted"),
            2 => line.starts_with(&format!("{shown}:2:")) && line.contains(": error: "),
            3 => line == format!("error: cannot read {shown}: stream did not contain valid UTF-8"),
            _ => false,
        };
        assert!(wanted, "file {at}: {line}");
        named.push(at);
    }
    let expected: Vec<usize> = (0..37).filter(|&i| kind(i) != 1).collect();
    assert_eq!(named, expected, "{stderr}");
    // Each unformatted file's line has its own hint right under it.
    for i in (0..37).filter(|&i| kind(i) == 0) {
        let difference =
            format!("line 1 is `fn main[log](){{ print( {i} ) }}` where lsc fmt writes `fn main[log]():`");
        assert!(stderr.contains(&not_formatted(&paths[i], &difference)), "file {i}: {stderr}");
    }

    let write = run("--write");
    assert_eq!(write.status.code(), Some(1));
    for (i, path) in paths.iter().enumerate() {
        let wanted =
            if kind(i) == 0 { format!("fn main[log]():\n  print({i})\n").into_bytes() } else { original(i) };
        assert_eq!(std::fs::read(path).unwrap(), wanted, "file {i}");
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn parse_errors_and_invalid_options_do_not_write() {
    let original = "fn main( {\n";
    let source = Source::new("invalid", original);
    for flags in [&[][..], &["--check"][..], &["--write"][..], &["--write", "--check"][..]] {
        let out = source.run(flags);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
        assert_eq!(source.read(), original);
    }
}

/// A `#` comment after a `~` group's opener reads as a `//` one does, and
/// `lsc fmt` keeps it.
#[test]
fn a_hash_comment_after_a_group_opener() {
    let formatted = "fn area(w: int, h: int) -> int:\n  w * h\n\nfn main[log]():\n  x = area~  # the width, then the height\n    3\n    4\n  print(x)\n";
    let source = Source::new("group-hash", formatted);
    let print = source.run(&[]);
    assert!(print.status.success(), "{}", String::from_utf8_lossy(&print.stderr));
    assert_eq!(String::from_utf8(print.stdout).unwrap(), formatted);
}

/// A `###` line with white space after it that `lsc fmt` trims, such as
/// U+00A0, is a block comment's line from the start, so formatting never
/// turns a line comment into a block: the block holds
/// `print(1)` before and after `lsc fmt`, and a second run changes nothing.
#[test]
fn a_block_line_is_one_before_and_after_fmt() {
    let source = Source::new("nbsp", "fn main[log]():\n  ###\u{a0}\n  print(1)\n  ###\n  print(2)\n");
    let first = source.run(&[]);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let text = String::from_utf8(first.stdout).unwrap();
    assert_eq!(text, "fn main[log]():\n  ###\n  print(1)\n  ###\n  print(2)\n");
    let again = Source::new("nbsp-again", &text);
    let second = again.run(&[]);
    assert_eq!(String::from_utf8(second.stdout).unwrap(), text);
}
