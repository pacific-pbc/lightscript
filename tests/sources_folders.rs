//! `lsc sources` (compiler/lsc/schema.lsc, `sourcesTool`): sources in more
//! than one folder are one program, as `lsc check` loads them, and the list
//! is what a combined build of them reads; a stand-aside writes its
//! reason on standard error and nothing on standard output, so that standard
//! output is only the file list.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sources_folders")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The paths a `sources` list names, in its order, with each digest checked.
fn listed(dir: &Path, stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(|line| {
            let (digest, path) = line.split_once("  ").unwrap_or_else(|| panic!("not a list line: {line:?}"));
            let bytes = std::fs::read(dir.join(path)).unwrap();
            assert_eq!(digest, sha256::hex(&sha256::digest(&bytes)), "{line}");
            path.to_string()
        })
        .collect()
}

/// Two sources in two folders, and the module both read from their common
/// folder: one list, which is what `lsc check` loads for them, whichever
/// order they are named in.
#[test]
fn sources_in_more_than_one_folder_list_what_a_combined_check_reads() {
    let dir = scratch("folders");
    write(&dir, "a/x.lsc", "import util\n\npub fn x() -> int:\n  util.one()\n");
    write(&dir, "b/y.lsc", "pub fn y() -> int:\n  2\n");
    write(&dir, "util/util.lsc", "pub fn one() -> int in 0..10:\n  1\n");
    write(&dir, "other/unread.lsc", "pub fn z() -> int:\n  3\n");
    let checked = lsc(&dir, &["check", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert!(checked.status.success(), "the combined check does not pass:\n{}", text(&checked.stderr));
    let out = lsc(&dir, &["sources", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stderr).is_empty(), "{}", text(&out.stderr));
    assert_eq!(listed(&dir, &text(&out.stdout)), ["a/x.lsc", "b/y.lsc", "util/util.lsc"]);
    let swapped = lsc(&dir, &["sources", "--lib", "b/y.lsc", "a/x.lsc"]);
    assert_eq!(
        text(&swapped.stdout),
        text(&out.stdout),
        "the order the sources are named in changes the list"
    );
    // A file the check reads is a file the list has: break the module and the
    // check and the list both refuse the same file.
    write(&dir, "util/util.lsc", "pub fn one( -> int:\n");
    let checked = lsc(&dir, &["check", "--lib", "a/x.lsc", "b/y.lsc"]);
    let sources = lsc(&dir, &["sources", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(sources.status.code(), Some(1));
    assert!(text(&checked.stderr).contains("util/util.lsc"), "{}", text(&checked.stderr));
    assert!(text(&sources.stderr).contains("util/util.lsc"), "{}", text(&sources.stderr));
    assert!(text(&sources.stdout).is_empty(), "{}", text(&sources.stdout));
}

/// Where a folder's deps.lsc is not read, `check` and `sources` refuse the
/// sources alike; where it is the common folder's, both read it and the list
/// has the dependency's files. A package.lsc in a folder below the common
/// folder is no manifest build, for `check` or for `sources`: neither lists it.
#[test]
fn deps_and_manifests_across_folders_are_read_as_check_reads_them() {
    let dir = scratch("deps");
    write(&dir, "a/deps.lsc", "[\n  Dep(name: \"extra\", path: \"../lib\")\n]\n");
    write(&dir, "a/x.lsc", "import extra/more\n\npub fn x() -> int:\n  more.two()\n");
    write(&dir, "b/y.lsc", "pub fn y() -> int:\n  2\n");
    write(&dir, "lib/more/m.lsc", "pub fn two() -> int:\n  2\n");
    let checked = lsc(&dir, &["check", "--lib", "a/x.lsc", "b/y.lsc"]);
    let sources = lsc(&dir, &["sources", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert_eq!(checked.status.code(), Some(1));
    assert_eq!(sources.status.code(), Some(1));
    assert!(
        text(&checked.stderr).contains("a/deps.lsc` lists the dependencies"),
        "{}",
        text(&checked.stderr)
    );
    assert_eq!(
        text(&sources.stderr),
        text(&checked.stderr),
        "sources and check refuse the deps.lsc differently"
    );
    assert!(text(&sources.stdout).is_empty());
    // The common folder's own deps.lsc is read by both.
    std::fs::remove_file(dir.join("a/deps.lsc")).unwrap();
    write(&dir, "deps.lsc", "[\n  Dep(name: \"extra\", path: \"lib\")\n]\n");
    let checked = lsc(&dir, &["check", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let sources = lsc(&dir, &["sources", "--lib", "a/x.lsc", "b/y.lsc"]);
    assert!(sources.status.success(), "{}{}", text(&sources.stdout), text(&sources.stderr));
    let files = listed(&dir, &text(&sources.stdout));
    assert!(files.contains(&"lib/more/m.lsc".to_string()), "{files:?}");
    assert!(files.contains(&"a/x.lsc".to_string()) && files.contains(&"b/y.lsc".to_string()), "{files:?}");
    // A package.lsc below the common folder.
    let pkg = scratch("manifest");
    write(
        &pkg,
        "pa/package.lsc",
        "Package(\n  name: \"me/pa\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
    );
    write(&pkg, "pa/x.lsc", "pub fn x() -> int:\n  1\n");
    write(&pkg, "pb/y.lsc", "pub fn y() -> int:\n  2\n");
    let checked = lsc(&pkg, &["check", "--lib", "pa/x.lsc", "pb/y.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let sources = lsc(&pkg, &["sources", "--lib", "pa/x.lsc", "pb/y.lsc"]);
    assert_eq!(listed(&pkg, &text(&sources.stdout)), ["pa/x.lsc", "pb/y.lsc"]);
}

/// A package that imports a package lsc carries (`lsc/json`): `sources`
/// lists the package's own files and leaves the carried module out, since
/// lsc reads it from its own binary and its own hash pins it, so no file on
/// disk is named for it. For a package.lsc package named as a folder, as a
/// consumer bump names it (its program sees the carried packages),
/// `sources` once stood aside on "lsc/json/doc.lsc cannot be read again";
/// a program with no manifest is checked the same way.
#[test]
fn a_package_importing_a_carried_package_lists_its_own_files_and_not_the_carried_ones() {
    let program = "import lsc/json\n\npub fn q() -> str:\n  json.quote(\"hi\")\n";
    // A package.lsc package, named as a folder, as a consumer bump names it.
    let pkg = scratch("carried-manifest");
    write(
        &pkg,
        "carrier/package.lsc",
        "Package(\n  name: \"me/carrier\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
    );
    write(&pkg, "carrier/x.lsc", program);
    let locked = lsc(&pkg, &["pkg", "lock", "carrier"]);
    assert!(locked.status.success(), "{}{}", text(&locked.stdout), text(&locked.stderr));
    let out = lsc(&pkg, &["sources", "carrier"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stderr).is_empty(), "{}", text(&out.stderr));
    // `listed` reads each named file back, so a carried file's name, which
    // names no file here, would fail it.
    let files = listed(&pkg, &text(&out.stdout));
    assert!(files.contains(&"carrier/x.lsc".to_string()), "{files:?}");
    assert!(!files.iter().any(|f| f.starts_with("lsc/")), "{files:?}");
    // A program with no manifest.
    let bare = scratch("carried-bare");
    write(&bare, "x.lsc", program);
    let out = lsc(&bare, &["sources", "--lib", "x.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let files = listed(&bare, &text(&out.stdout));
    assert!(files.contains(&"x.lsc".to_string()), "{files:?}");
    assert!(!files.iter().any(|f| f.starts_with("lsc/")), "{files:?}");
}

/// A stand-aside is a report on standard error, exit status 2, and nothing
/// on standard output: here a folder with a file whose name is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn a_stand_aside_writes_nothing_to_standard_output_and_its_reason_to_standard_error() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = scratch("aside");
    write(&dir, "x.lsc", "pub fn x() -> int:\n  1\n");
    std::fs::write(dir.join(OsStr::from_bytes(b"tool\xff.lsc")), "pub fn t() -> int:\n  1\n").unwrap();
    // lsc2 itself: the front door `lsc` turns a stand-aside into an error.
    let out = Command::new(shared_lsc::lsc())
        .current_dir(&dir)
        .args(["sources", "."])
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(text(&out.stdout).is_empty(), "stdout: {}", text(&out.stdout));
    assert!(text(&out.stderr).contains(": stands aside: "), "{}", text(&out.stderr));
}

#[test]
fn sources_lists_transitive_deps_lsc_modules_without_root_duplication() {
    let dir = scratch("transitive-sources");
    write(&dir, "leaf/leaf.lsc", "pub fn n() -> int:\n  42\n");
    write(&dir, "mid/deps.lsc", "[\n  Dep(name: \"leaf\", path: \"../leaf\")\n]\n");
    write(&dir, "mid/contract.lsc", "import leaf\n\npub fn v() -> int:\n  leaf.n()\n");
    write(&dir, "consumer/deps.lsc", "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n");
    write(&dir, "consumer/main.lsc", "import mid\n\nfn main[log]():\n  log(mid.v())\n");
    let out = lsc(&dir, &["sources", "consumer"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let files = listed(&dir, &text(&out.stdout));
    assert!(files.contains(&"consumer/main.lsc".to_string()), "{files:?}");
    assert!(files.contains(&"mid/contract.lsc".to_string()), "{files:?}");
    assert!(files.contains(&"leaf/leaf.lsc".to_string()), "{files:?}");
    assert!(!files.iter().any(|f| f.ends_with("deps.lsc")), "{files:?}");
    // Adding a new dep to mid/deps.lsc and importing it from mid/contract.lsc
    // without touching consumer/deps.lsc keeps `lsc sources consumer` green
    // and includes the newly added dep's files.
    write(&dir, "extra/extra.lsc", "pub fn bump() -> int:\n  1\n");
    write(
        &dir,
        "mid/deps.lsc",
        "[\n  Dep(name: \"leaf\", path: \"../leaf\")\n  Dep(name: \"extra\", path: \"../extra\")\n]\n",
    );
    write(
        &dir,
        "mid/contract.lsc",
        "import leaf\nimport extra\n\npub fn v() -> int:\n  leaf.n() + extra.bump()\n",
    );
    let out2 = lsc(&dir, &["sources", "consumer"]);
    assert!(out2.status.success(), "{}{}", text(&out2.stdout), text(&out2.stderr));
    let files2 = listed(&dir, &text(&out2.stdout));
    assert!(files2.contains(&"extra/extra.lsc".to_string()), "{files2:?}");
}
