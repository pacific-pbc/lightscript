//! A2: the diagnostics log (docs/a2-diagnostics-log.md). Every test sets
//! `LSC_DIAGNOSTICS_LOG` to a file under the target directory, so no test
//! touches the home directory.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/leading_dot.rs"]
mod leading_dot;

#[path = "support/json.rs"]
mod json;
#[path = "support/sha256.rs"]
mod sha256;

use json::Json;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A fresh directory for one test.
fn workspace(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("a2-diagnostics-log")
        .join(format!("{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `lsc` in `dir` with the log at `log`, no caller label, and `env` added.
fn command(dir: &Path, log: &Path, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", log)
        .env_remove("LSC_AGENT")
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("CLIP_SESSION_ID")
        .env_remove("LSC_DIAGNOSTICS_LOG_MAX_BYTES");
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd
}

fn lsc(dir: &Path, log: &Path, args: &[&str]) -> Output {
    command(dir, log, args, &[]).output().unwrap()
}

fn records(log: &Path) -> Vec<Json> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.lines().map(|line| json::parse(line).unwrap_or_else(|e| panic!("{e}: {line}"))).collect()
}

fn text<'a>(json: &'a Json, name: &str) -> &'a str {
    json.get(name).and_then(Json::as_str).unwrap_or_else(|| panic!("no `{name}` in {json:?}"))
}

fn number(json: &Json, name: &str) -> u64 {
    match json.get(name) {
        Some(Json::Number(n)) => n.parse().unwrap(),
        other => panic!("`{name}` is {other:?}"),
    }
}

const UNKNOWN_METHOD: &str = "fn main[log]():\n  s = \"abc\"\n  print(s.toUpperCase())\n  print(s)\n";

#[test]
fn an_error_record_has_every_field_and_a_bounded_excerpt() {
    let dir = workspace("fields");
    let log = dir.join("state/lightscript/diagnostics.jsonl");
    let long = format!("  // {}\n", "x".repeat(400));
    let source = UNKNOWN_METHOD.replace("  s = \"abc\"\n", &format!("  s = \"abc\"\n{long}"));
    std::fs::write(dir.join("main.lsc"), &source).unwrap();
    let output = lsc(&dir, &log, &["check", "--dev", "main.lsc"]);
    assert!(!output.status.success());
    let records = records(&log);
    assert_eq!(records.len(), 1, "{records:?}");
    let r = &records[0];
    assert_eq!(number(r, "v"), 1);
    assert!(number(r, "time") > 1_700_000_000);
    assert_eq!(text(r, "lsc"), env!("CARGO_PKG_VERSION"));
    // The compiler that wrote it: "dev" for a build that carries no
    // commit, else its release id (tests/compiler_lsc_home.rs,
    // `a_carried_stage_names_its_build_in_the_diagnostics_log`).
    let build = text(r, "build");
    let released = build
        .strip_prefix("lsc-")
        .is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert!(build == "dev" || released, "build is {build}");
    assert_eq!(text(r, "command"), "check");
    assert_eq!(text(r, "caller"), "unknown");
    assert_eq!(text(r, "target").len(), 16);
    assert_eq!(text(r, "outcome"), "error");
    assert_eq!(text(r, "kind"), "unknown method `_` for `_`");
    assert_eq!(text(r, "message"), "unknown method `toUpperCase` for `str`");
    let file = std::fs::canonicalize(dir.join("main.lsc")).unwrap();
    assert_eq!(text(r, "file"), file.to_str().unwrap());
    assert_eq!((number(r, "line"), number(r, "col")), (4, 10));
    let hash = sha256::hex(&sha256::digest(source.as_bytes()));
    assert_eq!(text(r, "source_sha256"), hash);
    let excerpt = r.get("excerpt").unwrap();
    assert_eq!(number(excerpt, "line"), 3);
    let lines: Vec<&str> = excerpt.get("text").unwrap().as_array().iter().filter_map(Json::as_str).collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].len(), 160, "a long line is cut");
    assert_eq!(lines[1], "  print(s.toUpperCase())");
    let guess = r.get("guess").unwrap();
    assert_eq!(
        (text(guess, "kind"), text(guess, "text"), text(guess, "from")),
        ("method", "toUpperCase", "javascript")
    );
    // The directory is created private, and so is the file.
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&log), 0o600);
    assert_eq!(mode(log.parent().unwrap()), 0o700);
}

#[test]
fn failed_guesses_name_the_text_and_the_language() {
    let cases: &[(&str, &str, &str, Option<&str>)] = &[
        ("fn main[log]():\n  x = 1\n  if x === 1: print(x)\n", "syntax", "===", Some("javascript")),
        ("fn main[log]():\n  x = 1\n  if x == 1 && x < 2: print(x)\n", "syntax", "&&", Some("c-family")),
        ("function main[log]():\n  print(1)\n", "syntax", "function", Some("javascript")),
        ("fn main[log]():\n  let mut x = 1\n  print(x)\n", "syntax", "let mut", Some("rust")),
        ("import lsc/nope\n\nfn main[log]():\n  print(1)\n", "import", "lsc/nope", None),
        ("fn main[log]():\n  print(y)\n", "name", "y", None),
        (UNKNOWN_METHOD, "method", "toUpperCase", Some("javascript")),
    ];
    for (i, (source, kind, guessed, from)) in cases.iter().enumerate() {
        let dir = workspace(&format!("guess-{i}"));
        let log = dir.join("log/d.jsonl");
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        assert!(!lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
        let records = records(&log);
        assert_eq!(records.len(), 1, "{source}: {records:?}");
        let guess = records[0].get("guess").unwrap_or_else(|| panic!("{source}: {records:?}"));
        assert_eq!(text(guess, "kind"), *kind, "{source}");
        assert_eq!(text(guess, "text"), *guessed, "{source}");
        assert_eq!(guess.get("from").and_then(Json::as_str), *from, "{source}");
    }
    let dir = workspace("guess-command");
    let log = dir.join("log/d.jsonl");
    assert!(!lsc(&dir, &log, &["compile", "main.lsc"]).status.success());
    let records = records(&log);
    assert_eq!(text(&records[0], "command"), "unknown");
    let guess = records[0].get("guess").unwrap();
    assert_eq!((text(guess, "kind"), text(guess, "text")), ("command", "compile"));
}

#[test]
fn a_success_after_failures_records_the_fix_once() {
    let dir = workspace("fix");
    let log = dir.join("log/d.jsonl");
    let main = dir.join("main.lsc");
    std::fs::write(&main, UNKNOWN_METHOD).unwrap();
    // A success with no failure before it writes nothing.
    std::fs::write(dir.join("other.lsc"), "fn main[log]():\n  print(1)\n").unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "other.lsc"]).status.success());
    assert!(records(&log).is_empty());
    for _ in 0..2 {
        assert!(!lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    }
    std::fs::write(&main, UNKNOWN_METHOD.replace("s.toUpperCase()", "s")).unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    let records = records(&log);
    let ok: Vec<&Json> = records.iter().filter(|r| text(r, "outcome") == "ok").collect();
    assert_eq!(ok.len(), 1, "{records:?}");
    assert!(ok[0].get("kind").is_none() && ok[0].get("message").is_none());
    let fixed = ok[0].get("fixed").unwrap();
    assert_eq!(text(fixed, "kind"), "unknown method `_` for `_`");
    assert_eq!(text(fixed, "before"), "  print(s.toUpperCase())");
    assert_eq!(text(fixed, "after"), "  print(s)");
    assert_eq!(number(fixed, "line"), 3);
    let errors = records.iter().filter(|r| text(r, "outcome") == "error").count() as u64;
    assert_eq!(number(fixed, "attempts"), errors);
    assert_eq!(text(ok[0], "target"), text(&records[0], "target"));
    // A second success writes nothing.
    let before = std::fs::read(&log).unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    assert_eq!(std::fs::read(&log).unwrap(), before);
}

#[test]
fn warnings_are_logged_and_the_command_still_succeeds() {
    let dir = workspace("warnings");
    let log = dir.join("log/d.jsonl");
    std::fs::write(
        dir.join("main.lsc"),
        "fn read_value() -> int: 7\n\nfn main[log]():\n  print(read_value())\n",
    )
    .unwrap();
    let output = lsc(&dir, &log, &["check", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let records = records(&log);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(text(&records[0], "outcome"), "warning");
    assert_eq!(text(&records[0], "kind"), "function names are camelCase: write `_`");
    assert_eq!(number(&records[0], "line"), 1);
}

#[test]
fn off_and_unwritable_logs_change_nothing_the_caller_sees() {
    let dir = workspace("off");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    std::fs::write(dir.join("ok.lsc"), "fn main[log]():\n  print(1)\n").unwrap();
    std::fs::write(dir.join("blocker"), "a file, not a directory").unwrap();
    for file in ["main.lsc", "ok.lsc"] {
        for args in [&["check", "--dev", file][..], &["run", "--dev", file][..]] {
            let off = lsc(&dir, Path::new("off"), args);
            let on = lsc(&dir, &dir.join("log/on.jsonl"), args);
            let blocked = lsc(&dir, &dir.join("blocker/log/d.jsonl"), args);
            for other in [&on, &blocked] {
                assert_eq!(off.status.code(), other.status.code(), "{args:?}");
                assert_eq!(off.stdout, other.stdout, "{args:?}");
                assert_eq!(off.stderr, other.stderr, "{args:?}");
            }
        }
    }
    assert!(!dir.join("off").exists());
    assert!(dir.join("log/on.jsonl").exists());
}

#[test]
fn the_log_rotates_at_its_limit() {
    let dir = workspace("rotate");
    let log = dir.join("log/d.jsonl");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    for _ in 0..3 {
        let output =
            command(&dir, &log, &["check", "--dev", "main.lsc"], &[("LSC_DIAGNOSTICS_LOG_MAX_BYTES", "1")])
                .output()
                .unwrap();
        assert!(!output.status.success());
    }
    assert_eq!(records(&log).len(), 1);
    assert_eq!(records(&dir.join("log/d.jsonl.1")).len(), 1);
}

#[test]
fn the_caller_is_a_label_and_no_other_environment_value() {
    let dir = workspace("caller");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    let secret = "sk-test-0123456789-do-not-log";
    for (env, expected) in [
        (&[("LSC_AGENT", "My Agent!/v2")][..], "myagentv2"),
        (&[("CLAUDECODE", "1")][..], "claude-code"),
        (&[("CLAUDE_CODE_ENTRYPOINT", "cli")][..], "claude-code"),
        (&[("CLIP_SESSION_ID", "child_clipsessionvalue")][..], "clip"),
        (&[("CLIP_SESSION_ID", "child_clipsessionvalue"), ("LSC_AGENT", "lane-a")][..], "lane-a"),
        (&[("CLIP_SESSION_ID", "child_clipsessionvalue"), ("CLAUDECODE", "1")][..], "claude-code"),
        (&[][..], "unknown"),
    ] {
        let log = dir.join(format!("log/{expected}-{}.jsonl", env.len()));
        let mut env = env.to_vec();
        env.push(("A2_TEST_SECRET", secret));
        assert!(
            !command(&dir, &log, &["check", "--dev", "main.lsc"], &env).output().unwrap().status.success()
        );
        let records = records(&log);
        assert_eq!(text(&records[0], "caller"), expected);
        let raw = std::fs::read_to_string(&log).unwrap();
        assert!(
            !raw.contains(secret) && !raw.contains("cli\"") && !raw.contains("clipsessionvalue"),
            "{raw}"
        );
    }
}

#[test]
fn concurrent_processes_write_whole_lines() {
    let dir = workspace("concurrent");
    let log = dir.join("log/d.jsonl");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    let children: Vec<_> = (0..20)
        .map(|_| {
            command(&dir, &log, &["check", "--dev", "main.lsc"], &[]).stderr(Stdio::null()).spawn().unwrap()
        })
        .collect();
    for mut child in children {
        assert!(!child.wait().unwrap().success());
    }
    let records = records(&log);
    assert_eq!(records.len(), 20);
    assert!(records.iter().all(|r| text(r, "kind") == "unknown method `_` for `_`"));
}

#[test]
fn the_summary_counts_kinds_guesses_and_fixes() {
    let dir = workspace("summary");
    let log = dir.join("log/d.jsonl");
    let main = dir.join("main.lsc");
    std::fs::write(dir.join("eq.lsc"), "fn main[log]():\n  x = 1\n  if x === 1: print(x)\n").unwrap();
    assert!(!lsc(&dir, &log, &["check", "--dev", "eq.lsc"]).status.success());
    std::fs::write(&main, UNKNOWN_METHOD).unwrap();
    assert!(!lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    assert!(!lsc(&dir, &log, &["build", "--dev", "main.lsc", "-o", "program"]).status.success());
    std::fs::write(&main, UNKNOWN_METHOD.replace("s.toUpperCase()", "s")).unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    let output = lsc(&dir, &log, &["diagnostics", "summary"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = String::from_utf8(output.stdout).unwrap();
    assert!(summary.contains("records: 4 (errors 3, warnings 0, fixed 1)"), "{summary}");
    assert!(summary.contains("callers: unknown 4"), "{summary}");
    assert!(summary.contains("     2  unknown method `_` for `_`\n"), "{summary}");
    assert!(summary.contains("     1  expected an expression, found `_`\n"), "{summary}");
    assert!(summary.contains("     2  method toUpperCase (javascript)\n"), "{summary}");
    assert!(summary.contains("     1  syntax === (javascript)\n"), "{summary}");
    assert!(summary.contains("fixes:\n     1  unknown method `_` for `_`\n"), "{summary}");
    assert!(summary.contains("before: print(s.toUpperCase())\n          after:  print(s)\n"), "{summary}");
    // `--top 1` keeps one line per list; the summary itself is not logged.
    let top = String::from_utf8(lsc(&dir, &log, &["diagnostics", "summary", "--top", "1"]).stdout).unwrap();
    assert!(!top.contains("syntax ==="), "{top}");
    assert_eq!(records(&log).len(), 4);
    let path = lsc(&dir, &log, &["diagnostics", "path"]);
    assert_eq!(String::from_utf8(path.stdout).unwrap().trim(), log.to_str().unwrap());
    let off = lsc(&dir, Path::new("off"), &["diagnostics", "path"]);
    assert_eq!(off.stdout, b"off\n");
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn token_like_text_is_redacted_from_excerpts_and_fixes() {
    let dir = workspace("redact");
    let log = dir.join("log/d.jsonl");
    let token = "sk-proj-4f9aQ2bX7cLm0pR8sT3vW6yZ";
    let main = dir.join("main.lsc");
    let source = format!("fn main[log]():\n  s = \"{token}\"\n  print(s.toUpperCase()) // {token}\n");
    std::fs::write(&main, &source).unwrap();
    assert!(!lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    std::fs::write(&main, source.replace("s.toUpperCase()", "s")).unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    let raw = std::fs::read_to_string(&log).unwrap();
    assert!(!raw.contains(token), "{raw}");
    let records = records(&log);
    let lines = records[0].get("excerpt").unwrap().get("text").unwrap().as_array();
    assert_eq!(lines[0].as_str(), Some("  s = \"[redacted]\""));
    let fixed = records[1].get("fixed").unwrap();
    assert_eq!(text(fixed, "before"), "  print(s.toUpperCase()) // [redacted]");
    assert_eq!(text(fixed, "after"), "  print(s) // [redacted]");
}

#[test]
fn an_unknown_command_keeps_only_a_short_lowercase_word() {
    let dir = workspace("command-word");
    let log = dir.join("log/d.jsonl");
    for word in ["Compile", "ghp_0123456789abcdefghij", "a-very-long-command-word-here"] {
        assert!(!lsc(&dir, &log, &[word, "main.lsc"]).status.success());
    }
    let raw = std::fs::read_to_string(&log).unwrap();
    assert!(!raw.contains("Compile") && !raw.contains("ghp_") && !raw.contains("a-very"), "{raw}");
    let records = records(&log);
    assert_eq!(records.len(), 3);
    for r in &records {
        assert_eq!(text(r, "message"), "unknown command");
        assert!(r.get("guess").is_none());
    }
}

/// `lsc ast` is lsc2's compare tool, and its errors are `lsc check`'s: it
/// logs nothing, as `lsc pkg` logs nothing.
#[test]
fn lsc_ast_is_not_logged() {
    let dir = workspace("ast");
    let log = dir.join("log/d.jsonl");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  print(1)\n").unwrap();
    std::fs::write(dir.join("broken.lsc"), "fn main[log]():\n  print(\n").unwrap();
    assert!(lsc(&dir, &log, &["ast", "main.lsc"]).status.success());
    assert!(!lsc(&dir, &log, &["ast", "broken.lsc"]).status.success());
    assert!(records(&log).is_empty(), "{:?}", records(&log));
}

#[test]
fn errors_with_no_source_position_log_a_kind_and_no_message() {
    let dir = workspace("unpositioned");
    let log = dir.join("log/d.jsonl");
    let secret = "postgres://user:hunter2@db.example";
    // A file error from `run`: its text names what the command was given.
    let missing = format!("{secret}.lsc");
    let output = lsc(&dir, &log, &["run", "--dev", &missing]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("hunter2"));
    // The program's own output and failure never reach lsc.
    std::fs::write(dir.join("ok.lsc"), format!("fn main[log]():\n  print(\"{secret}\")\n")).unwrap();
    assert!(lsc(&dir, &log, &["run", "--dev", "ok.lsc"]).status.success());
    let raw = std::fs::read_to_string(&log).unwrap();
    assert!(!raw.contains("hunter2"), "{raw}");
    let records = records(&log);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(text(&records[0], "kind"), "error with no source position");
    assert!(records[0].get("message").is_none() && records[0].get("excerpt").is_none());
}

#[test]
fn symlinks_and_other_files_at_the_log_path_are_refused() {
    let dir = workspace("symlink");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    std::fs::create_dir(dir.join("log")).unwrap();
    std::fs::set_permissions(dir.join("log"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, "unchanged").unwrap();
    // A symlink at the log path.
    let log = dir.join("log/d.jsonl");
    std::os::unix::fs::symlink(&victim, &log).unwrap();
    let off = lsc(&dir, Path::new("off"), &["check", "--dev", "main.lsc"]);
    let on = lsc(&dir, &log, &["check", "--dev", "main.lsc"]);
    assert_eq!((off.status.code(), off.stderr), (on.status.code(), on.stderr));
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "unchanged");
    // A directory at the log path.
    let directory = dir.join("log/dir.jsonl");
    std::fs::create_dir(&directory).unwrap();
    assert!(!lsc(&dir, &directory, &["check", "--dev", "main.lsc"]).status.success());
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    // A symlink at `.1`: the full log does not rotate onto it.
    let full = dir.join("log/full.jsonl");
    std::fs::write(&full, "{}\n").unwrap();
    std::os::unix::fs::symlink(&victim, dir.join("log/full.jsonl.1")).unwrap();
    let output =
        command(&dir, &full, &["check", "--dev", "main.lsc"], &[("LSC_DIAGNOSTICS_LOG_MAX_BYTES", "1")])
            .output()
            .unwrap();
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&full).unwrap(), "{}\n");
    assert!(std::fs::symlink_metadata(dir.join("log/full.jsonl.1")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "unchanged");
}

#[test]
fn wider_modes_are_corrected_or_refused() {
    let dir = workspace("modes");
    std::fs::write(dir.join("main.lsc"), UNKNOWN_METHOD).unwrap();
    // An existing log file with a wider mode is corrected to 0600.
    let private = dir.join("private");
    std::fs::create_dir(&private).unwrap();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700)).unwrap();
    let log = private.join("d.jsonl");
    std::fs::write(&log, "").unwrap();
    std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    assert_eq!(mode(&log), 0o600);
    assert_eq!(records(&log).len(), 1);
    // An override in a directory wider than 0700 is refused, and left alone.
    let shared = dir.join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!lsc(&dir, &shared.join("d.jsonl"), &["check", "--dev", "main.lsc"]).status.success());
    assert!(!shared.join("d.jsonl").exists());
    assert_eq!(mode(&shared), 0o755);
    // The default directory, under a stand-in HOME, is corrected to 0700.
    let home = dir.join("home");
    let state = home.join(".local/state/lightscript");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut cmd = command(&dir, &log, &["check", "--dev", "main.lsc"], &[("HOME", home.to_str().unwrap())]);
    cmd.env_remove("LSC_DIAGNOSTICS_LOG").env_remove("XDG_STATE_HOME");
    assert!(!cmd.output().unwrap().status.success());
    assert_eq!(mode(&state), 0o700);
    assert_eq!(records(&state.join("diagnostics.jsonl")).len(), 1);
}

#[test]
fn a_fix_reads_only_the_files_the_command_named() {
    let dir = workspace("named");
    let log = dir.join("log/d.jsonl");
    let main = dir.join("main.lsc");
    std::fs::write(&main, "fn main[log]():\n  print(1)\n").unwrap();
    let other = dir.join("other.lsc");
    std::fs::write(&other, "SECRET LINE\n").unwrap();
    // A planted error record for this target that points at another file.
    let named = std::fs::canonicalize(&main).unwrap();
    let hash = sha256::hex(&sha256::digest(named.to_str().unwrap().as_bytes()));
    let other = std::fs::canonicalize(&other).unwrap();
    let planted = format!(
        "{{\"v\":1,\"target\":\"{}\",\"outcome\":\"error\",\"kind\":\"k\",\"file\":\"{}\",\"line\":1}}\n",
        &hash[..16],
        other.display()
    );
    std::fs::create_dir(dir.join("log")).unwrap();
    std::fs::set_permissions(dir.join("log"), std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(&log, planted).unwrap();
    assert!(lsc(&dir, &log, &["check", "--dev", "main.lsc"]).status.success());
    let raw = std::fs::read_to_string(&log).unwrap();
    assert!(!raw.contains("SECRET"), "{raw}");
    let records = records(&log);
    assert_eq!(records.len(), 2, "{records:?}");
    let fixed = records[1].get("fixed").unwrap();
    assert!(fixed.get("after").is_none(), "{fixed:?}");
}

/// Each leading-dot mistake logs `code: leading-dot` right after `kind`
/// (docs/a2-diagnostics-log.md, "Codes"); an unrelated error, the error
/// for a qualified `Type.name` that names no case, and an unexpected
/// indent at a line that starts with `(` log none. The printed error never
/// shows the code. A build logs the code as a check does.
#[test]
fn leading_dot_mistakes_log_their_code() {
    let coded = leading_dot::coded();
    let uncoded = leading_dot::uncoded();
    for (name, source, message) in coded.iter().chain(&uncoded) {
        let dir = workspace(&format!("code-{name}"));
        let log = dir.join("log/d.jsonl");
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let output = lsc(&dir, &log, &["check", "--dev", "main.lsc"]);
        assert!(!output.status.success(), "{name}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // The first error line: a failed check whose error `lsc fix` repairs
        // prints "`lsc fix main.lsc` repairs this error" above it
        // (compiler/lsc/tool_output.lsc, `fixFirstLine`).
        let first_line = stderr.lines().find(|l| !l.starts_with("`lsc fix ")).unwrap_or("");
        assert!(first_line.contains("main.lsc:"), "{name}: {stderr}");
        assert!(first_line.contains(&format!(": error: {message}")), "{name}: {stderr}");
        assert!(!stderr.contains("leading-dot"), "{name}: {stderr}");
        let records = records(&log);
        let first = records.first().unwrap_or_else(|| panic!("{name}: no record"));
        assert!(text(first, "message").starts_with(message), "{name}: {first:?}");
        let is_coded = coded.iter().any(|(n, ..)| n == name);
        let code = first.get("code").and_then(Json::as_str);
        assert_eq!(code, is_coded.then_some("leading-dot"), "{name}: {first:?}");
        let raw = std::fs::read_to_string(&log).unwrap();
        if is_coded {
            assert!(raw.contains("\",\"code\":\"leading-dot\",\"message\":\""), "{name}: {raw}");
        } else {
            assert!(!raw.contains("\"code\""), "{name}: {raw}");
        }
    }
    let (name, source, _) = &coded[0];
    let dir = workspace(&format!("code-build-{name}"));
    let log = dir.join("log/d.jsonl");
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    assert!(!lsc(&dir, &log, &["build", "--dev", "main.lsc", "-o", "program"]).status.success());
    let records = records(&log);
    assert_eq!(text(&records[0], "command"), "build");
    assert_eq!(text(&records[0], "code"), "leading-dot", "{records:?}");
}

/// The summary's `codes` section: each code's error records, their share
/// of all the error records, and the targets they came from.
#[test]
fn the_summary_counts_codes() {
    let dir = workspace("summary-codes");
    let log = dir.join("log/d.jsonl");
    let coded = leading_dot::coded();
    let uncoded = leading_dot::uncoded();
    // Two leading-dot mistakes in a.lsc, one in b.lsc, and an unrelated
    // error in c.lsc: 3 of 4 errors, from 2 targets.
    std::fs::write(dir.join("a.lsc"), &coded[0].1).unwrap();
    std::fs::write(dir.join("b.lsc"), &coded[5].1).unwrap();
    std::fs::write(dir.join("c.lsc"), &uncoded[0].1).unwrap();
    for file in ["a.lsc", "a.lsc", "b.lsc", "c.lsc"] {
        assert!(!lsc(&dir, &log, &["check", "--dev", file]).status.success());
    }
    assert_eq!(records(&log).len(), 4);
    let output = lsc(&dir, &log, &["diagnostics", "summary"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = String::from_utf8(output.stdout).unwrap();
    assert!(
        summary.contains("\ncodes:\n     3  leading-dot  75.0% of 4 errors, 2 targets\nguesses:\n"),
        "{summary}"
    );
    // With no code in the log, the section is empty.
    let none = dir.join("none/d.jsonl");
    assert!(!lsc(&dir, &none, &["check", "--dev", "c.lsc"]).status.success());
    let empty = String::from_utf8(lsc(&dir, &none, &["diagnostics", "summary"]).stdout).unwrap();
    assert!(empty.contains("\ncodes:\nguesses:\n"), "{empty}");
}

/// The `check` records in the log at `log`, without the time and opaque
/// request IDs that differ between independent invocations. Check both
/// IDs before normalizing them; all other diagnostic fields still compare.
fn check_records(log: &Path) -> Vec<Json> {
    let comparable = |record: Json| {
        for name in ["compile_id", "root_compile_id"] {
            assert!(!text(&record, name).is_empty(), "empty `{name}` in {record:?}");
        }
        match record {
            Json::Object(members) => Json::Object(
                members
                    .into_iter()
                    .filter(|(name, _)| {
                        !matches!(name.as_str(), "time" | "compile_id" | "root_compile_id" | "fix_gate")
                    })
                    .collect(),
            ),
            other => other,
        }
    };
    records(log)
        .into_iter()
        .filter(|record| record.get("command").and_then(Json::as_str) == Some("check"))
        .map(comparable)
        .collect()
}

/// A folder program: `main.lsc`, or the test `test_room.lsc`, imports the
/// module `shapes` of its folder and adds a `str` to an `int`.
fn folder_with_a_type_error(dir: &Path, root: &str) {
    std::fs::create_dir_all(dir.join("shapes")).unwrap();
    std::fs::write(
        dir.join("shapes/room.lsc"),
        "pub struct Room:\n  n: int\n\npub fn make() -> Room:\n  Room(n: 1)\n",
    )
    .unwrap();
    std::fs::write(dir.join(root), "import shapes\n\nfn main[log]():\n  log(shapes.make().n + \"a\")\n")
        .unwrap();
}

/// A folder program's type error under `lsc run` and `lsc test` is logged
/// as the check's error, the record `lsc check` writes for it, though no
/// check child runs: the build that failed its type-check writes it, under
/// the words the check child would have run (main.lsc; run.lsc,
/// `checkWordsFor`).
#[test]
fn a_folder_programs_type_error_under_run_and_test_logs_the_checks_record() {
    for (command, root, check) in
        [("run", "main.lsc", ["check", "main.lsc"]), ("test", "test_room.lsc", ["check", "--tests"])]
    {
        let dir = workspace(&format!("folder-type-error-{command}"));
        folder_with_a_type_error(&dir, root);
        // Each log in a folder of its own, which lsc makes private: one in a
        // folder with a wider mode is refused (`wider_modes_are_corrected_or_refused`).
        let check_log = dir.join("check/diagnostics.jsonl");
        let mut words: Vec<&str> = check.to_vec();
        if command == "test" {
            words.push(root);
        }
        let checked = lsc(&dir, &check_log, &words);
        assert!(!checked.status.success(), "{command}");
        // The direct request uses its caller gate; compiler children deliberately
        // get LSC_FIX=off. Compare the diagnostic, but assert each gate separately.
        let expected_gate = records(&check_log)[0].get("fix_gate").cloned();
        assert!(expected_gate.is_some(), "direct request has no gate");
        let expected = check_records(&check_log);
        assert_eq!(expected.len(), 1, "{command}: {expected:?}");
        assert_eq!(text(&expected[0], "outcome"), "error", "{command}: {expected:?}");
        let log = dir.join("ran/diagnostics.jsonl");
        let ran = command_output(&dir, &log, &[command, root]);
        assert!(!ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        for row in records(&log) {
            assert_eq!(text(&row, "fix_gate"), "off_lsc_fix", "{command}: {row:?}");
        }
        assert_eq!(check_records(&log), expected, "{command}: the run's check record");
    }
}

/// `lsc <args>` in `dir`, as `lsc` runs it, with no standard input.
fn command_output(dir: &Path, log: &Path, args: &[&str]) -> Output {
    command(dir, log, args, &[]).stdin(Stdio::null()).output().unwrap()
}

/// An error with no `.lsc` position logs its shape (diag_log.lsc,
/// `diagShape`): plain words only, so a secret-shaped argument in it never
/// reaches the log.
#[test]
fn an_unpositioned_error_logs_its_shape_and_no_secret() {
    let dir = workspace("unpositioned-shape");
    let log = dir.join("log/d.jsonl");
    // Built at run time, so this test adds no literal the leak check reads
    // as a key.
    let key = format!("sk-{}-api03-abcdefghijklmnop", "ant");
    let planted =
        [key.as_str(), "0123456789abcdef0123456789abcdef01234567", "OPENAI_API_KEY=value", "deep/folder"];
    let missing = format!("{}.lsc", planted.join("_"));
    assert!(!lsc(&dir, &log, &["check", &missing]).status.success());
    let raw = std::fs::read_to_string(&log).unwrap();
    for secret in planted {
        assert!(!raw.contains(secret), "{secret} reached the log: {raw}");
    }
    let records = records(&log);
    let unplaced: Vec<_> =
        records.iter().filter(|r| text(r, "kind") == "error with no source position").collect();
    assert!(!unplaced.is_empty(), "{raw}");
    let shape = unplaced[0].get("shape").and_then(Json::as_str).unwrap_or_else(|| panic!("no shape: {raw}"));
    // The OS error is masked too: `No` is capitalised and `2` is a digit.
    assert_eq!(shape, "cannot read _: _ such file or directory (os error _)", "{raw}");
}

/// `lsc help` and `lsc version` are `lsc --help` and `lsc --version`: they
/// print to standard output, exit 0 and log nothing (a survey on
/// Nov 21 2026: 30 of them refused as unknown commands in 7 days).
#[test]
fn help_and_version_are_words_too() {
    let dir = workspace("help-version-words");
    let log = dir.join("log/d.jsonl");
    for (word, flag) in [("help", "--help"), ("version", "--version")] {
        let said = lsc(&dir, &log, &[word]);
        let flagged = lsc(&dir, &log, &[flag]);
        assert!(said.status.success(), "{word}: {}", String::from_utf8_lossy(&said.stderr));
        assert_eq!(said.stdout, flagged.stdout, "{word}");
        assert!(!said.stdout.is_empty(), "{word}");
    }
    // `lsc help <word>` gives the same help; `lsc version <word>` is refused
    // as itself, never as an unknown command.
    let about = lsc(&dir, &log, &["help", "check"]);
    assert!(about.status.success(), "{}", String::from_utf8_lossy(&about.stderr));
    assert_eq!(about.stdout, lsc(&dir, &log, &["--help"]).stdout);
    let worded = lsc(&dir, &log, &["version", "now"]);
    assert!(!worded.status.success());
    let said = String::from_utf8_lossy(&worded.stderr);
    assert!(said.contains("`lsc version` takes no words") && !said.contains("unknown command"), "{said}");
    assert!(!log.exists() || records(&log).is_empty(), "{:?}", std::fs::read_to_string(&log));
}

/// A usage error is its message alone on stderr, with status 1: no
/// `Usage: ` before a message that already says `usage: lsc`, and no trace
/// line into lsc's own source (main.lsc, `usageReported`). Bare `lsc`
/// printed `Usage: usage: lsc ...` and `  at mainCommand (main.lsc:309)`
/// until Nov 30 2026.
#[test]
fn a_usage_error_is_its_message_alone() {
    let dir = workspace("usage-alone");
    let log = dir.join("log/d.jsonl");
    let bare = lsc(&dir, &log, &[]);
    let said = String::from_utf8_lossy(&bare.stderr);
    assert_eq!(bare.status.code(), Some(1), "{said}");
    assert!(said.starts_with("usage: lsc "), "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(!said.contains("Usage: ") && !said.contains("  at "), "{said}");
    let worded = lsc(&dir, &log, &["version", "now"]);
    assert_eq!(worded.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&worded.stderr),
        "`lsc version` takes no words: write `lsc version`\n"
    );
}

/// The usage message's build `--target` list names every target a build
/// accepts today (`nativeTargets()` plus the bare-metal `bareTarget()`), so
/// the derived list cannot drop `arm64-none` again (the help-prose follow-up
/// item); the list derives from `buildTargets()`, so a new target joins
/// it without a change here.
#[test]
fn usage_lists_every_target_the_build_accepts() {
    let dir = workspace("usage-target-list");
    let log = dir.join("log/d.jsonl");
    let bare = lsc(&dir, &log, &[]);
    let said = String::from_utf8_lossy(&bare.stderr);
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos", "arm64-none"] {
        assert!(said.contains(target), "usage does not name `{target}`: {said}");
    }
}

/// An unknown first word names the command it most likely means, before
/// the usage, and still fails; a word that may be a secret is not echoed.
#[test]
fn an_unknown_command_names_the_nearest_one_and_still_fails() {
    let dir = workspace("unknown-nearest");
    let log = dir.join("log/d.jsonl");
    let typo = lsc(&dir, &log, &["chek", "main.lsc"]);
    assert!(!typo.status.success());
    let err = String::from_utf8_lossy(&typo.stderr);
    assert!(err.starts_with("error: unknown command `chek`: did you mean `lsc check`?\n"), "{err}");
    assert!(err.contains("usage:"), "{err}");
    let none = lsc(&dir, &log, &["zzqqxx", "main.lsc"]);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).starts_with("error: unknown command `zzqqxx`\n"));
    let secret = lsc(&dir, &log, &["ghp_0123456789abcdefghij", "main.lsc"]);
    assert!(!secret.status.success());
    assert!(!String::from_utf8_lossy(&secret.stderr).contains("ghp_"));
}

/// `caps`, `migrate`, `schema` and `sources` are logged as themselves, not
/// as unknown commands: a failure records under its command, and a run that
/// passes writes no error record.
#[test]
fn caps_migrate_schema_and_sources_are_logged_as_themselves() {
    let dir = workspace("named-logged");
    std::fs::write(dir.join("main.lsc"), "fn main():\n  pass\n").unwrap();
    let runs: [&[&str]; 4] = [
        &["caps", "no-such-file.lsc"],
        &["migrate", "no-such-file.lsc"],
        &["schema", "no-such-file.lsc"],
        &["sources", "no-such-file.lsc"],
    ];
    for words in runs {
        let command = words[0];
        let log = dir.join(format!("log/{command}.jsonl"));
        assert!(!lsc(&dir, &log, words).status.success(), "{command}");
        let records = records(&log);
        assert!(!records.is_empty(), "{command}: nothing logged");
        assert_eq!(text(&records[0], "command"), command);
        let raw = std::fs::read_to_string(&log).unwrap();
        assert!(!raw.contains("unknown command"), "{command}: {raw}");
    }
    let log = dir.join("log/sources-ok.jsonl");
    let passed = lsc(&dir, &log, &["sources", "main.lsc"]);
    assert!(passed.status.success(), "{}", String::from_utf8_lossy(&passed.stderr));
    let raw = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(!raw.contains("\"error\""), "{raw}");
}

/// A `lsc migrate` whose source set fails to check is logged as `migrate`,
/// with the set's positioned error, not dropped. The
/// project holds `.git`, so the walk for its record stops there, and is
/// recorded first, so no migration is due and the run reaches the set's
/// check, as tests/compiler_lsc_migrate.rs's `recorded_project` does.
#[test]
fn a_migrate_whose_set_fails_is_logged() {
    let dir = workspace("migrate-set-fails");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  log(1 + \"a\")\n").unwrap();
    let recorded = lsc(&dir, &dir.join("log/record.jsonl"), &["migrate", "--record"]);
    assert!(recorded.status.success(), "{}", String::from_utf8_lossy(&recorded.stderr));
    let log = dir.join("log/d.jsonl");
    let ran = lsc(&dir, &log, &["migrate"]);
    assert!(!ran.status.success());
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(said.contains("lsc migrate: `main.lsc` did not migrate: main.lsc:2:"), "{said}");
    let records = records(&log);
    let ours: Vec<_> = records.iter().filter(|r| text(r, "command") == "migrate").collect();
    assert_eq!(ours.len(), 1, "{records:?}");
    assert_eq!(text(ours[0], "outcome"), "error");
    assert_eq!(number(ours[0], "line"), 2, "{records:?}");
    assert!(text(ours[0], "file").ends_with("main.lsc"), "{records:?}");
}
