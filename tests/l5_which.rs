//! The pure LightScript `lsc/which` package (a `command -v` lookup on a
//! PATH-style string), exercised through the package-aware CLI over a
//! folder built at test time.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The test package, copied out of `lib/which` and locked there against the
/// library, as tests/l4_search.rs does.
fn workspace(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("l5-which")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let dependency = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/which");
    let manifest = include_str!("../lib/which/harness/package.lsc")
        .replace("path: \"..\"", &format!("path: \"{}\"", dependency.display()));
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), include_str!("../lib/which/harness/main.lsc")).unwrap();
    succeeded(invoke(&directory, &["pkg", "lock", "."]));
    directory
}

fn file(path: &Path, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// The folders lib/which/harness/main.lsc expects, each holding an entry named
/// `tool`: an executable file, a group-executable file, a file with no
/// execute bit, a folder, a link to the executable, a link to the folder and
/// a broken link. `rel/tool`, in the working directory, is executable too, so
/// a relative PATH entry that was not skipped would find it.
fn fixture(directory: &Path) -> PathBuf {
    let base = directory.join("bins");
    file(&base.join("exec/tool"), 0o755);
    file(&base.join("groupx/tool"), 0o614);
    file(&base.join("ownerx/tool"), 0o744);
    file(&base.join("plain/tool"), 0o644);
    std::fs::create_dir_all(base.join("dir/tool")).unwrap();
    std::fs::create_dir_all(base.join("linkfile")).unwrap();
    symlink(base.join("exec/tool"), base.join("linkfile/tool")).unwrap();
    std::fs::create_dir_all(base.join("linkdir")).unwrap();
    symlink(base.join("dir/tool"), base.join("linkdir/tool")).unwrap();
    std::fs::create_dir_all(base.join("broken")).unwrap();
    symlink(base.join("nothing/here"), base.join("broken/tool")).unwrap();
    file(&directory.join("rel/tool"), 0o755);
    base
}

#[test]
fn which_finds_the_first_executable_file_on_the_path() {
    let directory = workspace("cases");
    let base = fixture(&directory);
    let output = succeeded(invoke(&directory, &["run", ".", "--", base.to_str().unwrap()]));
    assert_eq!(output, "which cases passed: 17\n");
}
