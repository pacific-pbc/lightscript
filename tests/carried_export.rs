//! `lsc carried export [--with-deps] <package>... <dir>`
//! (compiler/lsc/carried_export.lsc): it writes the named packages of the
//! `lsc` library byte for byte as the running lsc carries them, each in
//! `<dir>/<name>/`, and a stamp, `<dir>/lightscript.carried`.
//!
//! 1. lsc bound to its home (tests/support/lsc.rs, `lsc`) reads the files
//!    from the region it carries, and the unbound lsc from the checkout
//!    above it, held to carried.lsc's sha256. Both are built from this tree,
//!    so each exported file is this checkout's lib/<name>/ file, byte for
//!    byte, and the files are those carried.lsc lists under lib/<name>/, no
//!    more (lib/json's tests and package.lsc are not carried).
//! 2. The stamp names the lsc as `lsc --version` does (both builds name no
//!    commit: `lsc 0.1.0`), each package, and each file's sha256.
//! 3. A folder that is not empty, and a name lsc does not carry, are
//!    refused before anything is written.
//! 4. `ot --with-deps` and `ot json sha256` write the same three folders,
//!    and a program that imports `ot` from them, each mapped with `--dep`,
//!    prints what the same program prints with lsc's own `lsc/ot`.

#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc::{lsc as lsc_bound, lsc_unbound};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test's files: `LSC_TEST_TARGET_TMPDIR` when the
/// run sets it (Bazel's copied_test), else cargo's CARGO_TARGET_TMPDIR.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let dir = base.join("carried_export").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn shown(what: &str, output: &Output) -> String {
    format!("{what}: {}\nstdout:\n{}\nstderr:\n{}", output.status, text(&output.stdout), text(&output.stderr))
}

/// `compiler`'s run of `args` in `dir`, with no diagnostics record and no
/// automatic fix.
fn lsc(compiler: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(compiler)
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The files carried_shards lists under lib/<name>/, as paths under that
/// folder, sorted.
fn carried_files(name: &str) -> BTreeSet<String> {
    let shards = root().join("compiler/lsc/carried_shards");
    let prefix = format!("path: \"lib/{name}/");
    let mut out = BTreeSet::new();
    for entry in std::fs::read_dir(&shards).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "lsc") {
            let listed = std::fs::read_to_string(&path).unwrap();
            for line in listed.lines() {
                if let Some(rest) = line.trim().strip_prefix(&prefix) {
                    out.insert(rest.trim_end_matches('"').to_string());
                }
            }
        }
    }
    out
}

/// Every file under `dir`, as a path under it, sorted.
fn files_under(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                out.insert(path.strip_prefix(dir).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    out
}

/// Checks `dir`, an export of `packages` by `what`: each package's folder
/// holds the files carried.lsc lists for it, each this checkout's text, and
/// the stamp names `lsc 0.1.0`, each package in order and each file's
/// sha256.
fn check_export(what: &str, dir: &Path, packages: &[&str]) {
    let mut written: BTreeSet<String> = files_under(dir);
    assert!(written.remove("lightscript.carried"), "{what}: no stamp in {}", dir.display());
    let mut want = BTreeSet::new();
    let mut lines = vec![
        "# lsc carried export: each file below is byte for byte the text this lsc carries".to_string(),
        "# lsc 0.1.0".to_string(),
    ];
    for name in packages {
        lines.push(format!("# package lsc/{name}"));
    }
    for name in packages {
        let files = carried_files(name);
        assert!(!files.is_empty(), "carried.lsc lists no file of lib/{name}");
        for file in files {
            let at = format!("{name}/{file}");
            let got = std::fs::read(dir.join(&at)).unwrap_or_else(|e| panic!("{what}: {at}: {e}"));
            let expected = std::fs::read(root().join("lib").join(name).join(&file)).unwrap();
            assert!(got == expected, "{what}: {at} is not lib/{name}/{file}, byte for byte");
            lines.push(format!("{}  {at}", sha256::hex(&sha256::digest(&got))));
            want.insert(at);
        }
    }
    assert_eq!(written, want, "{what}: the files written are not the files lsc carries");
    let stamp = std::fs::read_to_string(dir.join("lightscript.carried")).unwrap();
    assert_eq!(stamp, lines.join("\n") + "\n", "{what}: the stamp");
}

/// One package, by either name, from both builds: the files lsc carries,
/// byte for byte, and the stamp; the command prints the folder it wrote.
#[test]
fn an_export_is_the_carried_files_and_a_stamp() {
    let work = scratch("one");
    for (compiler, what) in [(lsc_bound(), "bound lsc"), (lsc_unbound(), "unbound lsc")] {
        for (index, name) in ["ot", "lsc/ot"].into_iter().enumerate() {
            let out = format!("out-{}-{index}", what.replace(' ', "-"));
            let ran = lsc(compiler, &work, &["carried", "export", name, &out]);
            assert!(ran.status.success(), "{}", shown(what, &ran));
            assert_eq!(text(&ran.stdout), format!("{out}/ot\n"), "{}", shown(what, &ran));
            assert!(ran.stderr.is_empty(), "{}", shown(what, &ran));
            check_export(what, &work.join(&out), &["ot"]);
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// A folder with a file in it, a file, and a name lsc does not carry are
/// refused, and nothing is written; words it can't read are exit 2.
#[test]
fn refusals_write_nothing() {
    let work = scratch("refused");
    let full = work.join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("keep"), "mine\n").unwrap();
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "ot", "full"]);
    assert_eq!(ran.status.code(), Some(1), "{}", shown("a folder with a file", &ran));
    assert!(text(&ran.stderr).contains("full is not empty, so it writes nothing"), "{}", shown("full", &ran));
    assert_eq!(files_under(&full), BTreeSet::from(["keep".to_string()]));

    std::fs::write(work.join("plain"), "a file\n").unwrap();
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "ot", "plain"]);
    assert_eq!(ran.status.code(), Some(1), "{}", shown("a file", &ran));
    assert!(text(&ran.stderr).contains("plain is not a folder"), "{}", shown("a file", &ran));

    let ran = lsc(lsc_bound(), &work, &["carried", "export", "ot", "lsc/nope", "fresh"]);
    assert_eq!(ran.status.code(), Some(1), "{}", shown("an unknown package", &ran));
    let said = text(&ran.stderr);
    assert!(
        said.contains("lsc carries no package `nope`, so it writes nothing; it carries ")
            && said.contains(", ot, ")
            && said.contains("json"),
        "{}",
        shown("an unknown package", &ran)
    );
    assert!(!work.join("fresh").exists(), "an unknown package made the folder");

    // An empty folder is taken.
    std::fs::create_dir_all(work.join("empty")).unwrap();
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "sha256", "empty"]);
    assert!(ran.status.success(), "{}", shown("an empty folder", &ran));
    check_export("an empty folder", &work.join("empty"), &["sha256"]);

    let unreadable: [&[&str]; 4] = [
        &["carried"],
        &["carried", "list"],
        &["carried", "export", "ot"],
        &["carried", "export", "--x", "ot", "o"],
    ];
    for words in unreadable {
        let ran = lsc(lsc_bound(), &work, words);
        assert_eq!(ran.status.code(), Some(2), "{}", shown(&words.join(" "), &ran));
        assert!(text(&ran.stderr).contains("usage: lsc carried export"), "{}", shown(&words.join(" "), &ran));
    }
    let help = lsc(lsc_bound(), &work, &["carried", "export", "--help"]);
    assert!(
        help.status.success() && text(&help.stdout).starts_with("usage: lsc carried export"),
        "{}",
        shown("--help", &help)
    );
    let _ = std::fs::remove_dir_all(&work);
}

/// A source folder named `carried` in the working directory: lsc names the
/// command it now runs and how to build the folder, and still exports.
#[test]
fn a_folder_named_carried_gets_a_hint() {
    let work = scratch("hint");
    std::fs::create_dir_all(work.join("carried")).unwrap();
    std::fs::write(work.join("carried/main.lsc"), "fn main() -> int in 0..255:\n  0\n").unwrap();
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "ot", "out"]);
    assert_eq!(ran.status.code(), Some(0), "{}", shown("with a carried folder", &ran));
    assert!(
        text(&ran.stderr)
            .contains("`carried` is now an lsc command; to build the folder, run `lsc ./carried`"),
        "{}",
        shown("the hint", &ran)
    );
    let plain = scratch("no-hint");
    let ran = lsc(lsc_bound(), &plain, &["carried", "export", "ot", "out"]);
    assert!(ran.status.success(), "{}", shown("no carried folder", &ran));
    assert!(!text(&ran.stderr).contains("is now an lsc command"), "{}", shown("no carried folder", &ran));
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir_all(&plain);
}

/// `ot --with-deps` writes ot and the packages it imports, json and sha256,
/// as naming all three does, and a program that imports `ot` from them
/// runs as one that imports lsc's own `lsc/ot`.
#[test]
fn ot_with_its_dependencies_builds_a_program() {
    let work = scratch("deps");
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "--with-deps", "lsc/ot", "deps"]);
    assert!(ran.status.success(), "{}", shown("--with-deps", &ran));
    assert_eq!(text(&ran.stdout), "deps/ot\ndeps/json\ndeps/sha256\n", "{}", shown("--with-deps", &ran));
    check_export("--with-deps", &work.join("deps"), &["ot", "json", "sha256"]);
    let ran = lsc(lsc_bound(), &work, &["carried", "export", "ot", "json", "sha256", "named"]);
    assert!(ran.status.success(), "{}", shown("ot json sha256", &ran));
    check_export("ot json sha256", &work.join("named"), &["ot", "json", "sha256"]);

    let program = "fn main[log]():\n  log(ot.genesisPrefix())\n";
    std::fs::create_dir_all(work.join("vendored")).unwrap();
    std::fs::create_dir_all(work.join("carried")).unwrap();
    std::fs::write(work.join("vendored/main.lsc"), format!("import ot\n\n{program}")).unwrap();
    std::fs::write(work.join("carried/main.lsc"), format!("import lsc/ot\n\n{program}")).unwrap();
    let deps = ["--dep", "ot=deps/ot", "--dep", "json=deps/json", "--dep", "sha256=deps/sha256"];
    let words: Vec<&str> = ["run"].into_iter().chain(deps).chain(["vendored/main.lsc"]).collect();
    let vendored = lsc(lsc_bound(), &work, &words);
    assert!(vendored.status.success(), "{}", shown("the program on the exported ot", &vendored));
    let carried = lsc(lsc_bound(), &work, &["run", "carried/main.lsc"]);
    assert!(carried.status.success(), "{}", shown("the program on lsc/ot", &carried));
    assert_eq!(text(&vendored.stdout), text(&carried.stdout));
    assert!(!text(&vendored.stdout).is_empty());
    let _ = std::fs::remove_dir_all(&work);
}
