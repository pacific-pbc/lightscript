//! `lsc2 fmt --write` (compiler/lsc2/fmt_write.lsc), checked against
//! fixed expectations: it stands aside, writing nothing, on a mode it
//! cannot keep, and writes the file a `./` path names.
//!
//! Its comparisons with `lsc fmt`, of every committed `.lsc` file and the
//! cases of the formatter's Rust unit tests (tests/compiler_lsc2_fmt/), and
//! the check that compiler/lsc2/usage.lsc is the Rust lsc's `USAGE`, went
//! with the Rust lsc's sources.

use shared_lsc2::cpu_limit;
#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc2::lsc2;

/// How much CPU time one `fmt` of one file may take. lsc2 formatted
/// compiler/lsc2/typer.lsc, 530 kB before its split,
/// in about 3 s.
const FILE_LIMIT: Duration = Duration::from_secs(60);

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-fmt")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Runs `command` in `dir`, with no stdin, failing the test if it takes
/// more than `FILE_LIMIT` of CPU time, or `cpu_limit::wall_limit` of that by
/// the clock (tests/cpu_limit/).
fn within_limit(command: &mut Command, dir: &Path, what: &str) -> Output {
    cpu_limit::run(command.current_dir(dir).stdin(Stdio::null()), FILE_LIMIT)
        .unwrap_or_else(|error| panic!("{what} {error}"))
}

const MESSY: &str = "fn main[log](){ print( 1 ) }\n";
const CLEAN: &str = "fn main[log]():\n  print(1)\n";

/// The files under `dir`, by path relative to it, with their bytes and
/// mode: what `--write` left there, temporary files included.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>, u32)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>, u32)>) {
        let mut entries: Vec<_> =
            std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).collect();
        entries.sort();
        for path in entries {
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(&path, base, out);
                continue;
            }
            #[cfg(unix)]
            let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o7777;
            #[cfg(not(unix))]
            let mode = 0;
            let bytes = if meta.is_file() { std::fs::read(&path).unwrap() } else { Vec::new() };
            out.push((path.strip_prefix(base).unwrap().display().to_string(), bytes, mode));
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// A scenario for `--write`: files to make, with their modes, and the
/// runs of `fmt` in that directory, one after another.
struct Scenario {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    modes: &'static [(&'static str, u32)],
    runs: &'static [&'static [&'static str]],
}

/// Makes `scenario`'s files under `dir`.
fn make(dir: &Path, scenario: &Scenario) {
    let _ = std::fs::remove_dir_all(dir);
    for (file, text) in scenario.files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    #[cfg(unix)]
    for (file, mode) in scenario.modes {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join(file), std::fs::Permissions::from_mode(*mode)).unwrap();
    }
}

/// A file to rewrite whose mode has a setuid or setgid bit: the Rust lsc
/// kept the bit, but lsc2's `fs.writeAtomic` takes a mode no greater than 0o777, so
/// lsc2 stands aside (exit 2) before it writes any file, rather than drop
/// the bit, on each way `--write` writes: one file alone, several
/// sources and a directory (the special file after a plain one it would
/// rewrite too), and one file of its directory's module.
#[cfg(unix)]
#[test]
fn lsc2_stands_aside_on_a_mode_it_cannot_keep() {
    const MAIN: &str = "fn main[log](){\nprint( helper( ) )}\n";
    const HELPER: &str = "fn helper( )->int in 0..100{\n7}\n";
    let scenarios = [
        Scenario {
            name: "alone",
            files: &[("source.lsc", MESSY)],
            modes: &[("source.lsc", 0o4755)],
            runs: &[&["--write", "source.lsc"]],
        },
        Scenario {
            name: "several",
            files: &[("helper.lsc", HELPER), ("main.lsc", MAIN)],
            modes: &[("main.lsc", 0o2755)],
            runs: &[&["--write", "helper.lsc", "main.lsc"], &["--write", "."]],
        },
        Scenario {
            name: "module",
            files: &[("helper.lsc", HELPER), ("main.lsc", MAIN)],
            modes: &[("main.lsc", 0o4644)],
            runs: &[&["--write", "main.lsc"]],
        },
    ];
    let base = scratch("write-special-mode");
    let mut failures = Vec::new();
    for scenario in &scenarios {
        let dir = base.join(scenario.name);
        make(&dir, scenario);
        let before = tree(&dir);
        for args in scenario.runs {
            let shown = args.join(" ");
            let got =
                within_limit(Command::new(lsc2()).arg("fmt").args(*args), &dir, &format!("lsc2 fmt {shown}"));
            let out = String::from_utf8_lossy(&got.stdout);
            let named = if scenario.name == "alone" { "source.lsc" } else { "main.lsc" };
            let want = format!(
                "{named}: stands aside: a file with a setuid, setgid or sticky bit, whose mode lsc cannot keep as it writes\n"
            );
            if got.status.code() != Some(2) || out != want {
                failures.push(format!(
                    "{}: lsc2 fmt {shown} exits {:?}, prints {out:?}, stderr {:?}",
                    scenario.name,
                    got.status.code(),
                    String::from_utf8_lossy(&got.stderr)
                ));
            }
            if tree(&dir) != before {
                failures.push(format!("{}: lsc2 fmt {shown} changed a file", scenario.name));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// `--write .//<dir>`, a relative path to `<dir>` under the working
/// directory: without its `./` it would name the absolute `/<dir>`,
/// another directory, so lsc2 keeps the `./` in the name of each file it
/// takes there (modules.lsc, `shownPath`) and writes the file named; it
/// does not touch `/<dir>`.
#[cfg(unix)]
#[test]
fn lsc2_writes_the_file_a_dot_slash_path_names_as_lsc_does() {
    let base = scratch("write-dot-slash");
    let mut failures = Vec::new();
    let dir = base.join("lsc2");
    let inner = dir.display().to_string().trim_start_matches('/').to_string();
    let scenario =
        Scenario { name: "dot-slash", files: &[("victim/main.lsc", MESSY)], modes: &[], runs: &[] };
    make(&dir, &scenario);
    let relative = dir.join(&inner).join("victim");
    std::fs::create_dir_all(&relative).unwrap();
    std::fs::write(relative.join("main.lsc"), MESSY).unwrap();
    let named = format!(".//{inner}/victim");
    let got = within_limit(
        Command::new(lsc2()).args(["fmt", "--write", named.as_str()]),
        &dir,
        &format!("lsc2 fmt --write {named}"),
    );
    if !got.status.success() || !got.stdout.is_empty() || !got.stderr.is_empty() {
        failures.push(format!(
            "lsc2 fmt --write {named} exits {:?}, stderr {:?}",
            got.status.code(),
            String::from_utf8_lossy(&got.stderr)
        ));
    }
    if std::fs::read_to_string(relative.join("main.lsc")).unwrap() != CLEAN {
        failures.push(format!("lsc2 did not write the file {named} names"));
    }
    if std::fs::read_to_string(dir.join("victim/main.lsc")).unwrap() != MESSY {
        failures.push(format!("lsc2 wrote `/{inner}/victim/main.lsc`, which {named} does not name"));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
