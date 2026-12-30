//! lsc2's front door (compiler/lsc/front.lsc;
//! docs/upgrading/next/the-rust-lsc-is-gone.md): started as `lsc`, lsc2 is
//! the only lsc. It hands nothing to a Rust lsc, which is gone; until the
//! Rust lsc's sources went, it handed what it could not do yet to one
//! beside it, `lsc-rust`, and these tests held those hand-offs.
//!
//! 1. What lsc can do stays lsc's, and an `lsc-rust` beside it is never
//!    started; a program that exits 2 itself runs once.
//! 2. `lsc msl` and `lsc ir` are errors with status 2, and so are
//!    `LSC_COMPILER=rust` and a set `LSC_RUST` for a binary started as
//!    `lsc`, whatever the command; `LSC_FRONT_DOOR=off` runs lsc2. A native
//!    `build` and `run`, with a `--memory` budget or a `--stamp`, stay
//!    lsc2's.
//! 3. Started as `lsc`, a stand-aside is the user's error: `error:
//!    <path>: lsc does not support <what> yet` on standard error, status 1
//!    and nothing on standard output, under `check`, `fmt`, `fix`, `build`,
//!    `run` and `test`, with no file written; `LSC_COMPILER=lsc` is the
//!    same as unset; `LSC_FRONT_DOOR=off`, the test suites'
//!    `LSC_TEST_COMPILER` and another name keep lsc's own line and
//!    status 2.
//! 4. A binary started under another name, as `lsc-other`, stays strict, and
//!    reads neither switch.
//! 5. `lsc run --os-sandbox` stays lsc2's: lsc2 starts the program
//!    under the OS sandbox itself.
//! 6. Each kind of team tool builds through the front door, with lsc
//!    alone, so none fails under `lsc`: `FRONT_DOOR_TOOLS`, a few small
//!    programs that each stand for a kind of tool.
//!    That every program under tools/ builds with lsc is
//!    the gaps test's part 1, which CI picks for any
//!    change under tools/.
//! 7. `--grant` holds through the front door's child lsc: a
//!    granted `build`'s program refuses the read its grant leaves out, and
//!    `check` and `build` refuse a grant `main` cannot take, or a target
//!    that takes none, as lsc's errors.
//!
//! The `lsc-rust` beside lsc here is a stand-in script that records each
//! start, so a test sees that nothing starts it.
//!
//! On x86_64 Linux only, as tests/compiler_lsc_run.rs.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use shared_lsc::cpu_limit::{self, CheckedOutput, CheckedStatus};

/// The CPU time one command may take, a build by the Rust lsc included.
const LIMIT: Duration = Duration::from_secs(300);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A folder in this checkout's lsc home, so a copy of lsc there reads
/// this checkout's files, holding a copy of lsc as `name` and, beside it,
/// a stand-in Rust lsc, `lsc-rust`, that records its words in `rust.calls`
/// and prints them.
fn door(test: &str, name: &str) -> PathBuf {
    let dir = shared_lsc::homed_scratch(&format!("compiler-lsc-front-{test}"));
    std::fs::copy(shared_lsc::lsc(), dir.join(name)).unwrap();
    let fake = dir.join("lsc-rust");
    std::fs::write(
        &fake,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$(dirname \"$0\")/rust.calls\"\nprintf 'rust-lsc %s\\n' \"$*\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

/// The words the stand-in Rust lsc in `dir` was started with, a line per
/// start.
fn calls(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("rust.calls")).unwrap_or_default()
}

/// `dir/<name> <words>` in `dir`, with a cache of its own and `extra` set.
fn run(dir: &Path, name: &str, words: &[&str], extra: &[(&str, &str)]) -> Output {
    let mut command = command(dir, name, words, extra);
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("{name} {}: {error}", words.join(" ")))
}

/// The command `run` runs.
fn command(dir: &Path, name: &str, words: &[&str], extra: &[(&str, &str)]) -> Command {
    let mut command = Command::new(dir.join(name));
    command
        .args(words)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_NODE_GAPS", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_HAND_OFF_LOG", dir.join("state/hand-offs.jsonl"))
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .env_remove("LSC_CLANG_JOBS")
        .env_remove("LSC_CLANG_WAIT_SECS")
        .env_remove("LSC_UNIT_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_SCRIPT");
    for (key, value) in extra {
        command.env(key, value);
    }
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether lsc said anything of the Rust lsc on standard error: the old
/// front door's hand-off line, `lsc: lsc2 ... LSC_COMPILER=lsc2 shows
/// lsc2's refusal instead`, among them. lsc hands nothing over now.
fn names_the_rust_lsc(output: &Output) -> bool {
    let stderr = text(&output.stderr);
    stderr.contains("Rust lsc") || stderr.contains("shows lsc2's refusal instead")
}

fn show(output: &Output) -> String {
    format!(
        "status {:?}\n--- stdout\n{}--- stderr\n{}",
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr)
    )
}

/// A program lsc builds, and one that exits 2 itself.
fn write_plain(dir: &Path) {
    std::fs::write(dir.join("hello.lsc"), "fn main[log]():\n  log(\"hello\")\n").unwrap();
    std::fs::write(dir.join("two.lsc"), "fn main[log]() -> int in 0..255:\n  log(\"ran\")\n  2\n").unwrap();
}

/// The first program of tests/compiler_lsc/unmatched whose native build
/// lsc (`dir/<name>`) stands aside at, copied into `dir` as `aside.lsc`;
/// false where none does, as once lsc matches them all.
fn write_aside(dir: &Path, name: &str) -> bool {
    let list = std::fs::read_to_string(root().join("tests/compiler_lsc/unmatched")).unwrap();
    for line in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let source = root().join(line);
        if !source.is_file() {
            continue;
        }
        std::fs::copy(&source, dir.join("aside.lsc")).unwrap();
        let strict =
            run(dir, name, &["build", "aside.lsc", "-o", "aside-strict"], &[("LSC_FRONT_DOOR", "off")]);
        if !strict.status.success() && show(&strict).contains("stands aside") {
            return true;
        }
    }
    false
}

#[test]
fn what_lsc_does_stays_lscs() {
    let dir = door("own", "lsc");
    write_plain(&dir);
    let version = run(&dir, "lsc", &["--version"], &[]);
    assert!(text(&version.stdout).starts_with("lsc "), "{}", show(&version));
    let checked = run(&dir, "lsc", &["check", "hello.lsc"], &[]);
    assert!(checked.status.success(), "{}", show(&checked));
    let built = run(&dir, "lsc", &["build", "--target", "node", "hello.lsc", "-o", "hello.js"], &[]);
    assert!(built.status.success(), "{}", show(&built));
    let ran = run(&dir, "lsc", &["run", "hello.lsc"], &[]);
    assert_eq!(text(&ran.stdout), "hello\n", "{}", show(&ran));
    for output in [&version, &checked, &built, &ran] {
        assert!(!names_the_rust_lsc(output), "{}", show(output));
    }
    assert_eq!(calls(&dir), "", "the Rust lsc was started");
    // A program that exits 2 runs once, and its status passes through.
    let two = run(&dir, "lsc", &["run", "two.lsc"], &[]);
    assert_eq!(two.status.code(), Some(2), "{}", show(&two));
    assert_eq!(text(&two.stdout), "ran\n", "{}", show(&two));
    assert_eq!(calls(&dir), "", "a program that exits 2 went to the Rust lsc");
}

/// The commands lsc2 lacks and the switches, now that the Rust lsc is gone
/// (docs/upgrading/next/the-rust-lsc-is-gone.md): `lsc msl` and `lsc ir`
/// are errors with status 2; `LSC_COMPILER=rust` and a set `LSC_RUST` are
/// errors with status 2 for a binary started as `lsc`, whatever the
/// command, where they handed it to the Rust lsc; and an `lsc-rust` beside
/// lsc is never started. Native builds and runs, under `--memory` and
/// `--stamp` too, stay lsc2's.
#[test]
fn commands_lsc_lacks_and_the_switches() {
    let dir = door("switches", "lsc");
    write_plain(&dir);
    let strict = [("LSC_FRONT_DOOR", "off")];
    // `lsc msl` refuses, naming lsc's last Rust release, status 2, with
    // or without the switch (docs/upgrading/next/lsc-msl-is-dropped.md).
    for extra in [&[][..], &strict] {
        let msl = run(&dir, "lsc", &["msl", "hello.lsc"], extra);
        assert_eq!((msl.status.code(), text(&msl.stdout)), (Some(2), String::new()), "{}", show(&msl));
        assert!(text(&msl.stderr).contains("`lsc msl` is not in this lsc yet"), "{}", show(&msl));
    }
    // `lsc ir` is gone, with any words, before any flag of it is read
    // (compiler/lsc/refusals.lsc, `irGone`).
    let gone = "error: `lsc ir` is gone: lsc makes no LLVM IR, since it builds machine code itself; to read that \
                code, disassemble a build, as `objdump -d` does (docs/upgrading)\n";
    for (words, extra) in [
        (&["ir", "hello.lsc"][..], &[][..]),
        (&["ir", "hello.lsc"], &strict),
        (&["ir", "--target", "dom", "hello.lsc"], &strict),
        (&["ir", "--unstable-macos-camera", "--unstable-macos-camera", "hello.lsc"], &strict),
        (&["ir"], &[]),
    ] {
        let ir = run(&dir, "lsc", words, extra);
        assert_eq!(
            (ir.status.code(), text(&ir.stdout), text(&ir.stderr)),
            (Some(2), String::new(), gone.to_string()),
            "{words:?} {extra:?}: {}",
            show(&ir)
        );
    }
    // The switches that asked for the Rust lsc are errors, status 2, for a
    // binary started as `lsc`, whatever the command
    // (docs/upgrading/next/the-rust-lsc-is-gone.md); `LSC_FRONT_DOOR=off`
    // runs lsc2, which never read `LSC_RUST`.
    // `LSC_COMPILER=lsc` is the same as unset, so a set `LSC_RUST` stops
    // lsc there too.
    let stand_in = dir.join("lsc-rust");
    let stand_in = stand_in.to_str().unwrap();
    let rust_gone = "error: LSC_RUST: the Rust lsc is gone, so lsc hands no command to it; unset LSC_RUST \
                     (docs/upgrading names lsc's last Rust release, for a command lsc lacks)\n";
    for (extra, said) in [
        (
            &[("LSC_COMPILER", "rust")][..],
            "error: LSC_COMPILER=rust: the Rust lsc is gone; unset LSC_COMPILER \
             (docs/upgrading names lsc's last Rust release, for a command lsc lacks)\n",
        ),
        (&[("LSC_RUST", stand_in)], rust_gone),
        (&[("LSC_COMPILER", "lsc"), ("LSC_RUST", stand_in)], rust_gone),
    ] {
        for words in [&["check", "hello.lsc"][..], &["build", "hello.lsc", "-o", "nothing"], &["--version"]] {
            let asked = run(&dir, "lsc", words, extra);
            assert_eq!(
                (asked.status.code(), text(&asked.stdout), text(&asked.stderr)),
                (Some(2), String::new(), said.to_string()),
                "{words:?} {extra:?}: {}",
                show(&asked)
            );
        }
    }
    assert!(!dir.join("nothing").exists(), "a refused build wrote its program");
    let switched =
        run(&dir, "lsc", &["check", "hello.lsc"], &[("LSC_FRONT_DOOR", "off"), ("LSC_RUST", stand_in)]);
    assert!(switched.status.success(), "{}", show(&switched));
    assert!(!names_the_rust_lsc(&switched), "{}", show(&switched));
    // A native build and run stay lsc's, a family program's under its
    // `--memory` budget too, now that lsc frees interface values'
    // payloads: no line, and the Rust lsc is never started.
    let families = root().join("tests/programs/error-families-tuples.lsc");
    let families = families.to_str().unwrap();
    let expected: String = std::fs::read_to_string(families)
        .unwrap()
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect();
    for words in [
        vec!["build", "hello.lsc", "-o", "hello"],
        vec!["build", "--dev", "--memory", "8_mib", families, "-o", "families"],
        vec!["run", "--dev", "--memory", "8_mib", families],
        vec!["run", "--memory", "8_mib", "hello.lsc"],
        vec!["hello.lsc", "-o", "bare"],
        vec!["--target", "x86_64-linux", "hello.lsc", "-o", "bare2"],
    ] {
        let output = run(&dir, "lsc", &words, &[]);
        assert!(output.status.success(), "{}: {}", words.join(" "), show(&output));
        assert!(!names_the_rust_lsc(&output), "{}", show(&output));
        if words[0] == "run" {
            let wanted = if words.contains(&families) { expected.as_str() } else { "hello\n" };
            assert_eq!(text(&output.stdout), wanted, "{}", show(&output));
        }
    }
    // A `--stamp` stays lsc2's too, which takes it as lsc does.
    std::fs::write(dir.join("stamp.lsc"), "fn main[log]():\n  log(build.get(\"k\") ?: \"none\")\n").unwrap();
    let stamped = run(&dir, "lsc", &["build", "--stamp", "k=v", "stamp.lsc", "-o", "stamped"], &[]);
    assert!(stamped.status.success(), "{}", show(&stamped));
    assert!(!names_the_rust_lsc(&stamped), "{}", show(&stamped));
    let built = Command::new(dir.join("stamped")).checked_output();
    assert_eq!(text(&built.stdout), "v\n", "{}", show(&built));
    let stamped = run(&dir, "lsc", &["run", "--stamp", "k=v", "stamp.lsc"], &[]);
    assert!(!names_the_rust_lsc(&stamped), "{}", show(&stamped));
    assert_eq!(text(&stamped.stdout), "v\n", "{}", show(&stamped));
    // The `lsc-rust` beside lsc was never started, nor its hand-off log
    // written.
    assert_eq!(calls(&dir), "", "lsc started the Rust lsc's stand-in");
    assert!(!dir.join("state/hand-offs.jsonl").exists(), "lsc wrote a hand-off log");
}

/// A folder in this checkout's lsc2 home holding a copy of lsc2 as `lsc`
/// and no Rust lsc beside it, as every user's lsc is after R-day.
fn bare(test: &str) -> PathBuf {
    let dir = shared_lsc::homed_scratch(&format!("compiler-lsc-front-{test}"));
    std::fs::copy(shared_lsc::lsc(), dir.join("lsc")).unwrap();
    dir
}

/// Programs lsc stands aside at for good reasons, in `dir`: `bad`, a
/// folder whose source is not UTF-8, which `check`, `build` and `run`
/// stand aside at; `setuid.lsc`, which `fmt --write` would change but whose
/// setuid bit lsc's write cannot keep; and `desc.lsc`, whose `describe`
/// block lsc's `fix` does not rewrite yet.
fn write_asides(dir: &Path) {
    std::fs::create_dir_all(dir.join("bad")).unwrap();
    std::fs::write(dir.join("bad/main.lsc"), b"fn main[log]():\n  log(\"\xff\")\n").unwrap();
    let setuid = dir.join("setuid.lsc");
    std::fs::write(&setuid, "fn main[log]():\n    log(\"x\")\n").unwrap();
    std::fs::set_permissions(&setuid, std::fs::Permissions::from_mode(0o4755)).unwrap();
    std::fs::write(
        dir.join("desc.lsc"),
        "describe \"d\":\n  it \"x\":\n    pass\n\nfn main[log]():\n  log(\"x\")\n",
    )
    .unwrap();
}

/// What a stand-aside's line, `<path>: stands aside: <what>`, becomes where
/// no Rust lsc takes the command over (compiler/lsc/front.lsc,
/// `errorOfAside`).
fn aside_error(line: &str) -> String {
    let (path, what) =
        line.split_once(": stands aside: ").unwrap_or_else(|| panic!("no stand-aside: {line:?}"));
    let said_yet = [" yet: ", " yet; ", " yet, "].iter().any(|said| what.contains(said));
    let yet = if what.ends_with("yet") || said_yet { "" } else { " yet" };
    format!("error: {path}: lsc does not support {what}{yet}\n")
}

/// The error `lsc` gives at `bad`, a folder whose source is not UTF-8.
const BAD: &str = "error: bad: lsc does not support a source that is not UTF-8 yet\n";

/// Started as `lsc` with no Rust lsc at hand, a stand-aside is the user's
/// error: `error: <path>: lsc does not support <what> yet` on
/// standard error, status 1, and nothing on standard output, where lsc2's
/// own report is its line on standard output (standard error for `sources`
/// and `schema`) and status 2, which a script
/// that reads standard error took for an empty failure. Nothing is written.
/// `LSC_COMPILER=lsc` is the same as unset.
/// `LSC_FRONT_DOOR=off`, the test suites' `LSC_TEST_COMPILER` and another
/// name keep lsc's line for the probe tests, and an `lsc-rust` beside it
/// changes nothing, as the Rust lsc is gone.
#[test]
fn a_stand_aside_is_an_error_where_no_rust_lsc_takes_it() {
    let dir = bare("no-rust");
    write_asides(&dir);
    let setuid_text = std::fs::read_to_string(dir.join("setuid.lsc")).unwrap();
    let desc_text = std::fs::read_to_string(dir.join("desc.lsc")).unwrap();
    let mut lines = Vec::new();
    for words in [&["check", "bad"][..], &["fmt", "--write", "setuid.lsc"][..], &["fix", "desc.lsc"][..]] {
        let strict = run(&dir, "lsc", words, &[("LSC_FRONT_DOOR", "off")]);
        let line = text(&strict.stdout);
        if strict.status.code() != Some(2) || !line.contains(": stands aside: ") {
            // lsc's `fix` may rewrite `describe` blocks one day; the other
            // two are for good.
            assert_eq!(
                words[0],
                "fix",
                "lsc no longer stands aside at {words:?}: pick another\n{}",
                show(&strict)
            );
            continue;
        }
        assert_eq!(text(&strict.stderr), "", "{words:?}: {}", show(&strict));
        // `LSC_COMPILER=lsc2`, the old name, is gone: lsc refuses it as an
        // invalid switch value before any work, never turning the front door
        // off (use `LSC_FRONT_DOOR=off`).
        let old = run(&dir, "lsc", words, &[("LSC_COMPILER", "lsc2")]);
        assert_eq!(
            (old.status.code(), text(&old.stdout), text(&old.stderr)),
            (
                Some(1),
                String::new(),
                "error: LSC_COMPILER=lsc2 is not a mode of lsc's compiler: write lsc or rust, or leave it \
                 unset for lsc, where a stand-aside is an error\n"
                    .to_string(),
            ),
            "LSC_COMPILER=lsc2 {words:?}: {}",
            show(&old)
        );
        let user = run(&dir, "lsc", words, &[]);
        assert_eq!(
            (user.status.code(), text(&user.stdout), text(&user.stderr)),
            (Some(1), String::new(), aside_error(line.trim_end())),
            "{words:?}: {}",
            show(&user)
        );
        // `LSC_COMPILER=lsc` is the same as unset: the user's error.
        let named = run(&dir, "lsc", words, &[("LSC_COMPILER", "lsc")]);
        assert_eq!(
            (named.status.code(), text(&named.stdout), text(&named.stderr)),
            (Some(1), String::new(), aside_error(line.trim_end())),
            "LSC_COMPILER=lsc {words:?}: {}",
            show(&named)
        );
        let probe = run(&dir, "lsc", words, &[("LSC_TEST_COMPILER", "/x/lsc")]);
        assert_eq!(
            (probe.status.code(), text(&probe.stdout), text(&probe.stderr)),
            (Some(2), line.clone(), String::new()),
            "{words:?}: {}",
            show(&probe)
        );
        lines.push(line);
    }
    assert!(lines.len() >= 2, "{lines:?}");
    assert_eq!(lines[0], "bad: stands aside: a source that is not UTF-8\n");
    assert_eq!(std::fs::read_to_string(dir.join("setuid.lsc")).unwrap(), setuid_text, "fmt wrote setuid.lsc");
    assert_eq!(std::fs::read_to_string(dir.join("desc.lsc")).unwrap(), desc_text, "fix wrote desc.lsc");
    // `sources` writes its stand-aside line on standard error, and
    // lsc reads it there: the same error, status 1, nothing on standard
    // output; lsc2's own forms keep status 2 and the line on standard error.
    let words = &["sources", "bad"][..];
    let strict = run(&dir, "lsc", words, &[("LSC_FRONT_DOOR", "off")]);
    assert_eq!(strict.status.code(), Some(2), "{}", show(&strict));
    assert_eq!(text(&strict.stdout), "", "{}", show(&strict));
    let line = text(&strict.stderr);
    assert!(line.contains(": stands aside: "), "{}", show(&strict));
    let user = run(&dir, "lsc", words, &[]);
    assert_eq!(
        (user.status.code(), text(&user.stdout), text(&user.stderr)),
        (Some(1), String::new(), aside_error(line.trim_end())),
        "{}",
        show(&user)
    );
    let named = run(&dir, "lsc", words, &[("LSC_COMPILER", "lsc")]);
    assert_eq!(
        (named.status.code(), text(&named.stdout), text(&named.stderr)),
        (Some(1), String::new(), aside_error(line.trim_end())),
        "LSC_COMPILER=lsc: {}",
        show(&named)
    );
    let probe = run(&dir, "lsc", words, &[("LSC_TEST_COMPILER", "/x/lsc")]);
    assert_eq!(
        (probe.status.code(), text(&probe.stdout), text(&probe.stderr)),
        (Some(2), String::new(), line.clone()),
        "{}",
        show(&probe)
    );
    // `schema` writes its stand-aside line on standard error too,
    // and lsc reads it there as it does for `sources`.
    let words = &["schema", "bad"][..];
    let strict = run(&dir, "lsc", words, &[("LSC_FRONT_DOOR", "off")]);
    assert_eq!(strict.status.code(), Some(2), "{}", show(&strict));
    assert_eq!(text(&strict.stdout), "", "{}", show(&strict));
    let line = text(&strict.stderr);
    assert!(line.contains(": stands aside: "), "{}", show(&strict));
    let user = run(&dir, "lsc", words, &[]);
    assert_eq!(
        (user.status.code(), text(&user.stdout), text(&user.stderr)),
        (Some(1), String::new(), aside_error(line.trim_end())),
        "{}",
        show(&user)
    );
    let named = run(&dir, "lsc", words, &[("LSC_COMPILER", "lsc")]);
    assert_eq!(
        (named.status.code(), text(&named.stdout), text(&named.stderr)),
        (Some(1), String::new(), aside_error(line.trim_end())),
        "LSC_COMPILER=lsc: {}",
        show(&named)
    );
    let probe = run(&dir, "lsc", words, &[("LSC_TEST_COMPILER", "/x/lsc")]);
    assert_eq!(
        (probe.status.code(), text(&probe.stdout), text(&probe.stderr)),
        (Some(2), String::new(), line.clone()),
        "{}",
        show(&probe)
    );
    // A native build's stand-aside, on standard error already, says it
    // as lsc does too, and writes no program.
    let built = run(&dir, "lsc", &["build", "bad", "-o", "b"], &[]);
    assert_eq!(built.status.code(), Some(1), "{}", show(&built));
    assert_eq!(text(&built.stdout), "", "{}", show(&built));
    assert!(text(&built.stderr).starts_with(BAD), "{}", show(&built));
    assert!(!show(&built).contains("stands aside"), "{}", show(&built));
    assert!(!dir.join("b").exists(), "{}", show(&built));
    // With no scratch folder for the child, lsc says so and does not do
    // the command itself, where a stand-aside would be quiet again; lsc2
    // started as itself needs none.
    let no_scratch = run(&dir, "lsc", &["check", "bad"], &[("TMPDIR", "/dev/null")]);
    let said = text(&no_scratch.stderr);
    assert_eq!(
        (no_scratch.status.code(), text(&no_scratch.stdout)),
        (Some(1), String::new()),
        "{}",
        show(&no_scratch)
    );
    assert!(
        said.starts_with(
            "error: lsc needs a scratch folder for the command: cannot create `/dev/null/lsc-front-"
        ) && said.lines().count() == 1,
        "{}",
        show(&no_scratch)
    );
    let strict = run(&dir, "lsc", &["check", "bad"], &[("TMPDIR", "/dev/null"), ("LSC_FRONT_DOOR", "off")]);
    assert_eq!(
        (strict.status.code(), text(&strict.stdout)),
        (Some(2), lines[0].clone()),
        "{}",
        show(&strict)
    );
    // Under another name, lsc keeps its own line.
    std::fs::copy(dir.join("lsc"), dir.join("lsc-other")).unwrap();
    let other = run(&dir, "lsc-other", &["check", "bad"], &[]);
    assert_eq!((other.status.code(), text(&other.stdout)), (Some(2), lines[0].clone()), "{}", show(&other));
    // An `lsc-rust` beside it changes nothing: the Rust lsc is gone, and
    // the stand-aside is still the user's error.
    std::fs::write(dir.join("lsc-rust"), "#!/bin/sh\nprintf 'rust-lsc %s\\n' \"$*\"\n").unwrap();
    std::fs::set_permissions(dir.join("lsc-rust"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let beside = run(&dir, "lsc", &["check", "bad"], &[]);
    assert_eq!(
        (beside.status.code(), text(&beside.stdout), text(&beside.stderr)),
        (Some(1), String::new(), BAD.to_string()),
        "{}",
        show(&beside)
    );
}

/// `lsc run` and `lsc test` with no Rust lsc at hand fail at a check that
/// stands aside, with lsc's error, before any program starts: the run on
/// standard error with status 1, and the test as one that does not build,
/// its error in the report and on standard error, while the others run.
/// A bare lsc skips the check, as before, and its build stands aside.
#[test]
fn a_run_or_test_that_stands_aside_is_an_error_where_no_rust_lsc_takes_it() {
    let dir = bare("no-rust-run");
    write_asides(&dir);
    let ran = run(&dir, "lsc", &["run", "bad"], &[]);
    assert_eq!(
        (ran.status.code(), text(&ran.stdout), text(&ran.stderr)),
        (Some(1), String::new(), BAD.to_string()),
        "{}",
        show(&ran)
    );
    // `LSC_COMPILER=lsc` is the same as unset, here and for `test` below.
    let named = run(&dir, "lsc", &["run", "bad"], &[("LSC_COMPILER", "lsc")]);
    assert_eq!(
        (named.status.code(), text(&named.stdout), text(&named.stderr)),
        (Some(1), String::new(), BAD.to_string()),
        "LSC_COMPILER=lsc: {}",
        show(&named)
    );
    let strict = run(&dir, "lsc", &["run", "bad"], &[("LSC_FRONT_DOOR", "off")]);
    assert_eq!(strict.status.code(), Some(1), "{}", show(&strict));
    assert!(text(&strict.stderr).contains(": error: lsc stands aside: "), "{}", show(&strict));
    let suite = dir.join("suite");
    std::fs::create_dir_all(suite.join("tests")).unwrap();
    std::fs::copy(dir.join("bad/main.lsc"), suite.join("tests/main.lsc")).unwrap();
    std::fs::write(suite.join("test_plain.lsc"), "fn main[log]():\n  log(\"plain\")\n").unwrap();
    let error = "error: suite/tests: lsc does not support a source that is not UTF-8 yet";
    for extra in [&[][..], &[("LSC_COMPILER", "lsc")]] {
        let tested = run(&dir, "lsc", &["test", "suite"], extra);
        assert_eq!(tested.status.code(), Some(1), "{extra:?}: {}", show(&tested));
        let out = text(&tested.stdout);
        assert!(out.contains("FAIL suite/tests (does not build)"), "{extra:?}: {}", show(&tested));
        assert!(
            out.lines().any(|l| l.starts_with("PASS suite/test_plain.lsc")),
            "{extra:?}: {}",
            show(&tested)
        );
        assert!(out.lines().any(|l| l == error), "{extra:?}: {}", show(&tested));
        assert_eq!(text(&tested.stderr), format!("{error}\n"), "{extra:?}: {}", show(&tested));
        assert!(!show(&tested).contains("stands aside"), "{extra:?}: {}", show(&tested));
    }
    let strict = run(&dir, "lsc", &["test", "suite"], &[("LSC_FRONT_DOOR", "off")]);
    assert_eq!(strict.status.code(), Some(1), "{}", show(&strict));
    assert!(text(&strict.stdout).contains("lsc stands aside: "), "{}", show(&strict));
    assert_eq!(text(&strict.stderr), "", "{}", show(&strict));
}

/// A binary started under another name, as `lsc-other`, is lsc as itself: the
/// front door reads neither `LSC_RUST` nor `LSC_COMPILER=rust`, so they
/// are no errors there, and a stand-aside keeps lsc's own line.
#[test]
fn lsc_under_another_name_stays_strict() {
    let dir = door("strict", "lsc-other");
    write_plain(&dir);
    let msl = run(
        &dir,
        "lsc-other",
        &["msl", "hello.lsc"],
        &[("LSC_RUST", dir.join("lsc-rust").to_str().unwrap())],
    );
    assert_eq!(msl.status.code(), Some(2), "{}", show(&msl));
    assert!(text(&msl.stderr).contains("`lsc msl` is not in this lsc yet"), "{}", show(&msl));
    let rust = run(&dir, "lsc-other", &["check", "hello.lsc"], &[("LSC_COMPILER", "rust")]);
    assert!(rust.status.success(), "{}", show(&rust));
    if write_aside(&dir, "lsc-other") {
        let strict = run(&dir, "lsc-other", &["build", "aside.lsc", "-o", "aside"], &[]);
        assert!(!strict.status.success() && show(&strict).contains("stands aside"), "{}", show(&strict));
    }
    assert_eq!(calls(&dir), "", "a binary named lsc-other started the Rust lsc");
}

/// A program that lsc refused at a gap of block calls until it was closed, and so
/// handed to the Rust lsc: a closure in a block function's body whose
/// copies in two regions carry different capability values, since one
/// caller holds `fs` whole and the other narrowed (compiler/lsc/bind.lsc, `regionClosing`).
const BLOCK_GAP: &str = "fn later[fs.read](path: str) -> str:\n  r <= fs.readTextStrict(path)\n  if r is IoError: return \"missing\"\n  \"read \" + r\n\nfn eachRead[fs.read](paths: List<str>, body: (str) -> unit):\n  read = p => later(p).await\n  for p in paths:\n    body(read(p))\n\nfn jailed[fs.read, log]():\n  await eachRead([\"/lsc-gap-none/a\"]): text =>\n    log(\"jailed: \" + text)\n\nfn main[fs, log]():\n  await eachRead([\"/lsc-gap-none/b\"]): text =>\n    log(\"main: \" + text)\n  await jailed[fs.read.under(\"/lsc-gap-none\"), log]()\n";

/// The block-call program that once was handed to the Rust lsc at its gap is lsc2's own now: the front door
/// builds and runs it with lsc2, and never starts an `lsc-rust` beside it. The one refusal left at
/// those copies, of copies that take or give different types, ends with
/// the gap's mark (`gapText`), as the earlier hand-off had this one's.
#[test]
fn a_block_call_gap_that_lsc_closed_stays_lscs() {
    let dir = door("block-gap", "lsc");
    std::fs::write(dir.join("gap.lsc"), BLOCK_GAP).unwrap();
    let built = run(&dir, "lsc", &["build", "gap.lsc", "-o", "gap"], &[]);
    assert!(built.status.success(), "{}", show(&built));
    assert!(!names_the_rust_lsc(&built), "{}", show(&built));
    let ran = run(&dir, "lsc", &["run", "gap.lsc"], &[]);
    assert!(ran.status.success(), "{}", show(&ran));
    assert!(!names_the_rust_lsc(&ran), "{}", show(&ran));
    assert_eq!(text(&ran.stdout), "main: missing\njailed: missing\n", "{}", show(&ran));
    assert_eq!(calls(&dir), "", "lsc handed the block-call program to the Rust lsc");
}

/// `lsc run --os-sandbox`: lsc2 starts the program under
/// the OS sandbox itself, with `proc.start`'s `confine:` and the grants
/// its own build wrote for `main`, so the run never reaches the Rust lsc,
/// strict or through the front door. lsc's errors for the flag stay lsc2's,
/// and after the first source the flag is the program's own word. The check that a child gets no more than
/// the program where the kernel has Landlock asked lsc's own sandbox code whether it
/// does, and went with it.
#[test]
fn lsc_runs_a_program_under_the_os_sandbox_itself() {
    let dir = door("os-sandbox", "lsc");
    write_plain(&dir);
    for extra in [&[("LSC_FRONT_DOOR", "off")][..], &[]] {
        let ran = run(&dir, "lsc", &["run", "--os-sandbox", "hello.lsc", "--", "x"], extra);
        assert!(!names_the_rust_lsc(&ran), "{extra:?}: {}", show(&ran));
        assert!(!text(&ran.stderr).contains("[lsc gap]"), "{extra:?}: {}", show(&ran));
        // This file runs on x86_64 Linux only; the refusals off Linux are
        // compiler/lsc/os_sandbox_texts.test.lsc's.
        assert!(ran.status.success(), "{extra:?}: {}", show(&ran));
        assert_eq!(text(&ran.stdout), "hello\n", "{extra:?}: {}", show(&ran));
    }
    assert_eq!(calls(&dir), "", "lsc handed a sandboxed run to the Rust lsc");
    // lsc's refusals of the flag are lsc2's too, word for word: no hand-off.
    for (words, said) in [
        (&["build", "--os-sandbox", "hello.lsc"][..], "`--os-sandbox` works only with `run`, not `build`"),
        (&["check", "--os-sandbox", "hello.lsc"][..], "`--os-sandbox` works only with `run`, not `check`"),
        (
            &["run", "--target", "node", "--os-sandbox", "hello.lsc"][..],
            "error: `--os-sandbox` confines a native program: drop `--target` (node has its own permission \
             model, which `lsc caps --target node` prints)\n",
        ),
        (&["run", "--os-sandbox", "--os-sandbox", "hello.lsc"][..], "error: `--os-sandbox` is given twice\n"),
        // The old spelling is refused
        // with the new one, for `run` and for any other command.
        (
            &["run", "--unstable-os-sandbox", "hello.lsc"][..],
            "`--unstable-os-sandbox` is now `--os-sandbox`: write `--os-sandbox`",
        ),
        (
            &["build", "--unstable-os-sandbox", "hello.lsc"][..],
            "`--unstable-os-sandbox` is now `--os-sandbox`: write `--os-sandbox`",
        ),
    ] {
        let refused = run(&dir, "lsc", words, &[]);
        assert_eq!(refused.status.code(), Some(1), "{words:?}: {}", show(&refused));
        assert!(!names_the_rust_lsc(&refused), "{words:?}: {}", show(&refused));
        assert!(text(&refused.stderr).contains(said), "{words:?}: {}", show(&refused));
    }
    // With `--opt-level` or `--timings` too, `check` and `caps` refuse
    // those first, in lsc's order: status 1 and no hand-off. The
    // check that the words were the Rust lsc's went with it.
    for words in [
        &["check", "--timings", "--os-sandbox", "missing.lsc"][..],
        &["check", "--os-sandbox", "--opt-level", "1", "missing.lsc"],
        &["check", "--opt-level=1", "--timings", "hello.lsc"],
        &["check", "--os-sandbox", "--", "--timings", "hello.lsc"],
        &["caps", "--target", "node", "--timings", "--os-sandbox", "hello.lsc"],
        &["caps", "--target", "node", "--os-sandbox", "--opt-level", "1", "hello.lsc"],
        &["caps", "--target", "node", "--os-sandbox", "hello.lsc"],
    ] {
        let refused = run(&dir, "lsc", words, &[]);
        assert_eq!(refused.status.code(), Some(1), "{words:?}: {}", show(&refused));
        assert!(!names_the_rust_lsc(&refused), "{words:?}: {}", show(&refused));
    }
    // After the first source, the flag is the program's own word.
    let own = run(&dir, "lsc", &["run", "hello.lsc", "--os-sandbox"], &[]);
    assert!(own.status.success(), "{}", show(&own));
    assert!(!names_the_rust_lsc(&own), "{}", show(&own));
    assert_eq!(text(&own.stdout), "hello\n", "{}", show(&own));
    assert_eq!(calls(&dir), "");
}

/// Reads `in/a.txt` and `b.txt`, and says which its `fs.read` refused.
const GRANTED_READER: &str = "fn shown[fs.read](path: str) -> str:
  r <= fs.readTextStrict(path)
  if r is IoError:
    if r is SandboxError: return path + \": refused\"
    return path + \": failed: \" + r.message
  path + \": \" + r

fn main[fs.read, log]():
  a <= shown(\"in/a.txt\")
  log(a)
  b <= shown(\"b.txt\")
  log(b)
";

/// `--grant` through the front door (tests/launch_grants.rs runs the `lsc` under test, whose
/// `LSC_TEST_COMPILER` keeps every command in one process): lsc started
/// as `lsc`, with none of the switches set, runs `build` and `check` in
/// its child lsc (front.lsc, `asideDoor`), which takes the grants from the
/// words the front door passes on, and `run` in this process. A granted
/// build's program refuses the read its grant leaves out, a check holds
/// the grants against `main`'s list, and the child's refusals of a grant
/// come out as lsc's errors, with status 1 and no program written.
#[test]
fn a_grant_holds_through_the_front_doors_child() {
    let dir = door("grants", "lsc");
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/a.txt"), "a").unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    std::fs::write(dir.join("reader.lsc"), GRANTED_READER).unwrap();
    let grants = ["--grant", "fs.read.under=./in", "--grant", "log"];
    let granted = "in/a.txt: a\nb.txt: refused\n";
    let built =
        run(&dir, "lsc", &[&["build"][..], &grants[..], &["reader.lsc", "-o", "granted"][..]].concat(), &[]);
    assert!(built.status.success(), "{}", show(&built));
    let program = Command::new(dir.join("granted")).current_dir(&dir).checked_output();
    assert_eq!(text(&program.stdout), granted, "{}", show(&program));
    // Without grants, `main` gets its `fs.read` whole, as before.
    let whole = run(&dir, "lsc", &["build", "reader.lsc", "-o", "whole"], &[]);
    assert!(whole.status.success(), "{}", show(&whole));
    let program = Command::new(dir.join("whole")).current_dir(&dir).checked_output();
    assert_eq!(text(&program.stdout), "in/a.txt: a\nb.txt: b\n", "{}", show(&program));
    // `run` takes them in this process, and so gives the same.
    let ran = run(&dir, "lsc", &[&["run"][..], &grants[..], &["reader.lsc"][..]].concat(), &[]);
    assert!(ran.status.success(), "{}", show(&ran));
    assert_eq!(text(&ran.stdout), granted, "{}", show(&ran));
    let checked = run(&dir, "lsc", &[&["check"][..], &grants[..], &["reader.lsc"][..]].concat(), &[]);
    assert!(checked.status.success(), "{}", show(&checked));
    for (words, said) in [
        (
            &["check", "--grant", "net", "reader.lsc"][..],
            "`--grant net` grants `net`, which `main` does not list",
        ),
        (
            &["build", "--grant", "fs.read.under=./in", "reader.lsc", "-o", "refused"][..],
            "`main` lists `log`, which no `--grant` grants",
        ),
        (&["build", "--grant", "fs.raed", "reader.lsc", "-o", "refused"][..], "`fs.raed` is no capability"),
        (
            &["build", "--target", "aarch64-none", "--grant", "log", "reader.lsc", "-o", "refused"][..],
            "`--grant` holds a native program so far: drop `--target aarch64-none`",
        ),
    ] {
        let refused = run(&dir, "lsc", words, &[]);
        assert_eq!(refused.status.code(), Some(1), "{words:?}: {}", show(&refused));
        assert!(text(&refused.stderr).contains(said), "{words:?}: {}", show(&refused));
    }
    assert!(!dir.join("refused").exists(), "a refused build wrote its program");
    assert_eq!(calls(&dir), "", "lsc started the Rust lsc's stand-in");
}

/// `f` of each item, on up to 8 threads, and no more than the jobs the host reserved
/// (`shared_lsc::reserved_jobs`), each holding one of the run's slots while it runs (`shared_lsc::run_slot`),
/// in the items' order.
fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads =
        std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(shared_lsc::reserved_jobs());
    let f = &f;
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(items.len().div_ceil(threads).max(1))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|item| {
                            let _slot = shared_lsc::run_slot();
                            f(item)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// The programs `team_tools_build_through_the_front_door` builds, from
/// tests/compiler_lsc_front/, each standing for a kind of team tool, with
/// the `--dep` words each is built with:
///
/// 1. folder_program, which links a module folder beside it, as a tool
///    does that once failed under `lsc` with a refusal from lsc2.
/// 2. flags_program, which links lsc/flags and reads a field of an optional
///    struct that holds a `str` with `?.`, and an optional `str` field
///    with a `?.` call. The tool it stands for once met a refusal on that
///    field read beside `crypto`; this stand-in has no `crypto`.
/// 3. dep_program, built with a `--dep` (`import deplib`).
///
/// The test once built every program under tools/ (434 on Nov 12 2026),
/// the same builds as the gaps test's part 1, with the same
/// lsc: in CI's pulls lanes it took 746 s, the longest test there, beside
/// gaps' four tool shards at 249 to 404 s. Gaps builds every tool, and CI
/// picks gaps for any change under tools/ (its pick rules' `folderReaders`).
/// The stand-ins here are small and public, so this test needs no tool,
/// and CI no longer picks it for a change under tools/.
const FRONT_DOOR_TOOLS: [(&str, &[(&str, &str)]); 3] = [
    ("tests/compiler_lsc_front/folder_program/main.lsc", &[]),
    ("tests/compiler_lsc_front/flags_program/main.lsc", &[]),
    ("tests/compiler_lsc_front/dep_program/main.lsc", &[("deplib", "tests/compiler_lsc_front/deplib")]),
];

/// The front door's builds of `FRONT_DOOR_TOOLS`, as `lsc build` builds
/// each from this checkout: lsc2 builds it, alone, now that the Rust lsc
/// is gone (an `lsc-rust` stand-in beside it is never started). After
/// native builds moved to lsc2, a team tool failed under `lsc` with a
/// refusal of lsc's, while the tests that then checked the tools with the
/// Rust lsc passed; with no Rust lsc to hand a program to, every program
/// must be lsc's own.
#[test]
fn team_tools_build_through_the_front_door() {
    let dir = door("tools", "lsc");
    let root = root();
    let found: Vec<(PathBuf, Vec<String>)> = FRONT_DOOR_TOOLS
        .iter()
        .map(|(program, deps)| {
            let words = deps
                .iter()
                .flat_map(|(name, at)| ["--dep".to_string(), format!("{name}={}", root.join(at).display())])
                .collect();
            (root.join(program), words)
        })
        .collect();
    for (path, _) in &found {
        assert!(path.is_file(), "{} is no program", path.display());
    }
    assert!(found.iter().any(|(_, deps)| !deps.is_empty()));
    let built = dir.join("built");
    std::fs::create_dir_all(&built).unwrap();
    let outcomes = in_parallel(&found, |(path, deps)| {
        let relative = path.strip_prefix(&root).unwrap().to_str().unwrap().to_string();
        let out = built.join(relative.replace('/', "_"));
        let mut words = vec!["build".to_string()];
        words.extend(deps.iter().cloned());
        words.push(relative.clone());
        words.extend(["-o".to_string(), out.to_str().unwrap().to_string()]);
        let mut command = command(&dir, "lsc", &[], &[]);
        command.current_dir(&root).args(&words);
        let output = cpu_limit::run(&mut command, LIMIT)
            .unwrap_or_else(|error| panic!("lsc {}: {error}", words.join(" ")));
        let wrote = out.is_file();
        let _ = std::fs::remove_file(&out);
        if output.status.success() && wrote && !names_the_rust_lsc(&output) {
            Ok(())
        } else {
            Err(format!("lsc {}:\n{}", words.join(" "), show(&output)))
        }
    });
    let failed: Vec<&String> = outcomes.iter().filter_map(|o| o.as_ref().err()).collect();
    eprintln!("{} of {} programs built by lsc", found.len() - failed.len(), found.len());
    assert_eq!(calls(&dir), "", "lsc started the Rust lsc's stand-in");
    assert!(
        failed.is_empty(),
        "{} of {} programs do not build through the front door, `lsc` alone, now that the \
         Rust lsc is gone: make lsc build each (an internal error is lsc's to fix), or rewrite the \
         program where it uses a construct lsc says it does not support yet:\n\n{}",
        failed.len(),
        found.len(),
        failed.iter().map(|f| f.as_str()).collect::<Vec<_>>().join("\n")
    );
}

/// lsc returns once its command child has written its status, all its
/// work done, without waiting for the child's exit (front.lsc,
/// `childStatusWritten`; run.lsc, `waitStatusForwarding`). The child is held
/// 8 s after its status (`LSC_CHILD_TEST_HOLD_MS`), standing in for a child
/// with gigabytes to free that takes long to exit:
/// - lsc returns well before the hold ends, and its standard output and
///   error reach end of file then (this test reads both to their end), so
///   a pipe reader is not held either. On Linux the child is tied
///   (`fixChildTied`), so once lsc returns the kernel ends the held child,
///   as it ends a child still freeing its memory: nothing of the child's
///   is left to run by then (front.test.lsc, "leaves nothing for after
///   main returns");
/// - a second build started at once builds and its program runs: no lock or
///   half-written entry of the first child stands in its way;
/// - under `LSC_CHILD_WAIT=on`, the kill switch, lsc waits out the hold.
#[test]
fn lsc_returns_once_its_child_has_written_its_status() {
    let dir = door("child-status", "lsc");
    write_plain(&dir);
    let off = [("LSC_SERVER", "off")];
    let warm = run(&dir, "lsc", &["build", "hello.lsc", "-o", "hello"], &off);
    assert!(warm.status.success(), "{}", show(&warm));
    let held = [("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD_MS", "8000")];
    let began = std::time::Instant::now();
    let first = run(&dir, "lsc", &["build", "hello.lsc", "-o", "first"], &held);
    let returned = began.elapsed();
    assert!(first.status.success(), "{}", show(&first));
    assert!(
        returned < std::time::Duration::from_secs(6),
        "lsc waited {returned:?} for a child held 8 s after its status: {}",
        show(&first)
    );
    let second = run(&dir, "lsc", &["build", "two.lsc", "-o", "second"], &off);
    assert!(second.status.success(), "{}", show(&second));
    assert!(
        began.elapsed() < std::time::Duration::from_secs(8),
        "the second build waited on the held child: {:?}",
        began.elapsed()
    );
    let ran = Command::new(dir.join("first")).checked_output();
    assert_eq!(text(&ran.stdout), "hello\n");
    let ran = Command::new(dir.join("second")).checked_output();
    assert_eq!((ran.status.code(), text(&ran.stdout)), (Some(2), "ran\n".to_string()));
    let waits = [("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD_MS", "3000"), ("LSC_CHILD_WAIT", "on")];
    let began = std::time::Instant::now();
    let waited = run(&dir, "lsc", &["build", "hello.lsc", "-o", "waited"], &waits);
    assert!(waited.status.success(), "{}", show(&waited));
    assert!(
        began.elapsed() >= std::time::Duration::from_secs(3),
        "LSC_CHILD_WAIT=on returned before the child's exit: {:?}",
        began.elapsed()
    );
}

/// The names in `dir` that are lsc's hidden old programs, `.<name>.lsc-old-<n>`.
fn old_programs(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".lsc-old-"))
        .collect();
    names.sort();
    names
}

/// A build that swaps its program into `-o` removes the old one after its
/// child has written the status (`LSC_ASIDE_AFTER_STATUS`), not before:
/// - with the child held 3 s after its status, lsc has returned while the
///   old program is still there, and the child, tied to lsc, never gets to
///   remove it; on a system that does not tie it the hold ends first, so the
///   check is made as lsc returns;
/// - the next build that swaps into that `-o` sweeps it;
/// - with the switch off, the old program is gone when lsc returns, as
///   before;
/// - with `LSC_CHILD_WAIT=on`, which writes no status, it is removed as the
///   build ends, as before.
#[test]
fn the_old_output_is_removed_after_the_childs_status() {
    let dir = door("aside-after-status", "lsc");
    write_plain(&dir);
    let off = [("LSC_SERVER", "off")];
    let held = [("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD_MS", "3000")];
    let first = run(&dir, "lsc", &["build", "hello.lsc", "-o", "prog"], &off);
    assert!(first.status.success(), "{}", show(&first));
    // A different program to the same output: a swap, with a hold.
    let second = run(&dir, "lsc", &["build", "two.lsc", "-o", "prog"], &held);
    assert!(second.status.success(), "{}", show(&second));
    assert_eq!(old_programs(&dir).len(), 1, "the old program was not left for after the status");
    // Another swap, with nothing held, sweeps it.
    let waits = [("LSC_SERVER", "off"), ("LSC_CHILD_WAIT", "on")];
    let third = run(&dir, "lsc", &["build", "hello.lsc", "-o", "prog"], &waits);
    assert!(third.status.success(), "{}", show(&third));
    assert_eq!(old_programs(&dir), Vec::<String>::new(), "the next build did not sweep it");
    // The kill switch: removed before the status, so gone while the child is held.
    let switched =
        [("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD_MS", "3000"), ("LSC_ASIDE_AFTER_STATUS", "off")];
    let fourth = run(&dir, "lsc", &["build", "two.lsc", "-o", "prog"], &switched);
    assert!(fourth.status.success(), "{}", show(&fourth));
    assert_eq!(old_programs(&dir), Vec::<String>::new(), "the switch off left the old program");
    // `LSC_CHILD_WAIT=on` writes no status: removed as the build ends.
    let fifth = run(&dir, "lsc", &["build", "hello.lsc", "-o", "prog"], &waits);
    assert!(fifth.status.success(), "{}", show(&fifth));
    assert_eq!(old_programs(&dir), Vec::<String>::new(), "LSC_CHILD_WAIT=on left the old program");
    let ran = Command::new(dir.join("prog")).checked_output();
    assert_eq!(text(&ran.stdout), "hello\n");
}

/// A command child that dies before it writes its status fails the
/// command, as before: here the child is `/bin/sleep 120`
/// (`LSC_CHILD_TEST_HOLD=front`), which writes none, and it is killed.
#[test]
fn a_child_that_dies_before_its_status_fails_the_command() {
    let dir = door("child-dies", "lsc");
    write_plain(&dir);
    let lsc = command(
        &dir,
        "lsc",
        &["build", "hello.lsc", "-o", "hello"],
        &[("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD", "front")],
    )
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .spawn()
    .unwrap();
    let parent = lsc.id().to_string();
    let began = std::time::Instant::now();
    let mut killed = false;
    while !killed && began.elapsed() < std::time::Duration::from_secs(60) {
        let found = Command::new("pgrep").args(["-P", &parent, "-x", "sleep"]).checked_output();
        let pid = text(&found.stdout).trim().to_string();
        if !pid.is_empty() {
            killed = Command::new("kill").args(["-KILL", &pid]).checked_status().success();
        } else {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    assert!(killed, "the held child never started");
    let output = lsc.wait_with_output().unwrap();
    assert!(!output.status.success(), "a child killed before its status passed: {}", show(&output));
}

/// What a command child prints is all in its output files when it writes
/// its status, so lsc, returning then, relays every byte of it: a long
/// output (`lsc doc guide`, from a child held 3 s after its status) is the
/// same, byte for byte, as with `LSC_CHILD_WAIT=on`, which reads it only
/// after the child's exit.
#[test]
fn a_childs_whole_output_is_relayed_at_its_status() {
    let dir = door("child-output", "lsc");
    let held = [("LSC_SERVER", "off"), ("LSC_CHILD_TEST_HOLD_MS", "3000")];
    let early = run(&dir, "lsc", &["doc", "guide"], &held);
    assert!(early.status.success(), "{}", show(&early));
    let waited = run(&dir, "lsc", &["doc", "guide"], &[("LSC_SERVER", "off"), ("LSC_CHILD_WAIT", "on")]);
    assert!(waited.status.success(), "{}", show(&waited));
    assert!(waited.stdout.len() > 10_000, "the guide is short: {} bytes", waited.stdout.len());
    assert_eq!(early.stdout, waited.stdout, "the output relayed at the status differs from the whole");
    assert_eq!(early.stderr, waited.stderr, "the error output relayed at the status differs");
}

/// The front door captures its command child's stdout and stderr over pipes
/// rather than scratch files in `TMPDIR`, so a full `TMPDIR` (reproduced
/// rootlessly with `RLIMIT_FSIZE=0` and `SIGXFSZ` ignored, which fails regular
/// file writes just like `ENOSPC` while leaving pipes unaffected) neither
/// silences warnings or errors nor turns exit 0 into a silent exit 1.
#[test]
fn a_front_door_child_relays_output_when_tmpdir_cannot_hold_files() {
    let dir = door("front-pipes", "lsc");
    // Generate >65,536 bytes of warnings on stderr so concurrent draining past
    // the 64 KiB kernel pipe buffer is exercised on stderr as well as stdout.
    let mut big_warn = String::from("fn main[log]():\n  let total = 0\n");
    for i in 0..1_200 {
        big_warn.push_str(&format!("  myCount{i} = {i}\n  now total = total.add(myCount{i}, saturate)\n"));
    }
    big_warn.push_str("  log(f'${total}')\n");
    std::fs::write(dir.join("big_warn.lsc"), big_warn).unwrap();
    std::fs::write(dir.join("bad_type.lsc"), "fn main[log]():\n  x: int = \"oops\"\n  log(f'${x}')\n")
        .unwrap();
    let run_fsize_zero = |words: &[&str]| -> Output {
        let mut cmd = Command::new("/bin/sh");
        cmd.current_dir(&dir)
            .env("HOME", &dir)
            .env("TMPDIR", &dir)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("LSC_SERVER", "off")
            .env("LSC_TIMINGS_LOG", "off")
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env_remove("LSC_FRONT_DOOR")
            .env_remove("LSC_TEST_COMPILER")
            .env_remove("LSC_COMPILER")
            .env_remove("LSC_RUST")
            .arg("-c")
            .arg("trap '' XFSZ; ulimit -f 0; exec \"$@\"")
            .arg("--")
            .arg(dir.join("lsc"))
            .args(words);
        cmd.checked_output()
    };
    let checked = run_fsize_zero(&["check", "big_warn.lsc"]);
    assert_eq!(checked.status.code(), Some(0), "{}", show(&checked));
    assert!(
        checked.stderr.len() > 65_536 && text(&checked.stderr).contains("warning:"),
        "stderr warnings were truncated or lost ({} bytes): {}",
        checked.stderr.len(),
        show(&checked)
    );
    let failed = run_fsize_zero(&["check", "bad_type.lsc"]);
    assert_eq!(failed.status.code(), Some(1), "{}", show(&failed));
    assert!(
        text(&failed.stderr).contains("error:"),
        "compile error was silenced when TMPDIR could not hold files: {}",
        show(&failed)
    );
    let doc = run_fsize_zero(&["doc", "all"]);
    assert_eq!(doc.status.code(), Some(0), "{}", show(&doc));
    assert!(
        doc.stdout.len() > 65_536,
        "stdout past 64 KiB pipe buffer was truncated or lost: {} bytes\n{}",
        doc.stdout.len(),
        show(&doc)
    );
}
