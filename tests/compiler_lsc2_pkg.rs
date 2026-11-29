//! `lsc2 pkg` (lsc2-shipover.md, section 4: `pkg lock`, `--check`, `fetch`
//! and `vendor` for path packages):
//!
//! 1. each case in tests/compiler_lsc2_pkg/: its files, written once, and
//!    its commands, run in order by lsc2. A command marked `aside:` must say
//!    it stands aside (exit status 2). lsc2 refuses no registry command
//!    since the registry port, so no case marks one `refused:`;
//! 2. a case with an `-- expect --` section carries what each unmarked
//!    command printed and its exit status, recorded from the Rust lsc
//!    before it went: lsc2 must print it (the registry port);
//! 3. A past shape: `pkg lock` of a package with absolute path
//!    dependencies and a long line of escapes passes within a CPU limit.
//!
//! Its comparisons with the Rust lsc's `lsc pkg` (the same output, exit
//! status and files for every package.lock here and every unmarked case
//! command) went with the Rust lsc's sources; the
//! `-- expect --` sections are what is left of them.
//!
//! A case is a text file in the form of Go's txtar archives: a comment,
//! then `-- <path> --` and the file's lines, or `-- <path> -> <target> --`
//! for a symbolic link, then `-- commands --` and one command per line,
//! the arguments after `lsc`. Each file ends with a newline. Each command
//! runs in the case's folder, with `LSC_CACHE=cache`, the package cache in
//! that folder, so registry packages (P2) fetch there. The folder holds an
//! empty `.git`, so it is the project root where `lsc fix` logs
//! (.lightscript/fix.log). The `-- expect --` section, after the
//! commands, holds one block for each command not marked `aside:` and
//! not a step, in order: `$ <command>`,
//! then each line it printed, `1> ` for standard output and `2> ` for
//! standard error (`1% ` or `2% ` for a last line with no line break),
//! then `exit <status>`. `LSC2_PKG_RECORD=1` writes, for each case without
//! one, the section lsc2's run gives, to
//! `<target tmp>/compiler-lsc2-pkg/<case>.expect`, to be checked by hand
//! (against lsc's last Rust release, say) and pasted into the case; such a
//! case runs every command, past any difference, and the test names each
//! command that differs.
//!
//! A step is a line of the commands that changes the case's folder between
//! commands, and is neither run nor compared:
//!
//! 1. `copy: <fixture> <path>` copies `<fixture>`, a file or a folder
//!    under tests/compiler_lsc2_pkg/, to `<path>` in the case's folder: each
//!    file over the file of its name there, and the folder's other files
//!    kept. A signed registry's log holds binary tiles, which a txtar file
//!    cannot, so its fixtures are files on disk,
//!    tests/compiler_lsc2_pkg/signed/ (its README says how the Rust lsc made
//!    them), and a case that writes (`lock`, `fetch`, `vendor`, a build)
//!    works on its own copy. A forged log is the files that differ from
//!    the snapshot it was made from, copied over that snapshot.
//! 2. `remove: <path>` removes a file or a folder of the case: a registry
//!    before a newer snapshot takes its place, or the cache, for a client
//!    that has seen nothing yet.
//!
//! Some of what the commands print depends on the time, and is masked
//! (`masked`) before it is compared or recorded: the Unix time of the last
//! check, which an offline build's yank or block names, as `Unix time
//! <N>`; and what `ssh-keygen` says of a signature that does not verify,
//! which differs between its versions, as `<ssh-keygen's words>`.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `f` of each of `items`, on up to 8 threads, and no more than the jobs the host reserved (`shared_lsc2::reserved_jobs`), each holding one of
/// the run's slots while it runs (`shared_lsc2::run_slot`), in the order
/// of `items`.
fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads =
        std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(shared_lsc2::reserved_jobs());
    let f = &f;
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(items.len().div_ceil(threads).max(1))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|item| {
                            let _slot = shared_lsc2::run_slot();
                            f(item)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// What a command printed, and its exit status.
#[derive(Debug, PartialEq)]
struct Printed {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

/// `program` run with `args` in `dir`.
fn printed(program: &Path, dir: &Path, args: &[&str]) -> Printed {
    // `lsc fix`'s log in the project, which .cargo/config.toml turns off
    // for the tests (`LSC_FIX_LOG`): the tool state compares it.
    let output = Command::new(program)
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CACHE", "cache")
        .env_remove("LSC_FIX_LOG")
        .args(args)
        .checked_output();
    Printed {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

/// Where the expected text and lsc2's first differ: the line, and both
/// texts of it.
fn first_difference(want: &str, got: &str) -> String {
    for (i, (w, g)) in want.lines().zip(got.lines()).enumerate() {
        if w != g {
            return format!("line {}:\n  expected: {w}\n  lsc2:     {g}", i + 1);
        }
    }
    format!("the expected text has {} lines, lsc2's {}", want.lines().count(), got.lines().count())
}

/// What the Rust lsc said, and lsc2 says, before `ssh-keygen`'s own words
/// about a signature that does not verify, which differ between its
/// versions.
const UNVERIFIED: &str = "a signature does not verify: ";

/// What an offline build says before the Unix time of the `lock` or
/// `fetch` that recorded a yank or a block.
const CHECKED_AT: &str = "Unix time ";

/// `text` with the digits after each `CHECKED_AT` written `<N>`, and the
/// rest of each line after `UNVERIFIED` written `<ssh-keygen's words>`.
fn masked(text: &str) -> String {
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let (line, end) = line.strip_suffix('\n').map_or((line, ""), |l| (l, "\n"));
        let mut rest = line;
        while let Some(at) = rest.find(CHECKED_AT) {
            let from = at + CHECKED_AT.len();
            let digits = rest[from..].bytes().take_while(u8::is_ascii_digit).count();
            out.push_str(&rest[..from]);
            out.push_str(if digits > 0 { "<N>" } else { "" });
            rest = &rest[from + digits..];
        }
        match rest.find(UNVERIFIED) {
            Some(at) => {
                out.push_str(&rest[..at + UNVERIFIED.len()]);
                out.push_str("<ssh-keygen's words>");
            }
            None => out.push_str(rest),
        }
        out.push_str(end);
    }
    out
}

/// `printed` with its texts `masked`.
fn masked_printed(printed: &Printed) -> Printed {
    Printed { status: printed.status, stdout: masked(&printed.stdout), stderr: masked(&printed.stderr) }
}

/// How `got` differs from `want`, what a case's `-- expect --` records, or
/// nothing where they match, once both are `masked`.
fn difference(want: &Printed, got: &Printed) -> Option<String> {
    let (want, got) = (&masked_printed(want), &masked_printed(got));
    if want.stdout != got.stdout {
        return Some(format!("standard output differs at {}", first_difference(&want.stdout, &got.stdout)));
    }
    if want.stderr != got.stderr {
        return Some(format!("standard error differs at {}", first_difference(&want.stderr, &got.stderr)));
    }
    (want.status != got.status)
        .then(|| format!("expected exit {:?}, lsc2 exits with {:?}", want.status, got.status))
}

/// The CPU time one `pkg lock` of `absolute_path_dependencies_*` may take.
/// lsc2 takes well under a second; before its fix it took minutes.
const LOCK_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// `program` run with `args` in `dir` under `LOCK_LIMIT` of CPU time.
fn printed_within(program: &Path, dir: &Path, args: &[&str]) -> Printed {
    let mut command = Command::new(program);
    command.current_dir(dir).env("LSC_DIAGNOSTICS_LOG", "off").env_remove("LSC_FIX_LOG").args(args);
    let output = shared_lsc2::cpu_limit::run(&mut command, LOCK_LIMIT)
        .unwrap_or_else(|error| panic!("{} {}: {error}", program.display(), args.join(" ")));
    Printed {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

/// A past shape: a package outside the repository whose package.lsc names
/// its path dependencies by absolute path, as tests/ot_lsc_common/ writes
/// lib/ot's test programs, with a line that holds a long string of escapes,
/// as their vectors do. lsc2's lexer walked such a string from its start at
/// each escape, so `pkg lock` spun for hours on the 820 kB lines of
/// tests/ot_lsc_node.rs. Now `pkg lock` and `pkg lock --check` pass within
/// `LOCK_LIMIT`.
#[test]
fn absolute_path_dependencies_and_a_long_line_of_escapes_lock_in_time() {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-pkg")
        .join(format!("absolute-{}", std::process::id()));
    let manifest = format!(
        "Package(\n  name: \"lsc/ot_tests\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"ot\", path: \"{}\"), Dep(name: \"json\", path: \"{}\")]\n)\n",
        root().join("lib/ot").display(),
        root().join("lib/json").display()
    );
    // 490 kB on one line, with 110,000 escapes.
    let escaped = r#"{\n  \"clients\": [\"a\", \"b\"],\n  \"n\": 1\n},"#.repeat(10_000);
    let source = format!("fn main[log]():\n  text = \"{escaped}\"\n  _ <= log.out(text.length().text())\n");
    let dir = scratch.join("lsc2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("package.lsc"), &manifest).unwrap();
    std::fs::write(dir.join("main.lsc"), &source).unwrap();
    for args in [&["pkg", "lock", "."][..], &["pkg", "lock", "--check", "."]] {
        let got = printed_within(lsc2(), &dir, args);
        assert_eq!(got.status, Some(0), "lsc2 {}: {got:?}", args.join(" "));
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// One entry of a case: a file and its text, or a link and its target.
enum Entry {
    File(String, String),
    Link(String, String),
}

/// A case of tests/compiler_lsc2_pkg/: its entries, its commands, and what
/// each command prints, where the case carries it (`-- expect --`).
struct Case {
    name: String,
    entries: Vec<Entry>,
    commands: Vec<String>,
    expect: Option<Vec<Printed>>,
}

fn parse_case(name: &str, text: &str) -> Case {
    let mut entries: Vec<Entry> = Vec::new();
    let mut commands: Vec<String> = Vec::new();
    let mut current: Option<(String, String)> = None;
    let mut in_commands = false;
    let mut expect_lines: Option<Vec<String>> = None;
    for line in text.lines() {
        if let Some(lines) = expect_lines.as_mut() {
            lines.push(line.to_string());
            continue;
        }
        let header = line.strip_prefix("-- ").and_then(|l| l.strip_suffix(" --"));
        if let Some(header) = header {
            if let Some((path, body)) = current.take() {
                entries.push(Entry::File(path, body));
            }
            if header == "commands" {
                in_commands = true;
            } else if header == "expect" {
                assert!(in_commands, "{name}: `-- expect --` before `-- commands --`");
                expect_lines = Some(Vec::new());
            } else if let Some((path, target)) = header.split_once(" -> ") {
                entries.push(Entry::Link(path.to_string(), target.to_string()));
            } else {
                current = Some((header.to_string(), String::new()));
            }
            continue;
        }
        if in_commands {
            if !line.trim().is_empty() {
                commands.push(line.to_string());
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some((path, body)) = current.take() {
        entries.push(Entry::File(path, body));
    }
    assert!(in_commands && !commands.is_empty(), "{name}: no `-- commands --`");
    let both: Vec<String> = commands.iter().filter(|c| compared(c)).cloned().collect();
    let expect = expect_lines.map(|lines| parse_expect(name, &both, &lines));
    Case { name: name.to_string(), entries, commands, expect }
}

/// The marks a line of a case's commands may start with: `aside:` for a
/// command whose answer the test knows, and the steps.
const MARKS: [&str; 3] = ["aside", "copy", "remove"];

/// The mark of `command`, if any, and the rest of its line.
fn marked(command: &str) -> (&str, &str) {
    match command.split_once(": ") {
        Some((mark, line)) if MARKS.contains(&mark) => (mark, line),
        _ => ("", command),
    }
}

/// Whether `command` has a block in a case's `-- expect --`: one not
/// marked `aside:`, and not a step.
fn compared(command: &str) -> bool {
    marked(command).0.is_empty()
}

/// The `-- expect --` section of case `name`: one block for each of
/// `commands`, the compared ones, in order.
fn parse_expect(name: &str, commands: &[String], lines: &[String]) -> Vec<Printed> {
    let mut out: Vec<Printed> = Vec::new();
    let mut at = 0;
    for command in commands {
        while lines.get(at).is_some_and(|l| l.trim().is_empty()) {
            at += 1;
        }
        let head = lines.get(at).map(String::as_str);
        assert_eq!(head, Some(format!("$ {command}").as_str()), "{name}: `-- expect --` line {}", at + 1);
        at += 1;
        let (mut stdout, mut stderr) = (String::new(), String::new());
        loop {
            let line = lines.get(at).unwrap_or_else(|| panic!("{name}: `$ {command}` has no `exit` line"));
            at += 1;
            if let Some(status) = line.strip_prefix("exit ") {
                let status = if status == "signal" { None } else { Some(status.parse().unwrap()) };
                out.push(Printed { status, stdout, stderr });
                break;
            }
            let (stream, text, ended) = match line.get(..3) {
                Some("1> ") => (&mut stdout, &line[3..], true),
                Some("2> ") => (&mut stderr, &line[3..], true),
                Some("1% ") => (&mut stdout, &line[3..], false),
                Some("2% ") => (&mut stderr, &line[3..], false),
                _ => panic!("{name}: `-- expect --` line {at}: {line:?}"),
            };
            stream.push_str(text);
            if ended {
                stream.push('\n');
            }
        }
    }
    assert!(
        lines[at..].iter().all(|l| l.trim().is_empty()),
        "{name}: `-- expect --` has more blocks than commands"
    );
    out
}

/// `printed` as an `-- expect --` block for `command`.
fn expect_block(command: &str, printed: &Printed) -> String {
    let mut out = format!("$ {command}\n");
    for (mark, text) in [("1", &printed.stdout), ("2", &printed.stderr)] {
        let mut rest = text.as_str();
        while !rest.is_empty() {
            match rest.split_once('\n') {
                Some((line, after)) => {
                    out.push_str(&format!("{mark}> {line}\n"));
                    rest = after;
                }
                None => {
                    out.push_str(&format!("{mark}% {rest}\n"));
                    rest = "";
                }
            }
        }
    }
    match printed.status {
        Some(status) => out.push_str(&format!("exit {status}\n")),
        None => out.push_str("exit signal\n"),
    }
    out
}

fn cases() -> Vec<Case> {
    let dir = root().join("tests/compiler_lsc2_pkg");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".txt"))
        .collect();
    names.sort();
    assert!(names.len() >= 10, "{names:?}");
    names.iter().map(|n| parse_case(n, &std::fs::read_to_string(dir.join(n)).unwrap())).collect()
}

/// A fresh copy of `case`'s entries in `dir`.
fn write_case(case: &Case, dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    // The case's folder holds `.git`, so it is the project root where
    // `lsc fix` writes its log (.lightscript/fix.log), never the checkout.
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for entry in &case.entries {
        let (Entry::File(path, _) | Entry::Link(path, _)) = entry;
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        match entry {
            Entry::File(_, text) => std::fs::write(&path, text).unwrap(),
            Entry::Link(_, target) => std::os::unix::fs::symlink(target, &path).unwrap(),
        }
    }
}

/// The folder of the fixtures that `copy:` steps name.
fn fixtures() -> PathBuf {
    root().join("tests/compiler_lsc2_pkg")
}

/// `path`, a step's path in a case's folder: relative, and never above it.
fn step_path(case: &Case, path: &str) -> PathBuf {
    let ok =
        !path.is_empty() && !path.starts_with('/') && path.split('/').all(|p| p != ".." && !p.is_empty());
    assert!(ok, "{}: `{path}` is not a path inside the case", case.name);
    PathBuf::from(path)
}

/// A copy of the file or folder `from` at `to`: each file over the file of
/// its name there, if any, and the other files there kept.
fn copy_over(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for item in std::fs::read_dir(from).unwrap() {
            let item = item.unwrap();
            copy_over(&item.path(), &to.join(item.file_name()));
        }
    } else {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, to).unwrap_or_else(|e| panic!("copy {}: {e}", from.display()));
    }
}

/// `path` gone, whether a file, a folder or nothing.
fn remove(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path).unwrap(),
        Ok(_) => std::fs::remove_file(path).unwrap(),
        Err(_) => {}
    }
}

/// Runs the step `mark` with its words `line` in `dir`, a copy of `case`.
fn run_step(case: &Case, dir: &Path, mark: &str, line: &str) {
    let words: Vec<&str> = line.split_whitespace().collect();
    match (mark, words.as_slice()) {
        ("copy", [from, to]) => {
            let from = fixtures().join(step_path(case, from));
            assert!(from.exists(), "{}: `copy: {line}`: no fixture {}", case.name, from.display());
            copy_over(&from, &dir.join(step_path(case, to)));
        }
        ("remove", [path]) => remove(&dir.join(step_path(case, path))),
        _ => panic!("{}: `{mark}: {line}` is not a step", case.name),
    }
}

/// The first command of `case` where lsc2 does not do what the case says,
/// or nothing: a marked command must stand aside as marked,
/// and an unmarked one must print what the case's `-- expect --` block for
/// it records, where the case has that section. Unmarked commands of a
/// case without one run for the files they leave, and nothing checks what
/// they print. A case being recorded (`LSC2_PKG_RECORD`) runs on past a
/// difference, and gives each command's.
fn run_case(case: &Case, lsc2: &Path) -> Option<String> {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiler-lsc2-pkg").join(format!(
        "{}-{}",
        case.name.trim_end_matches(".txt"),
        std::process::id()
    ));
    let got_dir = scratch.join("lsc2");
    write_case(case, &got_dir);
    let recording = case.expect.is_none() && std::env::var_os("LSC2_PKG_RECORD").is_some();
    let mut found: Vec<String> = Vec::new();
    let mut recorded = String::new();
    let mut compared_count = 0;
    for command in &case.commands {
        let (mark, line) = marked(command);
        if mark == "copy" || mark == "remove" {
            run_step(case, &got_dir, mark, line);
            continue;
        }
        let args: Vec<&str> = line.split_whitespace().collect();
        let got = printed(lsc2, &got_dir, &args);
        let expected = case.expect.as_ref().and_then(|e| e.get(compared_count));
        if compared(command) {
            compared_count += 1;
        }
        let differs = match mark {
            "aside" => {
                (got.status != Some(2) || !got.stdout.contains(": stands aside: ") || !got.stderr.is_empty())
                    .then(|| format!("lsc2 does not stand aside: {got:?}"))
            }
            _ => {
                recorded.push_str(&expect_block(command, &masked_printed(&got)));
                // What the case carries, recorded from the Rust lsc before
                // it went: lsc2 must still print it.
                expected.and_then(|expected| {
                    let d = difference(expected, &got)?;
                    Some(format!("against the case's `-- expect --`: {d}"))
                })
            }
        };
        if let Some(d) = differs {
            found.push(format!("{}: `{line}`: {d}", case.name));
            if !recording {
                break;
            }
        }
    }
    if recording {
        let file = scratch.with_file_name(format!("{}.expect", case.name.trim_end_matches(".txt")));
        std::fs::write(&file, format!("-- expect --\n{recorded}")).unwrap();
        eprintln!("{}: recorded {}", case.name, file.display());
    }
    if !found.is_empty() {
        return Some(found.join("\n"));
    }
    let _ = std::fs::remove_dir_all(&scratch);
    None
}

/// Each case's marked commands stand aside as marked, and
/// its unmarked ones print what its `-- expect --` section records.
#[test]
fn lsc2_pkg_stands_aside_and_prints_as_each_case_marks() {
    let cases = cases();
    let lsc2 = lsc2();
    let failures: Vec<String> =
        in_parallel(&cases, |case| run_case(case, lsc2)).into_iter().flatten().collect();
    let commands: usize = cases.iter().map(|c| c.commands.len()).sum();
    eprintln!("{} cases, {commands} commands; {} cases fail", cases.len(), failures.len());
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
