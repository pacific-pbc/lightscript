//! `lsc run` builds in `$TMPDIR/lsc-run-<random>/` where there is no cache
//! home, else in lsc's own `lsc/tmp/` (compiler/lsc2/run.lsc,
//! `buildScratchDir`; the Rust lsc's src/cache_dir.rs, `scratch`), and
//! `lsc run --target node` writes its script to
//! `$TMPDIR/lsc-run-js-<random>/`: under `/tmp` when `TMPDIR` is empty or
//! relative, never in the working directory. `std::env::temp_dir` returns such a `TMPDIR` as it is.
//! The Rust lsc's clang, which made its own temporary files in `TMPDIR`,
//! got `/tmp` too; lsc runs no clang (run.lsc, `ignoredVariables`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Lists the working directory: the count, then each name.
const LISTS: &str = "fn main[fs, log]() -> int in 0..255 | IoError:
  r <= fs.list(\".\")
  names = r!
  _ <= log.out(names.length())
  for name in names:
    _ <= log.out(name)
  0
";

/// A fresh folder with the program and an empty `cwd/`.
fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("run-temp-dir").join(name);
    if dir.exists() {
        std::fs::set_permissions(dir.join("cwd"), std::fs::Permissions::from_mode(0o755)).ok();
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(dir.join("cwd")).unwrap();
    std::fs::write(dir.join("lists.lsc"), LISTS).unwrap();
    dir
}

fn run(source: &Path, cwd: &Path, target: Option<&str>, tmpdir: &str) -> Output {
    run_cached(source, cwd, target, tmpdir, None)
}

/// `run`, with `XDG_CACHE_HOME` set to `cache` where one is given, else
/// with none, so that under cargo there is no cache home.
fn run_cached(source: &Path, cwd: &Path, target: Option<&str>, tmpdir: &str, cache: Option<&Path>) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command.arg("run");
    match cache {
        Some(cache) => command.env("XDG_CACHE_HOME", cache),
        None => command.env_remove("XDG_CACHE_HOME"),
    };
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    command
        .arg(source)
        .current_dir(cwd)
        .env("TMPDIR", tmpdir)
        .env("LSC_RUN_CACHE", "off")
        .env_remove("LSC_RUN_CACHE_LOG")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs the program natively and on node, with `TMPDIR` empty and relative:
/// each run succeeds and sees an empty working directory.
fn runs_see_an_empty_folder(dir: &Path) {
    let cwd = dir.join("cwd");
    for target in [None, Some("node")] {
        for tmpdir in ["", "tmp"] {
            let label = format!("--target {} with TMPDIR={tmpdir:?}", target.unwrap_or("native"));
            let output = run(&dir.join("lists.lsc"), &cwd, target, tmpdir);
            assert!(output.status.success(), "{label}: {}", text(&output.stderr));
            assert_eq!(text(&output.stdout), "0\n", "{label}: the program saw lsc's folder");
        }
    }
}

#[test]
fn an_empty_or_relative_tmpdir_puts_no_run_folder_in_the_working_directory() {
    let dir = workspace("lists");
    runs_see_an_empty_folder(&dir);
    assert_eq!(std::fs::read_dir(dir.join("cwd")).unwrap().count(), 0, "lsc left a folder");
}

/// Before, lsc's folder, and then clang's temporary files, went to the
/// working directory, and a run from a folder it cannot write failed with
/// "Permission denied".
#[test]
fn an_empty_or_relative_tmpdir_runs_from_a_read_only_folder() {
    let dir = workspace("read-only");
    let cwd = dir.join("cwd");
    std::fs::set_permissions(&cwd, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root passes the folder's mode, so the refusal needs another user.
    if std::fs::create_dir(cwd.join("probe")).is_err() {
        runs_see_an_empty_folder(&dir);
    }
    std::fs::set_permissions(&cwd, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Prints the path of the program that runs: the build or the node script.
const WHERE: &str = "fn main[args, log]() -> null:
  _ <= log.out(args.executable() ?: \"none\")
";

/// The run folder that holds `printed`, the program a run started: a
/// native build the run keeps no copy of runs as `named/<name>` in it, so
/// its process has the source's name (compiler/lsc2/run.lsc,
/// `namedScratchProgram`), and node's module is in it itself.
fn run_folder(printed: &Path, native: bool) -> &Path {
    let parent = printed.parent().unwrap();
    if !native {
        return parent;
    }
    assert_eq!(parent.file_name().unwrap(), "named", "{printed:?}");
    parent.parent().unwrap()
}

/// Each run folder is a new one with a random name, so a folder that
/// another user made in a shared `/tmp` is never used, and it is gone after
/// the run. The native
/// program runs as `named/where`, after its source `where.lsc`.
#[test]
fn each_run_folder_is_new_with_a_random_name_and_removed() {
    let dir = workspace("random");
    std::fs::write(dir.join("where.lsc"), WHERE).unwrap();
    let tmp = dir.join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    for (target, prefix, file) in [(None, "lsc-run-", "where"), (Some("node"), "lsc-run-js-", "program.mjs")]
    {
        let output = run(&dir.join("where.lsc"), &dir.join("cwd"), target, tmp.to_str().unwrap());
        assert!(output.status.success(), "{prefix}: {}", text(&output.stderr));
        let printed = PathBuf::from(text(&output.stdout).trim());
        assert_eq!(printed.file_name().unwrap(), file, "{printed:?}");
        let folder = run_folder(&printed, target.is_none());
        assert_eq!(folder.parent().unwrap(), tmp, "{printed:?}");
        let name = folder.file_name().unwrap().to_str().unwrap();
        let random = name.strip_prefix(prefix).unwrap_or_else(|| panic!("{name}"));
        assert!(random.len() == 32 && random.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
        // The run folder goes. (The Rust lsc left a clang slot folder in
        // `TMPDIR` where `LSC_CLANG_JOBS` was set; lsc ignores that
        // variable, run.lsc's `ignoredVariables`.)
        assert!(!folder.exists(), "{name} was not removed");
    }
    // With a cache home, a native build that no cache keeps is made in
    // lsc's own `lsc/tmp/`, which the OS sandbox leaves out of a confined
    // program's `fs.write`, and is gone after the run too.
    let cache = dir.join("cache");
    let output =
        run_cached(&dir.join("where.lsc"), &dir.join("cwd"), None, tmp.to_str().unwrap(), Some(&cache));
    assert!(output.status.success(), "{}", text(&output.stderr));
    let printed = PathBuf::from(text(&output.stdout).trim());
    assert_eq!(printed.file_name().unwrap(), "where", "{printed:?}");
    let folder = run_folder(&printed, true);
    assert_eq!(folder.parent().unwrap(), cache.join("lsc").join("tmp"), "{printed:?}");
    assert!(folder.file_name().unwrap().to_str().unwrap().starts_with("lsc-run-"), "{printed:?}");
    assert!(!folder.exists(), "{printed:?} was not removed");
}
