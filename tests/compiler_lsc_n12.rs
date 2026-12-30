//! lsc builds itself, the project plan's N12. Stage 1 is lsc
//! as a release builds it (tests/support/lsc.rs: the seed `LSC_TEST_SEED`
//! names, else the `lsc` on `PATH`; it was the Rust lsc until that went),
//! stage 2 is lsc as stage 1 builds it, and stage 3 is lsc as stage 2
//! builds it. Stage 3 is stage 2, byte for byte: this checkout's lsc,
//! built by itself, checks and lowers all of compiler/lsc as the release's
//! build of it does, within its heap. Stage 2's build also reports its field
//! borrows (`LSC_BORROW_FIELDS_REPORT`), and none of lsc's hot lowering
//! helpers may count a borrow it does not take.

#[path = "support/comments.rs"]
mod comments;
#[path = "support/docstrings.rs"]
mod docstrings;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use shared_lsc::{cpu_limit, lsc};

/// The CPU time a stage's build of compiler/lsc may take: about ten
/// times what one takes. On Oct 13 on a build host, at load 35, stage 1 built
/// stage 2 in 55 s and 700 MB, and stage 2 built stage 3 in 64 s and
/// 1.9 GB. CPU time grows with the host's load, so 300 s failed on busy
/// hosts while the fixed point held (Nov 6, the maintainers' call).
const STAGE_LIMIT: Duration = Duration::from_secs(600);

/// lsc's `--target` for this host, so that stage 2 runs here: on x86_64
/// and arm64 Linux, the tests' own word for it
/// (tests/support/lsc_build.rs, `HOST_TARGET`, as the release tool's
/// `lsc2TargetWord` names it); None elsewhere, an Apple Silicon Mac
/// included, where no run of the stages is checked. lsc builds for x86_64
/// Linux unless told otherwise; on an arm64 Linux host, such as the release
/// gate's gbox-1, exec of that file fails with ENOEXEC, and the C library
/// then hands it to /bin/sh. On a Mac,
/// stage 2 is an arm64 Mach-O that calls nothing in libSystem,
/// and now lsc builds scheduled programs there too. The Mac's arm stays
/// off: with it on, this test failed on a macOS CI host on Nov 16 (stage 3
/// is not stage 2), which fits a macOS binary still changing with
/// its `-o` name (AGENTS.md, engineering goal 6), since the stages are
/// written as `stage2` and `stage3`. That cause is not confirmed yet.
fn host_target() -> Option<&'static str> {
    if cfg!(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64")
    )) {
        Some(shared_lsc::HOST_TARGET)
    } else {
        None
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test's stages.
fn scratch() -> PathBuf {
    // In the home made for this checkout, so stage 2 reads this checkout's
    // runtime wherever the target directory is (tests/support/lsc.rs).
    shared_lsc::homed_scratch("compiler-lsc-n12-stages")
}

/// `compiler` builds compiler/lsc for `target` to `out`, with `env` set for
/// the build; `what` names the build in a failure. Gives the build's
/// standard error.
fn build(compiler: &Path, target: &str, out: &Path, what: &str, env: &[(&str, &str)]) -> String {
    let mut command = Command::new(compiler);
    // A stack arena, as tests/support/lsc.rs builds stage 1: lsc is a
    // scheduled program.
    command.current_dir(root()).args(["--stack", "1_gib", "--target", target, "compiler/lsc", "-o"]).arg(out);
    for (name, value) in env {
        command.env(name, value);
    }
    let output = cpu_limit::run(&mut command, STAGE_LIMIT).unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(
        output.status.success(),
        "{what}: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The lowering helpers that `LSC_BORROW_FIELDS_REPORT`'s hot line counts
/// (compiler/lsc/borrow_fields.lsc, `hotHelpers`), the six whose `Env` and
/// `TypeFacts` copies a profile of lsc's own lowering named.
const HOT_HELPERS: [&str; 6] =
    ["branchValue", "discardFresh", "fitTo", "heldTargets", "ownFitted", "returnValue"];

/// The field borrows of `LSC_BORROW_FIELDS_REPORT`'s hot line in `stderr`,
/// a build's standard error, that the analysis counted and did not borrow,
/// each as `name counted/borrowed`; panics where the line is missing or does
/// not name each of `HOT_HELPERS` once.
fn dropped_hot_borrows(stderr: &str) -> Vec<String> {
    let prefix = "lsc borrow-fields hot (counted/borrowed): ";
    let line = stderr
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in the build's standard error:\n{stderr}"));
    let mut names = Vec::new();
    let mut dropped = Vec::new();
    for entry in line.split(", ").filter(|entry| !entry.is_empty()) {
        let (name, counts) = entry.split_once(' ').unwrap_or_else(|| panic!("`{entry}` in `{line}`"));
        let (counted, borrowed) = counts.split_once('/').unwrap_or_else(|| panic!("`{entry}` in `{line}`"));
        let counted: u64 = counted.parse().unwrap_or_else(|_| panic!("`{entry}` in `{line}`"));
        let borrowed: u64 = borrowed.parse().unwrap_or_else(|_| panic!("`{entry}` in `{line}`"));
        names.push(name.to_string());
        if borrowed != counted {
            dropped.push(entry.to_string());
        }
    }
    names.sort();
    assert_eq!(
        names, HOT_HELPERS,
        "the hot line names other helpers than borrow_fields.lsc's `hotHelpers` and this test: a renamed or moved helper is renamed in both"
    );
    dropped
}

#[test]
fn lsc_builds_itself_to_the_same_bytes() {
    let Some(target) = host_target() else {
        eprintln!("no run of lsc's stages is checked on this host; the stages are not built");
        return;
    };
    let directory = scratch();
    let stage2 = directory.join("stage2");
    let stage3 = directory.join("stage3");
    build(lsc(), target, &stage2, "stage 1's build of compiler/lsc", &[]);
    // Stage 2 says how many field borrows its analysis gave lsc's own hot
    // lowering helpers (`LSC_BORROW_FIELDS_REPORT`, compiler/lsc/
    // borrow_fields.lsc, `printBorrowReport`), which writes nothing the
    // build makes; the build cache stays off, so the build reaches it.
    let report = build(
        &stage2,
        target,
        &stage3,
        "stage 2's build of compiler/lsc",
        &[("LSC_BORROW_FIELDS_REPORT", "1"), ("LSC_BUILD_CACHE", "off")],
    );
    // Each borrow the analysis counts in them, it borrows (`0/6`
    // dropped): under `LSC_BORROW_FIELDS_INTRA_FILE=on`, the default, a
    // `mut l: Lowering` passed across files may write any field of it, so a
    // local bound to `l.facts` in one of them copies `TypeFacts`, retaining
    // and releasing its ~96 shared buffers on each call, rather than borrow
    // it: on compiler/lsc that once made `lowerProgramFrom` 32.6% slower.
    // Pass the facts the frame holds instead
    // (compiler/lsc/lower.lsc, `Frame`).
    let dropped = dropped_hot_borrows(&report);
    assert!(
        dropped.is_empty(),
        "stage 2's analysis dropped field borrows in lsc's hot lowering helpers: {dropped:?}; pass the frame's facts (`f.facts`) or a `facts` parameter rather than binding `l.facts`"
    );
    let two = std::fs::read(&stage2).unwrap();
    let three = std::fs::read(&stage3).unwrap();
    let first = two.iter().zip(&three).position(|(a, b)| a != b).unwrap_or(two.len().min(three.len()));
    assert!(
        two == three,
        "stage 3 ({} bytes) is not stage 2 ({} bytes): the first byte that differs is at {first}",
        three.len(),
        two.len()
    );
    stage2_commands_run(&stage2, &directory);
    // The stages take about 44 MB; a failed run keeps them to read.
    std::fs::remove_dir_all(&directory).ok();
}

/// A smoke of stage 2's own commands, which stage 1's tests
/// (tests/compiler_lsc_driver.rs) never run: `lsc msl`,
/// dropped at R-day, with no argument, a file, a directory and `--help`,
/// prints the one line that says to use lsc's last Rust release, nothing
/// on standard output, and exits 2, as
/// `compiler_lsc_driver::msl_says_to_use_the_last_rust_release` holds
/// stage 1 to.
fn stage2_commands_run(stage2: &Path, directory: &Path) {
    let file = directory.join("a.lsc");
    std::fs::write(&file, "fn main[log]():\n  log(\"a\")\n").unwrap();
    let file = file.to_string_lossy().into_owned();
    let folder = directory.to_string_lossy().into_owned();
    for args in [&["msl"][..], &["msl", file.as_str()], &["msl", folder.as_str()], &["msl", "--help"]] {
        let got = Command::new(stage2)
            .current_dir(directory)
            .args(args)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .output()
            .unwrap_or_else(|error| panic!("stage 2 {args:?}: {error}"));
        assert_eq!(
            String::from_utf8_lossy(&got.stderr),
            "`lsc msl` is not in this lsc yet: Metal shader text for `gpu fn` kernels needs lsc's last Rust release for now\n",
            "stage 2 {args:?}"
        );
        assert!(got.stdout.is_empty(), "stage 2 {args:?}: {}", String::from_utf8_lossy(&got.stdout));
        assert_eq!(got.status.code(), Some(2), "stage 2 {args:?}");
    }
}

/// The directories lsc is built from: compiler/lsc, each package its
/// package.lock names, and runtime/, which every program holds.
fn lsc_sources() -> Vec<PathBuf> {
    let package = root().join("compiler/lsc");
    let lock = std::fs::read_to_string(package.join("package.lock")).unwrap();
    let mut directories = vec![package.clone(), root().join("runtime")];
    for line in lock.lines() {
        if let Some((_, path)) = line.split_once(" path ") {
            directories.push(package.join(path.trim()));
        }
    }
    directories
}

/// Each `.lsc` file under `directory`, less tests: `tests` directories and
/// `.test.lsc` files, which no build of lsc reads. Less
/// compiler/lsc/carried/ too, which `carried_modules` reads by its own
/// rule: a hidden module there joins a program only when the program uses
/// it.
fn sources_in(directory: &Path, files: &mut Vec<PathBuf>) {
    let carried = root().join("compiler/lsc/carried");
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" && path != carried {
                sources_in(&path, files);
            }
        } else if name.ends_with(".lsc") && !name.ends_with(".test.lsc") {
            files.push(path);
        }
    }
}

/// The hidden modules in compiler/lsc/carried/ that lsc's own build may
/// link (modules.lsc, `hiddenModules`): every one but fs_walk.lsc, the
/// half of the `fs` module that only a program calling `fs.walk` links.
/// lsc links the other half, fs_listing.lsc, into itself, since
/// run_manifest.lsc calls `fs.listInfo`, and lowering compiles every
/// function of a module it links, called or not.
fn carried_modules() -> Vec<PathBuf> {
    let mut modules = Vec::new();
    for entry in std::fs::read_dir(root().join("compiler/lsc/carried")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with(".lsc") && name != "fs_walk.lsc" {
            modules.push(path);
        }
    }
    modules
}

/// lsc has no generator: no function returns a `Seq<T>`, and no line
/// yields, in its own source or in a hidden module it may link
/// (`carried_modules`). So lsc2's source built by two lscs that lower
/// generators differently gives the same bytes, and stage 2 still equals
/// stage 3. A PR that gives lsc a generator drops this test, and
/// checks later changes to generator lowering by what lsc does rather
/// than by its self-build's bytes. A hidden module's generator goes in a
/// file of its own that only a program calling it links, as `fs.walk`'s
/// does, and lsc's own source never calls `fs.walk`.
#[test]
fn lsc_has_no_generator() {
    let mut files = Vec::new();
    for directory in lsc_sources() {
        sources_in(&directory, &mut files);
    }
    assert!(files.len() > 100, "only {} files under {:?}", files.len(), lsc_sources());
    let mut walks = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for n in walk_calls(&text) {
            walks.push(format!("{}:{}", file.display(), n));
        }
    }
    assert!(walks.is_empty(), "lsc's sources call fs.walk, which links its generator:\n{}", walks.join("\n"));
    let modules = carried_modules();
    assert!(
        modules.iter().any(|m| m.ends_with("fs_listing.lsc")),
        "no fs_listing.lsc among the hidden modules: {modules:?}"
    );
    files.extend(modules);
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for n in generator_lines(&text) {
            found.push(format!("{}:{}", file.display(), n));
        }
    }
    assert!(found.is_empty(), "lsc's sources hold a generator:\n{}", found.join("\n"));
}

/// `line`'s code: the line with the text inside each string literal, `"`
/// or `'` (an f-string's), left out, quotes kept. A help line that shows
/// `fs.walk(dir)` in a string is no call.
fn code_of(line: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in line.chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                    out.push(c);
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

/// The lines, from 1, of `text` whose code (`code_of`) calls `fs.walk`,
/// comments left out.
fn walk_calls(text: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    // A docstring's lines are bare text, not code.
    let in_doc = docstrings::docstring_mask(text);
    for (n, line) in text.lines().enumerate() {
        if in_doc.get(n).copied().unwrap_or(false) {
            continue;
        }
        let code = code_of(line);
        if !comments::is_comment(code.trim_start()) && code.contains("fs.walk(") {
            lines.push(n + 1);
        }
    }
    lines
}

/// The lines, from 1, of `text` whose code (`code_of`) yields or returns a
/// `Seq<T>`, comments left out.
fn generator_lines(text: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let in_doc = docstrings::docstring_mask(text);
    for (n, line) in text.lines().enumerate() {
        let full = code_of(line);
        let code = full.trim_start();
        if comments::is_comment(code) || in_doc.get(n).copied().unwrap_or(false) {
            continue;
        }
        let yields = code == "yield"
            || code.starts_with("yield ")
            || code.contains(": yield ")
            || code.ends_with(": yield");
        if yields || code.contains("-> Seq<") {
            lines.push(n + 1);
        }
    }
    lines
}

/// The scans read code, not strings or comments: a help line that shows
/// `fs.walk(dir)` is no call, and main's fs_listing.lsc before a later fix, with
/// `walk` in it, holds a generator the scan finds (its signature and its
/// `yield`s).
#[test]
fn the_generator_scans_read_code() {
    assert_eq!(code_of(r#"x = "write `fs.walk(dir)`""#), r#"x = """#);
    assert_eq!(code_of("x = f'lsc\\'s ${y}' + \"it's\""), "x = f'' + \"\"");
    let help =
        "    return \"write `for entry in fs.walk(dir):`; it's sorted\"\n// fs.walk(dir) in a comment\n";
    assert!(walk_calls(help).is_empty(), "{:?}", walk_calls(help));
    assert_eq!(walk_calls("  for entry in fs.walk(dir, follow: false):\n"), vec![1]);
    let walk = "pub fn walk[fs.read](dir: str, follow: bool) -> Seq<DirEntry | IoError>:\n  names <= fs.list(dir)\n  if names is IoError:\n    yield names\n  x = \"yield to it\"\n";
    assert_eq!(generator_lines(walk), vec![1, 4]);
}
