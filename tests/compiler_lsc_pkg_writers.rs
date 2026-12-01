//! The registry log's writers in lsc2: `lsc pkg registry init` and `rotate-key`, `owner add` and
//! `update`, `yank`, `unyank`, `block` and `witness`, and `publish`
//! into a registry with a log and into one without, end to end,
//! against what the Rust lsc printed and wrote. The suites that reach
//! these commands (tests/log.rs, owners.rs, serving.rs and registry.rs,
//! and the package server's end-to-end scripts) match much of what they print by
//! substrings, so this is
//! the byte-for-byte proof, and it keeps testing lsc2 once the Rust lsc
//! is gone: each script carries what each command must print and the
//! files it must leave.
//!
//! tests/compiler_lsc_pkg_writers/ holds the fixtures and scripts.txt.
//! The keys are Ed25519 keys made for these tests alone, private halves
//! too, since the writers sign: an SSHSIG of an Ed25519 key is the same
//! for the same text, so a log written twice with them is the same bytes.
//! The registries were made once by the Rust lsc (scripts.txt's comment
//! says how; `make_fixtures`, which went with the Rust lsc, is
//! in git history at 42130a0ec7).
//!
//! A script runs its commands in order, the arguments after `lsc` split
//! at spaces, in a fresh copy of the fixtures (`$DIR`), with each private
//! key at mode 0600 as `ssh-keygen` needs:
//!
//! ```text
//! -- script <name> --
//! $ <arguments>
//! 1> <a line of standard output>     (`1% ` for a last line with no line break)
//! 2> <a line of standard error>      (`2% ` likewise)
//! exit <status>
//! -- files <dir> <dir>... --
//! <length> <FNV-1a 64 of its bytes, hex>  <path>     (a file)
//! dir  <path>/                                     (a directory)
//! *  <path>                                        (a file whose bytes vary: a cosignature)
//! ```
//!
//! The files section lists every file and directory under the dirs it
//! names, after the last command, by path. A count of seconds, which
//! depends on when the test runs, is `<N>` in both texts (`masked`), and
//! the copy's path is `$DIR`.
//!
//! Beside the scripts: `lsc_as_lsc_runs_each_script_as_recorded` (the
//! scripts through lsc2's front door, lsc2 started as `lsc`, as users run
//! it), `a_held_lock_stops_lsc` (a lock file naming a live process),
//! `lsc_makes_files_under_the_umask` (the modes of what the writers make,
//! which the files section does not record). The tests that held lsc to
//! the Rust lsc went with it: the Rust lsc's own runs of the
//! scripts, its held lock and its umask,
//! `lsc_and_lsc_exclude_each_other_through_one_lock` and
//! `lsc_and_lsc_writers_keep_one_log_whole`. With
//! `LSC_PKG_WRITERS_RECORD=1`, `lsc_runs_each_script_as_recorded` writes
//! scripts.txt again from lsc's runs instead (`record`), for a
//! deliberate change of what lsc prints or leaves; the diff of
//! scripts.txt is then that change, for its review to read. With
//! `LSC_PKG_WRITERS_RECORD=new`, it runs and writes only the scripts with
//! a command that has no record yet.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_pkg_writers")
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

/// `text` with each run of digits right before ` seconds` written `<N>`.
fn masked(text: &str) -> String {
    let mut out = String::new();
    let mut rest: &str = text;
    while let Some(at) = rest.find(" seconds") {
        let before = &rest[..at];
        let digits = before.bytes().rev().take_while(u8::is_ascii_digit).count();
        out.push_str(&before[..before.len() - digits]);
        if digits > 0 {
            out.push_str("<N>");
        }
        out.push_str(" seconds");
        rest = &rest[at + " seconds".len()..];
    }
    out.push_str(rest);
    out
}

/// A fresh copy of the fixtures, but scripts.txt, for one run: each
/// private key at mode 0600, as `ssh-keygen` reads no key that others can.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-pkg-writers")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for item in std::fs::read_dir(fixtures()).unwrap() {
        let item = item.unwrap();
        if item.file_name() != "scripts.txt" {
            copy(&item.path(), &dir.join(item.file_name()));
        }
    }
    private_keys(&dir.join("keys"));
    dir
}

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
/// switch set, and with any hand-off logged in `door`'s folder.
fn command_at(program: &Path, dir: &Path, args: &[String], door: Option<&Path>) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CACHE", dir.join("cache"))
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

/// `command_at` with no hand-off log.
fn command(program: &Path, dir: &Path, args: &[String]) -> Command {
    command_at(program, dir, args, None)
}

/// The arguments of `line`, split at spaces, with `$DIR` the copy's path.
fn arguments(line: &str, dir: &Path) -> Vec<String> {
    line.split(' ').map(|a| a.replace("$DIR", &dir.to_string_lossy())).collect()
}

/// `program` run with the arguments of `line` in `dir`, as recorded: the
/// copy's path is `$DIR`, and seconds are `<N>`.
fn run(program: &Path, dir: &Path, line: &str) -> Printed {
    run_at(program, dir, line, None)
}

/// `run`, with any hand-off logged in `door`'s folder.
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

/// A file whose bytes depend on the time it was written: a cosignature,
/// which names the time, under `log/witness/` or named `cosig...`.
fn varies(path: &str) -> bool {
    path.contains("/log/witness/") || path.rsplit('/').next().is_some_and(|n| n.starts_with("cosig"))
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
        } else if varies(rel) {
            out.push(format!("*  {rel}"));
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
    assert!(scripts.len() >= 6, "scripts.txt holds {} scripts", scripts.len());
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
#[test]
fn lsc_runs_each_script_as_recorded() {
    if let Some(mode) = std::env::var_os("LSC_PKG_WRITERS_RECORD") {
        record(lsc(), mode == "new");
        return;
    }
    let failed = failures(lsc(), "lsc", None);
    assert!(failed.is_empty(), "\n{}", failed.join("\n\n"));
}

/// lsc2 started as `lsc`, the front door (compiler/lsc/front.lsc), runs
/// each script as recorded too, with a stand-in Rust lsc beside it and
/// with none, as every user's lsc is after R-day: it does the writers and
/// `witness` itself (pkg.lsc, `pkgUnheldCommands`), never in a child whose
/// output it holds as text, and never hands one to the Rust lsc.
#[test]
fn lsc_as_lsc_runs_each_script_as_recorded() {
    use std::os::unix::fs::PermissionsExt;
    for rust in [true, false] {
        let name = if rust { "pkg-writers-door" } else { "pkg-writers-bare" };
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

/// A writer that finds the log's lock held by a running process refuses at
/// once, names the holder, and leaves the lock and the log as they were.
fn a_held_lock_stops(program: &Path) {
    let dir = scratch(&format!("held-{}", program.file_name().unwrap().to_string_lossy()));
    let lock = format!("pid {}\nstarted 1\n", std::process::id());
    std::fs::write(dir.join("reg/log/lock"), &lock).unwrap();
    let before = files(&dir, &["reg".to_string()]);
    let got = run(program, &dir, "pkg owner add --registry reg --log-key keys/log acme keys/bob.pub");
    let want = Printed {
        status: Some(1),
        stdout: String::new(),
        stderr: format!(
            "error: another writer holds `reg/log/lock`: pid {}, started 1; wait for it\n",
            std::process::id()
        ),
    };
    assert_eq!(got, want);
    assert_eq!(std::fs::read_to_string(dir.join("reg/log/lock")).unwrap(), lock);
    assert_eq!(files(&dir, &["reg".to_string()]), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_held_lock_stops_lsc() {
    a_held_lock_stops(lsc());
}

/// The `fresh` script run by `program` (`tag` names the run) under each
/// umask: every directory it makes, `log/` among them, is 0777 less the
/// umask, and every file 0666 less it, as Rust's `create_dir` and
/// `create_new` make them, so no writer makes a registry wider than its
/// user's umask allows.
fn the_umask_holds(program: &Path, tag: &str) {
    use std::os::unix::fs::PermissionsExt;
    fn walk(root: &Path, rel: &str, out: &mut Vec<(String, bool, u32)>) {
        let Ok(meta) = std::fs::symlink_metadata(root.join(rel)) else { return };
        out.push((rel.to_string(), meta.is_dir(), meta.permissions().mode() & 0o777));
        if meta.is_dir() {
            for item in std::fs::read_dir(root.join(rel)).unwrap() {
                walk(root, &format!("{rel}/{}", item.unwrap().file_name().to_string_lossy()), out);
            }
        }
    }
    let (_, scripts) = scripts();
    let script = scripts.iter().find(|s| s.name == "fresh").unwrap();
    for mask in [0o022, 0o027, 0o077, 0o002] {
        let dir = scratch(&format!("umask-{tag}-{mask:03o}"));
        for step in &script.steps {
            let mut args = vec![
                "-c".to_string(),
                format!("umask {mask:03o} && exec \"$0\" \"$@\""),
                program.display().to_string(),
            ];
            args.extend(arguments(&step.args, &dir));
            let out = command(Path::new("/bin/sh"), &dir, &args).checked_output();
            assert!(out.status.success(), "{tag} {}: {}", step.args, String::from_utf8_lossy(&out.stderr));
        }
        let mut made = Vec::new();
        for root in ["fresh", "stf", "cosigf"] {
            walk(&dir, root, &mut made);
        }
        assert!(made.iter().any(|(rel, _, _)| rel == "fresh/log"), "{tag}: no log made");
        for (rel, is_dir, mode) in made {
            let want = if is_dir { 0o777 & !mask } else { 0o666 & !mask };
            assert_eq!(mode, want, "{tag}, umask {mask:03o}: `{rel}` is {mode:03o}, not {want:03o}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn lsc_makes_files_under_the_umask() {
    the_umask_holds(lsc(), "lsc");
}

/// scripts.txt written again from what `program` prints and leaves for
/// each script, keeping its comment and its scripts' order, over the
/// fixtures as they are. The fixtures themselves were made once by the
/// Rust lsc (`make_fixtures`, which went with it; git
/// history has it, at 42130a0ec7). With `only_new`, only the scripts
/// with a command that has no record yet are run and written, and the
/// rest are written as recorded.
fn record(program: &Path, only_new: bool) {
    let (comment, scripts) = scripts();
    let mut out = comment;
    for script in &scripts {
        out.push_str(&format!("-- script {} --\n", script.name));
        let recorded = script.steps.iter().all(|s| s.expect.is_some());
        if only_new && recorded {
            for step in &script.steps {
                out.push_str(&block(&step.args, step.expect.as_ref().unwrap()));
            }
            out.push_str(&format!("-- files {} --\n", script.dirs.join(" ")));
            for line in &script.files {
                out.push_str(&format!("{line}\n"));
            }
            continue;
        }
        let dir = scratch(&format!("record-{}", script.name));
        for step in &script.steps {
            out.push_str(&block(&step.args, &run(program, &dir, &step.args)));
        }
        out.push_str(&format!("-- files {} --\n", script.dirs.join(" ")));
        for line in files(&dir, &script.dirs) {
            out.push_str(&format!("{line}\n"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::write(fixtures().join("scripts.txt"), out).unwrap();
}
