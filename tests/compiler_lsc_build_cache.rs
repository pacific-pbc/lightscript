//! lsc's build cache (compiler/lsc/build_cache.lsc): `lsc build`
//! of a program it has built before gives back that executable, byte for
//! byte, and never a stale one.
//!
//! 1. A hit gives the executable bytes and warnings an uncached build
//!    gives; its optional summary identifies the build-cache hit.
//! 2. Each kind of input makes a miss: the root source, an imported
//!    module, a new file in a module's folder, a runtime unit file, each
//!    flag the key holds, each set of `--grant`s, and another
//!    lsc executable.
//! 3. A damaged or foreign entry is a miss that builds and stores the entry
//!    again, never an error.
//! 4. The warnings an entry holds, which its build printed, print again on
//!    a hit.
//! 5. `LSC_BUILD_CACHE=off`, and lsc's own `cargo test` without
//!    `XDG_CACHE_HOME`, write nothing to a cache.
//! 6. A build that misses reuses the runtime units' ops (units_cache.lsc)
//!    where the program asks the same of the same units' text, and gives
//!    the bytes a build without the cache gives.
//! 7. The cache keeps to its size, but never prunes the executable a build
//!    just stored or the units entry that build used.
//! 8. lsc's own switches for its build, `LSC_RUN_CACHE=off` and
//!    `LSC_RUN_CACHE_LOG=1`, work as the Rust lsc's did, and `-o` naming a
//!    link is written as the Rust lsc wrote it, or lsc2
//!    stands aside where a link's text may not be UTF-8.
//! 9. A miss ends with its output and its entry whole, though `main`
//!    leaves what the build made unfreed to the exit (build.lsc,
//!    `KeptBuild`).
//! 10. A read layer (`LSC_BUILD_CACHE_READ`, cache.lsc) this user can
//!     write to, or one that is not an absolute path to a folder, is not
//!     used, with one warning line, and the build neither reads nor writes
//!     it. A layer this user can't write to needs another user's files, so
//!     its hits are tested in compiler/lsc/cache_layer.test.lsc.
//! 11. `LSC_FREE_OFF_PATH=off` (compiler/lsc/drop_later.lsc), the kill
//!     switch for freeing the build's large dying values on a task's
//!     thread, gives the bytes the default build gives, with the front end
//!     kept and with it freed in a task.
//! 12. The join thread holds no entered ops as `lowerDone` returns
//!     (`lowerDone: 0 ops left for the join thread to free`), and
//!     `LSC_FREE_OFF_PATH=off` holds them, so the line counts something.
//! 13. On Linux, an lsc stage whose file another was renamed over while
//!     it ran uses no cache (build_cache.lsc, `ownIdentity`): it stores no
//!     entry under the new file's identity, which the new file would hit.
//!
//! Its comparisons with the Rust lsc went with the Rust lsc's sources.

#[path = "support/comments.rs"]
mod comments;
#[path = "support/docstrings.rs"]
mod docstrings;
#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;
#[path = "support/stopped_at_exec.rs"]
mod stopped_at_exec;

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc_unbound;

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-build-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended. A copy of lsc that another
/// test thread has just written can be busy for a moment (ETXTBSY: a
/// child that thread forked still held it open for writing), so that is
/// tried again.
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// `compiler` run in `directory` with `args`, its build cache in
/// `directory/cache`, and the cache's log on.
fn build_with(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    output_of(
        Command::new(compiler)
            .current_dir(directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            // lsc's own limits, not one our CI's test parts pass on: the
            // tests here count on the entries a build keeps.
            .env_remove("LSC_RUN_CACHE_MAX_BYTES")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .args(args),
    )
}

/// `build_with` with `LSC_OUTPUT_LINK=off`, for a test that changes the
/// entry or `-o` in place: where no clone can be made (ext4) `-o` is
/// otherwise a read-only hard link of the entry, which refuses the write
/// (tests/build_cache.rs covers a change made through that link).
fn build_copied(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    output_of(
        Command::new(compiler)
            .current_dir(directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("LSC_OUTPUT_LINK", "off")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_RUN_CACHE_MAX_BYTES")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .args(args),
    )
}

/// `build_with`, with every hit renewing its entry's time
/// (`LSC_CACHE_RENEW_AFTER=0`), as before the renew window: for the test of a killed renewal, whose hits must renew an entry used two minutes ago.
fn build_renewing(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    output_of(
        Command::new(compiler)
            .current_dir(directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("LSC_CACHE_RENEW_AFTER", "0")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_RUN_CACHE_MAX_BYTES")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .args(args),
    )
}

/// What the build cache said about the build: `hit`, `miss` or `off`.
fn said(output: &Output) -> &'static str {
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build failed: {err}");
    for word in ["hit", "miss", "off"] {
        if err.lines().any(|line| line == format!("lsc build: cache {word}")) {
            return word;
        }
    }
    panic!("no cache line: {err}")
}

/// The entries in `directory/cache` whose meta file's first line is
/// `version`: each entry's path.
fn entries_of(directory: &Path, version: &str) -> Vec<PathBuf> {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some(version)
        })
        .collect();
    out.sort();
    out
}

/// The build cache's executables in `directory/cache`.
fn entries(directory: &Path) -> Vec<PathBuf> {
    entries_of(directory, "lsc2-build-cache 1")
}

/// The unit cache's entries in `directory/cache` (units_cache.lsc).
fn unit_entries(directory: &Path) -> Vec<PathBuf> {
    entries_of(directory, "lsc2-units-cache 2")
}

/// The bytes lsc builds for `args` (which name `-o <out>`) without the
/// cache.
fn uncached(compiler: &Path, directory: &Path, args: &[&str], out: &str) -> Vec<u8> {
    let output = output_of(
        Command::new(compiler)
            .current_dir(directory)
            .env("LSC_BUILD_CACHE", "off")
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .args(args),
    );
    assert_eq!(said(&output), "off");
    std::fs::read(directory.join(out)).unwrap()
}

/// A program of two modules: main.lsc imports util.
fn program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n")
        .unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hello\"\n").unwrap();
}

/// The same program with a `--dep` folder outside its tree, built in two
/// folders with one cache: the second build is a hit, with the first's
/// bytes. The key names the dependency and its files by the dependency's
/// name, with their texts, not by the host's paths. A
/// dependency of the same name with another text misses.
#[test]
fn an_outside_dep_built_in_another_folder_hits_the_cache() {
    let top = scratch("outside-dep-hit");
    let cache = top.join("cache");
    let tree = |side: &str, greeting: &str| {
        let at = top.join(side);
        // `prog` is its own repository, so on any host none names the
        // dependency, whatever is above the scratch folder.
        std::fs::create_dir_all(at.join("prog/.git")).unwrap();
        std::fs::create_dir_all(at.join("elsewhere/util")).unwrap();
        std::fs::write(at.join("prog/main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n")
            .unwrap();
        std::fs::write(
            at.join("elsewhere/util/util.lsc"),
            format!("pub fn greeting() -> str:\n  \"{greeting}\"\n"),
        )
        .unwrap();
        at
    };
    let build = |at: &Path| {
        let dep = format!("util={}", at.join("elsewhere/util").display());
        output_of(
            Command::new(lsc_unbound())
                .current_dir(at.join("prog"))
                .env("XDG_CACHE_HOME", &cache)
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_RUN_CACHE")
                .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
                .args(["build", "main.lsc", "--dep", &dep, "-o", "out"]),
        )
    };
    let (x, y, z) = (tree("x", "hello"), tree("y", "hello"), tree("z", "other"));
    assert_eq!(said(&build(&x)), "miss");
    assert_eq!(said(&build(&y)), "hit", "the same program and dependency in another folder");
    assert!(
        std::fs::read(x.join("prog/out")).unwrap() == std::fs::read(y.join("prog/out")).unwrap(),
        "the hit gave other bytes"
    );
    assert_eq!(said(&build(&z)), "miss", "a dependency of the same name with another text");
}

/// One program in two checkouts, each its own repository, built by its
/// absolute path from outside them, with one cache: the program's own
/// files take their names from the checkout's root (modules.lsc,
/// `ownCallerNames`), so `callerLocation()` prints `tools/p/main.lsc:4` in
/// both, the builds give the same bytes with the cache off, and the second
/// build is a hit. A checkout whose module has another text misses, and
/// `--absolute-source-paths` keys the host paths, so its second checkout
/// misses too.
#[test]
fn a_program_built_by_absolute_path_in_two_checkouts_hits_the_cache() {
    let top = scratch("two-checkouts");
    let cache = top.join("cache");
    let checkout = |side: &str, there: &str| {
        let at = top.join(side);
        let program = at.join("tools/p");
        std::fs::create_dir_all(at.join(".git")).unwrap();
        std::fs::create_dir_all(program.join("spot")).unwrap();
        std::fs::write(
            program.join("main.lsc"),
            "import spot\n\nfn main[log]():\n  log(spot.place() + \" \" + spot.there())\n",
        )
        .unwrap();
        std::fs::write(
            program.join("spot/a.lsc"),
            format!("pub fn place() -> str:\n  callerLocation()\n\npub fn there() -> str: \"{there}\"\n"),
        )
        .unwrap();
        at
    };
    let build = |at: &Path, cache_on: bool, extra: &[&str]| {
        let main = at.join("tools/p/main.lsc").display().to_string();
        let out = at.join("out").display().to_string();
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&top)
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .args(["build", &main, "-o", &out])
            .args(extra);
        if cache_on {
            command.env_remove("LSC_BUILD_CACHE");
        } else {
            command.env("LSC_BUILD_CACHE", "off");
        }
        output_of(&mut command)
    };
    let ran = |at: &Path| text(&output_of(&mut Command::new(at.join("out"))).stdout);
    let (x, y, z) = (checkout("x", "here"), checkout("y", "here"), checkout("z", "elsewhere"));
    let x_cold = build(&x, false, &[]);
    assert!(x_cold.status.success(), "{}", text(&x_cold.stderr));
    let y_cold = build(&y, false, &[]);
    assert!(y_cold.status.success(), "{}", text(&y_cold.stderr));
    assert_eq!(ran(&x), "tools/p/main.lsc:4 here\n", "no host path in callerLocation()");
    assert!(
        std::fs::read(x.join("out")).unwrap() == std::fs::read(y.join("out")).unwrap(),
        "two checkouts gave other bytes with the cache off"
    );
    assert_eq!(said(&build(&x, true, &[])), "miss");
    assert_eq!(said(&build(&y, true, &[])), "hit", "the same program in another checkout");
    assert_eq!(ran(&y), "tools/p/main.lsc:4 here\n");
    assert_eq!(said(&build(&z, true, &[])), "miss", "a module with another text");
    let flag = ["--absolute-source-paths"];
    assert_eq!(said(&build(&x, true, &flag)), "miss", "the flag keys apart");
    assert_eq!(said(&build(&y, true, &flag)), "miss", "the flag keys the host paths");
}

/// A program built by its absolute path, its folder its own repository,
/// names its files from its folder (`main.lsc:4`); with that `.git` moved
/// up to its checkout, from there (`tools/p/main.lsc:4`). The files and their texts are the same
/// both times, so the link cache keys the module by the names too
/// (link_cache.lsc), or the second build would take the first's link and
/// print the old name.
#[test]
fn a_git_made_above_an_absolutely_named_program_renames_it_through_the_link_cache() {
    let top = scratch("git-above-absolute");
    let program = top.join("ckout/tools/p");
    // The program's folder is its own repository first, then its checkout
    // is, so the root is set on any host, whatever is above the scratch.
    std::fs::create_dir_all(program.join(".git")).unwrap();
    // A program of modules, so it links through the link cache (a file
    // that imports nothing is linked alone, with no link cache).
    std::fs::create_dir_all(program.join("spot")).unwrap();
    std::fs::write(program.join("spot/a.lsc"), "pub fn place() -> str:\n  callerLocation()\n").unwrap();
    std::fs::write(program.join("main.lsc"), "import spot\n\nfn main[log]():\n  log(spot.place())\n")
        .unwrap();
    let main = program.join("main.lsc").display().to_string();
    let out = top.join("out").display().to_string();
    let build = || {
        output_of(
            Command::new(lsc_unbound())
                .current_dir(&top)
                .env("XDG_CACHE_HOME", top.join("cache"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_RUN_CACHE")
                .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
                .args(["build", &main, "-o", &out]),
        )
    };
    let ran = || text(&output_of(&mut Command::new(top.join("out"))).stdout);
    assert_eq!(said(&build()), "miss");
    let first = ran();
    assert!(first.ends_with("main.lsc:4\n") && !first.contains('/'), "named from its folder: {first}");
    std::fs::remove_dir(program.join(".git")).unwrap();
    std::fs::create_dir_all(top.join("ckout/.git")).unwrap();
    assert_eq!(said(&build()), "miss", "the names changed, so the key did");
    assert_eq!(ran(), "tools/p/main.lsc:4\n", "the link cache gave the old name");
}

/// `lsc build <source> -o <out>` from `top`, by those absolute paths, with
/// the build cache at `top/cache` and its log on.
fn build_from(top: &Path, source: &Path, out: &Path) -> Output {
    output_of(
        Command::new(lsc_unbound())
            .current_dir(top)
            .env("XDG_CACHE_HOME", top.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
            .args(["build", source.to_str().unwrap(), "-o", out.to_str().unwrap()]),
    )
}

/// The warnings an entry keeps name the files from the program's root
/// (build_cache.lsc, `warningsFromRoot`), so a hit in a second checkout
/// prints that checkout's paths, as an uncached build there would, never
/// the first one's.
#[test]
fn a_hit_in_another_checkout_warns_with_its_own_paths() {
    let top = scratch("two-checkouts-warn");
    let checkout = |side: &str| {
        let program = top.join(side).join("tools/p");
        std::fs::create_dir_all(top.join(side).join(".git")).unwrap();
        std::fs::create_dir_all(program.join("spot")).unwrap();
        std::fs::write(program.join("spot/a.lsc"), "pub fn read_value() -> int: 7\n").unwrap();
        std::fs::write(
            program.join("main.lsc"),
            "import spot\n\nfn main[log]():\n  log(spot.read_value())\n",
        )
        .unwrap();
        program.join("main.lsc")
    };
    let (x, y) = (checkout("x"), checkout("y"));
    let warned = |output: &Output, side: &str| {
        let err = text(&output.stderr);
        let line = err
            .lines()
            .find(|line| line.contains("warning: function names are camelCase"))
            .unwrap_or_else(|| panic!("no warning: {err}"));
        let own = top.join(side).join("tools/p/spot/a.lsc").display().to_string();
        assert!(line.starts_with(&format!("{own}:")), "{side} warns with another place: {line}");
    };
    let first = build_from(&top, &x, &top.join("x-out"));
    assert_eq!(said(&first), "miss");
    warned(&first, "x");
    let second = build_from(&top, &y, &top.join("y-out"));
    assert_eq!(said(&second), "hit", "the same program in another checkout");
    warned(&second, "y");
}

/// A checkout reached through a link: its root is found by real path and
/// written as the build wrote it (modules.lsc, `callerRoot`), so its files
/// still take their names from the root, and a second checkout, named
/// directly, shares its entry.
#[test]
fn a_checkout_reached_through_a_link_names_its_files_from_its_root() {
    let top = scratch("linked-checkout");
    let checkout = |side: &str| {
        let program = top.join(side).join("tools/p");
        std::fs::create_dir_all(top.join(side).join(".git")).unwrap();
        std::fs::create_dir_all(program.join("spot")).unwrap();
        std::fs::write(program.join("spot/a.lsc"), "pub fn place() -> str:\n  callerLocation()\n").unwrap();
        std::fs::write(program.join("main.lsc"), "import spot\n\nfn main[log]():\n  log(spot.place())\n")
            .unwrap();
    };
    checkout("x");
    checkout("y");
    std::os::unix::fs::symlink(top.join("x"), top.join("x-link")).unwrap();
    let ran = |out: &Path| text(&output_of(&mut Command::new(out)).stdout);
    let linked = build_from(&top, &top.join("x-link/tools/p/main.lsc"), &top.join("x-out"));
    assert_eq!(said(&linked), "miss");
    assert_eq!(ran(&top.join("x-out")), "tools/p/main.lsc:4\n", "named from the linked checkout's root");
    let direct = build_from(&top, &top.join("y/tools/p/main.lsc"), &top.join("y-out"));
    assert_eq!(said(&direct), "hit", "the checkout named directly shares the linked one's entry");
    assert_eq!(ran(&top.join("y-out")), "tools/p/main.lsc:4\n");
}

/// A package set (package.lsc and package.lock) in two checkouts, built by
/// absolute path: its root, folders, manifests and lock are keyed from the
/// checkout's root (build_cache.lsc, `keyedPath`, `fileState`), so the
/// second checkout hits.
#[test]
fn a_package_set_in_two_checkouts_hits_the_cache() {
    let top = scratch("two-checkouts-pkg");
    let checkout = |side: &str| {
        let app = top.join(side).join("pkg");
        std::fs::create_dir_all(top.join(side).join(".git")).unwrap();
        std::fs::create_dir_all(app.join("app")).unwrap();
        std::fs::create_dir_all(app.join("util")).unwrap();
        std::fs::write(
            app.join("app/package.lsc"),
            "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"util\", path: \"../util\")]\n)\n",
        )
        .unwrap();
        std::fs::write(app.join("app/main.lsc"), "import util\n\nfn main[log]():\n  log(util.greet())\n")
            .unwrap();
        std::fs::write(app.join("util/package.lsc"), "Package(name: \"demo/util\", version: \"0.1.0\")\n")
            .unwrap();
        std::fs::write(app.join("util/util.lsc"), "pub fn greet() -> str:\n  \"hi\"\n").unwrap();
        let locked = output_of(Command::new(lsc_unbound()).current_dir(&app).args(["pkg", "lock", "app"]));
        assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
        app.join("app")
    };
    let (x, y) = (checkout("x"), checkout("y"));
    assert_eq!(said(&build_from(&top, &x, &top.join("x-out"))), "miss");
    assert_eq!(
        said(&build_from(&top, &y, &top.join("y-out"))),
        "hit",
        "the same package set in another checkout"
    );
    assert!(
        std::fs::read(top.join("x-out")).unwrap() == std::fs::read(top.join("y-out")).unwrap(),
        "the hit gave other bytes"
    );
}

/// `LSC_BUILD_CACHE_KEY_DUMP=<folder>` writes each build's key bytes to
/// `<folder>/<key>.key` (build_cache.lsc, `keyDump`), which hold the
/// program's own paths, so two builds' files can be diffed; unset, the
/// build writes none.
#[test]
fn the_key_dump_writes_each_builds_key_bytes() {
    let directory = scratch("key-dump");
    program(&directory);
    let dump = directory.join("dump");
    std::fs::create_dir_all(&dump).unwrap();
    let args = ["build", "main.lsc", "-o", "out"];
    let mut command = Command::new(lsc_unbound());
    command
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_BUILD_CACHE_KEY_DUMP", &dump)
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .args(args);
    assert_eq!(said(&output_of(&mut command)), "miss");
    let files: Vec<_> = std::fs::read_dir(&dump).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_str().unwrap().to_string();
    assert!(name.len() == 64 + 4 && name.ends_with(".key"), "{name}");
    let bytes = std::fs::read(&files[0]).unwrap();
    assert!(bytes.windows(8).any(|w| w == b"main.lsc"), "the key names the source");
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&files[0]).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the dump's mode");
    }
    // The same key again with the switch, as every unchanged program on a
    // lane's second run: the file is there, and the build says nothing of it.
    let mut again = Command::new(lsc_unbound());
    again
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_KEY_DUMP", &dump)
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .args(args);
    let repeated = output_of(&mut again);
    assert!(repeated.status.success(), "{}", text(&repeated.stderr));
    assert_eq!(text(&repeated.stderr), "", "the file already there was named");
    assert_eq!(std::fs::read_dir(&dump).unwrap().count(), 1);
    // Another key without the switch: nothing is written.
    let main = directory.join("main.lsc");
    let source = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{source}\n// another key\n")).unwrap();
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    assert_eq!(std::fs::read_dir(&dump).unwrap().count(), 1, "a build without the switch wrote one");
    // A folder that isn't there is a silent no-op, so the switch can be set
    // fleet-wide and only the host with the folder writes.
    let mut missing = Command::new(lsc_unbound());
    missing
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_KEY_DUMP", directory.join("no-such-folder"))
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .args(args);
    let quiet = output_of(&mut missing);
    assert!(quiet.status.success(), "{}", text(&quiet.stderr));
    assert_eq!(text(&quiet.stderr), "", "the missing folder was named");
    assert!(!directory.join("no-such-folder").exists(), "the switch made the folder");
}

#[test]
fn a_hit_gives_the_bytes_a_build_gives() {
    let directory = scratch("hit");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let first = build_with(lsc_unbound(), &directory, &args);
    assert_eq!(said(&first), "miss");
    let built = std::fs::read(directory.join("out")).unwrap();
    assert_eq!(entries(&directory).len(), 1);
    std::fs::remove_file(directory.join("out")).unwrap();
    let second = build_with(lsc_unbound(), &directory, &args);
    assert_eq!(said(&second), "hit");
    let reused = std::fs::read(directory.join("out")).unwrap();
    assert!(reused == built, "a hit gave other bytes");
    assert!(reused == uncached(lsc_unbound(), &directory, &args, "out"), "a hit gave what no build gives");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(directory.join("out")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    // Without the log, a miss and a hit print what a build prints: here,
    // nothing. The cache is emptied first, so the first build misses.
    std::fs::remove_dir_all(directory.join("cache/lsc/build")).unwrap();
    for _ in 0..2 {
        let quiet = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env_remove("LSC_BUILD_CACHE_LOG")
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_RUN_CACHE_LOG")
                .env_remove("LSC_RUN_CACHE")
                .args(["build", "main.lsc", "-o", "quiet"]),
        );
        assert!(quiet.status.success());
        assert_eq!(text(&quiet.stderr), "");
        assert_eq!(text(&quiet.stdout), "");
        assert_eq!(entries(&directory).len(), 1, "the quiet miss stored its entry");
    }
    // The cache is private: 0700, and so is the directory above it.
    let cache_mode = std::fs::metadata(directory.join("cache/lsc/build")).unwrap().permissions().mode();
    assert_eq!(cache_mode & 0o777, 0o700);
}

#[test]
fn each_input_makes_a_miss() {
    let directory = scratch("inputs");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let build = |args: &[&str]| said(&build_with(lsc_unbound(), &directory, args));
    assert_eq!(build(&args), "miss");
    assert_eq!(build(&args), "hit");
    // The root source.
    let main = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    std::fs::write(directory.join("main.lsc"), main.replace("greeting()", "greeting() + \"!\"")).unwrap();
    assert_eq!(build(&args), "miss");
    std::fs::write(directory.join("main.lsc"), &main).unwrap();
    assert_eq!(build(&args), "hit", "the first text's entry is still there");
    // An imported module.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hi\"\n").unwrap();
    assert_eq!(build(&args), "miss");
    assert!(
        std::fs::read(directory.join("out")).unwrap() == uncached(lsc_unbound(), &directory, &args, "out"),
        "a build after an edit gave stale bytes"
    );
    // A new file in a module's folder joins the module.
    std::fs::write(directory.join("util/more.lsc"), "pub fn more() -> int:\n  1\n").unwrap();
    assert_eq!(build(&args), "miss");
    std::fs::remove_file(directory.join("util/more.lsc")).unwrap();
    assert_eq!(build(&args), "hit");
    // Each flag.
    assert_eq!(build(&["build", "--dev", "main.lsc", "-o", "out"]), "miss");
    assert_eq!(build(&["build", "--memory", "128_mib", "main.lsc", "-o", "out"]), "miss");
    assert_eq!(build(&["build", "--stack", "2_mib", "main.lsc", "-o", "out"]), "miss");
    // Another target: an executable built, never run, here.
    let other_target = if cfg!(target_arch = "aarch64") { "x86_64-linux" } else { "arm64-linux" };
    assert_eq!(build(&["build", "--target", other_target, "main.lsc", "-o", "other-target"]), "miss");
    assert_eq!(build(&["build", "--target", other_target, "main.lsc", "-o", "other-target"]), "hit");
    // The output's name is no input.
    assert_eq!(build(&["build", "main.lsc", "-o", "elsewhere"]), "hit");
    // The same sources as several files, and as a directory.
    std::fs::create_dir_all(directory.join("one")).unwrap();
    std::fs::write(directory.join("one/a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    assert_eq!(build(&["build", "one", "-o", "one-out"]), "miss");
    assert_eq!(build(&["build", "one", "-o", "one-out"]), "hit");
    assert_eq!(build(&["build", "one/a.lsc", "-o", "one-out"]), "miss");
    assert_eq!(build(&["build", "one/a.lsc", "-o", "one-out"]), "hit");
}

/// The flags main added to the build path are in the key (`keyBytes`):
/// `--regalloc off` and `--tests` each make a miss, then a hit that gives
/// an uncached build's bytes, and `--regalloc on` is the default's entry.
/// `lsc build` takes neither `--lower-jobs` nor `--inline`: only lsc's
/// own form (`lsc --inline off <source> -o <out>`) does, and it has no
/// cache. So every cached build lowers in lsc's own jobs and inlines, and
/// a units hit is never checked against a miss with `--inline off`. The
/// key enters both anyway; a `lsc build` that comes to take one must
/// make this test check its miss.
#[test]
fn each_keyed_flag_makes_a_miss() {
    let directory = scratch("flags");
    program(&directory);
    std::fs::create_dir_all(directory.join("dir")).unwrap();
    std::fs::write(directory.join("dir/a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    let build = |args: &[&str]| said(&build_with(lsc_unbound(), &directory, args));
    assert_eq!(build(&["build", "main.lsc", "-o", "out"]), "miss");
    assert_eq!(build(&["build", "dir", "-o", "out"]), "miss");
    for args in [
        &["build", "--regalloc", "off", "main.lsc", "-o", "out"][..],
        &["build", "--tests", "dir", "-o", "out"][..],
    ] {
        assert_eq!(build(args), "miss", "{args:?}");
        assert_eq!(build(args), "hit", "{args:?}");
        let hit = std::fs::read(directory.join("out")).unwrap();
        assert!(hit == uncached(lsc_unbound(), &directory, args, "out"), "{args:?}: a hit gave other bytes");
    }
    assert_eq!(build(&["build", "--regalloc", "on", "main.lsc", "-o", "out"]), "hit");
    assert_eq!(build(&["build", "dir", "-o", "out"]), "hit");
    let stored = entries(&directory);
    for flag in [&["--lower-jobs", "1"][..], &["--inline", "off"][..]] {
        let args = [&["build"][..], flag, &["main.lsc", "-o", "out"][..]].concat();
        let output = build_with(lsc_unbound(), &directory, &args);
        assert!(
            !output.status.success(),
            "`lsc build` took {flag:?}: check here that it makes a miss and a hit an uncached build's bytes"
        );
    }
    assert_eq!(entries(&directory), stored);
}

/// Each `--grant` is in the key (build_cache.lsc, `keyBytes`):
/// builds with no grant, with grants, with other grants
/// and with a whole grant each make a miss and an entry of their own, and
/// each hit gives the bytes that set's own build without the cache gives.
/// So a granted build never takes an ungranted one's executable, whose
/// `main` holds `fs.read` whole, nor one built for other grants. Each
/// hit's program then runs and reads what its own grants let it: `in/a.txt`
/// under `./in` or whole, and nothing under `./other`.
#[test]
fn each_set_of_grants_makes_an_entry_of_its_own() {
    let directory = scratch("grants");
    std::fs::write(
        directory.join("main.lsc"),
        "fn main[fs.read, log]() -> null | IoError:\n  read <= fs.readTextStrict(\"in/a.txt\")\n  log(read!)\n  null\n",
    )
    .unwrap();
    std::fs::create_dir_all(directory.join("in")).unwrap();
    std::fs::create_dir_all(directory.join("other")).unwrap();
    std::fs::write(directory.join("in/a.txt"), "inside").unwrap();
    let build = |args: &[&str]| said(&build_with(lsc_unbound(), &directory, args));
    // Whether each set's program reads `in/a.txt`.
    let sets: [(&[&str], bool); 4] = [
        (&[], true),
        (&["--grant", "fs.read.under=./in", "--grant", "log"], true),
        (&["--grant", "fs.read.under=./other", "--grant", "log"], false),
        (&["--grant", "fs.read", "--grant", "log"], true),
    ];
    let words = |grants: &[&'static str]| [&["build"][..], grants, &["main.lsc", "-o", "out"][..]].concat();
    for (stored, (grants, reads)) in sets.iter().enumerate() {
        let args = words(grants);
        assert_eq!(build(&args), "miss", "{args:?}");
        assert_eq!(entries(&directory).len(), stored + 1, "{args:?}: no entry of its own");
        assert_eq!(build(&args), "hit", "{args:?}");
        let hit = std::fs::read(directory.join("out")).unwrap();
        assert!(hit == uncached(lsc_unbound(), &directory, &args, "out"), "{args:?}: a hit gave other bytes");
        let ran = Command::new(directory.join("out")).current_dir(&directory).checked_output();
        let printed = String::from_utf8_lossy(&ran.stdout).to_string();
        let shown = format!("{:?}: {}{}", ran.status, printed, String::from_utf8_lossy(&ran.stderr));
        if *reads {
            assert!(ran.status.success() && printed == "inside\n", "{args:?} should read in/a.txt: {shown}");
        } else {
            assert!(
                !ran.status.success() && !printed.contains("inside"),
                "{args:?} read past its grant: {shown}"
            );
        }
    }
    // Every set's entry is still there, the one with no grant among them.
    for (grants, _) in sets {
        let args = words(grants);
        assert_eq!(build(&args), "hit", "{args:?}");
    }
    assert_eq!(entries(&directory).len(), sets.len());
}

/// lsc at `bin/lsc` under a home of its own, with a copy of runtime/
/// (compiler/lsc/home.lsc): its runtime units can change without
/// touching this checkout's.
fn own_home(directory: &Path) -> PathBuf {
    let home = directory.join("home");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::create_dir_all(home.join("runtime")).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for part in ["lib", "docs"] {
        std::os::unix::fs::symlink(std::fs::canonicalize(root.join(part)).unwrap(), home.join(part)).unwrap();
    }
    // compiler/lsc/carried/'s LightScript files, the hidden modules lsc
    // carries, copied.
    let carried = home.join("compiler/lsc/carried");
    std::fs::create_dir_all(&carried).unwrap();
    for entry in std::fs::read_dir(root.join("compiler/lsc/carried")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() && path.extension().is_some_and(|e| e == "lsc") {
            std::fs::copy(&path, carried.join(path.file_name().unwrap())).unwrap();
        }
    }
    for entry in std::fs::read_dir(root.join("runtime")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, home.join("runtime").join(path.file_name().unwrap())).unwrap();
        }
    }
    let compiler = home.join("bin/lsc");
    std::fs::copy(lsc_unbound(), &compiler).unwrap();
    compiler
}

#[test]
fn lsc_own_files_make_a_miss() {
    let directory = scratch("own-files");
    program(&directory);
    let compiler = own_home(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let build = |compiler: &Path| said(&build_with(compiler, &directory, &args));
    assert_eq!(build(&compiler), "miss");
    assert_eq!(build(&compiler), "hit");
    // A runtime unit file, rewritten with the same text: a new time.
    let strings = compiler.parent().unwrap().parent().unwrap().join("runtime/strings.lsc");
    let same = std::fs::read(&strings).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&strings, &same).unwrap();
    assert_eq!(build(&compiler), "miss");
    assert_eq!(build(&compiler), "hit");
    // A hidden module lsc carries (compiler/lsc/carried/), rewritten with
    // the same text.
    let hidden = compiler.parent().unwrap().parent().unwrap().join("compiler/lsc/carried/hash.lsc");
    let same = std::fs::read(&hidden).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&hidden, &same).unwrap();
    assert_eq!(build(&compiler), "miss");
    assert_eq!(build(&compiler), "hit");
    // lsc rebuilt in its place: the same path, file and size, a new time.
    // (Its time is set, not its bytes written: a write can meet ETXTBSY.)
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::File::open(&compiler).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
    assert_eq!(build(&compiler), "miss");
    assert_eq!(build(&compiler), "hit");
    // Another lsc executable, even one with the same bytes.
    let other = compiler.with_file_name("lsc2-other");
    std::fs::copy(&compiler, &other).unwrap();
    assert_eq!(build(&other), "miss");
    assert_eq!(build(&other), "hit");
    assert_eq!(build(&compiler), "hit");
}

/// An lsc stage renamed over while it builds (held at its exec, so the
/// rename comes before its first line): `args.executable()` gives its
/// path, the new file's now, so without `ownIdentity`'s check
/// (home.lsc, `ownFileReplaced`) it would key and store its build under
/// the new file's identity, and the new file's first build would hit an
/// entry another compiler made. With it, the replaced one says
/// `cache off` and stores nothing, and the new file misses, then hits.
#[cfg(target_os = "linux")]
#[test]
fn a_stage_renamed_over_while_it_builds_uses_no_cache() {
    let directory = scratch("renamed-over");
    program(&directory);
    let compiler = own_home(&directory);
    // A copy is a file of its own, as the next build of a stage is.
    let next = compiler.with_file_name("lsc-next");
    std::fs::copy(&compiler, &next).unwrap();
    let args = ["build", "main.lsc", "-o", "out"];
    let mut command = Command::new(&compiler);
    command
        .current_dir(&directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
        .args(args);
    let Some(replaced) = stopped_at_exec::held(&mut command, |pid| {
        std::fs::rename(&next, &compiler).unwrap();
        assert!(stopped_at_exec::named_deleted(pid), "the stage's file was not replaced");
    }) else {
        return;
    };
    assert_eq!(said(&replaced), "off", "the replaced stage: {}", text(&replaced.stderr));
    assert!(entries(&directory).is_empty(), "the replaced stage stored an entry: {:?}", entries(&directory));
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello\n", "the replaced stage's program");
    let build = |compiler: &Path| said(&build_with(compiler, &directory, &args));
    assert_eq!(build(&compiler), "miss");
    assert_eq!(build(&compiler), "hit");
}

/// A damage done to an entry, and its name.
type Damage<'a> = (&'static str, Box<dyn Fn() + 'a>);

#[test]
fn a_damaged_entry_is_a_miss() {
    let directory = scratch("damaged");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let build = || said(&build_copied(lsc_unbound(), &directory, &args));
    assert_eq!(build(), "miss");
    let fresh = std::fs::read(directory.join("out")).unwrap();
    let entry = entries(&directory).pop().unwrap();
    let meta = entry.with_extension("meta");
    // Each damage, then a build that misses, stores the entry again, and
    // writes the bytes a build gives.
    let damages: Vec<Damage<'_>> = vec![
        (
            "a truncated executable",
            Box::new(|| {
                // Cut in place, on the same inode, so only the size and the
                // time in the meta file's identity line show it. A build
                // never runs this executable, so it can be cut in place;
                // the run cache's tests, which cut a program that has just
                // run, do it by a rename (tests/compiler_lsc_run.rs).
                let inode = std::fs::metadata(&entry).unwrap().ino();
                let bytes = std::fs::read(&entry).unwrap();
                std::fs::write(&entry, &bytes[..bytes.len() / 2]).unwrap();
                assert_eq!(std::fs::metadata(&entry).unwrap().ino(), inode, "the cut keeps the inode");
            }),
        ),
        ("a missing meta file", Box::new(|| std::fs::remove_file(&meta).unwrap())),
        ("a garbage meta file", Box::new(|| std::fs::write(&meta, b"\xff\xfe garbage").unwrap())),
        (
            "another cache's meta file",
            Box::new(|| {
                let kept = std::fs::read_to_string(&meta).unwrap();
                std::fs::write(&meta, kept.replacen("lsc2-build-cache 1", "lsc2-run-cache 2", 1)).unwrap();
            }),
        ),
        (
            "an executable replaced by a link",
            Box::new(|| {
                let aside = entry.with_extension("aside");
                std::fs::rename(&entry, &aside).unwrap();
                std::os::unix::fs::symlink(&aside, &entry).unwrap();
            }),
        ),
        (
            "an executable that is a directory",
            Box::new(|| {
                std::fs::remove_file(&entry).unwrap();
                std::fs::create_dir(&entry).unwrap();
            }),
        ),
    ];
    for (what, damage) in damages {
        assert_eq!(build(), "hit", "before {what}");
        damage();
        let output = build_with(lsc_unbound(), &directory, &args);
        let err = text(&output.stderr);
        assert!(output.status.success(), "{what}: {err}");
        assert_eq!(said(&output), "miss", "{what}");
        assert!(std::fs::read(directory.join("out")).unwrap() == fresh, "{what}: other bytes");
        if entry.is_dir() {
            // A directory under the key's name is not replaced; the build
            // still succeeds without storing.
            std::fs::remove_dir(&entry).unwrap();
            assert_eq!(build(), "miss", "{what}: stored again");
        }
    }
    assert_eq!(build(), "hit");
}

#[test]
fn a_hit_prints_the_entry_warnings() {
    let directory = scratch("warnings");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    let entry = entries(&directory).pop().unwrap();
    let meta = entry.with_extension("meta");
    let kept = std::fs::read_to_string(&meta).unwrap();
    assert!(kept.starts_with("lsc2-build-cache 1\n"), "{kept}");
    // Two warnings, as a build that warns stores them.
    let warned = format!("{kept}main.lsc:3:1: warning: first\u{0}main.lsc:4:1: warning: second\u{0}");
    std::fs::write(&meta, warned).unwrap();
    let quiet = output_of(
        Command::new(lsc_unbound())
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env_remove("LSC_BUILD_CACHE_LOG")
            .env_remove("LSC_BUILD_CACHE")
            .args(args),
    );
    assert!(quiet.status.success(), "{}", text(&quiet.stderr));
    assert_eq!(text(&quiet.stderr), "main.lsc:3:1: warning: first\nmain.lsc:4:1: warning: second\n");
}

/// A build that warns stores its warnings, and a hit prints them as that
/// build printed them (lsc build's warnings).
#[test]
fn a_hit_prints_the_warnings_its_build_printed() {
    let directory = scratch("warns");
    std::fs::write(
        directory.join("main.lsc"),
        "fn read_value() -> int:\n  someValue = 3.bitAnd(1)\n  someValue\n\nfn main[log]():\n  log(f'${read_value()}')\n",
    )
    .unwrap();
    let quiet = |out: &str| {
        output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env_remove("LSC_BUILD_CACHE_LOG")
                .env_remove("LSC_BUILD_CACHE")
                .args(["build", "main.lsc", "-o", out]),
        )
    };
    let missed = quiet("out1");
    assert!(missed.status.success(), "{}", text(&missed.stderr));
    assert!(text(&missed.stderr).contains(": warning: "), "{}", text(&missed.stderr));
    assert_eq!(entries(&directory).len(), 1);
    // The same file name in another folder: a macOS program's signature
    // names its file, as Apple's linker's does.
    std::fs::create_dir_all(directory.join("again")).unwrap();
    let kept = quiet("again/out1");
    assert!(kept.status.success(), "{}", text(&kept.stderr));
    assert_eq!(text(&kept.stderr), text(&missed.stderr));
    assert!(
        std::fs::read(directory.join("out1")).unwrap()
            == std::fs::read(directory.join("again/out1")).unwrap()
    );
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "out3"])), "hit");
}

/// A hit refuses to write over a file its build read, as a miss does:
/// an imported module's file, or a hard link to the one source.
#[test]
fn a_hit_never_writes_over_a_source() {
    let directory = scratch("over");
    let main = "import util\n\nfn main[log]():\n  log(f'${util.one()}')\n";
    let util = "pub fn one() -> int:\n  1\n";
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::write(directory.join("util/u.lsc"), util).unwrap();
    let alone = "fn main[log]():\n  log(\"a\")\n";
    std::fs::write(directory.join("a.lsc"), alone).unwrap();
    std::fs::hard_link(directory.join("a.lsc"), directory.join("hard")).unwrap();
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "out"])), "miss");
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "a.lsc", "-o", "a-out"])), "miss");
    for args in [&["build", "main.lsc", "-o", "util/u.lsc"][..], &["build", "a.lsc", "-o", "hard"][..]] {
        let got = build_with(lsc_unbound(), &directory, args);
        let err = text(&got.stderr);
        assert_eq!(got.status.code(), Some(1), "{args:?}: {err}");
        assert!(err.lines().any(|line| line == "lsc build: cache hit"), "{args:?}: {err}");
        assert!(err.ends_with(" would overwrite it; pass `-o <out>`\n"), "{args:?}: {err}");
    }
    assert_eq!(std::fs::read_to_string(directory.join("util/u.lsc")).unwrap(), util);
    assert_eq!(std::fs::read_to_string(directory.join("a.lsc")).unwrap(), alone);
}

#[test]
fn off_writes_no_cache() {
    let directory = scratch("off");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    uncached(lsc_unbound(), &directory, &args, "out");
    uncached(lsc_unbound(), &directory, &args, "out");
    assert!(!directory.join("cache").exists(), "LSC_BUILD_CACHE=off wrote a cache");
    // Under lsc's own tests (CARGO_PKG_NAME=lsc), with no XDG_CACHE_HOME,
    // there is no cache, not even in $HOME.
    let home = directory.join("home");
    std::fs::create_dir_all(&home).unwrap();
    for _ in 0..2 {
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("CARGO_PKG_NAME", "lsc")
                .env("HOME", &home)
                .env_remove("XDG_CACHE_HOME")
                .env_remove("LSC_BUILD_CACHE")
                .env("LSC_BUILD_CACHE_LOG", "1")
                .args(args),
        );
        assert_eq!(said(&output), "off");
    }
    assert!(!home.join(".cache").exists(), "a test filled $HOME/.cache");
    // A cache directory that is not this user's private one is not used,
    // and the build goes on.
    let cache = directory.join("linked-cache");
    std::fs::create_dir_all(cache.join("elsewhere")).unwrap();
    std::fs::create_dir_all(cache.join("lsc")).unwrap();
    std::os::unix::fs::symlink(cache.join("elsewhere"), cache.join("lsc/build")).unwrap();
    let output = output_of(
        Command::new(lsc_unbound())
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .args(args),
    );
    let err = text(&output.stderr);
    assert!(output.status.success(), "{err}");
    assert!(err.contains("lsc build: not used: "), "{err}");
    assert_eq!(std::fs::read_dir(cache.join("elsewhere")).unwrap().count(), 0);
}

#[test]
fn the_cache_keeps_to_its_size() {
    let directory = scratch("prune");
    program(&directory);
    let run = |args: &[&str], limit: &str| {
        output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env("LSC_BUILD_CACHE_MAX_BYTES", limit)
                // Every entry here is fresh, so the prune's renew-window
                // keep would hold them all: this test is of the size limit.
                .env("LSC_CACHE_RENEW_AFTER", "0")
                .env_remove("LSC_BUILD_CACHE")
                .args(args),
        )
    };
    let build = |args: &[&str], limit: &str| said(&run(args, limit));
    assert_eq!(build(&["build", "main.lsc", "-o", "out"], "1000000000"), "miss");
    assert_eq!(build(&["build", "--dev", "main.lsc", "-o", "out"], "1000000000"), "miss");
    assert_eq!(entries(&directory).len(), 2);
    assert_eq!(unit_entries(&directory).len(), 1, "a dev build asks the same of the units");
    // A limit of one byte keeps only the entries the build just used: the
    // executable it stored, and the units entry it stored, with other
    // budgets.
    let small = ["build", "--memory", "128_mib", "main.lsc", "-o", "out"];
    assert_eq!(both_said(&run(&small, "1")), ("miss", "miss"));
    assert_eq!(entries(&directory).len(), 1);
    assert_eq!(unit_entries(&directory).len(), 1, "the units entry the build stored was pruned");
    assert_eq!(build(&small, "1"), "hit");
    // So the next edit build reuses the units' ops, and keeps them again.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hullo\"\n").unwrap();
    assert_eq!(both_said(&run(&small, "1")), ("miss", "hit"));
    assert!(
        std::fs::read(directory.join("out")).unwrap() == uncached(lsc_unbound(), &directory, &small, "out"),
        "a units hit under the limit gave other bytes"
    );
    assert_eq!(entries(&directory).len(), 1);
    assert_eq!(unit_entries(&directory).len(), 1, "the units entry the build read was pruned");
}

/// The renew window's keep, through a build's own prune (build_cache.lsc,
/// the store's `cachePrune` with `cacheRenewKeptNs()`): with the switch
/// unset, a build under a one-byte limit keeps the entries the builds
/// just before it stored, as they were stored inside twice the window. Without
/// the keep at that prune it removes them, as `the_cache_keeps_to_its_size`
/// does with the window off.
#[test]
fn the_prune_keeps_what_the_renew_window_holds() {
    let directory = scratch("prune-window");
    program(&directory);
    let run = |args: &[&str], limit: &str| {
        output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env("LSC_BUILD_CACHE_MAX_BYTES", limit)
                .env_remove("LSC_CACHE_RENEW_AFTER")
                .env_remove("LSC_BUILD_CACHE")
                .args(args),
        )
    };
    assert_eq!(said(&run(&["build", "main.lsc", "-o", "out"], "1000000000")), "miss");
    assert_eq!(said(&run(&["build", "--dev", "main.lsc", "-o", "out"], "1000000000")), "miss");
    assert_eq!(entries(&directory).len(), 2);
    let small = ["build", "--memory", "128_mib", "main.lsc", "-o", "out"];
    assert_eq!(both_said(&run(&small, "1")), ("miss", "miss"));
    assert_eq!(entries(&directory).len(), 3, "the prune removed an entry used inside the renew window");
}

/// A renewal of an entry's time that a killed process left
/// (`.build-renew-<key>`, cache.lsc `cacheHit`) stops that entry's time
/// from being renewed while it is there. A store's prune removes one a
/// minute old, not a day old, and leaves one just begun.
/// A store walks the cache only when a walk is due (cache.lsc,
/// `cachePruneDue`), so the test makes one due: a ledger whose last walk
/// is long past, as 10 minutes after one.
#[test]
fn a_store_removes_a_killed_renewal() {
    let directory = scratch("renew");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(said(&build_renewing(lsc_unbound(), &directory, &args)), "miss");
    let entry = entries(&directory).pop().unwrap();
    let meta = entry.with_extension("meta");
    let cache = entry.parent().unwrap().to_path_buf();
    let key = entry.file_name().unwrap().to_str().unwrap().to_string();
    let killed = cache.join(format!(".build-renew-{key}"));
    let begun = cache.join(format!(".build-renew-{}", "0".repeat(64)));
    std::fs::write(&killed, "").unwrap();
    let ago = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    let set_time = |path: &Path| {
        std::fs::File::options().write(true).open(path).unwrap().set_modified(ago).unwrap();
    };
    set_time(&killed);
    set_time(&meta);
    let renewed =
        || std::fs::metadata(&meta).unwrap().modified().unwrap() > ago + std::time::Duration::from_secs(60);
    assert_eq!(said(&build_renewing(lsc_unbound(), &directory, &args)), "hit");
    assert!(!renewed(), "a hit renewed the entry beside another's renewal");
    // One begun just now, as the store runs, stays.
    std::fs::write(&begun, "").unwrap();
    std::fs::write(cache.join(".prune-ledger"), "walked 1\n").unwrap();
    assert_eq!(
        said(&build_renewing(lsc_unbound(), &directory, &["build", "--dev", "main.lsc", "-o", "dev"])),
        "miss"
    );
    assert!(!killed.exists(), "the store's prune left a renewal two minutes old");
    assert!(begun.exists(), "the store's prune removed a renewal just begun");
    assert_eq!(said(&build_renewing(lsc_unbound(), &directory, &args)), "hit");
    assert!(renewed(), "a hit did not renew the entry's time");
}

/// A store walks the build cache only when a walk is due (cache.lsc,
/// `cachePruneDue`): the first store, which finds no ledger, walks and starts
/// `.prune-ledger` with a `walked` line; a store within the slack (a sixteenth
/// of the default 1 GiB) adds one line of the bytes it wrote, the executable,
/// its meta file and the entries it stored as it built (build_cache.lsc,
/// `build_started_ns`), and walks nothing, so a stale
/// `.build-renew-` file stays; a store that finds the ledger past its slack
/// walks, removes it and starts the ledger afresh. On
/// our CI's main lanes a walk of a warm build cache cost each store seconds.
#[test]
fn a_store_walks_the_cache_only_when_due() {
    let directory = scratch("due");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    let cache = directory.join("cache/lsc/build");
    let ledger = cache.join(".prune-ledger");
    let lines =
        || -> Vec<String> { std::fs::read_to_string(&ledger).unwrap().lines().map(str::to_string).collect() };
    let first = lines();
    assert_eq!(first.len(), 1, "the first store's ledger: {first:?}");
    assert!(first[0].starts_with("walked "), "the first store did not walk: {first:?}");
    let stale = cache.join(format!(".build-renew-{}", "1".repeat(64)));
    std::fs::write(&stale, "").unwrap();
    let ago = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    std::fs::File::options().write(true).open(&stale).unwrap().set_modified(ago).unwrap();
    let edit = |n: u32| {
        std::fs::write(
            directory.join("main.lsc"),
            format!("import util\n\nfn main[log]():\n  log(util.greeting() + \"{n}\")\n"),
        )
        .unwrap();
    };
    // Each key file and meta file the second build writes from here on is
    // one of its stores, which its ledger line must count: the entries it
    // stored as it built (`build_started_ns`), not only its executable.
    let before = std::time::SystemTime::now();
    edit(1);
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    let second = lines();
    assert_eq!(second.len(), 2, "a store within the slack: {second:?}");
    assert_eq!(second[0], first[0], "a store within the slack walked: {second:?}");
    let stored: u64 = second[1].parse().unwrap();
    // The newest executable and its meta file, and every other key or meta
    // file the build wrote: those it stored as it went.
    let executable = entries(&directory)
        .into_iter()
        .max_by_key(|e| std::fs::metadata(e).unwrap().modified().unwrap())
        .unwrap();
    let executable_bytes = std::fs::metadata(&executable).unwrap().len()
        + std::fs::metadata(executable.with_extension("meta")).unwrap().len();
    let written = written_since(&cache, before);
    let during = written - executable_bytes;
    assert!(during > 0, "the edited build stored nothing as it built: {written} bytes written in all");
    assert!(
        stored >= written,
        "the ledger's line {stored} leaves out what the build wrote: {written} bytes, {during} as it built"
    );
    assert!(stale.exists(), "a store within the slack removed a stale renewal, so it walked");
    let mut past = std::fs::read_to_string(&ledger).unwrap();
    past.push_str("2000000000\n");
    std::fs::write(&ledger, past).unwrap();
    edit(2);
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    assert!(!stale.exists(), "a store past the slack did not walk");
    let third = lines();
    assert_eq!(third.len(), 1, "a walk did not start the ledger afresh: {third:?}");
    assert!(third[0].starts_with("walked ") && third[0] != first[0], "{third:?}");
}

/// The bytes of the key files (64 hex digits) and their meta files in the
/// build cache `cache` written at or after `since`.
fn written_since(cache: &Path, since: std::time::SystemTime) -> u64 {
    std::fs::read_dir(cache)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            let key = name.strip_suffix(".meta").unwrap_or(name);
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(|path| std::fs::metadata(path).unwrap())
        .filter(|meta| meta.is_file() && meta.modified().unwrap() >= since)
        .map(|meta| meta.len())
        .sum()
}

/// `lsc check`'s store walks the build cache only when due, as a build's
/// does (check_cache.lsc, `checkCommandDone`): the first
/// check that stores walks and starts the ledger; a check of an edit
/// within the slack adds a line of the bytes it stored and leaves a stale
/// `.build-renew-` file, so it walked nothing. Every CI main job runs
/// checks that store.
#[test]
fn a_check_store_walks_the_cache_only_when_due() {
    let directory = scratch("check-due");
    program(&directory);
    let checked = build_with(lsc_unbound(), &directory, &["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let cache = directory.join("cache/lsc/build");
    let ledger = cache.join(".prune-ledger");
    let lines =
        || -> Vec<String> { std::fs::read_to_string(&ledger).unwrap().lines().map(str::to_string).collect() };
    let first = lines();
    assert!(first.len() == 1 && first[0].starts_with("walked "), "the first check's ledger: {first:?}");
    let stale = cache.join(format!(".build-renew-{}", "2".repeat(64)));
    std::fs::write(&stale, "").unwrap();
    let ago = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    std::fs::File::options().write(true).open(&stale).unwrap().set_modified(ago).unwrap();
    std::fs::write(
        directory.join("main.lsc"),
        "import util\n\nfn main[log]():\n  log(util.greeting() + \"!\")\n",
    )
    .unwrap();
    // Each key and meta file the check writes from here on is one of its
    // stores, which its line must count, so a start taken after the check
    // (`check_started_ns`) fails here.
    let before = std::time::SystemTime::now();
    let again = build_with(lsc_unbound(), &directory, &["check", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    let second = lines();
    assert_eq!(second.len(), 2, "a check's store within the slack: {second:?}");
    let stored: u64 = second[1].parse().unwrap();
    let written = written_since(&cache, before);
    assert!(written > 0, "the edited check stored nothing");
    assert!(stored >= written, "the check's line {stored} leaves out what it wrote: {written} bytes");
    assert!(stale.exists(), "a check's store within the slack walked");
}

/// `lsc run`'s two build keys are dumped too (run.lsc, `builtEntry` and
/// `ranEntry`; build_cache.lsc, `keyDump`): a run that looks up a build's
/// entry writes the key it looks it up by, the build's own key where their
/// flags agree; and a build that compares its key with a run's writes the
/// run's, which `--regalloc off` keys apart from the build's (`runBuildFlags`
/// keys no `--regalloc off`), so two files. A `--dev` run, which keys apart
/// from the prod build and misses, still writes its key.
#[test]
fn the_key_dump_writes_lsc_runs_build_keys() {
    let directory = scratch("key-dump-run");
    program(&directory);
    let dumped = |name: &str, args: &[&str]| -> Vec<String> {
        let dump = directory.join(name);
        std::fs::create_dir_all(&dump).unwrap();
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&directory)
            .stdin(std::process::Stdio::null())
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_KEY_DUMP", &dump)
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .args(args);
        let output = output_of(&mut command);
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
        let mut names: Vec<String> = std::fs::read_dir(&dump)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    };
    // `builtEntry`: a build's entry there, then a run looks it up.
    let built = dumped("dump-build", &["build", "main.lsc", "-o", "out"]);
    assert_eq!(built.len(), 1, "{built:?}");
    let looked = dumped("dump-run", &["run", "main.lsc"]);
    assert!(
        looked.contains(&built[0]),
        "the run looked the build's entry up by another key: {looked:?} vs {built:?}"
    );
    // `ranEntry`: the run cache is there now; a build keyed apart writes its
    // own key and the run's.
    let apart = dumped("dump-apart", &["build", "--regalloc", "off", "main.lsc", "-o", "out2"]);
    assert_eq!(apart.len(), 2, "the run's key was not dumped: {apart:?}");
    assert!(apart.contains(&built[0]), "the run's key is the plain build's: {apart:?} vs {built:?}");
    // `builtEntry` on a miss, the case the dump is for: a `--dev` run keys
    // apart from the prod build, finds no entry, and still writes its key.
    let dev = dumped("dump-dev", &["run", "--dev", "main.lsc"]);
    assert_eq!(dev.len(), 1, "a run that missed wrote no key: {dev:?}");
    assert!(!dev.contains(&built[0]), "the --dev run keyed like the prod build: {dev:?}");
}

/// A build that copies the entry `lsc run` kept (build_cache.lsc, the run
/// cache's hit) adds that entry's bytes to the ledger rather than walk.
#[test]
fn a_copy_of_a_run_entry_adds_its_bytes_to_the_ledger() {
    let directory = scratch("copy-due");
    program(&directory);
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "out"])), "miss");
    let ledger = directory.join("cache/lsc/build/.prune-ledger");
    let lines =
        || -> Vec<String> { std::fs::read_to_string(&ledger).unwrap().lines().map(str::to_string).collect() };
    assert_eq!(lines().len(), 1, "{:?}", lines());
    std::fs::write(
        directory.join("main.lsc"),
        "import util\n\nfn main[log]():\n  log(util.greeting() + \"?\")\n",
    )
    .unwrap();
    let ran = build_with(lsc_unbound(), &directory, &["run", "main.lsc"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "out"])), "hit");
    let after = lines();
    assert_eq!(after.len(), 2, "the copy's store: {after:?}");
    assert!(after[1].parse::<u64>().unwrap() > 0, "the copy's line counts nothing: {after:?}");
}

/// The loading of named files, built from the cache: a named file that a module holds
/// folds into that module (`main.lsc lib/helper.lsc`), and several sources
/// whose root folder is not their common folder but the one whose deps.lsc
/// folds the others (`app/main.lsc lib/lib.lsc`, with `app/deps.lsc`
/// naming `../lib`). Each hit gives an uncached build's bytes, an edit of
/// the folded file is a miss, and the read-overrides list is read from the
/// root folder the loader settled on, app/.
#[test]
fn loaded_sources_hit_as_they_build() {
    let directory = scratch("loaded");
    let write = |path: &str, text: &str| {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write("fold/main.lsc", "import lib\n\nfn main[log]():\n  log(f'${lib.seven()}')\n");
    write("fold/lib/helper.lsc", "pub fn seven() -> int:\n  7\n");
    write("root/app/main.lsc", "import util\n\nfn main[log]():\n  log(util.word())\n");
    write("root/app/deps.lsc", "[Dep(name: \"util\", path: \"../lib\")]\n");
    write("root/lib/lib.lsc", "pub fn word() -> str:\n  \"w\"\n");
    let fold = ["build", "main.lsc", "lib/helper.lsc", "-o", "out"];
    let root = ["build", "app/main.lsc", "lib/lib.lsc", "-o", "out"];
    for (dir, args, folded, printed) in
        [("fold", &fold, "lib/helper.lsc", "7\n"), ("root", &root, "lib/lib.lsc", "w\n")]
    {
        let at = directory.join(dir);
        let build = || said(&build_with(lsc_unbound(), &at, args));
        assert_eq!(build(), "miss", "{dir}");
        assert_eq!(build(), "hit", "{dir}");
        let hit = std::fs::read(at.join("out")).unwrap();
        assert!(hit == uncached(lsc_unbound(), &at, args, "out"), "{dir}: a hit gave other bytes");
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            let ran = output_of(&mut Command::new(at.join("out")));
            assert!(ran.status.success(), "{dir}: {}", text(&ran.stderr));
            assert_eq!(text(&ran.stdout), printed, "{dir}");
        }
        let kept = std::fs::read_to_string(at.join(folded)).unwrap();
        std::fs::write(at.join(folded), format!("{kept}\n// an edit\n")).unwrap();
        assert_eq!(build(), "miss", "{dir}: an edit of {folded}");
        assert_eq!(build(), "hit", "{dir}");
        let hit = std::fs::read(at.join("out")).unwrap();
        assert!(
            hit == uncached(lsc_unbound(), &at, args, "out"),
            "{dir}: a hit after an edit gave other bytes"
        );
    }
    let at = directory.join("root");
    std::fs::create_dir_all(at.join("app/catalog-read-overrides.toml")).unwrap();
    let (code, _, err) = same_with_and_without(&at, &root);
    assert_eq!(code, Some(1), "app/'s read-overrides list was not read: {err}");
}

/// How many of its modules, the root aside, the loader parsed for a
/// build, and of how many (build_cache.lsc, the import memo's log line):
/// the last load's, where a build loaded again without the memo.
fn parsed_of(output: &Output) -> (usize, usize) {
    let err = text(&output.stderr);
    for line in err.lines().rev() {
        if let Some(rest) = line.strip_prefix("lsc build: loader parsed ") {
            let words: Vec<&str> = rest.split(' ').collect();
            return (words[0].parse().unwrap(), words[2].parse().unwrap());
        }
    }
    panic!("no loader line: {err}")
}

/// The import memo (modules.lsc, `ImportsMemo`): a no-op build parses no
/// module only to read its imports, as a build of a large app did with all 44
/// (Nov 12), and the memo never hides an import an
/// edit adds or drops: each such build gives what a build without the
/// cache gives, and parses only the modules whose text changed. A damaged
/// memo is passed over.
#[test]
fn a_no_op_parses_no_module() {
    let directory = scratch("memo");
    let write = |path: &str, text: &str| {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write("main.lsc", "import a\nimport b\n\nfn main[log]():\n  log(a.word() + b.word())\n");
    write("a/a.lsc", "import c\n\npub fn word() -> str:\n  \"a\" + c.word()\n");
    write("b/b.lsc", "pub fn word() -> str:\n  \"b\"\n");
    write("b/more.lsc", "pub fn more() -> int:\n  2\n");
    write("c/c.lsc", "pub fn word() -> str:\n  \"c\"\n");
    let args = ["build", "main.lsc", "-o", "out"];
    let build = || build_with(lsc_unbound(), &directory, &args);
    let check = |output: &Output, word: &str, parsed: usize, what: &str| -> usize {
        assert_eq!(said(output), word, "{what}");
        let (got, of) = parsed_of(output);
        assert_eq!(got, parsed, "{what}: parsed {got} of {of}");
        assert!(
            std::fs::read(directory.join("out")).unwrap()
                == uncached(lsc_unbound(), &directory, &args, "out"),
            "{what}: the build gave other bytes"
        );
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            let ran = output_of(&mut Command::new(directory.join("out")));
            assert!(ran.status.success(), "{what}: {}", text(&ran.stderr));
        }
        of
    };
    let first = build();
    let (all, _) = parsed_of(&first);
    let modules = check(&first, "miss", all, "the first build");
    assert!(modules >= 3, "a, b and c: {modules}");
    assert_eq!(all, modules, "the first build parses each module");
    check(&build(), "hit", 0, "a no-op");
    // An edit that keeps the imports parses only its module.
    write("b/b.lsc", "pub fn word() -> str:\n  \"B\"\n");
    check(&build(), "miss", 1, "an edit of b");
    check(&build(), "hit", 0, "a no-op after the edit");
    // An import the edit adds is seen: c now imports a new module, d.
    write("d/d.lsc", "pub fn word() -> str:\n  \"d\"\n");
    write("c/c.lsc", "import d\n\npub fn word() -> str:\n  \"c\" + d.word()\n");
    let added = build();
    assert_eq!(check(&added, "miss", 2, "c imports d"), modules + 1);
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let ran = output_of(&mut Command::new(directory.join("out")));
        assert_eq!(text(&ran.stdout), "acdB\n");
    }
    // And one it drops: d is no module of the program any more.
    write("c/c.lsc", "pub fn word() -> str:\n  \"c\"\n");
    let dropped = build();
    assert_eq!(said(&dropped), "hit", "c's first text, whose entry is kept");
    assert_eq!(parsed_of(&dropped), (0, modules), "c's first text is in the memo");
    // A memo that is not one the loader writes is passed over.
    let memo = directory.join("cache/lsc/build/imports-memo-2");
    assert!(memo.exists(), "no memo");
    let kept = std::fs::read_to_string(&memo).unwrap();
    std::fs::write(&memo, "not a memo\n\t\nzz\t1,2,a\n").unwrap();
    check(&build(), "hit", modules, "a damaged memo");
    check(&build(), "hit", 0, "the memo written again");
    // A line cut short, even right after its key, is passed over: a's line, which names c, cut after the tab.
    let a_line =
        kept.lines().find(|line| line.split('\t').nth(1).is_some_and(|i| i.ends_with(",c"))).unwrap();
    let key = a_line.split('\t').next().unwrap();
    std::fs::write(&memo, format!("{key}\t")).unwrap();
    check(&build(), "hit", modules, "a's line cut short");
    // A whole, sealed line that names other imports than a's text (none,
    // where a imports c) leaves out c: the load misses, its parse of a
    // does not match, and the build goes again without the memo, which
    // gives the stored executable.
    let body = format!("{key}\t");
    let forged = format!("{body}\t{}\n", sha256::hex(&sha256::digest(body.as_bytes())));
    std::fs::write(&memo, &forged).unwrap();
    let again = build();
    assert!(
        text(&again.stderr)
            .contains("lsc build: the load with the import memo failed: building again without it"),
        "{}",
        text(&again.stderr)
    );
    check(&again, "hit", modules, "a's forged line");
    check(&build(), "hit", 0, "the memo written again over the forged line");
    // A module that does not parse, beside modules the memo knows, fails
    // the build with the error a build without the cache gives, once
    // (once it went round again for ever), with a warm memo and again.
    let b = std::fs::read_to_string(directory.join("b/b.lsc")).unwrap();
    write("b/b.lsc", "pub fn word( -> str:\n  \"b\"\n");
    for round in ["first", "second"] {
        let (code, _, err) = same_with_and_without(&directory, &args);
        assert_ne!(code, Some(0), "{round}: a module that does not parse built");
        assert!(err.contains("b/b.lsc"), "{round}: {err}");
    }
    write("b/b.lsc", &b);
    check(&build(), "hit", 0, "b mended");
}

/// A hit whose `-o` still holds that entry's bytes, as the build that
/// wrote them recorded it (build_cache.lsc, `outputCurrent`), neither reads
/// the entry nor writes the output again, as Go does not link an
/// up-to-date binary again: 19 ms of a large app's no-op build (Nov 12). Any change to the output since (its bytes, its time, its
/// mode, or another file moved over it) writes it again, with an
/// uncached build's bytes; so does a build of other sources to it.
#[test]
fn an_unchanged_output_is_not_written_again() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch("output");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let out = directory.join("out");
    let build = || build_copied(lsc_unbound(), &directory, &args);
    let unchanged =
        |output: &Output| text(&output.stderr).lines().any(|l| l.starts_with("lsc build: output unchanged"));
    let identity = || {
        let m = std::fs::metadata(&out).unwrap();
        (m.ino(), m.mtime(), m.mtime_nsec(), m.mode())
    };
    let first = build();
    assert_eq!(said(&first), "miss");
    assert!(!unchanged(&first));
    let written = identity();
    // An uncached build's bytes, to an output of the same name, which a
    // macOS program is signed under.
    std::fs::create_dir_all(directory.join("fresh")).unwrap();
    let elsewhere = ["build", "main.lsc", "-o", "fresh/out"];
    let fresh = uncached(lsc_unbound(), &directory, &elsewhere, "fresh/out");
    let again = build();
    assert_eq!(said(&again), "hit");
    assert!(unchanged(&again), "{}", text(&again.stderr));
    assert_eq!(identity(), written, "the output was written again");
    assert!(std::fs::read(&out).unwrap() == fresh);
    // Each change to the output writes it again.
    let changes: [(&str, &dyn Fn()); 4] = [
        ("its bytes", &|| std::fs::write(&out, b"not the program").unwrap()),
        ("its time", &|| {
            let file = std::fs::File::options().write(true).open(&out).unwrap();
            file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400))
                .unwrap();
        }),
        ("its mode", &|| std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o700)).unwrap()),
        ("a file moved over it", &|| {
            std::fs::copy(&out, directory.join("copy")).unwrap();
            std::fs::rename(directory.join("copy"), &out).unwrap();
        }),
    ];
    for (what, change) in changes {
        change();
        let rewritten = build();
        assert_eq!(said(&rewritten), "hit", "{what}");
        assert!(!unchanged(&rewritten), "{what}: the output was taken as current");
        assert!(std::fs::read(&out).unwrap() == fresh, "{what}: the output holds other bytes");
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "{what}");
        assert!(unchanged(&build()), "{what}: the output written again is current again");
    }
    // Other sources to the same output: written, then current.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"other\"\n").unwrap();
    let other = build();
    assert_eq!(said(&other), "miss");
    assert!(std::fs::read(&out).unwrap() == uncached(lsc_unbound(), &directory, &elsewhere, "fresh/out"));
    assert!(unchanged(&build()));
    // The first sources' entry: a hit, written, since the output holds the
    // second's bytes.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hello\"\n").unwrap();
    let back = build();
    assert_eq!(said(&back), "hit");
    assert!(!unchanged(&back), "the output holds the other sources' bytes");
    assert!(std::fs::read(&out).unwrap() == fresh);
    // An output through a link: current while the link leads to the file
    // written; once it is pointed at `real/`, which asks for a folder, the
    // build ends as one without the cache does, never taking the file as
    // current.
    std::fs::rename(&out, directory.join("real")).unwrap();
    std::os::unix::fs::symlink("real", &out).unwrap();
    assert!(!unchanged(&build()), "the output moved behind a link was taken as current");
    assert!(unchanged(&build()), "the output through the link");
    std::fs::remove_file(&out).unwrap();
    std::os::unix::fs::symlink("real/", &out).unwrap();
    let (code, _, err) = same_with_and_without(&directory, &args);
    assert_ne!(code, Some(0), "an output through `real/` built: {err}");
}

/// `an_unchanged_output_is_not_written_again` with `LSC_OUTPUT_LINK` on,
/// the default: where no clone can be made (ext4) `-o` is a read-only hard
/// link of the entry, so a change to `out` is a change to the entry. A
/// write (after a chmod) or a new mtime makes the next build a miss; a
/// `chmod 700` keeps it a hit, which links `out` again, and a file moved
/// over `out` leaves the entry whole, a hit that links it again. Each ends
/// with `out` the fresh program, 0555, current on the next build, and no
/// temporary left beside it, with the swap and with the rename
/// (`LSC_OUTPUT_EXCHANGE=off`: a rename of two names of one file does
/// nothing, so the build removes its temporary itself).
#[test]
fn an_unchanged_linked_output_is_not_written_again() {
    use std::os::unix::fs::PermissionsExt;
    for exchange in ["on", "off"] {
        let directory = scratch(&format!("linked-output-{exchange}"));
        program(&directory);
        let args = ["build", "main.lsc", "-o", "out"];
        let out = directory.join("out");
        let build = || {
            output_of(
                Command::new(lsc_unbound())
                    .current_dir(&directory)
                    .env("XDG_CACHE_HOME", directory.join("cache"))
                    .env("LSC_BUILD_CACHE_LOG", "1")
                    .env("LSC_OUTPUT_LINK", "on")
                    .env("LSC_OUTPUT_EXCHANGE", exchange)
                    .env_remove("LSC_BUILD_CACHE")
                    .env_remove("LSC_RUN_CACHE")
                    .env_remove("LSC_RUN_CACHE_MAX_BYTES")
                    .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
                    .args(args),
            )
        };
        let unchanged = |output: &Output| {
            text(&output.stderr).lines().any(|l| l.starts_with("lsc build: output unchanged"))
        };
        let first = build();
        assert_eq!(said(&first), "miss");
        if !text(&first.stderr).contains("output linked from the entry") {
            // A clone (btrfs, xfs, APFS), or no entry (arm64 macOS):
            // `an_unchanged_output_is_not_written_again` covers a file of
            // its own.
            return;
        }
        std::fs::create_dir_all(directory.join("fresh")).unwrap();
        let fresh =
            uncached(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "fresh/out"], "fresh/out");
        let again = build();
        assert_eq!(said(&again), "hit");
        assert!(unchanged(&again), "{}", text(&again.stderr));
        let strays = || -> Vec<String> {
            std::fs::read_dir(&directory)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(".out.lsc-"))
                .collect()
        };
        let changes: [(&str, &str, &dyn Fn()); 4] = [
            ("its bytes", "miss", &|| {
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755)).unwrap();
                std::fs::write(&out, b"not the program").unwrap();
            }),
            ("its time", "miss", &|| {
                let file = std::fs::File::open(&out).unwrap();
                file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400))
                    .unwrap();
            }),
            ("its mode", "hit", &|| {
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o700)).unwrap()
            }),
            ("a file moved over it", "hit", &|| {
                std::fs::copy(&out, directory.join("copy")).unwrap();
                std::fs::rename(directory.join("copy"), &out).unwrap();
            }),
        ];
        for (what, expected, change) in changes {
            change();
            let rewritten = build();
            let said_text = text(&rewritten.stderr);
            assert_eq!(said(&rewritten), expected, "{exchange} {what}: {said_text}");
            assert!(!unchanged(&rewritten), "{exchange} {what}: the output was taken as current");
            assert!(std::fs::read(&out).unwrap() == fresh, "{exchange} {what}: the output holds other bytes");
            let mode = std::fs::metadata(&out).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o555, "{exchange} {what}");
            assert_eq!(strays(), Vec::<String>::new(), "{exchange} {what}: a temporary was left");
            assert!(unchanged(&build()), "{exchange} {what}: the output written again is current again");
        }
    }
}

/// What a build printed and how it ended, without the build cache's own
/// lines.
fn outcome(output: &Output) -> (Option<i32>, String, String) {
    let err: Vec<String> = text(&output.stderr)
        .lines()
        .filter(|line| !line.starts_with("lsc build: "))
        .map(str::to_string)
        .collect();
    (output.status.code(), text(&output.stdout), err.join("\n"))
}

/// `args` built with the cache and without it, in `directory`: they must
/// end alike and print alike.
fn same_with_and_without(directory: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let cached = outcome(&build_with(lsc_unbound(), directory, args));
    let plain = output_of(
        Command::new(lsc_unbound()).current_dir(directory).env("LSC_BUILD_CACHE", "off").args(args),
    );
    assert_eq!(cached, outcome(&plain), "{args:?}");
    cached
}

/// The inputs a build reads after loading, and the loader's refusals: a
/// change to any of them after an entry was stored gives what a fresh
/// build gives, success or error, never the stored executable.
#[test]
fn a_changed_input_after_a_store_gives_the_fresh_outcome() {
    let directory = scratch("fresh");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "hit");
    // The read-overrides list, as a folder lsc cannot read.
    std::fs::create_dir_all(directory.join("catalog-read-overrides.toml")).unwrap();
    same_with_and_without(&directory, &args);
    std::fs::remove_dir(directory.join("catalog-read-overrides.toml")).unwrap();
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "hit");

    // A file that imports nothing, with `--dep`: a folder named like the
    // dependency is refused, though an entry was stored without it.
    std::fs::write(directory.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    std::fs::create_dir_all(directory.join("dep")).unwrap();
    std::fs::write(directory.join("dep/d.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    let dep_args = ["build", "--dep", "d=dep", "a.lsc", "-o", "a-out"];
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &dep_args)), "miss");
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &dep_args)), "hit");
    std::fs::create_dir_all(directory.join("d")).unwrap();
    let (code, _, err) = same_with_and_without(&directory, &dep_args);
    assert_eq!(code, Some(1), "{err}");

    // A package's package.lock, removed.
    let app = directory.join("pkg");
    std::fs::create_dir_all(app.join("app")).unwrap();
    std::fs::create_dir_all(app.join("util")).unwrap();
    std::fs::write(
        app.join("app/package.lsc"),
        "Package(\n  name: \"demo/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"util\", path: \"../util\")]\n)\n",
    )
    .unwrap();
    std::fs::write(app.join("app/main.lsc"), "import util\n\nfn main[log]():\n  log(util.greet())\n")
        .unwrap();
    std::fs::write(app.join("util/package.lsc"), "Package(name: \"demo/util\", version: \"0.1.0\")\n")
        .unwrap();
    std::fs::write(app.join("util/util.lsc"), "pub fn greet() -> str:\n  \"hi\"\n").unwrap();
    let locked = output_of(Command::new(lsc_unbound()).current_dir(&app).args(["pkg", "lock", "app"]));
    assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
    let pkg_args = ["build", "app", "-o", "app-out"];
    assert_eq!(said(&build_with(lsc_unbound(), &app, &pkg_args)), "miss");
    assert_eq!(said(&build_with(lsc_unbound(), &app, &pkg_args)), "hit");
    let lock = std::fs::read(app.join("app/package.lock")).unwrap();
    std::fs::remove_file(app.join("app/package.lock")).unwrap();
    let (code, _, err) = same_with_and_without(&app, &pkg_args);
    assert_eq!(code, Some(1), "{err}");
    std::fs::write(app.join("app/package.lock"), &lock).unwrap();
    // The same text back: the key holds the lock's text, not its file's
    // inode or time (build_cache.lsc, `fileState`), so the entry built from
    // that text is the build's.
    assert_eq!(said(&build_with(lsc_unbound(), &app, &pkg_args)), "hit", "the lock's text is the same");
    // A manifest that names another dependency place.
    std::fs::rename(app.join("util"), app.join("util2")).unwrap();
    let (code, _, err) = same_with_and_without(&app, &pkg_args);
    assert_eq!(code, Some(1), "{err}");
}

/// A package named `lsc` given with `--dep` is the program's own text, not
/// the library lsc carries: an edit of it is a miss.
#[test]
fn a_dependency_named_lsc_is_keyed_by_its_text() {
    let directory = scratch("dep-lsc");
    std::fs::create_dir_all(directory.join("mine/thing")).unwrap();
    std::fs::write(directory.join("mine/thing/t.lsc"), "pub fn word() -> str:\n  \"one\"\n").unwrap();
    std::fs::write(directory.join("main.lsc"), "import lsc/thing\n\nfn main[log]():\n  log(thing.word())\n")
        .unwrap();
    let args = ["build", "--dep", "lsc=mine", "main.lsc", "-o", "out"];
    let (code, _, err) = same_with_and_without(&directory, &args);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "hit");
    std::fs::write(directory.join("mine/thing/t.lsc"), "pub fn word() -> str:\n  \"two\"\n").unwrap();
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "miss");
}

/// Two builds of one key at once both succeed, and leave one whole entry.
#[test]
fn builds_at_once_share_an_entry() {
    let directory = scratch("at-once");
    program(&directory);
    let start = |out: &str| {
        Command::new(lsc_unbound())
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .args(["build", "main.lsc", "-o", out])
            .spawn()
            .unwrap()
    };
    // One file name in a folder for each build: a macOS program's
    // signature names its file, as Apple's linker's does.
    for folder in ["1", "2", "3", "4"] {
        std::fs::create_dir_all(directory.join(folder)).unwrap();
    }
    let children: Vec<_> = ["1/out", "2/out", "3/out"].iter().map(|out| start(out)).collect();
    for child in children {
        assert!(child.wait_with_output().unwrap().status.success());
    }
    let one = std::fs::read(directory.join("1/out")).unwrap();
    assert!(std::fs::read(directory.join("2/out")).unwrap() == one);
    assert!(std::fs::read(directory.join("3/out")).unwrap() == one);
    assert_eq!(entries(&directory).len(), 1);
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "4/out"])), "hit");
    assert!(std::fs::read(directory.join("4/out")).unwrap() == one);
    let left: Vec<_> = std::fs::read_dir(directory.join("cache/lsc/build"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".build-"))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

/// What the unit cache said about the build: `hit` or `miss`.
fn units_said(output: &Output) -> &'static str {
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build failed: {err}");
    for word in ["hit", "miss"] {
        if err.lines().any(|line| line.starts_with(&format!("lsc build: units cache {word}"))) {
            return word;
        }
    }
    panic!("no units cache line: {err}")
}

/// What the build cache and the unit cache said about a build.
fn both_said(output: &Output) -> (&'static str, &'static str) {
    (said(output), units_said(output))
}

#[test]
fn an_edit_reuses_the_runtime_units_ops() {
    let directory = scratch("units");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let build = |args: &[&str]| both_said(&build_with(lsc_unbound(), &directory, args));
    assert_eq!(build(&args), ("miss", "miss"));
    assert_eq!(unit_entries(&directory).len(), 1);
    // An edit that asks nothing new of the units.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"hullo\"\n").unwrap();
    assert_eq!(build(&args), ("miss", "hit"));
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(built == uncached(lsc_unbound(), &directory, &args, "out"), "a units hit gave other bytes");
    // A dev build asks the same of the units.
    let dev = ["build", "--dev", "main.lsc", "-o", "dev-out"];
    assert_eq!(build(&dev), ("miss", "hit"));
    let built = std::fs::read(directory.join("dev-out")).unwrap();
    assert!(
        built == uncached(lsc_unbound(), &directory, &dev, "dev-out"),
        "a dev units hit gave other bytes"
    );
    // Other budgets, and another target, lower the units again.
    assert_eq!(build(&["build", "--memory", "128_mib", "main.lsc", "-o", "out"]), ("miss", "miss"));
    let other_target = if cfg!(target_arch = "aarch64") { "x86_64-linux" } else { "arm64-linux" };
    assert_eq!(build(&["build", "--target", other_target, "main.lsc", "-o", "other"]), ("miss", "miss"));
    // An edit that asks more of them: a float's text.
    std::fs::write(
        directory.join("main.lsc"),
        "import util\n\nfn main[log]():\n  x = 2.5\n  log(util.greeting() + x.text())\n",
    )
    .unwrap();
    assert_eq!(build(&args), ("miss", "miss"));
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(built == uncached(lsc_unbound(), &directory, &args, "out"), "a units miss gave other bytes");
    assert_eq!(unit_entries(&directory).len(), 4);
}

#[test]
fn units_are_keyed_by_their_text() {
    let directory = scratch("units-text");
    program(&directory);
    let compiler = own_home(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let build = || both_said(&build_with(&compiler, &directory, &args));
    assert_eq!(build(), ("miss", "miss"));
    // The same text, at a new time: the executable is built again, but
    // from the units' kept ops.
    let strings = compiler.parent().unwrap().parent().unwrap().join("runtime/strings.lsc");
    let same = std::fs::read(&strings).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&strings, &same).unwrap();
    assert_eq!(build(), ("miss", "hit"));
    // New text.
    let mut more = same.clone();
    more.extend_from_slice(b"\n// one more line\n");
    std::fs::write(&strings, &more).unwrap();
    assert_eq!(build(), ("miss", "miss"));
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(
        built == uncached(&compiler, &directory, &args, "out"),
        "a build after a unit's edit gave other bytes"
    );
    // Another lsc, with the same bytes.
    let other = compiler.with_file_name("lsc2-other");
    std::fs::copy(&compiler, &other).unwrap();
    assert_eq!(both_said(&build_with(&other, &directory, &args)), ("miss", "miss"));
}

/// A change made to a units entry's bytes, given them and the entry's
/// first bytes; its name; and what the unit cache then says.
type UnitDamage = (&'static str, fn(&[u8], &[u8]) -> Vec<u8>, &'static str);

#[test]
fn a_damaged_units_entry_is_a_miss() {
    let directory = scratch("units-damaged");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(both_said(&build_with(lsc_unbound(), &directory, &args)), ("miss", "miss"));
    let main = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    // The entry's on-disk magic (units_cache.lsc), which keeps its lsc2 name.
    let magic = b"lsc2 units\n".to_vec();
    // Each damage, with the meta file made to name the damaged file, so
    // only what the entry holds can tell; then an edit, so the build
    // misses its executable and reads the units' entry. The same bytes,
    // so rewritten, still hit: the meta file is made right.
    let damages: Vec<UnitDamage> = vec![
        ("the same bytes", |bytes, _| bytes.to_vec(), "hit"),
        ("cut in half", |bytes, _| bytes[..bytes.len() / 2].to_vec(), "miss"),
        ("cut by a byte", |bytes, _| bytes[..bytes.len() - 1].to_vec(), "miss"),
        ("one byte more", |bytes, _| [bytes, &[0u8][..]].concat(), "miss"),
        ("not an entry", |_, _| vec![0xff; 4096], "miss"),
        ("the magic, then garbage", |_, magic| [magic, &[0xffu8; 4096][..]].concat(), "miss"),
        ("empty", |_, _| Vec::new(), "miss"),
    ];
    for (i, (what, damage, expected)) in damages.into_iter().enumerate() {
        let entries = unit_entries(&directory);
        assert_eq!(entries.len(), 1, "{what}");
        let entry = &entries[0];
        let damaged = damage(&std::fs::read(entry).unwrap(), &magic);
        std::fs::write(entry, &damaged).unwrap();
        let meta = entry.with_extension("meta");
        let kept = std::fs::read_to_string(&meta).unwrap();
        let info = std::fs::metadata(entry).unwrap();
        let named =
            format!("{} {} {}", info.size(), info.ino(), info.mtime() * 1_000_000_000 + info.mtime_nsec());
        let mut lines: Vec<&str> = kept.split('\n').collect();
        lines[1] = &named;
        std::fs::write(&meta, lines.join("\n")).unwrap();
        std::fs::write(directory.join("main.lsc"), format!("{main}\n// {i}\n")).unwrap();
        let output = build_with(lsc_unbound(), &directory, &args);
        assert_eq!(both_said(&output), ("miss", expected), "{what}");
        let built = std::fs::read(directory.join("out")).unwrap();
        assert!(built == uncached(lsc_unbound(), &directory, &args, "out"), "{what}: other bytes");
    }
}

/// A program the tasks unit schedules, which holds a float: its units
/// hold the scheduler's atomic ops and the float ops, and its own
/// functions get checked entries over the units' (stacks.lsc).
const SCHEDULED: &str = "fn fib(n: int in 0..40) -> int:\n  let a = 0\n  let b = 1\n  let i = 0\n  while i < n:\n    c = a.add(b, saturate)\n    now a = b\n    now b = c\n    now i = i + 1\n  a\n\nfn main[log, task]():\n  h = task fib(10)\n  x <= h\n  y = 2.5\n  log(x.text() + \" \" + y.text())\n";

#[test]
fn a_scheduled_program_reuses_the_units_ops() {
    let directory = scratch("units-scheduled");
    std::fs::write(directory.join("main.lsc"), SCHEDULED).unwrap();
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(both_said(&build_with(lsc_unbound(), &directory, &args)), ("miss", "miss"));
    std::fs::write(directory.join("main.lsc"), format!("{SCHEDULED}\n// an edit\n")).unwrap();
    assert_eq!(both_said(&build_with(lsc_unbound(), &directory, &args)), ("miss", "hit"));
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(
        built == uncached(lsc_unbound(), &directory, &args, "out"),
        "a scheduled units hit gave other bytes"
    );
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let ran = output_of(&mut Command::new(directory.join("out")));
        assert!(ran.status.success(), "{}", text(&ran.stderr));
        assert_eq!(text(&ran.stdout), "55 2.5\n");
    }
}

/// Every runtime unit, with every export of it lowered for each target,
/// comes back from a units entry with each op, each field of its code and
/// its functions that get checked entries (`checked`) as it went in
/// (`lsc --units-round-trip`, units_cache.lsc). A field of
/// an op that `putOp` does not write would come back as the default that
/// `takeOp` gives it, and a cached build would quietly differ from one
/// that lowered its units: cache format 4 (abb0cb1c8, `Asm.clobbers`) was
/// caught only because that field had no default.
#[test]
fn every_units_ops_come_back_from_an_entry() {
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .args(["--units-round-trip", target]),
        );
        let out = text(&output.stdout);
        assert!(output.status.success(), "{target}: {}{out}", text(&output.stderr));
        assert!(out.starts_with(&format!("{target}: ")) && out.ends_with(" come back the same\n"), "{out}");
    }
}

/// The lines of the top-level item of `text` that starts with `header`, up
/// to the next line at column 0 that is neither blank nor a comment.
fn item<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with(header));
    let first = lines.next().unwrap_or_else(|| panic!("no `{header}`"));
    let mut out = vec![first];
    out.extend(
        lines.take_while(|line| line.is_empty() || line.starts_with(' ') || comments::is_comment(line)),
    );
    out
}

/// The fields of `pub struct <name>` in compiler/codegen/ops.lsc.
fn fields_of(ops: &str, name: &str) -> Vec<String> {
    // A field's docstring is bare text, so its lines are left out with the
    // comments.
    let body = item(ops, &format!("pub struct {name}:"))[1..].join("\n");
    docstrings::lines_outside_docstrings(&body)
        .iter()
        .filter(|line| line.starts_with("  ") && !comments::is_comment(line.trim_start()))
        .filter_map(|line| line.trim().split(':').next())
        .map(str::to_string)
        .collect()
}

/// Whether `text` names `field` as a constructor's label, `field:`, and not
/// as the end of a longer name.
fn labels(text: &str, field: &str) -> bool {
    let label = format!("{field}:");
    text.match_indices(&label)
        .any(|(at, _)| !text[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
}

/// From `codegen.<name>(` in `text` to its closing parenthesis.
fn constructor<'a>(text: &'a str, name: &str) -> &'a str {
    let open = format!("codegen.{name}(");
    let start = text.find(&open).unwrap_or_else(|| panic!("no `{open}`"));
    let mut depth = 0;
    for (at, c) in text[start..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &text[start..start + at + 1];
                }
            }
            _ => {}
        }
    }
    panic!("`{open}` is not closed")
}

/// Each field of each op of compiler/codegen/ops.lsc, of its `AsmUse` and
/// `AsmResult` and of `Code` is one the units cache writes and reads
/// (units_cache.lsc: `putOp`, `takeOp`, `encodeUnits` and `decodeUnits`).
/// A new field fails here until the cache holds it, `unitsFormat` with it,
/// even one with a default that `takeOp` would quietly give; and
/// `every_units_ops_come_back_from_an_entry` checks the values.
#[test]
fn the_units_cache_holds_every_op_field() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ops = std::fs::read_to_string(root.join("compiler/codegen/ops.lsc")).unwrap();
    let cache = std::fs::read_to_string(root.join("compiler/lsc/units_cache.lsc")).unwrap();
    let kinds: Vec<String> = item(&ops, "pub type Op = (")
        .iter()
        .skip(1)
        .map(|line| line.trim().trim_start_matches('|').trim())
        .filter(|name| !name.is_empty() && *name != ")")
        .map(str::to_string)
        .collect();
    assert!(kinds.len() > 30, "found only {kinds:?} in `pub type Op`");
    let put = item(&cache, "fn putOp(").join("\n");
    let take = item(&cache, "fn takeOp(").join("\n");
    let mut lost = Vec::new();
    for kind in &kinds {
        let arm_head = format!("| is codegen.{kind}:");
        let start = put.find(&arm_head).unwrap_or_else(|| panic!("`putOp` has no arm for `{kind}`"));
        let rest = &put[start + arm_head.len()..];
        let arm = &rest[..rest.find("| is codegen.").unwrap_or(rest.len())];
        let built = constructor(&take, kind);
        for field in fields_of(&ops, kind) {
            if !arm.contains(&format!("op.{field}")) {
                lost.push(format!("`putOp` does not write {kind}.{field}"));
            }
            if !labels(built, &field) {
                lost.push(format!("`takeOp` does not read {kind}.{field}"));
            }
        }
    }
    for (kind, name) in [("AsmUse", "use"), ("AsmResult", "result")] {
        let built = constructor(&take, kind);
        for field in fields_of(&ops, kind) {
            if !put.contains(&format!("{name}.{field}")) {
                lost.push(format!("`putOp` does not write {kind}.{field}"));
            }
            if !labels(built, &field) {
                lost.push(format!("`takeOp` does not read {kind}.{field}"));
            }
        }
    }
    let encode = item(&cache, "fn encodeUnits(").join("\n");
    let decode = item(&cache, "fn decodeUnits(").join("\n");
    let code = constructor(&decode, "Code");
    for field in fields_of(&ops, "Code") {
        if !encode.contains(&format!("code.{field}")) {
            lost.push(format!("`encodeUnits` does not write Code.{field}"));
        }
        if !labels(code, &field) {
            lost.push(format!("`decodeUnits` does not read Code.{field}"));
        }
    }
    assert!(
        lost.is_empty(),
        "the units cache would lose fields (raise `unitsFormat` as you add them):\n{}",
        lost.join("\n")
    );
}

/// Where a build said its modules' nodes and lines start (modules.lsc,
/// `moduleSlot`).
fn module_places(output: &Output) -> String {
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build failed: {err}");
    let line = err.lines().find(|line| line.starts_with("lsc build: modules at "));
    line.unwrap_or_else(|| panic!("no modules line: {err}")).to_string()
}

/// A module's ids and lines take a slot of their own, so an edit that
/// adds a statement and a line to one module moves no other module's
/// nodes or lines, which the caches between builds key on.
/// Nor does one that takes the
/// root module across steps of both its slots: each slot is a whole
/// number of 2048s.
#[test]
fn an_edit_moves_no_other_module() {
    let directory = scratch("module-places");
    program(&directory);
    let args = ["build", "main.lsc", "-o", "out"];
    let first = module_places(&build_with(lsc_unbound(), &directory, &args));
    let places = first.strip_prefix("lsc build: modules at ").unwrap();
    let (nodes, lines) = places.split_once(", lines ").unwrap();
    assert!(nodes.split(' ').count() >= 2 && lines.split(' ').count() >= 2, "{first}");
    // A statement and a line more in the root module, which comes first,
    // and in util.
    std::fs::write(
        directory.join("main.lsc"),
        "import util\n\nfn main[log]():\n  word = util.greeting()\n  log(word + \".\")\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("util/util.lsc"),
        "pub fn greeting() -> str:\n  word = \"hello\"\n  word + \"!\"\n",
    )
    .unwrap();
    assert_eq!(module_places(&build_with(lsc_unbound(), &directory, &args)), first);
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(built == uncached(lsc_unbound(), &directory, &args, "out"), "an edited build gave other bytes");
    // 300 statements, one a line, in the root: past a step of its slot of
    // node ids and of its slot of lines, and short of 2048 of either.
    let mut main = String::from("import util\n\nfn main[log]():\n  w0 = util.greeting()\n");
    for i in 1..300 {
        main.push_str(&format!("  w{i} = w{} + \".\"\n", i - 1));
    }
    main.push_str("  log(w299)\n");
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    assert_eq!(module_places(&build_with(lsc_unbound(), &directory, &args)), first);
    let built = std::fs::read(directory.join("out")).unwrap();
    assert!(
        built == uncached(lsc_unbound(), &directory, &args, "out"),
        "a build past a slot's step gave other bytes"
    );
}

/// lsc2 run in `directory` with `args` and lsc's switches for its build:
/// the cache home `directory/cache`, `LSC_RUN_CACHE_LOG=1`, and
/// `LSC_RUN_CACHE=off` where `off`; lsc2's own variables are unset.
fn with_run_switches(directory: &Path, args: &[&str], off: bool) -> Output {
    let mut command = Command::new(lsc_unbound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
        .args(args);
    if off {
        command.env("LSC_RUN_CACHE", "off");
    }
    output_of(&mut command)
}

/// lsc's build takes `lsc run`'s switches: with
/// `LSC_RUN_CACHE_LOG=1`, lsc2 prints lsc's lines and none of its own, and
/// `LSC_RUN_CACHE=off` turns its cache off, so it stores nothing.
#[test]
fn lsc_run_cache_switches_work_as_lsc_build_takes_them() {
    let steps: [(&[&str], bool); 3] = [
        (&["build", "main.lsc", "-o", "out"], false),
        (&["build", "main.lsc", "-o", "again"], false),
        (&["build", "--dev", "main.lsc", "-o", "dev"], true),
    ];
    let directory = scratch("run-switches");
    program(&directory);
    let mut said = Vec::new();
    for (args, off) in steps {
        let output = with_run_switches(&directory, args, off);
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
        said.push(text(&output.stderr));
    }
    assert_eq!(said, ["lsc build: cache miss\n", "lsc build: cache hit\n", "lsc build: cache off\n"]);
    assert_eq!(entries(&directory).len(), 1, "LSC_RUN_CACHE=off stored an entry");
}

/// `-o` naming a link writes the program to the file the link leads to, by
/// a rename beside it, and the link stays, on a miss and a hit; a path the
/// kernel will not follow for its links, here a linked folder and 40
/// links, is refused in lsc's words and no file changes.
#[test]
fn an_output_link_is_written_through_as_lsc_writes_it() {
    let directory = scratch("link-out");
    program(&directory);
    std::fs::create_dir(directory.join("bin")).unwrap();
    std::os::unix::fs::symlink("bin/real", directory.join("link-out")).unwrap();
    for round in ["miss", "hit"] {
        let built = build_with(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "link-out"]);
        assert!(built.status.success(), "{round}: {}", text(&built.stderr));
        let link = std::fs::symlink_metadata(directory.join("link-out")).unwrap();
        assert!(link.file_type().is_symlink(), "{round}: the link was replaced");
        let ran = Command::new(directory.join("bin/real")).checked_output();
        assert_eq!(text(&ran.stdout), "hello\n", "{round}");
        let names: Vec<String> = std::fs::read_dir(directory.join("bin"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["real"], "{round}: a file was left beside the output");
    }
    std::fs::create_dir(directory.join("real")).unwrap();
    std::os::unix::fs::symlink("real", directory.join("alias")).unwrap();
    std::fs::write(directory.join("real/dest"), "keep").unwrap();
    for i in 0..40 {
        let next = if i == 39 { "dest".to_string() } else { format!("link{}", i + 1) };
        std::os::unix::fs::symlink(next, directory.join(format!("real/link{i}"))).unwrap();
    }
    if std::fs::metadata(directory.join("alias/link0")).is_ok() {
        // This kernel follows more than 41 links; nothing to refuse.
        return;
    }
    let refused = output_of(
        Command::new(lsc_unbound())
            .current_dir(&directory)
            .env("LSC_BUILD_CACHE", "off")
            .env("LSC_RUN_CACHE", "off")
            .args(["build", "main.lsc", "-o", "alias/link0"]),
    );
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(
        text(&refused.stderr).lines().next(),
        Some("error: cannot write alias/link0: too many levels of symbolic links")
    );
    assert_eq!(std::fs::read_to_string(directory.join("real/dest")).unwrap(), "keep");
    assert!(std::fs::symlink_metadata(directory.join("real/link0")).unwrap().file_type().is_symlink());
}

/// lsc2 reads a link's text as UTF-8, with U+FFFD for bytes that are not,
/// where lsc follows the bytes. So at an `-o` link whose text holds U+FFFD,
/// at the end or as a folder on the way, lsc stands aside (exit 2) and
/// writes nothing, rather than write to another file than lsc writes to.
#[test]
fn an_output_link_whose_text_may_not_be_utf8_is_a_stand_aside() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let directory = scratch("link-not-utf8");
    program(&directory);
    let odd = OsStr::from_bytes(b"real-\xff");
    if std::fs::write(directory.join(odd), "keep").is_err() {
        // This file system takes no name that is not UTF-8.
        return;
    }
    std::os::unix::fs::symlink(odd, directory.join("odd-out")).unwrap();
    std::fs::write(directory.join("real-\u{FFFD}"), "keep").unwrap();
    std::os::unix::fs::symlink("real-\u{FFFD}", directory.join("replacement-out")).unwrap();
    std::fs::create_dir(directory.join(OsStr::from_bytes(b"dir-\xff"))).unwrap();
    std::os::unix::fs::symlink(OsStr::from_bytes(b"dir-\xff"), directory.join("alias")).unwrap();
    std::fs::write(directory.join(OsStr::from_bytes(b"dir-\xff/dest")), "keep").unwrap();
    // Past such a folder link, 40 links to `dest`,
    // which the kernel refuses to follow from `alias/link0`.
    for i in 0..40 {
        let next = if i == 39 { "dest".to_string() } else { format!("link{}", i + 1) };
        std::os::unix::fs::symlink(
            next,
            directory.join(OsStr::from_bytes(b"dir-\xff")).join(format!("link{i}")),
        )
        .unwrap();
    }
    let listed = || {
        let mut names: Vec<Vec<u8>> = std::fs::read_dir(&directory)
            .unwrap()
            .map(|e| e.unwrap().file_name().as_bytes().to_vec())
            .collect();
        names.sort();
        names
    };
    let before = listed();
    for out in ["odd-out", "replacement-out", "alias/dest", "alias/link0"] {
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("LSC_BUILD_CACHE", "off")
                .args(["build", "main.lsc", "-o", out]),
        );
        assert_eq!(output.status.code(), Some(2), "{out}: {}", text(&output.stderr));
        let stdout = text(&output.stdout);
        assert!(stdout.contains("stands aside: an `-o` link whose text holds U+FFFD"), "{out}: {stdout}");
        assert_eq!(listed(), before, "{out}: a file was written");
    }
    for kept in [
        directory.join(odd),
        directory.join("real-\u{FFFD}"),
        directory.join(OsStr::from_bytes(b"dir-\xff/dest")),
    ] {
        assert_eq!(std::fs::read(&kept).unwrap(), b"keep", "{}", kept.display());
    }
}

/// `-o` with a trailing `/` or `/.` asks for a folder, so it fails,
/// whatever is there: a folder, a file or a link to a file. So does a link
/// whose text ends in `/`. It writes nothing, in a folder or beside it
/// (lsc once put its temporary file in the
/// folder, and its `fs` drops a trailing `/`, so it wrote over the file).
#[test]
fn an_output_with_a_trailing_slash_writes_nothing() {
    let directory = scratch("folder-out");
    program(&directory);
    std::fs::create_dir(directory.join("sub")).unwrap();
    std::fs::write(directory.join("sub/kept"), "keep").unwrap();
    std::fs::write(directory.join("file"), "keep").unwrap();
    std::fs::write(directory.join("linked"), "keep").unwrap();
    std::os::unix::fs::symlink("linked", directory.join("link")).unwrap();
    std::os::unix::fs::symlink("file/", directory.join("to-file")).unwrap();
    std::os::unix::fs::symlink("link/", directory.join("to-link")).unwrap();
    let listed = |dir: &Path| {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let (top, inside) = (listed(&directory), listed(&directory.join("sub")));
    // A link whose text ends in `/` asks for a folder too: lsc names where it led.
    let outs = [
        ("sub/", "sub/"),
        ("sub/.", "sub/."),
        ("file/", "file/"),
        ("file/.", "file/."),
        ("link/", "link/"),
        ("to-file", "file/"),
        ("to-link", "link/"),
    ];
    for (out, said) in outs {
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("LSC_BUILD_CACHE", "off")
                .env("LSC_RUN_CACHE", "off")
                .args(["build", "main.lsc", "-o", out]),
        );
        assert_eq!(output.status.code(), Some(1), "{out}: {}", text(&output.stderr));
        assert!(
            text(&output.stderr).starts_with(&format!("error: cannot write {said}")),
            "{out}: {}",
            text(&output.stderr)
        );
        assert_eq!(listed(&directory), top, "{out}: a file was left beside the folder");
        assert_eq!(listed(&directory.join("sub")), inside, "{out}: a file was left in the folder");
    }
    for kept in ["sub/kept", "file", "linked"] {
        assert_eq!(std::fs::read_to_string(directory.join(kept)).unwrap(), "keep", "{kept}");
    }
    for link in ["link", "to-file", "to-link"] {
        assert!(std::fs::symlink_metadata(directory.join(link)).unwrap().file_type().is_symlink(), "{link}");
    }
}

/// A program of registry packages (P2) gets a kept executable only while
/// the lock's check passes again, as the Rust lsc checks the packages
/// before it uses a hit (src/main.rs, `cached_build`): its
/// manifest's `registry:` changed to another path of the same length is a
/// miss that fails as a build without the cache does, whether the entry
/// is the build cache's own or one that `lsc run` kept.
#[test]
fn a_registry_program_hits_only_while_its_lock_holds() {
    let directory = scratch("registry");
    let write = |path: &str, text: &str| {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(
        "reg/lsc/util/1.0.0/package.lsc",
        "Package(name: \"lsc/util\", version: \"1.0.0\", capabilities: [], deps: [])\n",
    );
    write("reg/lsc/util/1.0.0/u.lsc", "pub fn two() -> int in 0..10: 2\n");
    let manifest = |registry: &str| {
        format!(
            "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log], registry: \"{registry}\", deps: [Dep(name: \"util\", pkg: \"lsc/util\", version: \"1.0\")])\n"
        )
    };
    write("app/package.lsc", &manifest("../reg"));
    write("app/main.lsc", "import util\n\nfn main[log]():\n  log(util.two())\n");
    let lsc = |args: &[&str]| {
        output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_CACHE", directory.join("packages"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_RUN_CACHE")
                .args(args),
        )
    };
    let locked = lsc(&["pkg", "lock", "app"]);
    assert!(locked.status.success(), "{}", text(&locked.stderr));
    let build = ["build", "app", "-o", "out"];
    let moved = "error: `lsc/util` is now in `../reh 1.0.0`, but app/package.lock records `../reg 1.0.0`: run `lsc pkg lock app` and review the diff\n";
    // The build cache's own entry.
    assert_eq!(said(&lsc(&build)), "miss");
    assert_eq!(said(&lsc(&build)), "hit");
    write("app/package.lsc", &manifest("../reh"));
    let refused = lsc(&build);
    let err = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{err}");
    assert!(err.ends_with(moved), "{err}");
    assert!(!err.lines().any(|line| line == "lsc build: cache hit"), "{err}");
    // The entry `lsc run` kept, which a build takes as a hit too.
    write("app/package.lsc", &manifest("../reg"));
    std::fs::remove_dir_all(directory.join("cache")).unwrap();
    let ran = lsc(&["run", "app"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "2\n");
    assert_eq!(said(&lsc(&build)), "hit");
    write("app/package.lsc", &manifest("../reh"));
    let refused = lsc(&build);
    let err = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{err}");
    assert!(err.ends_with(moved), "{err}");
    assert!(!err.lines().any(|line| line == "lsc build: cache hit"), "{err}");
}

/// The names in `dir` that start with `prefix`: a writer's temporary files.
fn left_with(dir: &Path, prefix: &str) -> Vec<String> {
    let Ok(listed) = std::fs::read_dir(dir) else { return Vec::new() };
    listed
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(prefix))
        .collect()
}

#[test]
fn a_miss_ends_with_its_output_and_entry_whole() {
    // `lsc build`'s `main` holds what the build made to its return, which
    // leaves it to the exit unfreed (build.lsc, `KeptBuild`;
    // lower_frees.lsc, `releaseAtExit`). The output is written and the
    // entry stored before that, so a miss ends with both whole: the
    // output runs, the entry holds its bytes, no temporary file is left,
    // and the successful timed build ends with its summary line and
    // status 0.
    let directory = scratch("ends-whole");
    program(&directory);
    let args = ["build", "--timings", "main.lsc", "-o", "out"];
    let first = build_with(lsc_unbound(), &directory, &args);
    assert_eq!(said(&first), "miss");
    let err = text(&first.stderr);
    assert!(err.lines().any(|line| line.starts_with("lsc build: cache store ")), "{err}");
    // The whole build's time, then the summary line, which `--timings`
    // always prints (compiler/lsc/timings.lsc, `buildSummaryWanted`).
    let last: Vec<&str> = err.lines().rev().take(2).collect();
    assert!(last[0].starts_with("built out: "), "the build's last line: {err}");
    assert!(last[1].starts_with("lsc timing: build "), "the line before it: {err}");
    assert_eq!(first.status.code(), Some(0), "{err}");
    let built = std::fs::read(directory.join("out")).unwrap();
    let stored = entries(&directory);
    assert_eq!(stored.len(), 1);
    assert!(std::fs::read(&stored[0]).unwrap() == built, "the entry holds other bytes than the output");
    assert_eq!(left_with(&directory, ".out.lsc-"), Vec::<String>::new());
    assert_eq!(left_with(&directory.join("cache/lsc/build"), ".build-"), Vec::<String>::new());
    let ran = output_of(Command::new(directory.join("out")).current_dir(&directory));
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "hello\n");
    assert!(built == uncached(lsc_unbound(), &directory, &["build", "main.lsc", "-o", "out"], "out"));
    std::fs::remove_file(directory.join("out")).unwrap();
    assert_eq!(said(&build_with(lsc_unbound(), &directory, &args)), "hit");
    assert!(std::fs::read(directory.join("out")).unwrap() == built, "a hit gave other bytes");
    // An error still ends the build with its line and status 1.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  1\n").unwrap();
    let failed = build_with(lsc_unbound(), &directory, &args);
    let failed_err = text(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1), "{failed_err}");
    assert!(failed_err.contains("error"), "{failed_err}");
}

/// The summary line (compiler/lsc/timings.lsc, `buildSummaryLine`;
/// docs/build-speed.md, "The summary line"): with `LSC_BUILD_SUMMARY=on`,
/// `lsc build` and `lsc check` end with one line that counts the modules
/// the check cache read back whole and the module runs the lowering cache
/// read back, so a slow build says how much it read back: none cold, the
/// whole executable from the build cache warm (an unchanged output, a
/// missing one, or the entry `lsc run` kept), and the rest of both after
/// an edit of one module. A warm check reads back every module, with
/// `--tests` too, where a module's tests are a run of their own. A node
/// build names the module it wrote. `lsc run` prints none, and neither
/// does a build whose standard error is a pipe, unless it asks;
/// `LSC_BUILD_SUMMARY=off` wins over `--timings`. An unset or empty
/// `LSC_BUILD_SUMMARY` uses the default behavior; a nonempty value other
/// than `on` or `off` is refused before source loading.
#[test]
fn the_summary_line_says_what_the_caches_gave() {
    let directory = scratch("summary");
    let write = |path: &str, text: &str| {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    // `joined` is for the tests below to call (words.test.lsc); the root's
    // functions come first in the loop, so they are a run
    // (check_cache.lsc, `checkRuns`).
    write(
        "main.lsc",
        "import a\nimport b\n\nfn joined() -> str:\n  a.word() + b.word()\n\nfn main[log]():\n  log(joined())\n",
    );
    write("a/a.lsc", "pub fn word() -> str:\n  \"a\"\n");
    write("b/b.lsc", "pub fn word() -> str:\n  \"b\"\n");
    let run = |summary: Option<&str>, args: &[&str]| {
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env_remove("LSC_STDERR_TERMINAL")
            .args(args);
        for name in [
            "LSC_BUILD_CACHE_LOG",
            "LSC_BUILD_CACHE",
            "LSC_RUN_CACHE",
            "LSC_RUN_CACHE_LOG",
            "LSC_CHECK_CACHE",
            "LSC_LOWER_CACHE",
            "LSC_LINK_CACHE",
        ] {
            command.env_remove(name);
        }
        match summary {
            Some(mode) => command.env("LSC_BUILD_SUMMARY", mode),
            None => command.env_remove("LSC_BUILD_SUMMARY"),
        };
        output_of(&mut command)
    };
    // The one line on standard error, which must be the summary: its text
    // before ` in `, after it checks the seconds.
    let summary_of = |output: &Output| -> String {
        let err = text(&output.stderr);
        assert!(output.status.success(), "{err}");
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines.len(), 1, "one line: {err}");
        let (said, took) = lines[0].rsplit_once(" in ").unwrap_or_else(|| panic!("no time: {err}"));
        let seconds = took.strip_suffix(" s").unwrap_or_else(|| panic!("no ` s`: {err}"));
        let (whole, tenth) = seconds.split_once('.').unwrap_or_else(|| panic!("no tenths: {err}"));
        assert!(whole.parse::<u64>().is_ok() && tenth.len() == 1 && tenth.parse::<u64>().is_ok(), "{err}");
        said.to_string()
    };
    let numbers_of = |said: &str| -> Vec<u64> {
        said.split(|c: char| !c.is_ascii_digit())
            .filter(|word| !word.is_empty())
            .map(|word| word.parse().unwrap())
            .collect()
    };
    // `built out: checked <m> modules (<h> cached), lowered <r> runs (<k> cached)`.
    let counts_of = |said: &str| -> (u64, u64, u64, u64) {
        let rest = said.strip_prefix("built out: checked ").unwrap_or_else(|| panic!("{said}"));
        let numbers = numbers_of(rest);
        assert_eq!(numbers.len(), 4, "{said}");
        let shown = format!(
            "{} modules ({} cached), lowered {} runs ({} cached)",
            numbers[0], numbers[1], numbers[2], numbers[3]
        );
        assert_eq!(rest, shown, "{said}");
        (numbers[0], numbers[1], numbers[2], numbers[3])
    };
    // `checked <m> modules (<h> cached)`, never more read back than checked.
    let check_counts = |args: &[&str]| -> (u64, u64) {
        let said = summary_of(&run(Some("on"), args));
        let rest = said.strip_prefix("checked ").unwrap_or_else(|| panic!("{said}"));
        let numbers = numbers_of(rest);
        assert_eq!(numbers.len(), 2, "{said}");
        assert_eq!(rest, format!("{} modules ({} cached)", numbers[0], numbers[1]), "{said}");
        assert!(numbers[1] <= numbers[0], "{args:?}: {said}");
        (numbers[0], numbers[1])
    };
    let hit = "built out from the build cache";
    let build = ["build", "main.lsc", "-o", "out"];
    // Cold: nothing cached.
    let (modules, cached, runs, kept) = counts_of(&summary_of(&run(Some("on"), &build)));
    // b's one function is the check's last, so b has no run of its own
    // (check_cache.lsc, `checkModuleCount`).
    assert!(modules >= 2, "main and a: {modules}");
    assert_eq!(cached, 0, "a cold check reads nothing back");
    assert!(runs >= 1, "{runs}");
    assert_eq!(kept, 0, "a cold lowering reads nothing back");
    // Warm: the executable whole, where the output holds it already, and
    // where it is gone.
    assert_eq!(summary_of(&run(Some("on"), &build)), hit);
    std::fs::remove_file(directory.join("out")).unwrap();
    assert_eq!(summary_of(&run(Some("on"), &build)), hit, "a missing output");
    // An edit of a, which has a run: the rest from the caches.
    write("a/a.lsc", "pub fn word() -> str:\n  \"A\"\n");
    let (edited, edited_cached, edited_runs, edited_kept) = counts_of(&summary_of(&run(Some("on"), &build)));
    assert_eq!((edited, edited_runs), (modules, runs), "the same program");
    assert!(edited_cached > 0 && edited_cached < modules, "{edited_cached} of {modules}");
    assert!(edited_kept > 0 && edited_kept < runs, "{edited_kept} of {runs}");
    // `lsc check` of the same program, twice: the second reads back every
    // module.
    let (checked, _) = check_counts(&["check", "main.lsc"]);
    assert_eq!(checked, modules);
    assert_eq!(check_counts(&["check", "main.lsc"]), (modules, modules), "a warm check");
    // `lsc run` of new text prints no summary, from itself or its
    // children, and keeps the entry a build then takes whole.
    write("b/b.lsc", "pub fn word() -> str:\n  \"C\"\n");
    let ran = run(Some("on"), &["run", "main.lsc"]);
    let ran_err = text(&ran.stderr);
    assert!(ran.status.success(), "{ran_err}");
    assert_eq!(text(&ran.stdout), "AC\n");
    assert!(
        !ran_err.lines().any(|line| line.starts_with("built ") || line.starts_with("checked ")),
        "{ran_err}"
    );
    assert_eq!(summary_of(&run(Some("on"), &build)), hit, "the entry `lsc run` kept");
    // Unset, with standard error a pipe: nothing, for a miss too.
    write("b/b.lsc", "pub fn word() -> str:\n  \"D\"\n");
    let quiet = run(None, &build);
    assert!(quiet.status.success(), "{}", text(&quiet.stderr));
    assert_eq!(text(&quiet.stderr), "");
    let quiet_check = run(None, &["check", "main.lsc"]);
    assert_eq!(text(&quiet_check.stderr), "");
    // `--tests`, where a module's tests are a run of their own: never more
    // read back than checked, and every module warm.
    write(
        "words.test.lsc",
        "import lsc/testing\n\ndescribe \"joined\":\n  it \"joins two words\":\n    testing.expectEqual(joined().length(), 2)!\n",
    );
    write(
        "b/b.test.lsc",
        "import lsc/testing\n\ndescribe \"word\":\n  it \"is one letter\":\n    testing.expectEqual(word().length(), 1)!\n",
    );
    let (tested, _) = check_counts(&["check", "--tests", "."]);
    assert!(tested >= 2, "{tested}");
    assert_eq!(check_counts(&["check", "--tests", "."]), (tested, tested), "a warm check of the tests");
    // A node build names the module it wrote.
    let node = summary_of(&run(Some("on"), &["build", "--target", "node", "main.lsc", "-o", "out-node"]));
    assert_eq!(node, "built out-node.mjs");
    assert!(directory.join("out-node.mjs").exists());
    // `off` wins over `--timings`.
    let timed = run(Some("off"), &["build", "--timings", "main.lsc", "-o", "out"]);
    let timed_err = text(&timed.stderr);
    assert!(timed.status.success(), "{timed_err}");
    assert!(timed_err.lines().all(|line| line.starts_with("lsc timing: ")), "{timed_err}");
    // A nonempty value other than `on` or `off` is refused before source
    // loading.
    for command in [&build[..], &["check", "main.lsc"][..]] {
        let refused = run(Some("yes"), command);
        let err = text(&refused.stderr);
        assert_eq!(refused.status.code(), Some(1), "{command:?}: {err}");
        assert!(
            err.contains(
                "error: LSC_BUILD_SUMMARY=yes is not a mode of lsc's build summary: write on or off,"
            ),
            "{command:?}: {err}"
        );
    }
}

/// Each file in `dir` with its size and modification time, sorted: what a
/// build must leave as it was.
fn folder_state(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            format!(
                "{} {} {}",
                entry.file_name().to_string_lossy(),
                meta.size(),
                meta.mtime_nsec() + meta.mtime() * 1_000_000_000
            )
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_read_layer_this_user_can_write_is_not_used_with_one_warning() {
    // A cache this user filled: a layer it could change.
    let filled = scratch("layer-filled");
    program(&filled);
    let args = ["build", "main.lsc", "-o", "out"];
    assert_eq!(said(&build_with(lsc_unbound(), &filled, &args)), "miss");
    let layer = filled.join("cache/lsc/build");
    let before = folder_state(&layer);
    let directory = scratch("layer-own");
    program(&directory);
    for given in [layer.to_str().unwrap(), "relative/build", "/nonexistent-lsc-layer/build"] {
        let _ = std::fs::remove_dir_all(directory.join("cache"));
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env("LSC_BUILD_CACHE_READ", given)
                .env_remove("LSC_BUILD_CACHE")
                .env_remove("LSC_RUN_CACHE")
                .env_remove("LSC_RUN_CACHE_MAX_BYTES")
                .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
                .args(args),
        );
        let err = text(&output.stderr);
        // The private cache is empty, and the layer is not read: a miss.
        assert_eq!(said(&output), "miss", "{given}: {err}");
        let warnings: Vec<&str> = err.lines().filter(|line| line.contains("LSC_BUILD_CACHE_READ=")).collect();
        assert_eq!(warnings.len(), 1, "{given}: one warning line: {err}");
        assert!(warnings[0].contains("is not used"), "{given}: {}", warnings[0]);
        if given == layer.to_str().unwrap() {
            assert!(warnings[0].contains("this user owns"), "{}", warnings[0]);
        }
        // Stores went to the private cache alone.
        assert_eq!(entries(&directory).len(), 1, "{given}: the miss stored its entry privately");
        assert_eq!(folder_state(&layer), before, "{given}: the layer was changed");
    }
    // With the layer unset, nothing is said of it.
    let _ = std::fs::remove_dir_all(directory.join("cache"));
    let plain = build_with(lsc_unbound(), &directory, &args);
    assert_eq!(said(&plain), "miss");
    assert!(!text(&plain.stderr).contains("LSC_BUILD_CACHE_READ"));
}

/// A front end at or over `LSC_FRONT_DROP_NODES` nodes is freed in
/// a task while lower runs, and one under it is kept, as before; the
/// program's bytes are the same either way, and the cache's log says which.
#[test]
fn a_front_end_freed_in_a_task_builds_the_same_bytes() {
    let mut built = vec![];
    for (nodes, said_front) in [("0", "freed in a task"), ("1000000000", "kept")] {
        let directory = scratch(&format!("front-{nodes}"));
        program(&directory);
        let output = output_of(
            Command::new(lsc_unbound())
                .current_dir(&directory)
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_BUILD_CACHE_LOG", "1")
                .env("LSC_FRONT_DROP_NODES", nodes)
                .env_remove("LSC_BUILD_CACHE")
                .args(["build", "main.lsc", "-o", "out"]),
        );
        let err = text(&output.stderr);
        assert!(output.status.success(), "the build failed: {err}");
        assert!(
            err.lines().any(|line| line.contains("front: ") && line.ends_with(said_front)),
            "LSC_FRONT_DROP_NODES={nodes}: no `front: ... {said_front}` line in: {err}"
        );
        built.push(std::fs::read(directory.join("out")).unwrap());
    }
    assert!(built[0] == built[1], "a front end freed in a task gave other bytes");
}

/// `LSC_FREE_OFF_PATH=off` frees `lowerDone`'s ops, the check's
/// start and the linked root where main did, and unset frees them on a
/// task's thread (drop_later.lsc); the program's bytes are the same
/// either way, with the front end kept or freed in a task, each
/// build a miss in its own cache so it lowers the units.
#[test]
fn the_free_off_path_switch_builds_the_same_bytes() {
    let mut built = vec![];
    for (free, nodes) in [("", "0"), ("off", "0"), ("", "1000000000"), ("off", "1000000000")] {
        let directory = scratch(&format!("free-off-path-{free}-{nodes}"));
        program(&directory);
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("LSC_FRONT_DROP_NODES", nodes)
            .env_remove("LSC_BUILD_CACHE")
            .args(["build", "main.lsc", "-o", "out"]);
        if free.is_empty() {
            command.env_remove("LSC_FREE_OFF_PATH");
        } else {
            command.env("LSC_FREE_OFF_PATH", free);
        }
        let output = output_of(&mut command);
        assert_eq!(said(&output), "miss", "LSC_FREE_OFF_PATH={free:?} LSC_FRONT_DROP_NODES={nodes}");
        built.push(std::fs::read(directory.join("out")).unwrap());
    }
    for (i, bytes) in built.iter().enumerate().skip(1) {
        assert!(*bytes == built[0], "build {i} of the free-off-path switch gave other bytes");
    }
}

/// The join thread frees none of the entered runs' ops: `lowerDone` gives
/// them to the tasks that enter them (stacks.lsc, `enteringRuns`), so
/// the build's log line `lowerDone: N ops left for the join thread to
/// free` says 0. With `LSC_FREE_OFF_PATH=off` they stay with it, and the
/// line says more than 0, which shows the line counts something (a large app's
/// edit build's join thread spent about 130 ms freeing them, lower
/// swinging 150 ms with it).
#[test]
fn the_join_thread_has_no_entered_ops_left_to_free() {
    let mut left = vec![];
    for free in ["", "off"] {
        let directory = scratch(&format!("join-left-{free}"));
        program(&directory);
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env_remove("LSC_BUILD_CACHE")
            .args(["build", "main.lsc", "-o", "out"]);
        if free.is_empty() {
            command.env_remove("LSC_FREE_OFF_PATH");
        } else {
            command.env("LSC_FREE_OFF_PATH", free);
        }
        let output = output_of(&mut command);
        assert_eq!(said(&output), "miss", "LSC_FREE_OFF_PATH={free:?}");
        let err = text(&output.stderr);
        let line = err
            .lines()
            .find_map(|line| line.strip_prefix("lsc build: lowerDone: "))
            .unwrap_or_else(|| panic!("no `lowerDone:` line in: {err}"));
        let count: u64 = line
            .strip_suffix(" ops left for the join thread to free")
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| {
                panic!("`lowerDone:` did not count (this program must take the entered-runs path): {line}")
            });
        left.push(count);
    }
    assert_eq!(left[0], 0, "the join thread was left ops to free");
    assert!(left[1] > 0, "LSC_FREE_OFF_PATH=off left the join thread nothing to free: {left:?}");
}

/// `LSC_LINK_TIMES=on` (compiler/lsc/timings.lsc, `linkProbe`): a build
/// that misses prints a `lsc link times:` line for each section of the
/// `parse` phase, and a total that its sections add up to and that
/// `lsc timing: parse` holds; off prints none; the executable is the
/// same bytes either way.
#[test]
fn link_times_print_each_section_and_change_no_byte() {
    let ms = |err: &str, name: &str| -> i64 {
        let prefix = format!("lsc link times: {name} ");
        let line = err
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("no `{name}` line: {err}"));
        line[prefix.len()..].strip_suffix(" ms").unwrap().parse().unwrap()
    };
    let sections = [
        "setup",
        "tree read",
        "before link",
        "linkReadingFor",
        "hiddenScansSideBySide",
        "codec tree take",
        "link setup (hidden push, passes 0 to 3)",
        "join loop (pass 4)",
        "link digest and shadow",
        "linkRoutes",
        "linkCodecs (with its mode and prekey)",
        "link renames",
        "link after join (package rules, result)",
        "link stores",
        "remainder",
    ];
    let mut outputs: Vec<Vec<u8>> = Vec::new();
    for switch in ["on", "off", "unset"] {
        let directory = scratch(&format!("link-times-{switch}"));
        program(&directory);
        let mut command = Command::new(lsc_unbound());
        command
            .current_dir(&directory)
            .env("XDG_CACHE_HOME", directory.join("cache"))
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_RUN_CACHE")
            .env_remove("LSC_LINK_TIMES")
            .args(["build", "--timings", "main.lsc", "-o", "out"]);
        if switch != "unset" {
            command.env("LSC_LINK_TIMES", switch);
        }
        let output = output_of(&mut command);
        let err = text(&output.stderr);
        assert!(output.status.success(), "{err}");
        if switch == "on" {
            let total = ms(&err, "total");
            let sum: i64 = sections.iter().map(|name| ms(&err, name)).sum();
            // Each line rounds down to a millisecond.
            assert!(
                (total - sum).abs() <= sections.len() as i64,
                "sections {sum} ms, total {total} ms: {err}"
            );
            let parse = err
                .lines()
                .find_map(|line| {
                    line.strip_prefix("lsc timing: parse ").and_then(|rest| rest.strip_suffix(" ms"))
                })
                .unwrap_or_else(|| panic!("no parse lap: {err}"))
                .parse::<i64>()
                .unwrap();
            assert!(total <= parse + 5, "the sections ({total} ms) are within the lap ({parse} ms): {err}");
            assert!(
                parse - total <= 5,
                "the lap ({parse} ms) holds time no section does ({total} ms): {err}"
            );
        } else {
            assert!(!err.contains("lsc link times:"), "{switch}: {err}");
        }
        outputs.push(std::fs::read(directory.join("out")).unwrap());
    }
    assert_eq!(outputs[0], outputs[1], "the executable with the switch on and off");
    assert_eq!(outputs[1], outputs[2]);
}

/// `LSC_LINK_TIMES=on` where the link gives no probe back: a program with a
/// local named `uuid` links again without the unreached library module,
/// untimed inside (modules.lsc, `unreachedLibrary`), so `buildLinked` prints
/// the whole link as one `link join` section, none of the inner ones, and
/// the sections still add up to the total within the lap.
#[test]
fn link_times_give_one_link_join_section_where_the_link_gives_no_probe() {
    let directory = scratch("link-times-relink");
    program(&directory);
    std::fs::write(
        directory.join("util/util.lsc"),
        "pub fn greeting() -> str:\n  uuid = \"u\"\n  uuid + \"hello\"\n",
    )
    .unwrap();
    link_join_alone(&directory);
}

/// The same for the second link without `writeSecret`'s half (link.lsc,
/// `linkLoadedReusing`), which a program that spells
/// `stdio.output.writeSecret` and shadows every `stdio` makes.
#[test]
fn link_times_give_one_link_join_section_for_the_second_link_of_a_shadowed_write_secret() {
    let directory = scratch("link-times-secret");
    program(&directory);
    std::fs::write(
        directory.join("main.lsc"),
        "import util

struct Out:
  tag: str

  fn writeSecret(self, s: Secret<Bytes>) -> str:
    f'${self.tag} ${s}'

struct Io:
  output: Out

fn main[log]():
  stdio = Io(output: Out(tag: \"local\"))
  log(stdio.output.writeSecret(Secret(\"x\".bytes())))
  log(util.greeting())
",
    )
    .unwrap();
    link_join_alone(&directory);
}

/// Builds the program in `directory` with `LSC_LINK_TIMES=on`: one `link
/// join` section, none of the link's inner ones, and sections that add up
/// to the total within the lap.
fn link_join_alone(directory: &Path) {
    let mut command = Command::new(lsc_unbound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env("LSC_LINK_TIMES", "on")
        .args(["build", "--timings", "main.lsc", "-o", "out"]);
    let output = output_of(&mut command);
    let err = text(&output.stderr);
    assert!(output.status.success(), "{err}");
    let ms_of = |prefix: &str| -> Option<i64> {
        err.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(|rest| rest.strip_suffix(" ms").unwrap().parse().unwrap())
    };
    for inner in [
        "link setup (hidden push, passes 0 to 3)",
        "join loop (pass 4)",
        "linkRoutes",
        "linkCodecs (with its mode and prekey)",
    ] {
        assert!(ms_of(&format!("lsc link times: {inner} ")).is_none(), "{inner}: {err}");
    }
    let sections = [
        "setup",
        "tree read",
        "before link",
        "linkReadingFor",
        "hiddenScansSideBySide",
        "codec tree take",
        "link join",
        "link stores",
        "remainder",
    ];
    let sum: i64 = sections.iter().map(|name| ms_of(&format!("lsc link times: {name} ")).expect(name)).sum();
    let total = ms_of("lsc link times: total ").expect("total");
    let parse = ms_of("lsc timing: parse ").expect("parse lap");
    assert!((total - sum).abs() <= sections.len() as i64, "{sum} vs {total}: {err}");
    assert!(total <= parse + 5 && parse - total <= 5, "{total} vs lap {parse}: {err}");
}
