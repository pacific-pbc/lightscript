//! Script mode (an earlier change): a `#!` header on line 1, and the `lsc run`
//! build cache, so a `.lsc` file runs directly with no shell launcher.

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The scripts here print, which only a dev build takes.
const HEADER: &str = "#!/usr/bin/env -S lsc run --dev";

/// Evaluates a jq expression against embedded `lsc/jsonpath` (lsc-embed-stdlib)
/// and prints the result's text, or exits 3 on a query error.
const JSONPATH_PROGRAM: &str = r#"import lsc/jsonpath
fn main[log]() -> int in 0..255:
  r = jsonpath.jqRun("{\"a\": 7}", ".a / 2", jsonpath.jqOptions())
  if r is jsonpath.QueryError: return 3
  print(r.text)
  0
"#;

/// Prints each argument on its own line, then copies standard input to
/// standard output. With no arguments it returns an error, which prints on
/// standard error and exits 1; else it exits 7.
const ECHO: &str = "error struct Refused:
  message: str

fn main[args, stdio]() -> int in 0..255 | Refused:
  list = args.list()
  if list.length() == 0: return Refused(message: \"no arguments\")
  for a in list:
    _ <= stdio.output.write((a + \"\\n\").bytes())
  while chunk <:= stdio.input.read(max: 4096):
    if chunk:
      | is IoError: return 2
      | else: _ <= stdio.output.write(chunk)
  7
";

/// A fresh directory with its own cache home.
fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("script-mode").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cache_home(dir: &Path) -> PathBuf {
    dir.join("cache")
}

fn run_dir(dir: &Path) -> PathBuf {
    cache_home(dir).join("lsc").join("run")
}

/// Writes an executable script: the header, then `body`.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("{HEADER}\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// `lsc` on `PATH` for `/usr/bin/env`, a private cache home, the cache log
/// on, and the diagnostics log off.
fn environment(command: &mut Command, dir: &Path) {
    let bin = Path::new(lsc_test_compiler::path()).parent().unwrap().to_path_buf();
    let mut path = std::ffi::OsString::from(bin);
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    command
        .env("PATH", path)
        .env("XDG_CACHE_HOME", cache_home(dir))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .current_dir(dir);
}

/// Runs `step` again while it fails with ETXTBSY, up to 50 times 20 ms apart.
/// On Linux, an exec of a script just written fails that way while a child
/// that another test thread forked still holds the writing descriptor, until
/// that child's own exec closes it. A write to a temporary name and a rename
/// would not help: the descriptor is on the inode, which the rename keeps.
/// (A cached program that has just run can be busy too, and for longer: on
/// Linux 6.17 and later its binary can stay denied for writing after its
/// parent reaped it. The tests here change such a program by a
/// rename instead, so nothing retries for that.)
///
/// macOS has no such errors.
fn retry_busy<T>(what: &Path, mut step: impl FnMut() -> std::io::Result<T>) -> T {
    for _ in 0..50 {
        match step() {
            Ok(value) => return value,
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) => panic!("{}: {error}", what.display()),
        }
    }
    panic!("{} stayed busy", what.display());
}

/// Runs `command`, which starts `program`, to completion.
fn run_to_end(program: &Path, command: &mut Command) -> Output {
    retry_busy(program, || command.output())
}

/// Runs `program` with `args` and `input` on standard input.
fn execute(dir: &Path, program: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    environment(&mut command, dir);
    let mut child = retry_busy(program, || command.spawn());
    child_stdin::feed(&mut child.stdin.take().unwrap(), input);
    child.wait_with_output().unwrap()
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.args(args);
    environment(&mut command, dir);
    command.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The cached programs: each file in a folder named by a 64-digit hex key,
/// `<key>/<name>` (compiler/lsc2/run.lsc, `runEntryPath`).
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(run_dir(dir)).unwrap() {
        let folder = entry.unwrap().path();
        if folder.file_name().unwrap().len() != 64 || !folder.is_dir() {
            continue;
        }
        found.extend(std::fs::read_dir(&folder).unwrap().map(|program| program.unwrap().path()));
    }
    found.sort();
    found
}

/// The meta file of the cached program `program` (`entries`): `<key>.meta`,
/// beside its key's folder.
fn meta_of(program: &Path) -> PathBuf {
    let mut meta = program.parent().unwrap().as_os_str().to_owned();
    meta.push(".meta");
    PathBuf::from(meta)
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_shebang_script_runs_directly_with_its_arguments_input_and_exit_status() {
    let dir = workspace("direct");
    let path = script(&dir, "echo.lsc", ECHO);
    // Every argument reaches the program unchanged: `--`, flags of `lsc run`,
    // and names of `.lsc` files included.
    let args = ["two words", "--", "--target", "node", "--dep", "x.lsc", "."];
    let output = execute(&dir, &path, &args, b"from stdin\n");
    assert_eq!(output.status.code(), Some(7), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "two words\n--\n--target\nnode\n--dep\nx.lsc\n.\nfrom stdin\n");
    assert_eq!(text(&output.stderr), "lsc run: cache miss\n");
    // The program's standard error and exit status pass through too.
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    // L3.3: the report ends with the error's trace, which names the script
    // from its own folder.
    let report = "lsc run: cache hit\nRefused: no arguments\n  at main (echo.lsc:7)\n".to_string();
    assert_eq!(text(&output.stderr), report);
    // A script without the `.lsc` extension, as an installed tool is named.
    let tool = script(&dir, "echo-tool", ECHO);
    let output = execute(&dir, &tool, &["a"], b"");
    assert_eq!(output.status.code(), Some(7), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "a\n");
    // `lsc run <script>` behaves as running the script.
    let output = lsc(&dir, &["run", "--dev", "echo.lsc", "--", "b"]);
    assert_eq!(output.status.code(), Some(7), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "--\nb\n");
}

#[test]
fn the_second_run_is_a_cache_hit_and_a_changed_source_rebuilds() {
    let dir = workspace("hit");
    let path = script(&dir, "hello.lsc", "fn main[log](): print(\"one\")\n");
    let first = execute(&dir, &path, &[], b"");
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert_eq!(text(&first.stdout), "one\n");
    assert_eq!(text(&first.stderr), "lsc run: cache miss\n");
    let second = execute(&dir, &path, &[], b"");
    assert_eq!(text(&second.stdout), "one\n");
    assert_eq!(text(&second.stderr), "lsc run: cache hit\n");
    assert_eq!(entries(&dir).len(), 1);
    // A hit runs even when the C compiler is gone: it compiles nothing. The
    // key holds each file's name from the program's folder (this script
    // names no `callerLocation` and is no test build), so this run, which
    // names the script as the kernel did, takes the same entry.
    let mut command = Command::new(lsc_test_compiler::path());
    command.args(["run", "--dev"]).arg(&path);
    environment(&mut command, &dir);
    let output = command.env("PATH", "/nonexistent").output().unwrap();
    assert_eq!(text(&output.stdout), "one\n", "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "lsc run: cache hit\n");

    script(&dir, "hello.lsc", "fn main[log](): print(\"two\")\n");
    let changed = execute(&dir, &path, &[], b"");
    assert_eq!(text(&changed.stdout), "two\n");
    assert_eq!(text(&changed.stderr), "lsc run: cache miss\n");
    let again = execute(&dir, &path, &[], b"");
    assert_eq!(text(&again.stdout), "two\n");
    assert_eq!(text(&again.stderr), "lsc run: cache hit\n");
    assert_eq!(entries(&dir).len(), 2);
}

#[test]
fn the_cache_directory_and_its_entries_are_private() {
    let dir = workspace("private");
    let path = script(&dir, "hello.lsc", "fn main[log](): print(1)\n");
    assert!(execute(&dir, &path, &[], b"").status.success());
    assert_eq!(mode(&run_dir(&dir)), 0o700);
    assert_eq!(mode(run_dir(&dir).parent().unwrap()), 0o700);
    let [program] = &entries(&dir)[..] else { panic!("one entry") };
    assert_eq!(mode(program), 0o700);
    // A wider mode is corrected on the next run.
    std::fs::set_permissions(run_dir(&dir), std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stderr), "lsc run: cache hit\n");
    assert_eq!(mode(&run_dir(&dir)), 0o700);
}

#[test]
fn a_symlinked_cache_directory_is_not_used() {
    let dir = workspace("symlink");
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(run_dir(&dir).parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, run_dir(&dir)).unwrap();
    let path = script(&dir, "hello.lsc", "fn main[log](): print(1)\n");
    let output = execute(&dir, &path, &[], b"");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "1\n");
    let stderr = text(&output.stderr);
    assert!(stderr.starts_with("lsc run: building without the cache: "), "{stderr}");
    assert!(stderr.contains("not a directory owned by this user"), "{stderr}");
    assert!(std::fs::read_dir(&elsewhere).unwrap().next().is_none(), "nothing is written through the link");
}

#[test]
fn a_corrupt_or_partial_entry_rebuilds() {
    let dir = workspace("corrupt");
    let path = script(&dir, "hello.lsc", "fn main[log](): print(\"whole\")\n");
    assert!(execute(&dir, &path, &[], b"").status.success());
    let [program] = &entries(&dir)[..] else { panic!("one entry") };
    let length = std::fs::metadata(program).unwrap().len();
    // A truncated program. The run has just run it, and on Linux 6.17 and
    // later its binary can still be denied for writing then, so the
    // cut half goes to a new file, with the program's mode, renamed over it.
    // The cache compares the program's size, inode and modification time
    // as one line (compiler/lsc2/cache.lsc, `programIdentity`), so the cut
    // is a miss, here with a new inode as well as a new size and time. The
    // same-inode cut is tests/compiler_lsc2_build_cache.rs's
    // (`a_damaged_entry_is_a_miss`).
    let half = std::fs::read(program).unwrap()[..(length / 2) as usize].to_vec();
    let cut = program.with_extension("cut");
    std::fs::write(&cut, &half).unwrap();
    std::fs::set_permissions(&cut, std::fs::metadata(program).unwrap().permissions()).unwrap();
    std::fs::rename(&cut, program).unwrap();
    assert_eq!(std::fs::metadata(program).unwrap().len(), length / 2);
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stdout), "whole\n", "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "lsc run: cache miss\n");
    assert_eq!(std::fs::metadata(program).unwrap().len(), length);
    // A program with no `.meta` file.
    let meta = meta_of(program);
    std::fs::remove_file(&meta).unwrap();
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stdout), "whole\n");
    assert_eq!(text(&output.stderr), "lsc run: cache miss\n");
    // A `.meta` file cut short: the cache's own version line alone, read
    // from the file the run just wrote, so the missing identity line is the
    // only thing wrong with it. (A hand-written version line went stale
    // once: `lsc-run-cache 1` where lsc2 wrote `lsc2-run-cache 1`, and the
    // step then missed on the version too. lsc2 writes `lsc2-run-cache 2`
    // now.)
    let kept = std::fs::read_to_string(&meta).unwrap();
    let mut lines = kept.lines();
    let version = lines.next().unwrap();
    assert!(lines.next().is_some(), "a whole meta file has an identity line to cut: {kept:?}");
    assert_eq!(version, "lsc2-run-cache 2", "the run wrote compiler/lsc2/run.lsc's cache version line");
    let cut_short = format!("{version}\n");
    std::fs::write(&meta, cut_short).unwrap();
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stderr), "lsc run: cache miss\n");
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stderr), "lsc run: cache hit\n");
}

#[test]
fn warnings_print_again_on_a_cache_hit() {
    let dir = workspace("warnings");
    let path = script(&dir, "warn.lsc", "fn read_value() -> int: 7\n\nfn main[log](): print(read_value())\n");
    let first = execute(&dir, &path, &[], b"");
    let second = execute(&dir, &path, &[], b"");
    assert_eq!(text(&second.stdout), "7\n");
    let warning = "warn.lsc:2:1: warning: function names are camelCase: write `readValue`";
    let first = text(&first.stderr);
    assert!(first.starts_with("lsc run: cache miss\n") && first.contains(warning), "{first}");
    assert_eq!(text(&second.stderr), first.replace("cache miss", "cache hit"));
}

#[test]
fn the_cache_keeps_to_its_size_limit_and_can_be_turned_off() {
    let dir = workspace("limit");
    let one = script(&dir, "one.lsc", "fn main[log](): print(1)\n");
    let two = script(&dir, "two.lsc", "fn main[log](): print(2)\n");
    assert!(execute(&dir, &one, &[], b"").status.success());
    let first = entries(&dir);
    let mut command = Command::new(&two);
    environment(&mut command, &dir);
    let output = run_to_end(&two, command.env("LSC_RUN_CACHE_MAX_BYTES", "1"));
    assert_eq!(text(&output.stdout), "2\n", "{}", text(&output.stderr));
    // Only the newest entry is kept under a 1-byte limit, and the evicted
    // entry's key folder goes whole.
    let kept = entries(&dir);
    assert_eq!(kept.len(), 1);
    assert_ne!(kept, first);
    let folders = std::fs::read_dir(run_dir(&dir))
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().path().is_dir())
        .filter(|entry| entry.as_ref().unwrap().file_name().len() == 64)
        .count();
    assert_eq!(folders, 1);

    let off = workspace("off");
    let path = script(&off, "hello.lsc", "fn main[log](): print(1)\n");
    let mut command = Command::new(&path);
    environment(&mut command, &off);
    let output = run_to_end(&path, command.env("LSC_RUN_CACHE", "off"));
    assert_eq!(text(&output.stdout), "1\n");
    assert_eq!(text(&output.stderr), "lsc run: cache off\n");
    // The runtime units' cache keeps its entries with the build cache's
    // executables, not in `run/` (compiler/lsc2/units_cache.lsc); the Rust
    // lsc's IR cache had a directory and a switch of its own
    // (src/unit_cache.rs).
    assert!(!run_dir(&off).exists());
}

#[test]
fn a_shebang_after_line_1_is_a_parse_error() {
    let dir = workspace("late-header");
    std::fs::write(dir.join("late.lsc"), format!("fn main(): pass\n{HEADER}\n")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "late.lsc"]);
    assert!(!output.status.success());
    assert_eq!(
        text(&output.stderr),
        "late.lsc:2:1: error: a `#!` line is allowed only as line 1 of the program's first file, \
         as a script header such as `#!/usr/bin/env -S lsc run`\n\
         the language reference: `lsc doc`, and one topic of it: `lsc doc <topic>`\n"
    );
    // Line 1 of a second file is not line 1 of the program.
    std::fs::write(dir.join("a.lsc"), "fn one() -> int: 1\n").unwrap();
    std::fs::write(dir.join("b.lsc"), format!("{HEADER}\nfn main[log](): print(one())\n")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "a.lsc", "b.lsc"]);
    assert!(text(&output.stderr).starts_with("b.lsc:1:1: error: a `#!` line is allowed only as line 1"));
    // Nor is line 1 of an imported module.
    std::fs::create_dir_all(dir.join("app/util")).unwrap();
    std::fs::write(dir.join("app/util/u.lsc"), format!("{HEADER}\npub fn one() -> int: 1\n")).unwrap();
    std::fs::write(dir.join("app/main.lsc"), "import util\n\nfn main[log](): print(util.one())\n").unwrap();
    let output = lsc(&dir.join("app"), &["check", "--dev", "main.lsc"]);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("1:1: error: a `#!` line is allowed only as line 1"), "{stderr}");
    assert!(stderr.starts_with("util/u.lsc:"), "{stderr}");
}

#[test]
fn fmt_keeps_the_header_unchanged() {
    let dir = workspace("fmt");
    let header = "#!/usr/bin/env -S lsc run --dep x=.";
    std::fs::write(dir.join("s.lsc"), format!("{header}\n\nfn main[log]( ):  print( 1 )\n")).unwrap();
    let output = lsc(&dir, &["fmt", "s.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), format!("{header}\n\nfn main[log]():\n  print(1)\n"));
    let output = lsc(&dir, &["fmt", "--write", "s.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(lsc(&dir, &["fmt", "--check", "s.lsc"]).status.success());
    assert_eq!(
        std::fs::read_to_string(dir.join("s.lsc")).unwrap(),
        format!("{header}\n\nfn main[log]():\n  print(1)\n")
    );
}

/// docs/script-mode.md, "The embedded `lib/` packages": item 4 quotes the
/// error a typo under `lsc/` gives a script exactly, and item 1 names
/// every package under lib/, as that error does.
#[test]
fn the_embedded_package_docs_quote_the_real_message() {
    let dir = workspace("typo");
    std::fs::write(dir.join("typo.lsc"), "#!/usr/bin/env lsc run\nimport lsc/nosuch\n\nfn main(): pass\n")
        .unwrap();
    let output = lsc(&dir, &["check", "typo.lsc"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    let message = stderr.lines().next().unwrap();
    let doc = include_str!("../docs/script-mode.md");
    assert!(
        doc.contains(&format!("`` {message} ``")),
        "docs/script-mode.md, item 4, should quote: {message}"
    );
    let mut packages: Vec<String> = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("lib"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().join("package.lsc").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    packages.sort();
    assert!(message.ends_with(&format!("lsc carries {}", packages.join(", "))), "{message}");
    // The item's own text, before its first sub-item.
    let item = doc.split("\n1. A release lsc carries").nth(1).unwrap().split("\n   1. ").next().unwrap();
    // tools/docs-packages.lsc writes the list between marker comments.
    let item: String =
        item.lines().filter(|line| !line.trim_start().starts_with("<!--")).collect::<Vec<_>>().join(" ");
    let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
    let (last, rest) = packages.split_last().unwrap();
    let listed =
        format!("{} and `{last}`.", rest.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", "));
    assert!(item.ends_with(&listed), "docs/script-mode.md, item 1, should end: {listed}");
}

/// tools/docs-packages.lsc's `check`: docs/script-mode.md's lists and
/// docs/reference.md's package table are what it writes from lib/, each
/// row from its package's package.lsc.
#[test]
fn the_package_lists_are_written_from_lib() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new(lsc_test_compiler::path())
        .current_dir(root)
        .args(["run", "tools/docs-packages.lsc", "--", "check"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "`lsc run tools/docs-packages.lsc -- check` failed: run its `write` and commit the docs:\n{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

/// A copy of what tools/docs-packages.lsc reads and writes: the tool, every
/// lib/<package>/package.lsc and the two docs, under `dir`.
fn docs_packages_tree(dir: &Path) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in ["tools/docs-packages.lsc", "docs/script-mode.md", "docs/reference.md"] {
        std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
        std::fs::copy(root.join(file), dir.join(file)).unwrap();
    }
    for entry in std::fs::read_dir(root.join("lib")).unwrap() {
        let package = entry.unwrap().path().join("package.lsc");
        if !package.is_file() {
            continue;
        }
        let name = package.parent().unwrap().file_name().unwrap();
        let to = dir.join("lib").join(name);
        std::fs::create_dir_all(&to).unwrap();
        std::fs::copy(&package, to.join("package.lsc")).unwrap();
    }
}

fn docs_packages(dir: &Path, mode: &str) -> (i32, String) {
    let output = lsc(dir, &["run", "tools/docs-packages.lsc", "--", mode]);
    (output.status.code().unwrap(), text(&output.stdout) + &text(&output.stderr))
}

/// `check` refuses each way the docs and lib/ can disagree, naming what
/// to change, and `write` mends a stale place.
#[test]
fn docs_packages_check_refuses_stale_docs() {
    let dir = workspace("docs-packages");
    docs_packages_tree(&dir);
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("docs-packages: current\n"), "{out}");

    // A row edited by hand in docs/reference.md is named, and `write` puts
    // back the package.lsc's.
    let reference = dir.join("docs/reference.md");
    let original = std::fs::read_to_string(&reference).unwrap();
    // `lsc doc libraries` prints this doc as it is, so its table has no
    // marker comment.
    assert!(!original.contains("docs-packages"));
    let row = original.lines().find(|l| l.starts_with("| `lsc/csv` |")).unwrap().to_string();
    std::fs::write(&reference, original.replace(&row, "| `lsc/csv` | edited here |")).unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("docs/reference.md's row for lsc/csv is not lib/csv/package.lsc's: change it there"),
        "{out}"
    );
    assert!(out.contains("docs/reference.md is stale"), "{out}");
    assert_eq!(docs_packages(&dir, "write").0, 0);
    assert_eq!(std::fs::read_to_string(&reference).unwrap(), original);

    // A changed summary makes the table stale until `write`.
    let csv = dir.join("lib/csv/package.lsc");
    let header = std::fs::read_to_string(&csv).unwrap();
    let blank = header.find("\n//\n").unwrap() + 4;
    let changed = format!("{}// A new summary.\n{}", &header[..blank], {
        let rest = &header[blank..];
        let end = rest.lines().take_while(|l| l.starts_with("//")).map(|l| l.len() + 1).sum::<usize>();
        &rest[end..]
    });
    std::fs::write(&csv, &changed).unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("row for lsc/csv"), "{out}");
    assert_eq!(docs_packages(&dir, "write").0, 0);
    assert!(std::fs::read_to_string(&reference).unwrap().contains("| `lsc/csv` | A new summary. |"));
    assert_eq!(docs_packages(&dir, "check").0, 0);

    // The docs keep the indent of a close marker inside a list item (the
    // first `check` passing shows `write` leaves them as they are), and the
    // package list's lines stay within 72 columns.
    let script_mode = std::fs::read_to_string(dir.join("docs/script-mode.md")).unwrap();
    assert!(script_mode.contains("\n   <!-- /docs-packages: error -->\n"), "{script_mode}");
    let list = script_mode.split("<!-- docs-packages: list -->\n").nth(1).unwrap();
    let list = list.split("<!-- /docs-packages: list -->").next().unwrap();
    for line in list.lines() {
        assert!(line.len() <= 72, "{line:?}");
    }

    // A new package with no summary, or a summary with a bare `|`, is
    // refused with exit 2, as is a missing table header or marker.
    let added = dir.join("lib/added");
    std::fs::create_dir_all(&added).unwrap();
    std::fs::write(added.join("package.lsc"), "// lsc/added.\n").unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("lib/added/package.lsc has no summary"), "{out}");
    std::fs::write(added.join("package.lsc"), "// lsc/added.\n//\n// `a | b`.\n").unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("lib/added/package.lsc's summary holds a `|`"), "{out}");
    std::fs::remove_dir_all(&added).unwrap();
    std::fs::write(&reference, original.replace("| Package | Public API |\n", "")).unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("docs/reference.md has no `| Package | Public API |` table"), "{out}");
    let unmarked = script_mode.replace("<!-- docs-packages: list -->\n", "");
    std::fs::write(dir.join("docs/script-mode.md"), unmarked).unwrap();
    std::fs::write(&reference, &original).unwrap();
    let (code, out) = docs_packages(&dir, "check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("docs/script-mode.md has no <!-- docs-packages: list --> marker"), "{out}");
}

#[test]
fn help_describes_scripts_and_the_cache() {
    let output = Command::new(lsc_test_compiler::path()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = text(&output.stdout);
    assert!(help.starts_with("New to LightScript? `lsc doc guide`"), "{help}");
    assert!(help.contains("\nthe language reference: `lsc doc`"), "{help}");
    assert!(help.contains("\n\nusage:"), "{help}");
    assert!(help.contains("#!/usr/bin/env -S lsc run"), "{help}");
    assert!(help.contains("lsc/run/ (mode 0700)"), "{help}");
    assert!(help.contains("dev or prod and lsc's own identity"), "{help}");
    assert!(help.contains("`run --target node` is not cached"), "{help}");
}

#[test]
fn tests_never_fill_the_users_cache() {
    // Cargo sets CARGO_PKG_NAME=lsc for every test, so an `lsc run` with no
    // XDG_CACHE_HOME of its own builds uncached, whatever HOME is.
    assert_eq!(std::env::var("CARGO_PKG_NAME").as_deref(), Ok("lsc"));
    let dir = workspace("users-cache");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = script(&dir, "hello.lsc", "fn main[log](): print(1)\n");
    let mut command = Command::new(&path);
    environment(&mut command, &dir);
    let output = run_to_end(&path, command.env_remove("XDG_CACHE_HOME").env("HOME", &home));
    assert_eq!(text(&output.stdout), "1\n", "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "lsc run: cache off\n");
    assert!(!home.join(".cache").exists());
}

unsafe extern "C" {
    safe fn kill(pid: i32, signum: i32) -> i32;
}

/// The pids of the children of `parent`.
fn children(parent: u32) -> Vec<i32> {
    let output = Command::new("pgrep").arg("-P").arg(parent.to_string()).output().unwrap();
    text(&output.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect()
}

#[test]
fn sigterm_to_lsc_reaches_the_program() {
    let dir = workspace("sigterm");
    // With an argument it exits at once, which puts it in the cache; then
    // the run under test starts no compiler, and lsc's one child is the
    // program.
    let path = script(
        &dir,
        "sleep.lsc",
        "fn main[args, clock, log]():\n  if args.list().length() == 0:\n    print(\"sleeping\")\n    <= clock.sleepMs(30000)\n",
    );
    let warm = execute(&dir, &path, &["quick"], b"");
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    let mut command = Command::new(&path);
    environment(&mut command, &dir);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut lsc = retry_busy(&path, || command.spawn());
    let start = std::time::Instant::now();
    let child = loop {
        if let [child] = children(lsc.id())[..] {
            break child;
        }
        assert!(start.elapsed().as_secs() < 30, "the program never started");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(kill(lsc.id() as i32, 15), 0);
    let stopped = std::time::Instant::now();
    let status = loop {
        if let Some(status) = lsc.try_wait().unwrap() {
            break status;
        }
        if stopped.elapsed().as_secs() >= 2 {
            let _ = kill(child, 9);
            let _ = lsc.kill();
            panic!("lsc still runs 2 s after SIGTERM");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(stopped.elapsed().as_secs() < 2);
    // lsc reaped the program, so no process has its pid now.
    let alive = kill(child, 0) == 0;
    if alive {
        kill(child, 9);
    }
    assert!(!alive, "the program {child} outlived lsc");
    // A program that dies by a signal makes `lsc run` exit 1.
    assert_eq!(status.code(), Some(1));
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut lsc.stderr.take().unwrap(), &mut stderr).unwrap();
    assert_eq!(stderr, "lsc run: cache hit\n");
}

/// Prints `args.script()`, whether `env.get`, `env.list()` or a child
/// started with `inherit: true` sees `LSC_RUN_SCRIPT`, and nothing else.
const WHERE: &str = "fn said(b: Bytes) -> str:
  t = b.text()
  if t:
    | is Utf8Error: \"bad\"
    | else: t

fn drain(s: Stream) -> Bytes | IoError:
  let out = \"\".bytes()
  while chunk <:= s.read(max: 4096):
    now out = out + chunk!
  out

fn askChild[proc, env, log]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"printf 'child: [%s]' \\\"$LSC_RUN_SCRIPT\\\"\"], inherit: true)
  if p:
    | is IoError: print(\"start: \" + p.message)
    | else:
      out <= drain(p.stdout)
      print(said(out!))
  null

fn main[args, env, proc, log]():
  print(args.script() ?: \"null\")
  print(env.get(\"LSC_RUN_SCRIPT\") catch null ?: \"hidden\")
  let listed = false
  for entry in env.list():
    if entry.contains(\"LSC_RUN_SCRIPT\"):
      now listed = true
  print(f'listed: ${listed}')
  _ <= askChild()
";

/// `lsc run` from `folder`, with the private cache home under `dir`.
fn lsc_in(dir: &Path, folder: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.args(args);
    environment(&mut command, dir);
    command.current_dir(folder).output().unwrap()
}

/// `args.script()` (docs/m9-steady-features.md, "Command-line arguments"):
/// under `lsc run` it is the real path of the script, also when the script
/// is reached through a symlinked folder; two copies of one script share a
/// cached build and each sees its own path; `env.get`, `env.list()` and a
/// child never see the variable that carries it. A program built with `lsc
/// build` and started directly gets `null`, or, by hand, the variable's text.
#[test]
fn args_script_is_the_real_path_of_the_running_script() {
    let dir = workspace("args-script");
    let real = dir.join("real");
    let copy = dir.join("copy");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::create_dir_all(&copy).unwrap();
    let path = script(&real, "where.lsc", WHERE);
    script(&copy, "where.lsc", WHERE);
    let link = dir.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let real_path = std::fs::canonicalize(&path).unwrap();
    let copy_path = std::fs::canonicalize(copy.join("where.lsc")).unwrap();
    let expect = |script: &Path| format!("{}\nhidden\nlisted: false\nchild: []\n", script.display());
    // The cache log's lines: all of standard error. (The Rust lsc's link
    // could split an IR of this script's size and log `lsc: split link: `
    // lines, which this left out; lsc2 writes none.)
    let cache_said = |output: &std::process::Output| -> String { text(&output.stderr) };

    // Run directly, by the kernel's `#!`, through the symlinked folder.
    let through = link.join("where.lsc");
    let output = execute(&dir, &through, &[], b"");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), expect(&real_path));
    assert_eq!(cache_said(&output), "lsc run: cache miss\n");

    // `lsc run where.lsc` in the linked folder, then in the copy's: the
    // second is a cache hit, since the key holds no path, and still prints
    // its own file.
    // The key names files from the program's folder, so the run by the
    // `#!` line's absolute path and this one share an entry (the run cache's key design).
    let output = lsc_in(&dir, &link, &["run", "--dev", "where.lsc"]);
    assert_eq!(text(&output.stdout), expect(&real_path), "{}", text(&output.stderr));
    assert_eq!(cache_said(&output), "lsc run: cache hit\n");
    let output = lsc_in(&dir, &copy, &["run", "--dev", "where.lsc"]);
    assert_eq!(text(&output.stdout), expect(&copy_path), "{}", text(&output.stderr));
    assert_eq!(cache_said(&output), "lsc run: cache hit\n");

    // A value that lsc inherits is replaced, never passed on.
    let mut command = Command::new(lsc_test_compiler::path());
    command.args(["run", "--dev", "where.lsc"]);
    environment(&mut command, &dir);
    let output = command.current_dir(&copy).env("LSC_RUN_SCRIPT", "/inherited").output().unwrap();
    assert_eq!(text(&output.stdout), expect(&copy_path), "{}", text(&output.stderr));

    // `lsc build`: started directly, `null`; started by hand with the
    // variable set, its text, still hidden from the program and its child.
    let built = real.join("where-built");
    let output = lsc(&dir, &["build", "--dev", path.to_str().unwrap(), "-o", built.to_str().unwrap()]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let mut command = Command::new(&built);
    environment(&mut command, &dir);
    let output = run_to_end(&built, command.env_remove("LSC_RUN_SCRIPT"));
    assert_eq!(text(&output.stdout), "null\nhidden\nlisted: false\nchild: []\n", "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "");
    let mut command = Command::new(&built);
    environment(&mut command, &dir);
    let output = run_to_end(&built, command.env("LSC_RUN_SCRIPT", "by hand"));
    assert_eq!(
        text(&output.stdout),
        "by hand\nhidden\nlisted: false\nchild: []\n",
        "{}",
        text(&output.stderr)
    );
    assert_eq!(text(&output.stderr), "");

    // Node: `lsc run --target node` passes the same variable.
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    if found {
        let output = lsc_in(&dir, &link, &["run", "--dev", "--target", "node", "where.lsc"]);
        assert_eq!(text(&output.stdout), expect(&real_path), "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "");
    }
}

/// A `main` that holds `args` but not `env`
/// still gets `args.script()` on native, since `args` alone now passes the
/// startup environment to the runtime.
#[test]
fn args_script_needs_only_args() {
    let dir = workspace("args-script-args-only");
    let path = script(&dir, "only.lsc", "fn main[args, log]():\n  print(args.script() ?: \"null\")\n");
    let real_path = std::fs::canonicalize(&path).unwrap();
    let output = lsc_in(&dir, &dir, &["run", "--dev", "only.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), format!("{}\n", real_path.display()));
}

/// lsc-embed-stdlib: a one-file script outside this repository, with no
/// `--dep` and no `package.lsc`, can still `import lsc/jsonpath` and the
/// other packages under `lib/`, since lsc carries `lib/` in its own binary.
#[test]
fn a_script_with_no_dep_flag_imports_the_embedded_lsc_jsonpath_package() {
    let dir = workspace("embedded-jsonpath");
    let path = script(&dir, "query.lsc", JSONPATH_PROGRAM);
    let output = execute(&dir, &path, &[], b"");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "3.5\n\n");
}

/// An explicit `--dep lsc=dir` still wins over the embedded packages: this
/// one is empty, so `jsonpath` still names no module, as it would with no
/// embedding at all.
#[test]
fn an_explicit_dep_lsc_overrides_the_embedded_packages() {
    let dir = workspace("embedded-override");
    std::fs::write(dir.join("query.lsc"), JSONPATH_PROGRAM).unwrap();
    let empty = dir.join("empty-lsc");
    std::fs::create_dir_all(&empty).unwrap();
    let output = lsc(&dir, &["run", "--dev", "--dep", &format!("lsc={}", empty.display()), "query.lsc"]);
    assert!(!output.status.success());
    assert_eq!(
        text(&output.stderr),
        "lsc run: cache miss\nquery.lsc:1:1: error: `import lsc/jsonpath` names no module: \
         add the directory, or a dependency named `lsc`\n  help: a directory `lsc/` beside the sources is a module; \
         `--dep lsc=<dir>` on the `lsc` command line, or `Dep(name: \"lsc\", path: \"<dir>\")` in a deps.lsc \
         beside the sources, makes a folder the dependency `lsc`\n\
         the language reference on this error: `lsc doc modules`; all topics: `lsc doc`\n"
    );
}

/// The packages under `lib/`, each a directory with a `package.lsc`, sorted:
/// what lsc embeds, read here so a new package needs no test change.
fn lib_packages() -> Vec<String> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    let mut names: Vec<String> = std::fs::read_dir(&lib)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().join("package.lsc").is_file())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

/// A typo under the embedded library names what lsc actually carries, at
/// the import's position, keeping "names no module" for the A2 log's guess.
#[test]
fn a_typo_under_the_embedded_lsc_library_names_the_packages_it_carries() {
    let dir = workspace("embedded-typo");
    let path = script(&dir, "typo.lsc", "import lsc/nosuch\nfn main[log](): print(1)\n");
    let output = execute(&dir, &path, &[], b"");
    assert!(!output.status.success());
    assert_eq!(
        text(&output.stderr),
        format!(
            "{}:2:1: error: `import lsc/nosuch` names no module: lsc carries {}\n\
             the language reference on this error: `lsc doc libraries`; all topics: `lsc doc`\n",
            path.display(),
            lib_packages().join(", ")
        )
    );
}

/// A local `lsc/` directory beside the script keeps winning: with no
/// `jsonpath` of its own, this program's import still fails the same way it
/// would with no embedded library at all, not with a "shares a name" error.
#[test]
fn a_local_lsc_directory_beside_the_script_keeps_winning() {
    let dir = workspace("embedded-local-dir");
    std::fs::create_dir_all(dir.join("lsc")).unwrap();
    std::fs::write(dir.join("lsc/other.lsc"), "pub fn x() -> int: 9\n").unwrap();
    let path = script(&dir, "main.lsc", "import lsc\nfn main[log](): print(lsc.x())\n");
    let output = execute(&dir, &path, &[], b"");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "9\n");
}

/// Each embedded package imports with no `--dep`, with its own
/// imports of the others resolved inside the embedded tree.
#[test]
fn every_embedded_package_imports_with_no_dep_flag() {
    let dir = workspace("embedded-all");
    // A package that builds for `dom` only (lsc/page, M6 U4) imports in a
    // page's build.
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    let (pages, natives): (Vec<String>, Vec<String>) = lib_packages().into_iter().partition(|name| {
        std::fs::read_to_string(lib.join(name).join("package.lsc")).unwrap().contains("targets: [dom]")
    });
    assert!(pages.iter().any(|p| p == "page"), "{pages:?}");
    let page: String = pages.iter().map(|name| format!("import lsc/{name}\n")).collect();
    std::fs::write(dir.join("all.dom.lsc"), format!("{page}fn main[dom]():\n  dom.writeText(\"1\")\n"))
        .unwrap();
    let output = lsc(&dir, &["check", "--target", "dom", "all.dom.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    // `log` is a capability's name, so `lsc/log` imports under another.
    let imports: String = natives
        .iter()
        .map(|name| {
            if name == "log" {
                "import lsc/log as logger\n".to_string()
            } else {
                format!("import lsc/{name}\n")
            }
        })
        .collect();
    std::fs::write(dir.join("all.lsc"), format!("{imports}fn main[log](): print(1)\n")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "all.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
}

/// A `--dep` directory that holds an `lsc/` subdirectory turns the
/// embedding off, so `import lsc/jsonpath` fails as it did before.
#[test]
fn a_dep_directory_with_an_lsc_subdirectory_turns_the_embedding_off() {
    let dir = workspace("embedded-dep-subdir");
    std::fs::create_dir_all(dir.join("helper/lsc")).unwrap();
    std::fs::write(dir.join("helper/lsc/x.lsc"), "pub fn x() -> int: 9\n").unwrap();
    let app = dir.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("query.lsc"), JSONPATH_PROGRAM).unwrap();
    let output = lsc(
        &app,
        &["check", "--dev", "--dep", &format!("helper={}", dir.join("helper").display()), "query.lsc"],
    );
    assert!(!output.status.success());
    assert!(
        text(&output.stderr).contains("`import lsc/jsonpath` names no module"),
        "{}",
        text(&output.stderr)
    );
}

/// A `package.lsc` build whose manifest names no `lsc/...` registry
/// dependency gets the embedded packages, as a program without one does;
/// one whose folder holds an `lsc/` folder of its own gets none, and its
/// `import lsc/jsonpath` names that folder.
#[test]
fn a_manifest_build_gets_embedded_packages_unless_it_has_its_own_lsc() {
    let dir = workspace("embedded-manifest");
    std::fs::write(
        dir.join("package.lsc"),
        "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: []\n)\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.lsc"), JSONPATH_PROGRAM).unwrap();
    let output = lsc(&dir, &["check", "--dev", "."]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    std::fs::create_dir_all(dir.join("lsc/other")).unwrap();
    std::fs::write(dir.join("lsc/other/o.lsc"), "pub fn o() -> int: 1\n").unwrap();
    let output = lsc(&dir, &["check", "--dev", "."]);
    assert!(!output.status.success());
    assert!(
        text(&output.stderr).contains("`import lsc/jsonpath` names no module"),
        "{}",
        text(&output.stderr)
    );
}

/// The `#!` script that `tools/lsc-release.lsc` runs with every binary it
/// stages (its smoke test 3), read from the tool itself. The header has no
/// `--dev`, as a port's has not, so this is a prod `lsc run`: were the binary
/// to refuse the script, the release would stage no binary for any target.
/// The tool holds the script in two forms (smokeScripts),
/// newest first, and the lsc of today runs the first; the second is for an
/// lsc2 from before an earlier release, which the release bot builds when it adds a target
/// to an older release.
#[test]
fn the_release_smoke_script_runs_as_a_prod_script() {
    // The release tool stays out of the public copy, which the export marks
    // with .public-copy; here a missing tool still fails the test.
    if Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.public-copy")).exists() {
        eprintln!("skipped: tools/lsc-release.lsc is not in the public copy");
        return;
    }
    let tool =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/lsc-release.lsc")).unwrap();
    // The first script's literal, on whichever line `lsc fmt` puts it: it
    // ends at the first quote that no backslash escapes.
    let open = "\"#!/usr/bin/env -S lsc run\\n";
    assert_eq!(tool.matches(open).count(), 2, "smokeScripts holds the script in two forms");
    let start = tool.find(open).unwrap() + 1;
    let rest = &tool[start..];
    let end = start + rest.char_indices().find(|&(i, c)| c == '"' && !rest[..i].ends_with('\\')).unwrap().0;
    let literal = &tool[start..end];
    assert!(!literal.contains("\\\\"), "{literal}");
    let source = literal.replace("\\n", "\n").replace("\\\"", "\"");
    assert!(source.starts_with("#!/usr/bin/env -S lsc run\n"), "{source}");
    let dir = workspace("release-smoke");
    let path = dir.join("smoke");
    std::fs::write(&path, &source).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = execute(&dir, &path, &[], b"");
    assert_eq!(text(&output.stdout), "ok\n", "{}", text(&output.stderr));
    assert!(output.status.success(), "{}", text(&output.stderr));
}
