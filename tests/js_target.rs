//! A library's TypeScript declarations are `<out>.d.mts`, and `--target js`
//! builds the node target's library for any JS host:
//! the same bytes, with refusals of
//! what would make the module import a `node:` module or throw outside
//! node. The TypeScript run takes its `tsc` from tests/support/tsc.rs, and
//! skips with a line where there is none (`LSC_REQUIRE_TSC=1` makes that a
//! failure).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/tsc.rs"]
mod tsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).env("LSC_DIAGNOSTICS_LOG", "off").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lsc-js-target-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two exports whose types are strings and booleans, which every version of
/// the export boundary types the same.
const LIBRARY: &str = "pub fn greet(name: str) -> str:\n  \"hi \" + name\n\npub fn shout(s: str, loud: bool) -> str:\n  if loud: s + \"!\" else: s\n";

fn write_library(dir: &Path) -> String {
    let path = dir.join("lib.lsc");
    std::fs::write(&path, LIBRARY).unwrap();
    path.to_str().unwrap().to_string()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `--target node` and `--target js` write `<out>.mjs` and `<out>.d.mts`,
/// the same bytes, and no `<out>.d.ts`. `-o lib.js` is `lib.mjs`, as
/// before.
#[test]
fn node_and_js_write_the_same_module_and_a_d_mts() {
    let dir = scratch("names");
    let source = write_library(&dir);
    for (target, out) in [("node", "node/lib"), ("js", "js/lib.js")] {
        let out = dir.join(out);
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        let built = lsc(&["build", "--target", target, &source, "-o", out.to_str().unwrap()]);
        assert!(built.status.success(), "{target}: {}", text(&built.stderr));
        assert_eq!(names(out.parent().unwrap()), ["lib.d.mts", "lib.mjs", "lib.mjs.map"], "{target}");
    }
    for file in ["lib.mjs", "lib.mjs.map", "lib.d.mts"] {
        let node = std::fs::read(dir.join("node").join(file)).unwrap();
        let js = std::fs::read(dir.join("js").join(file)).unwrap();
        assert!(node == js, "{file} differs between --target node and --target js");
    }
    let declarations = std::fs::read_to_string(dir.join("js/lib.d.mts")).unwrap();
    assert!(declarations.contains("export declare function greet(name: string): string;"), "{declarations}");
    // Beside the source, with no `-o`.
    let built = lsc(&["build", "--target", "js", &source]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(
        dir.join("lib.mjs").is_file() && dir.join("lib.mjs.map").is_file() && dir.join("lib.d.mts").is_file()
    );
    assert!(!dir.join("lib.d.ts").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A library with no export writes `export {};` as its declarations, on
/// either name, so a rebuild that drops the exports leaves no `.d.mts`
/// that still declares them; a node program (`--main`) has none.
#[test]
fn a_library_with_no_export_declares_none() {
    let dir = scratch("none");
    let source = dir.join("plain.lsc");
    let program = dir.join("program.lsc");
    std::fs::write(&program, "fn main():\n  pass\n").unwrap();
    let (library, program) = (source.to_str().unwrap(), program.to_str().unwrap());
    for target in ["js", "node"] {
        let out = dir.join(target);
        std::fs::create_dir_all(&out).unwrap();
        let plain = out.join("plain");
        let build = || lsc(&["build", "--target", target, library, "-o", plain.to_str().unwrap()]);
        std::fs::write(&source, LIBRARY).unwrap();
        let built = build();
        assert!(built.status.success(), "{target}: {}", text(&built.stderr));
        let declared = std::fs::read_to_string(out.join("plain.d.mts")).unwrap();
        assert!(declared.contains("greet"), "{target}: {declared}");
        std::fs::write(&source, "fn helper() -> int:\n  1\n").unwrap();
        let built = build();
        assert!(built.status.success(), "{target}: {}", text(&built.stderr));
        assert_eq!(names(&out), ["plain.d.mts", "plain.mjs", "plain.mjs.map"], "{target}");
        assert_eq!(std::fs::read_to_string(out.join("plain.d.mts")).unwrap(), "export {};\n", "{target}");
    }
    let out = dir.join("program");
    std::fs::create_dir_all(&out).unwrap();
    let built =
        lsc(&["build", "--target", "node", "--main", program, "-o", out.join("program").to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(names(&out), ["program.mjs", "program.mjs.map"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A library that hashes takes `node:crypto` from
/// `process.getBuiltinModule` where the host has it: a string, not an
/// import, so `--target js` builds it, and the module imports no `node:`
/// module. Outside node it runs compiler/lsc/carried/hash.lsc's LightScript.
#[test]
fn a_hashing_library_builds_for_js() {
    let dir = scratch("hash");
    let source = dir.join("digest.lsc");
    std::fs::write(&source, "pub fn digest(s: str) -> str:\n  hash.sha256(s.bytes()).finish().hex()\n")
        .unwrap();
    let out = dir.join("digest");
    let built = lsc(&["build", "--target", "js", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("digest.mjs")).unwrap();
    assert!(
        module.contains("\"node:crypto\""),
        "the hash runtime's lookup is gone; this test no longer tests it"
    );
    assert!(!module.contains("from \"node:") && !module.contains("import \"node:"), "a node: import");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A library whose only mention of Ed25519 is a string that holds each of
/// its runtime's entry names builds for js: only a call in
/// the code carries the runtime that `--target js` refuses, as
/// `the_js_target_refuses_what_needs_node` checks.
#[test]
fn a_string_that_names_the_ed25519_runtime_builds_for_js() {
    let dir = scratch("ed25519-text");
    let source = dir.join("names.lsc");
    std::fs::write(
        &source,
        "pub fn names() -> str:\n  \"$ed25519Key( $ed25519Verify( $ed25519Sign( $ed25519PublicKey( $ed25519ErrorMake( $isEd25519Key(\"\n",
    )
    .unwrap();
    let out = dir.join("names");
    let built = lsc(&["build", "--target", "js", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("names.mjs")).unwrap();
    assert!(
        module.contains("\"$ed25519Key( $ed25519Verify("),
        "the string is gone; this test no longer tests it"
    );
    assert!(!module.contains("$ed25519Crypto"), "the module carries the ed25519 runtime");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A `<out>.d.ts` that an older lsc wrote fails a library build on either
/// name, before it writes anything, so no step that copies it over the new
/// `<out>.d.mts` goes unnoticed; a program build (`--main`) has no
/// declarations and builds.
#[test]
fn an_old_d_ts_beside_a_library_fails_the_build() {
    let dir = scratch("stale");
    let source = write_library(&dir);
    let program = dir.join("program.lsc");
    std::fs::write(&program, "fn main():\n  pass\n").unwrap();
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let old = out.join("lib.d.ts");
    std::fs::write(&old, "export declare function greet(name: string): string;\n").unwrap();
    let lib = out.join("lib");
    for target in ["node", "js"] {
        let refused = lsc(&["build", "--target", target, &source, "-o", lib.to_str().unwrap()]);
        assert_eq!(refused.status.code(), Some(1), "{target}");
        let want = format!(
            "error: {} is beside this library build: lsc now writes its TypeScript declarations to {}, the file TypeScript reads for the module; delete {}, and any step that copies or reads it (docs/upgrading)",
            old.display(),
            out.join("lib.d.mts").display(),
            old.display()
        );
        assert_eq!(text(&refused.stderr).lines().next(), Some(want.as_str()), "{target}");
        assert_eq!(names(&out), ["lib.d.ts"], "{target} wrote a file");
    }
    let built =
        lsc(&["build", "--target", "node", "--main", program.to_str().unwrap(), "-o", lib.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    std::fs::remove_file(&old).unwrap();
    let built = lsc(&["build", "--target", "js", &source, "-o", lib.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A program build, `--main` or node's `--tests`, fails before it writes
/// anything while a library's `<out>.d.mts` is beside it: TypeScript would
/// read the library's exports for a program that has none.
#[test]
fn a_program_build_beside_a_d_mts_fails() {
    let dir = scratch("program-beside");
    let source = write_library(&dir);
    let program = dir.join("program.lsc");
    std::fs::write(&program, "fn main():\n  pass\n").unwrap();
    let tested = dir.join("tested");
    std::fs::create_dir_all(&tested).unwrap();
    // A `--tests` build is a program, so its code exports nothing.
    std::fs::write(tested.join("lib.lsc"), "fn greet(name: str) -> str:\n  \"hi \" + name\n").unwrap();
    std::fs::write(
        tested.join("lib.test.lsc"),
        "import lsc/testing.{expectEqual}\n\nit \"greets\":\n  expectEqual(greet(\"a\"), \"hi a\")!\n",
    )
    .unwrap();
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let lib = out.join("lib");
    let lib = lib.to_str().unwrap();
    let built = lsc(&["build", "--target", "node", &source, "-o", lib]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read(out.join("lib.mjs")).unwrap();
    let want = format!(
        "error: {} is beside this program build: TypeScript would read its declarations for {}, which is now a program with no exports; delete {}, or build the program to another `-o`",
        out.join("lib.d.mts").display(),
        out.join("lib.mjs").display(),
        out.join("lib.d.mts").display()
    );
    for flags in [["--main", program.to_str().unwrap()], ["--tests", tested.to_str().unwrap()]] {
        let refused = lsc(&["build", "--target", "node", flags[0], flags[1], "-o", lib]);
        assert_eq!(refused.status.code(), Some(1), "{flags:?}");
        assert_eq!(text(&refused.stderr).lines().next(), Some(want.as_str()), "{flags:?}");
        assert_eq!(names(&out), ["lib.d.mts", "lib.mjs", "lib.mjs.map"], "{flags:?}");
        assert_eq!(std::fs::read(out.join("lib.mjs")).unwrap(), module, "{flags:?} wrote the module");
    }
    std::fs::remove_file(out.join("lib.d.mts")).unwrap();
    for flags in [["--main", program.to_str().unwrap()], ["--tests", tested.to_str().unwrap()]] {
        let built = lsc(&["build", "--target", "node", flags[0], flags[1], "-o", lib]);
        assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
        assert_eq!(names(&out), ["lib.mjs", "lib.mjs.map"], "{flags:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The acceptance test of the frontend's M2: `tsc --strict` checks
/// `import "./lib.mjs"` against the built declarations with no rename, in
/// node's module resolution and a bundler's, and a call with a wrong type
/// fails (so the declarations were read, not an implicit `any`).
#[test]
fn typescript_checks_an_import_of_the_built_library() {
    let Some(tsc) = tsc::tsc() else {
        return;
    };
    let dir = scratch("tsc");
    let source = write_library(&dir);
    let built = lsc(&["build", "--target", "js", &source, "-o", dir.join("lib").to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    std::fs::write(
        dir.join("app.mts"),
        "import { greet, shout } from \"./lib.mjs\";\nconst g: string = greet(\"tw\");\nconst s: string = shout(g, true);\nexport { g, s };\n",
    )
    .unwrap();
    std::fs::write(dir.join("bad.mts"), "import { greet } from \"./lib.mjs\";\ngreet(10);\n").unwrap();
    let run = |module: &[&str], file: &str| {
        Command::new(&tsc)
            .args(["--strict", "--noEmit", "--target", "es2022"])
            .args(module)
            .arg(file)
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    for module in [&["--module", "nodenext"][..], &["--module", "esnext", "--moduleResolution", "bundler"]] {
        let good = run(module, "app.mts");
        assert!(good.status.success(), "{module:?}: {}{}", text(&good.stdout), text(&good.stderr));
        let bad = run(module, "bad.mts");
        assert!(!bad.status.success(), "{module:?}: tsc took `greet(10)`");
        assert!(text(&bad.stdout).contains("error TS2345"), "{module:?}: {}", text(&bad.stdout));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// tests/support/tsc.rs's choice: `LSC_TSC` first, then on a
/// CI runner `$LSC_CI_HOME/typescript` (`RUNNER_TSC`), then
/// `PINNED_TSC`, then the repo's TypeScript unpacked (asked for only when
/// none of those runs), then `tsc` on PATH. With none it skips, unless
/// `LSC_REQUIRE_TSC=1`, or on a CI runner (`LSC_CI_HOME`) while the
/// runners have TypeScript, where it fails and says to put `node` on PATH.
/// A set `LSC_TSC` that does not run fails, and so does a repo copy that
/// does not match its sha256, even where `tsc` on PATH runs.
#[test]
fn a_missing_tsc_skips_here_and_fails_on_a_ci_runner() {
    let env = |lsc_tsc: Option<&str>, ci_home: Option<&str>, require_tsc: bool| tsc::Env {
        lsc_tsc: lsc_tsc.map(Into::into),
        ci_home: ci_home.map(Into::into),
        require_tsc,
    };
    let runner = Path::new("/ci").join(tsc::RUNNER_TSC);
    let repo = Path::new("/cache/typescript-10e108c9cf7d5f28/bin/tsc");
    let unpacked = || -> Result<Option<PathBuf>, String> { Ok(Some(repo.to_path_buf())) };
    let none = |_: &Path| false;
    let only = |name: &'static str| move |tsc: &Path| tsc == Path::new(name);

    assert_eq!(tsc::find(&env(None, None, false), true, unpacked, none), Ok(None));
    assert_eq!(
        tsc::find(&env(None, Some("/ci"), false), false, unpacked, none),
        Ok(None),
        "with the runners switch off"
    );
    let ci = tsc::find(&env(None, Some("/ci"), false), true, unpacked, none).unwrap_err();
    assert!(
        ci.contains("this is a CI runner (LSC_CI_HOME is set), where the CI gate checks that `node` runs"),
        "{ci}"
    );
    assert!(!ci.contains("is to be at"), "a runner needs no install: {ci}");
    assert!(ci.contains("fails instead of skipping"), "{ci}");
    assert!(
        ci.contains("tried /ci/typescript/bin/tsc, /opt/typescript/bin/tsc, /cache/typescript-10e108c9cf7d5f28/bin/tsc, and `tsc` on PATH"),
        "{ci}"
    );
    assert!(ci.contains("put a `node` that runs on PATH"), "{ci}");
    assert!(!ci.contains("npm"), "nothing comes from npm: {ci}");
    let required = tsc::find(&env(None, None, true), false, unpacked, none).unwrap_err();
    assert!(required.contains("LSC_REQUIRE_TSC=1 is set"), "{required}");
    assert!(required.contains("tried /opt/typescript/bin/tsc, /cache/"), "{required}");
    assert!(!required.contains("npm"), "nothing comes from npm: {required}");

    let found =
        |env: &tsc::Env, runs: &dyn Fn(&Path) -> bool| tsc::find(env, true, unpacked, runs).unwrap().unwrap();
    let ci_env = env(None, Some("/ci"), false);
    let here = env(None, None, false);
    assert_eq!(found(&ci_env, &|tsc: &Path| tsc == runner), runner);
    assert_eq!(found(&ci_env, &|_| true), runner, "a runner's own before pinned, the repo's and PATH");
    assert_eq!(found(&ci_env, &only(tsc::PINNED_TSC)), Path::new(tsc::PINNED_TSC));
    assert_eq!(found(&here, &|_| true), Path::new(tsc::PINNED_TSC), "pinned before the repo's and PATH");
    assert_eq!(found(&ci_env, &|tsc: &Path| tsc == repo), repo, "a runner with none installed");
    assert_eq!(found(&here, &|tsc: &Path| tsc != Path::new(tsc::PINNED_TSC)), repo, "the repo's before PATH");
    assert_eq!(found(&ci_env, &only("tsc")), Path::new("tsc"));
    assert_eq!(found(&env(Some("/x/tsc"), Some("/ci"), true), &|_| true), Path::new("/x/tsc"));
    let broken = tsc::find(&env(Some("/x/tsc"), None, false), false, unpacked, only("tsc")).unwrap_err();
    assert!(broken.starts_with("LSC_TSC=/x/tsc does not run"), "{broken}");

    // The repo's copy is unpacked only when no installed `tsc` runs.
    let asked = std::cell::Cell::new(false);
    let watched = || -> Result<Option<PathBuf>, String> {
        asked.set(true);
        Ok(Some(repo.to_path_buf()))
    };
    assert_eq!(tsc::find(&ci_env, true, watched, |_: &Path| true), Ok(Some(runner.clone())));
    assert!(!asked.get(), "unpacked the repo's copy though the runner's own runs");
    // A copy that does not match fails, here too, where a missing `tsc`
    // would skip and `tsc` on PATH runs: no fallback.
    let changed =
        || -> Result<Option<PathBuf>, String> { Err("x.tgz has sha256 00, not the pinned 10".to_string()) };
    let refused = tsc::find(&here, true, changed, only("tsc")).unwrap_err();
    assert_eq!(refused, "x.tgz has sha256 00, not the pinned 10");
    // With no `node`, the repo's copy is checked but not unpacked (`None`):
    // `tsc` on PATH is next, then a skip, or the failure, which says so.
    let no_node = || -> Result<Option<PathBuf>, String> { Ok(None) };
    assert_eq!(tsc::find(&here, true, no_node, none), Ok(None), "no node, nothing required: skips");
    assert_eq!(tsc::find(&here, true, no_node, only("tsc")), Ok(Some(PathBuf::from("tsc"))));
    let no_node_required = tsc::find(&env(None, None, true), false, no_node, none).unwrap_err();
    assert!(
        no_node_required.contains(
            "tried /opt/typescript/bin/tsc, the repo's TypeScript 5.9.3 (not unpacked, as no `node` runs), and `tsc` on PATH"
        ),
        "{no_node_required}"
    );
    assert!(no_node_required.contains("put a `node` that runs on PATH"), "{no_node_required}");
}

/// Removes its folder when dropped, so that a test that fails part way
/// leaves no unpack behind.
struct RemovedOnDrop(PathBuf);

impl Drop for RemovedOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Sets the modification time of `path`, a file or a folder, to `ago`
/// before now.
fn age(path: &Path, ago: std::time::Duration) {
    let when = std::time::SystemTime::now() - ago;
    std::fs::File::open(path).unwrap().set_modified(when).unwrap();
}

/// The repo's TypeScript (tests/support/typescript-5.9.3.tgz) is npm's
/// `typescript-5.9.3.tgz` as pinned: `tsc::unpacked` checks its sha256 and
/// unpacks it into a fresh folder with a marker of the whole sha256, a
/// second call finds it there, and a copy with one byte changed is refused
/// before anything is unpacked. Where `node` runs, the unpacked `tsc` says
/// it is 5.9.3. A folder with no marker (from an earlier build's code) takes one and
/// is kept; one whose marker names another tarball is unpacked again.
/// Unpacks of other tarballs that no test used for a day are removed, and
/// with no `node` the tarball is checked but not unpacked. This runs on
/// every host, runners included, whose own TypeScript comes first in
/// `tsc()`.
#[test]
fn the_repos_typescript_is_the_pinned_tarball() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tsc-tarball-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _removed = RemovedOnDrop(dir.clone());
    let cache = dir.join("cache");
    let tarball = Path::new(tsc::TARBALL);
    let tsc = tsc::unpacked(tarball, tsc::TARBALL_SHA256, &cache).unwrap_or_else(|why| panic!("{why}"));
    let dest = cache.join("typescript-10e108c9cf7d5f28");
    assert_eq!(tsc, dest.join("bin").join("tsc"));
    assert!(tsc.is_file(), "{}", tsc.display());
    let package = std::fs::read_to_string(dest.join("package.json")).unwrap();
    assert!(package.contains("\"version\": \"5.9.3\""), "{package}");
    let marker = dest.join(tsc::MARKER);
    let marked = || std::fs::read_to_string(&marker).unwrap_or_default();
    assert_eq!(marked(), tsc::TARBALL_SHA256);
    let left: Vec<String> = std::fs::read_dir(&cache)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("unpacking-"))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
    assert_eq!(tsc::unpacked(tarball, tsc::TARBALL_SHA256, &cache), Ok(tsc.clone()), "a second call");
    if tsc::runs(&tsc) {
        let version = Command::new(&tsc).arg("--version").output().unwrap();
        assert_eq!(text(&version.stdout).trim(), "Version 5.9.3");
    } else {
        eprintln!("no `node` on PATH runs, so the unpacked tsc was not run");
    }

    let mut bytes = std::fs::read(tarball).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    let changed = dir.join("changed.tgz");
    std::fs::write(&changed, &bytes).unwrap();
    let other = dir.join("other");
    let refused = tsc::unpacked(&changed, tsc::TARBALL_SHA256, &other).unwrap_err();
    assert!(
        refused.contains("not the pinned 10e108c9cf7d5f2879053dff18515fb405abf2ccef63eaaf017d9c571687a1d3"),
        "{refused}"
    );
    assert!(!other.exists(), "unpacked a tarball that does not match");

    // With no `node`, the sha256 is checked, a mismatch still fails, and
    // nothing is unpacked.
    let no_node = dir.join("no-node");
    assert_eq!(tsc::from_repo(tarball, tsc::TARBALL_SHA256, &no_node, false), Ok(None));
    assert!(!no_node.exists(), "unpacked with no `node`");
    let refused = tsc::from_repo(&changed, tsc::TARBALL_SHA256, &no_node, false).unwrap_err();
    assert!(refused.contains("not the pinned"), "{refused}");
    assert!(!no_node.exists(), "unpacked a tarball that does not match");

    // A folder with no marker, as an earlier build's code left it, is kept and marked,
    // not unpacked again: the file put in it stays.
    let kept = dest.join("kept-by-the-test");
    std::fs::write(&kept, "").unwrap();
    std::fs::remove_file(&marker).unwrap();
    assert_eq!(tsc::unpacked(tarball, tsc::TARBALL_SHA256, &cache), Ok(tsc.clone()), "no marker");
    assert_eq!(marked(), tsc::TARBALL_SHA256, "no marker: marked");
    assert!(kept.exists(), "unpacked again a folder with no marker");
    // A marker that names another tarball: unpacked again, marked.
    std::fs::write(&marker, "0".repeat(64)).unwrap();
    assert_eq!(tsc::unpacked(tarball, tsc::TARBALL_SHA256, &cache), Ok(tsc.clone()), "another marker");
    assert_eq!(marked(), tsc::TARBALL_SHA256, "another marker: marked");
    assert!(!kept.exists(), "kept a folder whose marker names another tarball");

    // tsc()'s path, `from_repo` where `node` runs: an unpack leaves our CI's
    // keep marker in the cache (the CI service's prepare keeps a folder of
    // CARGO_TARGET_TMPDIR that holds it), and a reuse writes it again
    // where it went missing.
    let fresh = dir.join("fresh");
    let keep_marker = fresh.join(tsc::KEEP_MARKER);
    let fresh_tsc = fresh.join("typescript-10e108c9cf7d5f28").join("bin").join("tsc");
    assert_eq!(tsc::from_repo(tarball, tsc::TARBALL_SHA256, &fresh, true), Ok(Some(fresh_tsc.clone())));
    assert!(keep_marker.is_file(), "an unpack left no {}", keep_marker.display());
    std::fs::remove_file(&keep_marker).unwrap();
    assert_eq!(tsc::from_repo(tarball, tsc::TARBALL_SHA256, &fresh, true), Ok(Some(fresh_tsc)), "a reuse");
    assert!(keep_marker.is_file(), "a reuse did not write {} again", keep_marker.display());

    // Other tarballs' unpacks: those no test used for a day go, the one
    // used an hour ago stays, and so does this one, used just now.
    let day = tsc::KEEP + std::time::Duration::from_secs(60);
    let hour = std::time::Duration::from_secs(60 * 60);
    let old = cache.join("typescript-0000000000000000");
    let recent = cache.join("typescript-1111111111111111");
    let unmarked = cache.join("typescript-2222222222222222");
    for folder in [&old, &recent, &unmarked] {
        std::fs::create_dir_all(folder.join("bin")).unwrap();
    }
    std::fs::write(old.join(tsc::MARKER), "0".repeat(64)).unwrap();
    std::fs::write(recent.join(tsc::MARKER), "1".repeat(64)).unwrap();
    age(&old.join(tsc::MARKER), day);
    age(&recent.join(tsc::MARKER), hour);
    age(&unmarked, day);
    age(&marker, day);
    let mut unused = tsc::unused(&cache, &dest);
    unused.sort();
    assert_eq!(unused, [old.clone(), unmarked.clone()]);
    assert_eq!(tsc::unpacked(tarball, tsc::TARBALL_SHA256, &cache), Ok(tsc.clone()), "a use that removes");
    assert!(!old.exists(), "kept an unpack no test used for a day");
    assert!(!unmarked.exists(), "kept an unpack with no marker that no test used for a day");
    assert!(recent.exists(), "removed an unpack used an hour ago");
    assert!(tsc.is_file(), "removed this tarball's unpack");
    let used = std::fs::metadata(&marker).unwrap().modified().unwrap().elapsed().unwrap();
    assert!(used < hour, "the use was not marked: {used:?} ago");
}

/// A `--target js` library's own
/// functions take an optional capability's mask as node's do. `plain`
/// holds nothing, so `mark` takes its absent paths; `logged` holds `log`,
/// which the host grants through the library's `caps`, so `mark` finds it
/// present and `clock`, which `logged` does not list, absent; `mark[]`
/// passes none. No library holds `mem`, so every call passes the absent
/// `mem?` value (jsgen-runtime-library.js, `$memDeny`) and `mark` takes
/// its absent path.
#[test]
fn a_js_librarys_functions_pass_optional_capabilities() {
    let dir = scratch("optional");
    let src = dir.join("lib.lsc");
    std::fs::write(
        &src,
        "fn mark[log?, clock?, mem?](label: str) -> str:
  let out = label + \": no log\"
  if log != null: now out = label + \": log\"
  if clock != null: now out = out + \", clock\"
  if mem != null:
    now out = out + \", mem\"
  else:
    now out = out + \", no mem\"
  out

pub fn plain(label: str) -> str:
  mark(label)

pub fn logged[log](label: str) -> str:
  mark(label) + \" | \" + mark[](label)
",
    )
    .unwrap();
    let out = dir.join("lib.mjs");
    let built = lsc(&["build", "--target", "js", src.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let script = dir.join("run.mjs");
    std::fs::write(
        &script,
        "import * as m from \"./lib.mjs\";\nconsole.log(m.plain(\"a\"));\nconsole.log(m.logged(m.caps({ log: true }), \"b\"));\n",
    )
    .unwrap();
    let Ok(ran) = Command::new("node").arg(&script).output() else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
        return;
    };
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "a: no log, no mem\nb: log, no mem | b: no log, no mem\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A proven `b[i]` reads the value's typed array directly (js_gen.lsc,
/// `indexRead`): a parameter's and a body binding's array is fetched once,
/// into a `const` beside the binding (`u8s`), and a `let` binding's at each
/// read, through `$bytesU8`. tests/programs/bytes-index-direct.lsc checks
/// what such reads print on both targets.
#[test]
fn a_proven_bytes_index_reads_the_typed_array() {
    let dir = scratch("bytes-u8");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "fn first(b: Bytes) -> int:\n  if b.length() > 0: return int(b[0])\n  0\n\n\
         fn main[log]():\n  t = \"hi\".bytes()\n  let r = \"ok\".bytes()\n  \
         if t.length() > 1 and r.length() > 0: log(f'${first(t)} ${t[1]} ${r[0]}')\n",
    )
    .unwrap();
    let out = dir.join("main");
    let built =
        lsc(&["build", "--target", "node", "--main", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    for want in [
        "const $u8$v_b = $bytesU8($v_b);",
        "$u8$v_b[0]",
        "const $u8$v_t = $bytesU8($v_t);",
        "$u8$v_t[1]",
        "$bytesU8($v_r)[0]",
    ] {
        assert!(module.contains(want), "no `{want}` in:\n{module}");
    }
    assert!(!module.contains("$bytesAt($v_"), "a `$bytesAt` call");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A string literal's `bytes()` calls the literal's helper, one per text,
/// which builds the bytes once (js_gen.lsc, `literalBytes`): two reads of
/// `"key"` share one helper, `"group"` gets its own, and a receiver that is
/// not a literal still calls `$stringBytes`. tests/programs/bytes-literal-kept.lsc
/// checks what such reads print on both targets.
#[test]
fn a_string_literals_bytes_are_built_by_one_helper_per_text() {
    let dir = scratch("literal-bytes");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "fn main[log, args]():\n  a = \"key\".bytes()\n  b = \"key\".bytes()\n  c = \"group\".bytes()\n  \
         who = args.list().get(0) ?: \"x\"\n  d = who.bytes()\n  \
         log(a.hex() + b.hex() + c.hex() + d.hex())\n",
    )
    .unwrap();
    let out = dir.join("main");
    let built =
        lsc(&["build", "--target", "node", "--main", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    assert_eq!(module.matches("$literalBytes(\"").count(), 2, "one helper per text in:\n{module}");
    let helper = |literal: &str| -> String {
        let made = format!(" = $literalBytes(\"{literal}\"));");
        let at = module.find(&made).unwrap_or_else(|| panic!("no helper for {literal:?} in:\n{module}"));
        let line = module[..at].rsplit('\n').next().unwrap();
        let start = line.find("return ").unwrap() + "return ".len();
        let end = line[start..].find('v').unwrap() + start;
        line[start..end].to_string()
    };
    let key = helper("key");
    let group = helper("group");
    assert_ne!(key, group, "two texts share a helper in:\n{module}");
    for (name, want) in [("$v_a", &key), ("$v_b", &key), ("$v_c", &group)] {
        assert!(
            module.contains(&format!("{name} = {want}();")),
            "`{name}` does not call `{want}()` in:\n{module}"
        );
    }
    assert!(module.contains("$stringBytes($v_who)"), "a non-literal receiver's `$stringBytes` in:\n{module}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A returned struct literal stores an owned local that it names once
/// uncopied (js_gen.lsc, `returned`), and still copies one it names twice.
/// tests/programs/struct-return-move.lsc checks what such values print on
/// both targets.
#[test]
fn a_returned_struct_moves_a_local_list_it_names_once() {
    let dir = scratch("struct-move");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "struct One:\n  xs: List<int>\n\nstruct Two:\n  a: List<int>\n  b: List<int>\n\n\
         fn one(n: int) -> One:\n  mut moved_list: List<int> = []\n  now moved_list.push(n)\n  One(xs: moved_list)\n\n\
         fn two(n: int) -> Two:\n  mut twice_list: List<int> = []\n  now twice_list.push(n)\n  return Two(a: twice_list, b: twice_list)\n\n\
         fn main[log]():\n  log(f'${one(1).xs.length()} ${two(2).b.length()}')\n",
    )
    .unwrap();
    let out = dir.join("main");
    let built =
        lsc(&["build", "--target", "node", "--main", source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    assert!(
        module.contains("$v_moved_list"),
        "the function `one` is gone; this test no longer tests it:\n{module}"
    );
    assert!(!module.contains("$listCopy($v_moved_list)"), "a copy of the moved list in:\n{module}");
    assert!(module.contains("$listCopy($v_twice_list)"), "no copy of the list named twice in:\n{module}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A node build with `LSC_JS_NUMBER_INTS` set to `value`, or unset: the
/// folder's `main.mjs`.
fn number_ints_build(dir: &Path, source: &Path, library: bool, value: Option<&str>) -> String {
    let out = dir.join("main");
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.env("LSC_DIAGNOSTICS_LOG", "off").env_remove("LSC_JS_NUMBER_INTS");
    if let Some(value) = value {
        cmd.env("LSC_JS_NUMBER_INTS", value);
    }
    cmd.args(["build", "--target", "node"]);
    if !library {
        cmd.arg("--main");
    }
    let built = cmd.args([source.to_str().unwrap(), "-o", out.to_str().unwrap()]).output().unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    std::fs::read_to_string(dir.join("main.mjs")).unwrap()
}

/// A parameter or return value declared within +-(2^53 - 1) is a `number`
/// on the node target, and `LSC_JS_NUMBER_INTS=off` gives it its `bigint`
/// back (the JS number-ints design; js_gen.lsc,
/// `fnNums`). A product whose raw range passes 2^53 takes the `bigint` path
/// (`intArith`). tests/programs/js-number-ints.lsc checks what such values
/// print on both targets.
#[test]
fn a_range_typed_parameter_and_result_are_numbers_unless_switched_off() {
    let dir = scratch("number-ints");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "fn bump(x: int in 0..1000) -> int in 0..1001:\n  x + 1\n\n\
         fn wide(a: int in 0..134217727, b: int in 0..134217727) -> int:\n  a * b\n\n\
         fn main[log]():\n  log(f'${bump(7)} ${wide(3, 4)}')\n",
    )
    .unwrap();
    for (value, numbers) in [(None, true), (Some("on"), true), (Some("off"), false)] {
        let module = number_ints_build(&dir, &source, false, value);
        let bump = module.split("function $f_bump(").nth(1).expect("no `$f_bump`");
        let bump = bump.split("\n}\n").next().unwrap();
        assert_eq!(bump.contains("return ($v_x + 1);"), numbers, "{value:?}: bump:\n{bump}");
        assert_eq!(module.contains("$f_bump(7)"), numbers, "{value:?}:\n{module}");
        assert_eq!(module.contains("$f_bump(7n)"), !numbers, "{value:?}:\n{module}");
        // Both operands are numbers, but the product's range passes 2^53: it is a bigint product.
        let wide = module.split("function $f_wide(").nth(1).expect("no `$f_wide`");
        let wide = wide.split("\n}\n").next().unwrap();
        assert_eq!(wide.contains("($BigInt($v_a) * $BigInt($v_b))"), numbers, "{value:?}: wide:\n{wide}");
        assert!(!wide.contains("$v_a * $v_b + 0"), "{value:?}: a number product in wide:\n{wide}");
        let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() else {
            assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
            continue;
        };
        assert_eq!(text(&run.stdout).trim(), "8 12", "{value:?}: {}", text(&run.stderr));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `x.add(y, mode)`, `sub` and `mul` whose result range fits a JS number
/// are a `number` on the node target (js_gen.lsc, `JsGen.safe`'s `Arith`
/// case): the step is computed on numbers and written as it is, where it
/// was made a `bigint` and a `number` again (`$Number($BigInt(...))`), and
/// a second step chained on it ran on `bigint`s. `LSC_JS_NUMBER_INTS=off`
/// writes the `bigint` steps of before. Narrow types (`int8`, `uint16`)
/// and a `bigint` receiver keep their forms. Each function's value, at the
/// edges of its range and where `saturate` and `wrap` meet the type's
/// bounds, is the same on node, with the switch either way, and natively.
#[test]
fn an_arith_step_with_a_mode_is_a_number_when_its_range_fits_unless_switched_off() {
    let dir = scratch("number-ints-arith");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "type Span = int in -1..9007199254740990\n\n\
         fn up(x: Span) -> int in 0..9007199254740991:\n  x.add(1, saturate)\n\n\
         fn down(x: Span) -> int in -2..9007199254740989:\n  x.sub(1, saturate)\n\n\
         fn twice(x: int in 0..1000000) -> int in 0..2000000:\n  x.mul(2, saturate)\n\n\
         fn chain(x: int in 0..1000) -> int in 0..1002:\n  x.add(1, saturate).add(1, saturate)\n\n\
         fn sat8(x: int8, y: int8) -> int8:\n  x.add(y, saturate)\n\n\
         fn wrap16(x: uint16, y: uint16) -> uint16:\n  x.add(y, wrap)\n\n\
         fn small(x: int) -> int in 0..10:\n  if x >= 0 and x <= 9: x.add(1, saturate) else: 0\n\n\
         fn main[log]():\n\
         \x20 _ <= log.out(f'${up(-1)} ${up(9007199254740990)} ${down(-1)} ${down(9007199254740990)}')\n\
         \x20 _ <= log.out(f'${twice(1000000)} ${chain(1000)} ${sat8(100, 100)} ${sat8(-100, -100)}')\n\
         \x20 _ <= log.out(f'${wrap16(65535, 2)} ${small(9)} ${small(-5)}')\n",
    )
    .unwrap();
    let expected = "0 9007199254740991 -2 9007199254740989\n2000000 1002 127 -128\n1 10 0";
    let body = |module: &str, name: &str| -> String {
        let f =
            module.split(&format!("function $f_{name}(")).nth(1).unwrap_or_else(|| panic!("no `$f_{name}`"));
        f.split("\n}\n").next().unwrap().to_string()
    };
    for (value, numbers) in [(None, true), (Some("on"), true), (Some("off"), false)] {
        let module = number_ints_build(&dir, &source, false, value);
        let steps = [
            ("up", "return ($v_x + 1);", "return ($v_x + 1n);"),
            ("down", "return ($v_x - 1);", "return ($v_x - 1n);"),
            ("twice", "return ($v_x * 2 + 0);", "return ($v_x * 2n);"),
            ("chain", "return (($v_x + 1) + 1);", "return (($v_x + 1n) + 1n);"),
        ];
        for (name, on, off) in steps {
            let f = body(&module, name);
            let want = if numbers { on } else { off };
            assert!(f.contains(want), "{value:?}: `{name}` does not read `{want}`:\n{f}");
            assert!(
                !f.contains("$BigInt(") && !f.contains("$Number("),
                "{value:?}: a conversion in `{name}`:\n{f}"
            );
        }
        // Narrow types were numbers already; a `bigint` receiver converts its result once.
        assert!(body(&module, "sat8").contains("$clamp(($v_x + $v_y), (-128), 127)"), "{value:?}:\n{module}");
        assert!(body(&module, "wrap16").contains("(($v_x + $v_y) & 65535)"), "{value:?}:\n{module}");
        let small = body(&module, "small");
        let small_step = if numbers { "return $Number(($v_x + 1n));" } else { "return ($v_x + 1n);" };
        assert!(small.contains(small_step), "{value:?}: small:\n{small}");
        let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() else {
            assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
            continue;
        };
        assert_eq!(text(&run.stdout).trim(), expected, "{value:?}: {}", text(&run.stderr));
    }
    let native = dir.join("native");
    let built = lsc(&["build", source.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&native).output().unwrap();
    assert_eq!(text(&run.stdout).trim(), expected, "native: {}", text(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Whether a JS value written to a local is a plain `number`: no
/// `$BigInt(...)`, `$Number(...)` or `bigint` literal (`1n`) in its own form.
/// Call arguments and indexes are left out: `jsonAt(jsonSkipSpace(bytes,
/// $BigInt(at)))` converts an argument and `$v_frames[$Number($v_depth)]` an
/// index, not the value.
fn plain_number_write(value: &str) -> bool {
    let mut outside = String::new();
    let mut skipped = 0;
    let mut previous = ' ';
    for c in value.chars() {
        let call = c == '(' && (previous.is_ascii_alphanumeric() || previous == '_' || previous == '$');
        if skipped > 0 {
            match c {
                '(' | '[' => skipped += 1,
                ')' | ']' => skipped -= 1,
                _ => {}
            }
            if skipped == 0 {
                outside.push(c);
            }
        } else {
            if call || c == '[' {
                skipped = 1;
            }
            outside.push(c);
        }
        previous = c;
    }
    let bigint_literal = outside.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| {
        word.len() > 1 && word.ends_with('n') && word[..word.len() - 1].bytes().all(|b| b.is_ascii_digit())
    });
    !outside.contains("$BigInt(") && !outside.contains("$Number(") && !bigint_literal
}

/// lib/json/parse.lsc's `jsonTape` keeps its offsets (`at`, `key_start`,
/// `key_end`, `top`, `top_state` and the scans' ends) as JS `number`s on
/// node, and every write to them stays a `number`: one `if` value or a
/// `bigint` step written to `at` would make it a `bigint` again, and node's
/// parse would lose its gain with no failing output, only a slower nightly
/// bench. Call arguments and indexes may convert (`$BigInt(at)` into a
/// helper that takes an `int`); the value written may not. CI picks this
/// suite on a change to lib/json/parse.lsc, which this comment names, and
/// to the JS backend.
#[test]
fn the_json_tapes_offsets_are_numbers_on_node() {
    for (value, plain) in [
        ("($v_at + 1);", true),
        ("$f_lsc_mjson_mjsonAt($f_lsc_mjson_mjsonSkipSpace($v_bytes, $BigInt($v_at)));", true),
        ("$v_frames[$Number($v_depth)].node;", true),
        ("($v_at + 1n);", false),
        ("$BigInt($v_at);", false),
        ("$Number(($v_at + 1n));", false),
        ("(($v_c === 34) ? 1n : 2n);", false),
    ] {
        assert_eq!(plain_number_write(value), plain, "{value}");
    }
    let dir = scratch("json-tape-numbers");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "import lsc/json\n\n\
         fn main[log]() -> json.JsonError | null:\n\
         \x20 d = json.parse(\"{\\\"a\\\": [1, 2.5, \\\"x\\\", true, null, {\\\"b\\\": false}]}\")!\n\
         \x20 log(f'${d.nodes.length()}')\n\
         \x20 null\n",
    )
    .unwrap();
    let module = number_ints_build(&dir, &source, false, None);
    let tape = module
        .split("function $f_lsc_mjson_mjsonTape(")
        .nth(1)
        .expect("no `jsonTape` in the module; this test no longer tests it");
    let tape = tape.split("\n}\n").next().unwrap();
    for name in ["at", "key_start", "key_end", "top", "top_state"] {
        let number = format!("let $v_{name} = {};", if name == "top" { "(-1)" } else { "0" });
        assert!(tape.contains(&number), "`{name}` is not declared as `{number}`, a `number`:\n{tape}");
    }
    let written =
        ["at", "key_start", "key_end", "top", "top_state", "start", "value_end", "number_end", "key_scan"];
    // Each name must be written at least once, so a rename or a new
    // binding form that hides one fails here instead of checking nothing.
    let mut writes = [0; 9];
    for line in tape.lines() {
        let line = line.trim();
        let Some(index) = written.iter().position(|name| {
            ["", "let ", "const "].iter().any(|form| line.starts_with(&format!("{form}$v_{name} = ")))
        }) else {
            continue;
        };
        writes[index] += 1;
        let value = line.split_once(" = ").unwrap().1;
        assert!(
            plain_number_write(value),
            "a write to `{}` in `jsonTape` is not a plain `number`: `{line}`:\n{tape}",
            written[index]
        );
    }
    for (name, count) in written.iter().zip(writes) {
        assert!(
            count > 0,
            "no write to `{name}` found in `jsonTape`; this test no longer checks it:\n{tape}"
        );
    }
    if let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() {
        assert_eq!(text(&run.stdout).trim(), "9", "{}", text(&run.stderr));
    } else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `value ?: fallback` with an `int` result writes the fallback in the
/// value's own representation (js_gen.lsc, `coalesce`), so a `List<int>`
/// read with an integer default, `xs.get(i) ?: 0`, is `bigint` on both
/// sides and converts nothing, where the whole was wrapped in a `$BigInt`
/// that converted a `bigint` again at every read. A nullable range-typed
/// parameter is held as a `bigint` too, so its fallback is one, and the
/// result converts once only where it is a `number`. A fallback that runs
/// statements (`catch`) goes in an `if`, and its temp is the result.
/// `LSC_JS_NUMBER_INTS=off`
/// coerces the whole, as before. Each prints the same on node and natively.
#[test]
fn a_coalesce_writes_its_fallback_in_the_values_representation() {
    let dir = scratch("coalesce-repr");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "type Small = int in 0..10\n\n\
         error struct Bad:\n  why: str\n\n\
         fn parsedInt(k: int) -> int | Bad:\n  if k == 0: return Bad(why: \"zero\")\n  k\n\n\
         fn pick(xs: List<int>, i: int) -> int:\n  xs.get(i) ?: 0\n\n\
         fn pick2(xs: List<int>, i: int, k: int) -> int:\n  xs.get(i) ?: (parsedInt(k) catch 9)\n\n\
         fn small(x: Small | null) -> Small:\n  x ?: 3\n\n\
         fn widen(x: Small | null) -> int:\n  x ?: 7\n\n\
         fn main[log]():\n\
         \x20 xs = [5, 9007199254740993]\n\
         \x20 log(f'${pick(xs, 0)} ${pick(xs, 1)} ${pick(xs, 5)} ${small(4)} ${small(null)} ${widen(null)} ${widen(2)}')\n\
         \x20 log(f'${pick2(xs, 1, 0)} ${pick2(xs, 7, 0)} ${pick2(xs, 7, 4)}')\n",
    )
    .unwrap();
    let expected = "5 9007199254740993 0 4 3 7 2\n9007199254740993 9 4";
    let module = number_ints_build(&dir, &source, false, None);
    let body = |name: &str| -> String {
        let f =
            module.split(&format!("function $f_{name}(")).nth(1).unwrap_or_else(|| panic!("no `$f_{name}`"));
        f.split("\n}\n").next().unwrap().to_string()
    };
    let pick = body("pick");
    assert!(pick.contains("?? 0n)"), "pick's fallback is not a `bigint`:\n{pick}");
    assert!(!pick.contains("$BigInt(") && !pick.contains("$Number("), "a conversion in pick:\n{pick}");
    let small = body("small");
    assert!(small.contains("return $Number(($v_x ?? 3n));"), "small does not convert once:\n{small}");
    // A fallback that runs statements moves into an `if` on the value,
    // which is held in a temp of the value's representation; the temp is
    // the result, with no conversion around it.
    let pick2 = body("pick2");
    let last = pick2.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("");
    assert!(pick2.contains("=== null)) {"), "pick2's fallback is not in an `if`:\n{pick2}");
    assert!(
        last.starts_with("return $t") && last.ends_with(';') && !last.contains('('),
        "pick2's result is converted:\n{pick2}"
    );
    let widen = body("widen");
    assert!(widen.contains("?? 7n)"), "widen's fallback is not a `bigint`:\n{widen}");
    assert!(!widen.contains("$BigInt(") && !widen.contains("$Number("), "a conversion in widen:\n{widen}");
    if let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() {
        assert_eq!(text(&run.stdout).trim(), expected, "{}", text(&run.stderr));
    } else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    }
    // `LSC_JS_NUMBER_INTS=off` coerces the whole, as before.
    let off = number_ints_build(&dir, &source, false, Some("off"));
    let off_pick =
        off.split("function $f_pick(").nth(1).expect("no `$f_pick`").split("\n}\n").next().unwrap();
    assert!(off_pick.contains("$BigInt(("), "off: pick is not coerced as a whole:\n{off_pick}");
    if let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() {
        assert_eq!(text(&run.stdout).trim(), expected, "off: {}", text(&run.stderr));
    }
    let native = dir.join("native");
    let built = lsc(&["build", source.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&native).output().unwrap();
    assert_eq!(text(&run.stdout).trim(), expected, "native: {}", text(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `value catch fallback` with an `int` result writes an integer fallback
/// in the representation of the value's integer member, that member's own
/// type's (js_gen.lsc, `coalesce`), as `?:` does (the test above). So
/// `int.parse(s) catch 0` is a `bigint` on both sides and converts nothing,
/// where the whole was wrapped in a `$BigInt` that converted a `bigint`
/// again (lib/yaml's `floatText`). An `int32` member is a `number`
/// and takes a `number` fallback. A range-typed `Small | Bad` member is a
/// `bigint`, so its fallback is one, and the `Small` result converts once,
/// to the `number` the function returns. A fallback that runs statements
/// goes in the `if` on the error test, and its temp is the result.
/// `LSC_JS_NUMBER_INTS=off` coerces the whole, as before. Each prints the
/// same on node and natively.
#[test]
fn a_catch_writes_its_fallback_in_the_values_representation() {
    let dir = scratch("catch-repr");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "type Small = int in 0..10\n\n\
         error struct Bad:\n  why: str\n\n\
         fn parsed(s: str) -> int:\n  int.parse(s) catch 0\n\n\
         fn parsed32(s: str) -> int32:\n  int32.parse(s) catch 0\n\n\
         fn costly(k: int) -> int | Bad:\n  if k == 0: return Bad(why: \"zero\")\n  k\n\n\
         fn guarded(s: str, k: int) -> int:\n  int.parse(s) catch (costly(k) catch 9)\n\n\
         fn smallOr(k: Small) -> Small | Bad:\n  if k == 0: return Bad(why: \"zero\")\n  k\n\n\
         fn small(k: Small) -> Small:\n  smallOr(k) catch 3\n\n\
         fn main[log]():\n\
         \x20 log(f'${parsed(\"9007199254740993\")} ${parsed(\"x\")} ${parsed32(\"-7\")} ${parsed32(\"x\")}')\n\
         \x20 log(f'${guarded(\"5\", 0)} ${guarded(\"x\", 0)} ${guarded(\"x\", 4)} ${small(4)} ${small(0)}')\n",
    )
    .unwrap();
    let expected = "9007199254740993 0 -7 0\n5 9 4 4 3";
    let module = number_ints_build(&dir, &source, false, None);
    let body = |module: &str, name: &str| -> String {
        let f =
            module.split(&format!("function $f_{name}(")).nth(1).unwrap_or_else(|| panic!("no `$f_{name}`"));
        f.split("\n}\n").next().unwrap().to_string()
    };
    let last_line = |f: &str| f.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("").to_string();
    let converts = |f: &str| f.contains("$BigInt(") || f.contains("$Number(");
    // `int.parse(s) catch 0`: a `bigint` fallback and no conversion.
    let parsed = body(&module, "parsed");
    assert!(parsed.contains(" = 0n;"), "parsed's fallback is not a `bigint`:\n{parsed}");
    assert!(!converts(&parsed), "a conversion in parsed:\n{parsed}");
    // `int32.parse(s) catch 0`: a `number` member, fallback and result.
    let parsed32 = body(&module, "parsed32");
    assert!(parsed32.contains(" = 0;"), "parsed32's fallback is not a `number`:\n{parsed32}");
    assert!(!converts(&parsed32), "a conversion in parsed32:\n{parsed32}");
    // A fallback that runs statements (an inner `catch`) stays in the
    // `if`, and the outer temp is the result, unconverted.
    let guarded = body(&module, "guarded");
    let last = last_line(&guarded);
    assert!(!converts(&guarded), "a conversion in guarded:\n{guarded}");
    assert!(
        last.starts_with("return $t") && last.ends_with(';') && !last.contains('('),
        "guarded's result is converted:\n{guarded}"
    );
    // `Small | Bad` holds its `Small` as a `bigint`: the fallback is one,
    // and the only conversion is the `number` result's.
    let small = body(&module, "small");
    assert!(small.contains(" = 3n;"), "small's fallback is not a `bigint`:\n{small}");
    assert!(!small.contains("$BigInt("), "small converts to a `bigint`:\n{small}");
    assert_eq!(small.matches("$Number(").count(), 1, "small does not convert once:\n{small}");
    if let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() {
        assert_eq!(text(&run.stdout).trim(), expected, "{}", text(&run.stderr));
    } else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    }
    // `LSC_JS_NUMBER_INTS=off` coerces the whole, as before.
    let off = number_ints_build(&dir, &source, false, Some("off"));
    let off_parsed = body(&off, "parsed");
    assert!(off_parsed.contains(" = 0;"), "off: parsed's fallback is not natural:\n{off_parsed}");
    assert!(
        last_line(&off_parsed).starts_with("return $BigInt($t"),
        "off: parsed is not coerced as a whole:\n{off_parsed}"
    );
    if let Ok(run) = Command::new("node").arg(dir.join("main.mjs")).output() {
        assert_eq!(text(&run.stdout).trim(), expected, "off: {}", text(&run.stderr));
    }
    let native = dir.join("native");
    let built = lsc(&["build", source.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let run = Command::new(&native).output().unwrap();
    assert_eq!(text(&run.stdout).trim(), expected, "native: {}", text(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A library's exported signature is the same with the switch on and off:
/// the wrapper takes a `bigint`, checks its range and passes the function a
/// `number`, and a `number` result leaves as a `bigint`.
#[test]
fn an_exported_range_typed_function_keeps_its_bigint_signature() {
    let dir = scratch("number-ints-export");
    let source = dir.join("main.lsc");
    std::fs::write(&source, "pub fn bump(x: int in 0..1000) -> int in 0..1001:\n  x + 1\n").unwrap();
    let on = number_ints_build(&dir, &source, true, None);
    let on_dts = std::fs::read_to_string(dir.join("main.d.mts")).unwrap();
    let off = number_ints_build(&dir, &source, true, Some("off"));
    let off_dts = std::fs::read_to_string(dir.join("main.d.mts")).unwrap();
    assert_eq!(on_dts, off_dts);
    assert!(on_dts.contains("export declare function bump(x: bigint): bigint;"), "{on_dts}");
    assert!(on.contains("$v_x = $Number($v_x);") && on.contains("$BigInt($f_bump($v_x))"), "{on}");
    assert!(!off.contains("$Number($v_x)") && !off.contains("$BigInt($f_bump"), "{off}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `LSC_JS_NUMBER_INTS=off` writes main's JS byte for byte (the JS number-ints design): the part of the module
/// after the runtime, for tests/programs/js-number-ints.lsc, is the
/// snapshot tests/js_number_ints_off.mjs.txt, taken with main's compiler at
/// 4de800da8cdf (before the change). Every number path the program uses is
/// in it, so a later change that lets one leak past the switch fails here.
/// To refresh it after the program or the JS codegen changes, put the program
/// in an empty folder as `main.lsc`, build it with the switch off
/// (`LSC_JS_NUMBER_INTS=off lsc build --target node --main main.lsc -o main`),
/// check that the diff against the old snapshot changes only what your change
/// meant to and adds no `number` path, and keep the text from the
/// `// --- runtime ready ---` line to the end of main.mjs.
#[test]
fn the_kill_switch_writes_mains_js_byte_for_byte() {
    let dir = scratch("number-ints-off-snapshot");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::copy(root.join("tests/programs/js-number-ints.lsc"), dir.join("main.lsc")).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_JS_NUMBER_INTS", "off")
        .args(["build", "--target", "node", "--main", "main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("main.mjs")).unwrap();
    let ready = module.find("// --- runtime ready ---").expect("no runtime marker");
    let snapshot = std::fs::read_to_string(root.join("tests/js_number_ints_off.mjs.txt")).unwrap();
    let written = &module[ready..];
    if written.trim_end() != snapshot.trim_end() {
        let at = written
            .lines()
            .zip(snapshot.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| written.lines().count().min(snapshot.lines().count()));
        panic!(
            "the switch off no longer writes main's JS: first difference at line {}:\n  now:  {}\n  main: {}",
            at + 1,
            written.lines().nth(at).unwrap_or("(end)"),
            snapshot.lines().nth(at).unwrap_or("(end)")
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A struct field declared within +-(2^53 - 1) is a `number` on the node
/// target, except in a struct that a library's exported signature reaches,
/// whose fields keep their `bigint` for the host (the JS number-ints design;
/// js.lsc, `jsExportReach`).
#[test]
fn a_struct_field_is_a_number_unless_an_export_reaches_the_struct() {
    let dir = scratch("number-ints-fields");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "pub struct Cell:\n  at: int in 0..9\n\nstruct Inner:\n  at: int in 0..9\n\n\
         pub fn mk(x: int in 0..9) -> Cell:\n  Cell(at: x)\n\n\
         pub fn inner(w: int) -> int:\n  if w >= 0 and w <= 9: Inner(at: w).at else: 0\n",
    )
    .unwrap();
    let module = number_ints_build(&dir, &source, true, None);
    assert!(module.contains("$make_Cell($BigInt($v_x))"), "{module}");
    assert!(module.contains("$make_Inner($Number($v_w))"), "{module}");
    let declarations = std::fs::read_to_string(dir.join("main.d.mts")).unwrap();
    assert!(declarations.contains("readonly at: bigint;"), "{declarations}");
    let off = number_ints_build(&dir, &source, true, Some("off"));
    assert!(off.contains("$make_Inner($v_w)") && !off.contains("$make_Inner($Number("), "{off}");
    let script = format!(
        "const m = await import({:?});\n\
         const c = m.mk(5n);\n\
         console.log(typeof c.at, c.at, typeof m.inner(3n), m.inner(3n));\n",
        format!("file://{}", dir.join("main.mjs").display())
    );
    let Ok(run) = Command::new("node").args(["--input-type=module", "-e", &script]).output() else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
        return;
    };
    assert_eq!(text(&run.stdout).trim(), "bigint 5n bigint 3n", "{}", text(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A waiting export takes its `number` parameter as a checked `bigint` and
/// its result leaves as a `bigint` through `$runExport`'s result function,
/// as a plain export's does (js.lsc, `jsWriteExport`).
#[test]
fn a_waiting_export_of_range_typed_values_keeps_its_bigint_signature() {
    let dir = scratch("number-ints-waiting");
    let source = dir.join("main.lsc");
    std::fs::write(
        &source,
        "fn double(x: int in 0..1000) -> int in 0..2000:\n  x * 2\n\n\
         pub fn viaTask[task](x: int in 0..1000) -> int in 0..2000:\n  t = task double(x)\n  r <= t\n  r\n\n\
         pub fn plain(x: int in 0..1000) -> int in 0..2000:\n  double(x)\n",
    )
    .unwrap();
    let module = number_ints_build(&dir, &source, true, None);
    assert!(module.contains("(r) => $BigInt(r)"), "{module}");
    assert!(module.contains("$BigInt($f_plain($v_x))"), "{module}");
    let declarations = std::fs::read_to_string(dir.join("main.d.mts")).unwrap();
    assert!(declarations.contains("viaTask(x: bigint): Promise<bigint>;"), "{declarations}");
    assert!(declarations.contains("plain(x: bigint): bigint;"), "{declarations}");
    let script = format!(
        "const m = await import({:?});\n\
         const a = await m.viaTask(21n);\n\
         const b = m.plain(5n);\n\
         let bad = 'no error';\n\
         try {{ m.plain(5000n); }} catch (e) {{ bad = 'refused'; }}\n\
         console.log(typeof a, a, typeof b, b, bad);\n",
        format!("file://{}", dir.join("main.mjs").display())
    );
    let Ok(run) = Command::new("node").args(["--input-type=module", "-e", &script]).output() else {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
        return;
    };
    assert_eq!(text(&run.stdout).trim(), "bigint 42n bigint 10n refused", "{}", text(&run.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// In a build that won't ship (`--tests` or `--dev`, which `lsc test` makes), a proven `b[i]` keeps
/// the checked read `$bytesAt`, which throws on an index outside the value,
/// so a wrong proof (a compiler bug) fails the test instead of reading
/// `undefined`; a program build keeps the direct read
/// (`a_proven_bytes_index_reads_the_typed_array`). A module whose index is
/// rewritten out of range, as a wrong proof would write it, then throws.
#[test]
fn a_build_that_wont_ship_checks_a_proven_bytes_index() {
    let dir = scratch("bytes-checked");
    let tested = dir.join("tested");
    std::fs::create_dir_all(&tested).unwrap();
    let lib = "fn first(b: Bytes) -> int:\n  if b.length() > 0: return int(b[0])\n  0\n";
    std::fs::write(tested.join("lib.lsc"), lib).unwrap();
    std::fs::write(
        tested.join("lib.test.lsc"),
        "import lsc/testing.{expectEqual}\n\nit \"reads\":\n  expectEqual(first(\"hi\".bytes()), 104)!\n",
    )
    .unwrap();
    let out = dir.join("tested-out");
    let built =
        lsc(&["build", "--target", "node", "--tests", tested.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let module = std::fs::read_to_string(dir.join("tested-out.mjs")).unwrap();
    assert!(module.contains("$bytesAt($v_b, 0)"), "no checked read in:\n{module}");
    assert!(!module.contains("$u8$v_b[0]"), "a direct read in a test build:\n{module}");
    assert!(!module.contains("$bytesU8($v_b)"), "a typed-array hoist in a test build:\n{module}");

    let program = dir.join("program");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::write(
        program.join("main.lsc"),
        format!("{lib}\nfn main[log]():\n  log(f'${{first(\"hi\".bytes())}}')\n"),
    )
    .unwrap();
    let plain = dir.join("plain");
    let built = lsc(&[
        "build",
        "--target",
        "node",
        "--main",
        program.join("main.lsc").to_str().unwrap(),
        "-o",
        plain.to_str().unwrap(),
    ]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let plain_module = std::fs::read_to_string(dir.join("plain.mjs")).unwrap();
    assert!(plain_module.contains("$u8$v_b[0]"), "no direct read in:\n{plain_module}");
    assert!(!plain_module.contains("$bytesAt($v_"), "a checked read in a program build:\n{plain_module}");

    // A `--dev --main` build won't ship either, so it keeps the checked read.
    let dev = dir.join("dev");
    let built = lsc(&[
        "build",
        "--target",
        "node",
        "--dev",
        "--main",
        program.join("main.lsc").to_str().unwrap(),
        "-o",
        dev.to_str().unwrap(),
    ]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let dev_module = std::fs::read_to_string(dir.join("dev.mjs")).unwrap();
    assert!(dev_module.contains("$bytesAt($v_b, 0)"), "no checked read in a --dev build:\n{dev_module}");
    assert!(!dev_module.contains("$u8$v_b[0]"), "a direct read in a --dev build:\n{dev_module}");
    assert!(!dev_module.contains("$bytesU8($v_b)"), "a typed-array hoist in a --dev build:\n{dev_module}");

    // A `--target dom --dev` page won't ship either: it keeps the checked
    // read too, and a plain page build the direct one.
    let page = dir.join("page");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(
        page.join("main.dom.lsc"),
        format!("{lib}\nfn main[dom]():\n  dom.writeText(f'${{first(\"hi\".bytes())}}')\n"),
    )
    .unwrap();
    for (name, flags, checked) in [("page-dev", vec!["--dev"], true), ("page-plain", vec![], false)] {
        let out = dir.join(name);
        let mut args = vec!["build", "--target", "dom"];
        args.extend(flags.iter().copied());
        args.extend([page.to_str().unwrap(), "-o", out.to_str().unwrap()]);
        let built = lsc(&args);
        assert!(built.status.success(), "{name}: {}", text(&built.stderr));
        let module = std::fs::read_to_string(dir.join(format!("{name}.mjs"))).unwrap();
        assert_eq!(module.contains("$bytesAt($v_b, 0)"), checked, "{name}: checked read in:\n{module}");
        assert_eq!(!module.contains("$u8$v_b[0]"), checked, "{name}: direct read in:\n{module}");
        assert_eq!(!module.contains("$bytesU8($v_b)"), checked, "{name}: typed-array hoist in:\n{module}");
    }

    // `--target node --page <dir>` (page.lsc, `pageBuild`): `--dev` won't
    // ship, so it keeps the checked read and no hoist; a plain page
    // build keeps the direct read.
    let plib = dir.join("plib");
    std::fs::create_dir_all(&plib).unwrap();
    std::fs::write(plib.join("plib.lsc"), format!("{lib}\npub fn hi() -> int:\n  first(\"hi\".bytes())\n"))
        .unwrap();
    for (name, flags, checked) in [("pagelib-dev", vec!["--dev"], true), ("pagelib-plain", vec![], false)] {
        let out = dir.join(name);
        let mut args = vec!["build", "--target", "node"];
        args.extend(flags.iter().copied());
        let source = plib.join("plib.lsc");
        args.extend(["--page", out.to_str().unwrap(), source.to_str().unwrap()]);
        let built = lsc(&args);
        assert!(built.status.success(), "{name}: {}", text(&built.stderr));
        // The page's code is in its shared module.
        let module = std::fs::read_to_string(out.join("lsc-page.mjs")).unwrap();
        assert_eq!(module.contains("$bytesAt($v_b, 0)"), checked, "{name}: checked read in:\n{module}");
        assert_eq!(!module.contains("$u8$v_b[0]"), checked, "{name}: direct read in:\n{module}");
        assert_eq!(!module.contains("$bytesU8($v_b)"), checked, "{name}: typed-array hoist in:\n{module}");
    }

    // `lsc test --target node` builds through the form without `build`
    // (tester.lsc, `lscPair`: `--target node [--dev] --tests|--main ... -o`),
    // which is node_build.lsc's path, not `lsc build`'s.
    for (name, flags, source) in [
        ("tester-tests", vec!["--tests"], tested.clone()),
        ("tester-dev", vec!["--dev", "--main"], program.join("main.lsc")),
    ] {
        let out = dir.join(name);
        let mut args = vec!["--target", "node"];
        args.extend(flags.iter().copied());
        args.extend([source.to_str().unwrap(), "-o", out.to_str().unwrap()]);
        let built = lsc(&args);
        assert!(built.status.success(), "{name}: {}", text(&built.stderr));
        let module = std::fs::read_to_string(dir.join(format!("{name}.mjs"))).unwrap();
        assert!(module.contains("$bytesAt($v_b, 0)"), "{name}: no checked read in:\n{module}");
        assert!(!module.contains("$u8$v_b[0]"), "{name}: a direct read in:\n{module}");
        assert!(!module.contains("$bytesU8($v_b)"), "{name}: a typed-array hoist in:\n{module}");
    }

    if !Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    }
    let bad = dir.join("bad.mjs");
    std::fs::write(&bad, module.replace("$bytesAt($v_b, 0)", "$bytesAt($v_b, 99)")).unwrap();
    let ran = Command::new("node").arg(&bad).output().unwrap();
    let both = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
    assert!(both.contains("Bytes: index out of range"), "a bad proof did not throw:\n{both}");
    std::fs::remove_dir_all(&dir).unwrap();
}
