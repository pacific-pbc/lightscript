//! `lsc pkg audit`, `diff` and `review` in lsc2, end to end, against what the Rust lsc
//! printed and wrote. The suite that reaches these commands
//! (tests/audit.rs) also needs `lsc pkg publish`, `registry`, `owner`,
//! `yank` and `block` (tested in lsc by tests/compiler_lsc_pkg_writers.rs);
//! this is their proof, and it keeps testing lsc2 once the Rust lsc is gone: each
//! script carries what each command must print and the files it must
//! leave, byte for byte.
//!
//! tests/compiler_lsc_pkg_audit/ holds the fixtures and scripts.txt. The
//! keys are Ed25519 keys made for these tests alone, private halves too,
//! since `review` signs: an SSHSIG of an Ed25519 key is the same for the
//! same text, so a record signed twice is the same bytes. The registries,
//! the program, its lock and the review records were made once by the
//! Rust lsc (scripts.txt's comment says how; `make_fixtures`, which went
//! with the Rust lsc, is in git history at 5510151118).
//!
//! A script runs its commands in order, the arguments after `lsc` split
//! at spaces, in a fresh copy of the fixtures (`$DIR`), with each private
//! key at mode 0600 as `ssh-keygen` needs, the package cache in
//! `$DIR/cache` and the temporary folders in `$DIR/tmp`:
//!
//! ```text
//! -- script <name> --
//! $ <arguments>
//! 1> <a line of standard output>     (`1% ` for a last line with no line break)
//! 2> <a line of standard error>      (`2% ` likewise)
//! exit <status>
//! -- files <dir> <dir>... --         (none: no files are checked)
//! <length> <FNV-1a 64 of its bytes, hex>  <path>     (a file)
//! dir  <path>/                                     (a directory)
//! ```
//!
//! The files section lists every file and directory under the dirs it
//! names, after the last command, by path. What depends on when or where
//! the test runs is masked in both texts (`masked`): the copy's path is
//! `$DIR`, a temporary folder's random name `lsc-sign-<hex>`, the time of
//! a yank's check `Unix time <N>`, and the file times on a source diff's
//! `---` and `+++` lines `<mtime>`.
//!
//! Beside the scripts: `lsc_as_lsc_runs_each_script_as_recorded` (the
//! scripts through lsc2's front door, lsc2 started as `lsc`, as users run
//! it, which runs `audit`, `diff` and `review` itself and hands nothing
//! to the Rust lsc). The test that held the record to the Rust lsc,
//! `lsc_runs_each_script_as_recorded`, went with it. With
//! `LSC_PKG_AUDIT_RECORD=1`, `lsc_runs_each_script_as_recorded` writes
//! scripts.txt again from lsc's runs instead (`record`), for a
//! deliberate change of what lsc prints or leaves; the diff of
//! scripts.txt is then that change, for its review to read.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_pkg_audit")
}

/// What a command printed, and its exit status.
#[derive(Clone, Debug, PartialEq)]
struct Printed {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

/// One command of a script, and what it printed when recorded.
struct Step {
    args: String,
    expect: Option<Printed>,
}

/// A script of scripts.txt: its commands, the dirs whose files it checks,
/// and those files' lines.
struct Script {
    name: String,
    steps: Vec<Step>,
    dirs: Vec<String>,
    files: Vec<String>,
}

/// The comment before the first script, and the scripts of `text`.
fn parse(text: &str) -> (String, Vec<Script>) {
    let mut comment = String::new();
    let mut scripts: Vec<Script> = Vec::new();
    let mut in_files = false;
    for line in text.lines() {
        let header = line.strip_prefix("-- ").and_then(|l| l.strip_suffix(" --"));
        if let Some(name) = header.and_then(|h| h.strip_prefix("script ")) {
            scripts.push(Script {
                name: name.to_string(),
                steps: Vec::new(),
                dirs: Vec::new(),
                files: Vec::new(),
            });
            in_files = false;
            continue;
        }
        let Some(script) = scripts.last_mut() else {
            comment.push_str(line);
            comment.push('\n');
            continue;
        };
        if let Some(dirs) = header.and_then(|h| h.strip_prefix("files ")) {
            script.dirs = dirs.split(' ').map(str::to_string).collect();
            in_files = true;
            continue;
        }
        if in_files {
            if !line.trim().is_empty() {
                script.files.push(line.to_string());
            }
            continue;
        }
        if let Some(args) = line.strip_prefix("$ ") {
            script.steps.push(Step { args: args.to_string(), expect: None });
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let step = script
            .steps
            .last_mut()
            .unwrap_or_else(|| panic!("{}: a line before its `$`: {line}", script.name));
        let printed =
            step.expect.get_or_insert(Printed { status: None, stdout: String::new(), stderr: String::new() });
        if let Some(status) = line.strip_prefix("exit ") {
            printed.status = Some(status.parse().expect("an exit status is a number"));
            continue;
        }
        let (stream, rest, ended) = match line.get(..3) {
            Some("1> ") => (&mut printed.stdout, &line[3..], true),
            Some("2> ") => (&mut printed.stderr, &line[3..], true),
            Some("1% ") => (&mut printed.stdout, &line[3..], false),
            Some("2% ") => (&mut printed.stderr, &line[3..], false),
            _ => panic!("{}: a line out of place: {line:?}", script.name),
        };
        stream.push_str(rest);
        if ended {
            stream.push('\n');
        }
    }
    (comment, scripts)
}

fn scripts() -> (String, Vec<Script>) {
    parse(&std::fs::read_to_string(fixtures().join("scripts.txt")).unwrap())
}

/// `printed` as a script's block for `args`.
fn block(args: &str, printed: &Printed) -> String {
    let mut out = format!("$ {args}\n");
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
    out.push_str(&format!("exit {}\n", printed.status.map_or("signal".to_string(), |s| s.to_string())));
    out
}

/// `text` with what depends on the run masked: each run of digits right
/// after `Unix time ` written `<N>`, each temporary folder's 32 hex digits
/// after `lsc-sign-` written `<hex>`, and the time a source diff's `---`
/// and `+++` lines give each file, after its escaped tab, written
/// `<mtime>`.
fn masked(text: &str) -> String {
    let mut out = mask_after(text, "Unix time ", |b| b.is_ascii_digit(), "<N>");
    out = mask_after(&out, "lsc-sign-", |b| b.is_ascii_hexdigit(), "<hex>");
    out = mask_after(&out, "\\u{9}", |b| b.is_ascii_digit() || b" -:.+".contains(&b), "<mtime>");
    out
}

/// `text` with the run of bytes that `keep` takes right after each
/// `marker` written `with`.
fn mask_after(text: &str, marker: &str, keep: impl Fn(u8) -> bool, with: &str) -> String {
    let mut out = String::new();
    let mut rest: &str = text;
    while let Some(at) = rest.find(marker) {
        let after = &rest[at + marker.len()..];
        let run = after.bytes().take_while(|b| keep(*b)).count();
        out.push_str(&rest[..at + marker.len()]);
        if run > 0 {
            out.push_str(with);
        }
        rest = &after[run..];
    }
    out.push_str(rest);
    out
}

/// A fresh copy of the fixtures, but scripts.txt, for one run: each
/// private key at mode 0600, as `ssh-keygen` reads no key that others can,
/// app's lock at its name (`APP_LOCK`), and an empty `tmp/` for the
/// temporary folders.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-pkg-audit")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    for item in std::fs::read_dir(fixtures()).unwrap() {
        let item = item.unwrap();
        if item.file_name() != "scripts.txt" {
            copy(&item.path(), &dir.join(item.file_name()));
        }
    }
    std::fs::rename(dir.join(APP_LOCK), dir.join("app/package.lock")).unwrap();
    let probe = dir.join("plain/lsc/json/1.5.0/json.lsc");
    let text = std::fs::read_to_string(&probe).unwrap();
    std::fs::write(&probe, format!("{text}{PROBE}")).unwrap();
    private_keys(&dir.join("keys"));
    dir
}

/// app's package.lock, as the fixtures keep it: by another name, since
/// tests/package_locks.rs checks every package.lock in the repository
/// with the user's own package cache, and app's registry is a fixture.
const APP_LOCK: &str = "app/package.lock.fixture";

/// The test block each run's copy of plain/lsc/json/1.5.0/json.lsc ends
/// with, which the fixtures leave out: every package under tests/ is
/// checked by lsc and lsc2 alike (compiler_lsc_n13_tools.rs,
/// compiler_lsc_catalog.rs), and where a test block in the root meets
/// a module that does not parse, lsc2's `check` names the block and lsc
/// the module.
const PROBE: &str = "\nit \"probe\":\n  pass\n";

/// Copies the file or directory `from` to `to`.
fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for item in std::fs::read_dir(from).unwrap() {
            let item = item.unwrap();
            copy(&item.path(), &to.join(item.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
    }
}

/// Each private key in `keys` (a file without `.pub`) at mode 0600.
fn private_keys(keys: &Path) {
    use std::os::unix::fs::PermissionsExt;
    for item in std::fs::read_dir(keys).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_none_or(|e| e != "pub") {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }
}

/// `program` with `args`, in `dir`, as a script runs it: with no compiler
/// switch set, the cache and the temporary folders in `dir`, and any
/// hand-off logged in `door`'s folder.
fn command_at(program: &Path, dir: &Path, args: &[String], door: Option<&Path>) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CACHE", dir.join("cache"))
        .env("TMPDIR", dir.join("tmp"))
        .env_remove("LSC_FIX_LOG")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .env_remove("SSH_AUTH_SOCK")
        .args(args);
    if let Some(door) = door {
        command.env("LSC_HAND_OFF_LOG", door.join("hand-offs.jsonl"));
    }
    command
}

/// The arguments of `line`, split at spaces, with `$DIR` the copy's path.
fn arguments(line: &str, dir: &Path) -> Vec<String> {
    line.split(' ').map(|a| a.replace("$DIR", &dir.to_string_lossy())).collect()
}

/// `program` run with the arguments of `line` in `dir`, as recorded
/// (`masked`, and the copy's path `$DIR`), with any hand-off logged in
/// `door`'s folder.
fn run_at(program: &Path, dir: &Path, line: &str, door: Option<&Path>) -> Printed {
    let output = command_at(program, dir, &arguments(line, dir), door).checked_output();
    let shown = |b: &[u8]| masked(&String::from_utf8_lossy(b).replace(&*dir.to_string_lossy(), "$DIR"));
    Printed { status: output.status.code(), stdout: shown(&output.stdout), stderr: shown(&output.stderr) }
}

/// FNV-1a, 64 bits: a stable digest of a file's bytes to compare with the
/// record. Not a defence against a forger, which the tests need not be.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// The lines of the files section for `dirs` in `root`: each dir in the
/// order given, then what it holds, depth first, by name.
fn files(root: &Path, dirs: &[String]) -> Vec<String> {
    fn walk(root: &Path, rel: &str, out: &mut Vec<String>) {
        let path = root.join(rel);
        if !path.exists() {
            return;
        }
        if path.is_dir() {
            out.push(format!("dir  {rel}/"));
            let mut names: Vec<String> = std::fs::read_dir(&path)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            for name in names {
                walk(root, &format!("{rel}/{name}"), out);
            }
        } else {
            let bytes = std::fs::read(&path).unwrap();
            out.push(format!("{} {:016x}  {rel}", bytes.len(), fnv(&bytes)));
        }
    }
    let mut out = Vec::new();
    for dir in dirs {
        walk(root, dir, &mut out);
    }
    out
}

/// How `got` differs from `want` for the command `args` of `script`.
fn difference(script: &str, args: &str, want: &Printed, got: &Printed) -> Option<String> {
    if want == got {
        return None;
    }
    Some(format!(
        "{script}: `{args}`:\n  want:\n{}  got:\n{}",
        block(args, want).replace('\n', "\n    "),
        block(args, got).replace('\n', "\n    ")
    ))
}

/// Each script's differences under `program`, each run in a copy named
/// after its script and `tag`, with any hand-off logged in `door`'s folder.
fn failures(program: &Path, tag: &str, door: Option<&Path>) -> Vec<String> {
    let (_, scripts) = scripts();
    assert!(scripts.len() >= 3, "scripts.txt holds {} scripts", scripts.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = scripts
            .iter()
            .map(|script| {
                scope.spawn(move || {
                    let _slot = shared_lsc::run_slot();
                    let dir = scratch(&format!("{}-{tag}", script.name));
                    let mut found = Vec::new();
                    for step in &script.steps {
                        let got = run_at(program, &dir, &step.args, door);
                        let want = step
                            .expect
                            .as_ref()
                            .unwrap_or_else(|| panic!("{}: `{}` has no record", script.name, step.args));
                        found.extend(difference(&script.name, &step.args, want, &got));
                    }
                    let left = files(&dir, &script.dirs);
                    if left != script.files {
                        found.push(format!(
                            "{}: the files differ:\n  want:\n    {}\n  got:\n    {}",
                            script.name,
                            script.files.join("\n    "),
                            left.join("\n    ")
                        ));
                    }
                    let _ = std::fs::remove_dir_all(&dir);
                    found
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// lsc2 prints, on each stream, what the Rust lsc printed for each
/// command of each script, exits as it did, and leaves the same files.
/// With `LSC_PKG_AUDIT_RECORD=1`, scripts.txt is written again from
/// lsc's runs (`record`).
#[test]
fn lsc_runs_each_script_as_recorded() {
    if std::env::var_os("LSC_PKG_AUDIT_RECORD").is_some() {
        record(lsc());
        return;
    }
    let failed = failures(lsc(), "lsc", None);
    assert!(failed.is_empty(), "\n{}", failed.join("\n\n"));
}

/// lsc2 started as `lsc`, the front door (compiler/lsc/front.lsc), runs
/// each script as recorded too, with a stand-in Rust lsc beside it and
/// with none, as every user's lsc is after R-day: it does `audit`, `diff`
/// and `review` itself (pkg.lsc, `pkgUnheldCommands`), never in a child
/// whose output it holds as text, and hands no command of the scripts to
/// the Rust lsc.
#[test]
fn lsc_as_lsc_runs_each_script_as_recorded() {
    use std::os::unix::fs::PermissionsExt;
    for rust in [true, false] {
        let name = if rust { "pkg-audit-door" } else { "pkg-audit-bare" };
        let dir = shared_lsc::homed_scratch(name);
        // The hand-off log is written only in a private folder.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::copy(lsc(), dir.join("lsc")).unwrap();
        if rust {
            let fake = dir.join("lsc-rust");
            std::fs::write(
                &fake,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$(dirname \"$0\")/rust.calls\"\nprintf 'rust-lsc %s\\n' \"$*\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let failed = failures(&dir.join("lsc"), name, Some(&dir));
        assert!(failed.is_empty(), "as `lsc`, Rust lsc beside it: {rust}:\n{}", failed.join("\n\n"));
        assert!(!dir.join("rust.calls").exists(), "the Rust lsc was started");
        assert!(!dir.join("hand-offs.jsonl").exists(), "a command was handed off");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// scripts.txt written again from what `program` prints and leaves for
/// each script, keeping its comment and its scripts' order, over the
/// fixtures as they are. The fixtures themselves were made once by the
/// Rust lsc (`make_fixtures`, which went with it; git
/// history has it, at 5510151118).
fn record(program: &Path) {
    let (comment, scripts) = scripts();
    let mut out = comment;
    for script in &scripts {
        let dir = scratch(&format!("record-{}", script.name));
        out.push_str(&format!("-- script {} --\n", script.name));
        for step in &script.steps {
            out.push_str(&block(&step.args, &run_at(program, &dir, &step.args, None)));
        }
        if !script.dirs.is_empty() {
            out.push_str(&format!("-- files {} --\n", script.dirs.join(" ")));
            for line in files(&dir, &script.dirs) {
                out.push_str(&format!("{line}\n"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::write(fixtures().join("scripts.txt"), out).unwrap();
}
