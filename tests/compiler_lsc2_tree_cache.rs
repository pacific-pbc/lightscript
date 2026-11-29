//! lsc2's tree cache (compiler/lsc2/tree_cache.lsc): an edit build reads
//! from the build cache the parsed tree of each module whose imports the
//! loader took from the imports memo, rather than parsing it again.
//!
//! 1. The first build parses every module, fills the memo and stores each
//!    tree (`LSC_TREE_STORE`); the later builds read the memo modules'
//!    trees, and each gives the bytes a build with no cache gives.
//! 2. The keys a build read or stored survive its prune, even at a limit
//!    of one byte, so the next edit build still reads the tree.
//! 3. A damaged entry, a byte changed in place, fails its seal and is a
//!    miss, not a failed build.
//! 4. `LSC_SOURCES_CACHE=verify` compares each tree read; `off` reads
//!    none; a value other than `off`, `verify` and `on` is refused.
//! 5. A hidden module the link adds (here `fs`, for `fs.listInfo`) has its
//!    tree stored once and read by the next build; a read renews its
//!    entry's time, and its key survives that build's prune at one byte.
//! 6. A program that spells `stdio.output.writeSecret` but shadows every
//!    `stdio` links again without `secret`'s write half: only that link's
//!    hidden trees count and are stored, once each.
//! 7. The json codecs the link writes:
//!    the first build parses them and stores their tree; an edit that
//!    leaves the codecs' source as it was reads the tree; an edit to a
//!    type a codec reads parses again; `LSC_CODEC_TREE=verify` and
//!    `LSC_SOURCES_CACHE=verify` compare it with the parse and say so,
//!    each skipping the whole-build lookup for an unchanged program and
//!    naming itself, and `LSC_CODEC_TREE=verify` fails the build where
//!    the kept tree under the text's key is not the parse; `LSC_SOURCES_CACHE=off` and `LSC_CODEC_TREE=off` neither
//!    read nor store it, and another `LSC_CODEC_TREE` value is refused;
//!    the tree and its pointer survive a prune at one byte; each build
//!    whose bytes the test checks gives a build's with no cache.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc2::cpu_limit::CheckedOutput;
use shared_lsc2::lsc2;

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-tree-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended, tried again where a copy of
/// lsc2 another test thread just wrote is busy for a moment (ETXTBSY).
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc2::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// `lsc build main.lsc -o out` in `directory`, its cache in
/// `directory/cache`, with the cache's log and `vars`.
fn build_with(directory: &Path, vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc2());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_SOURCES_CACHE")
        .env_remove("LSC_CODEC_TREE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(["build", "main.lsc", "-o", "out"]))
}

/// The bytes the build wrote and its log.
fn outcome(directory: &Path, vars: &[(&str, &str)]) -> (Vec<u8>, String) {
    let output = build_with(directory, vars);
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build ({vars:?}) failed: {err}");
    (std::fs::read(directory.join("out")).unwrap(), err)
}

/// The bytes a build of the same text with no cache at all writes.
fn fresh(directory: &Path) -> Vec<u8> {
    outcome(directory, &[("LSC_BUILD_CACHE", "off")]).0
}

/// From the log's `tree cache: <read> read, <parsed> parsed` line, or
/// (0, 0) where the build read and parsed none.
fn trees(log: &str) -> (usize, usize) {
    let Some(line) = log.lines().find_map(|line| line.strip_prefix("lsc build: tree cache: ")) else {
        return (0, 0);
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |at: usize| -> usize { words[at].parse().unwrap_or_else(|_| panic!("`{line}`, word {at}")) };
    (number(0), number(2))
}

const MAIN: &str = "import util

fn main[log]():
  _ <= log.out(util.greeting())
  _ <= log.out(util.twice(3))
";

const UTIL: &str = "pub fn greeting() -> str:
  \"hello\"

pub fn twice(n: int in 0..1000) -> int:
  n * 2
";

fn program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), UTIL).unwrap();
}

/// The root edited for build `n`: a comment line of its own at its end,
/// so only the root changes and `util` comes from the memo.
fn edit_root(directory: &Path, n: usize) {
    std::fs::write(directory.join("main.lsc"), format!("{MAIN}\n// edit {n}\n")).unwrap();
}

/// The tree cache's entries in `directory/cache` (tree_cache.lsc,
/// `treeCacheVersion`).
fn tree_entries(directory: &Path) -> Vec<PathBuf> {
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
            text(&meta).lines().next() == Some("lsc2-tree-cache 3")
        })
        .collect();
    out.sort();
    out
}

/// Three builds, each after an edit of the root: the first fills the memo
/// and stores the tree, the second and third read it. Gives the third
/// build's log.
fn read_after_store(directory: &Path, vars: &[(&str, &str)]) -> String {
    for n in 1..=2 {
        edit_root(directory, n);
        let (bytes, log) = outcome(directory, &[]);
        assert!(bytes == fresh(directory), "build {n} gave other bytes");
        if n == 2 {
            assert_eq!(trees(&log), (1, 0), "the second build read the tree the first stored: {log}");
        }
    }
    assert_eq!(tree_entries(directory).len(), 1, "util's tree, stored by the first build, is the one entry");
    edit_root(directory, 3);
    let (bytes, log) = outcome(directory, vars);
    assert!(bytes == fresh(directory), "the third build ({vars:?}) gave other bytes");
    log
}

#[test]
fn an_edit_build_reads_the_tree_it_stored() {
    let directory = scratch("read");
    program(&directory);
    let log = read_after_store(&directory, &[]);
    assert_eq!(trees(&log), (1, 0), "{log}");
}

#[test]
fn its_keys_survive_the_prune() {
    let directory = scratch("prune");
    program(&directory);
    let log = read_after_store(&directory, &[("LSC_BUILD_CACHE_MAX_BYTES", "1")]);
    assert_eq!(trees(&log), (1, 0), "{log}");
    assert_eq!(tree_entries(&directory).len(), 1, "the prune kept the tree it read");
    edit_root(&directory, 4);
    let (_, again) = outcome(&directory, &[]);
    assert_eq!(trees(&again), (1, 0), "the next build read it again: {again}");
}

#[test]
fn a_damaged_entry_is_a_miss() {
    let directory = scratch("damaged");
    program(&directory);
    read_after_store(&directory, &[]);
    let entry = tree_entries(&directory).pop().unwrap();
    let mut whole = std::fs::read(&entry).unwrap();
    // A byte inside the tree's codec bytes, before the 64-digit seal.
    let at = whole.len() / 2;
    whole[at] ^= 0x01;
    // The entry's file keeps its size and mode, so `cacheHit` finds it.
    let modified = std::fs::metadata(&entry).unwrap().modified().unwrap();
    std::fs::write(&entry, &whole).unwrap();
    let file = std::fs::File::options().write(true).open(&entry).unwrap();
    file.set_modified(modified).unwrap();
    drop(file);
    edit_root(&directory, 5);
    let (bytes, log) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "a damaged entry gave other bytes");
    assert_eq!(trees(&log).0, 0, "a damaged entry was read: {log}");
}

#[test]
fn verify_compares_and_off_reads_none() {
    let directory = scratch("modes");
    program(&directory);
    let log = read_after_store(&directory, &[("LSC_SOURCES_CACHE", "verify")]);
    assert!(log.contains("lsc build: tree cache verify: 1 compared"), "{log}");
    edit_root(&directory, 6);
    let (bytes, off) = outcome(&directory, &[("LSC_SOURCES_CACHE", "off")]);
    assert!(bytes == fresh(&directory), "off gave other bytes");
    assert_eq!(trees(&off), (0, 0), "{off}");
}

#[test]
fn an_unknown_mode_is_refused() {
    let directory = scratch("unknown");
    program(&directory);
    for cache in ["on", "off"] {
        let output = build_with(&directory, &[("LSC_SOURCES_CACHE", "verfy"), ("LSC_BUILD_CACHE", cache)]);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "LSC_BUILD_CACHE={cache}: built: {err}");
        assert!(err.contains("LSC_SOURCES_CACHE=verfy is not a mode"), "LSC_BUILD_CACHE={cache}: {err}");
    }
}

const HIDDEN_MAIN: &str = "import util

fn main[fs, log]():
  _ <= log.out(util.greeting())
  listed <= fs.listInfo(\".\")
  if listed is IoError: _ <= log.out(\"no list\")
";

/// From the log's `tree cache hidden: <read> read, <parsed> parsed` line,
/// or (0, 0) where the build read and parsed none.
fn hidden_trees(log: &str) -> (usize, usize) {
    let Some(line) = log.lines().find_map(|line| line.strip_prefix("lsc build: tree cache hidden: ")) else {
        return (0, 0);
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |at: usize| -> usize { words[at].parse().unwrap_or_else(|_| panic!("`{line}`, word {at}")) };
    (number(0), number(2))
}

#[test]
fn a_hidden_module_is_stored_once_then_read() {
    let directory = scratch("hidden");
    program(&directory);
    std::fs::write(directory.join("main.lsc"), HIDDEN_MAIN).unwrap();
    let (bytes, first) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the first build gave other bytes");
    let parsed = hidden_trees(&first);
    assert!(parsed.0 == 0 && parsed.1 >= 1, "the first build parsed the hidden module: {first}");
    std::fs::write(directory.join("main.lsc"), format!("{HIDDEN_MAIN}\n// edit\n")).unwrap();
    let (bytes, second) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the second build gave other bytes");
    assert_eq!(hidden_trees(&second), (parsed.1, 0), "the second build read it: {second}");
    std::fs::write(directory.join("main.lsc"), format!("{HIDDEN_MAIN}\n// edit 2\n")).unwrap();
    let (_, verify) = outcome(&directory, &[("LSC_SOURCES_CACHE", "verify")]);
    assert_eq!(hidden_trees(&verify).0, parsed.1, "verify compared it: {verify}");
}

#[test]
fn a_hidden_tree_survives_the_prune_and_its_time_is_renewed() {
    let directory = scratch("hidden-prune");
    program(&directory);
    std::fs::write(directory.join("main.lsc"), HIDDEN_MAIN).unwrap();
    let (_, first) = outcome(&directory, &[]);
    let stored = hidden_trees(&first).1;
    assert!(stored >= 1, "the first build parsed the hidden module: {first}");
    // Every entry's meta time set far back, so a read that renews it shows.
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    // After the first build the entries are the hidden modules' and `util`'s:
    // the loader parsed `util` itself, with no memo yet, and its tree is
    // stored as well (`LSC_TREE_STORE`).
    let hidden = tree_entries(&directory);
    let entries = stored + 1;
    assert_eq!(hidden.len(), entries, "the first build stored the hidden trees and util's");
    for entry in &hidden {
        let meta = std::fs::File::options().write(true).open(entry.with_extension("meta")).unwrap();
        meta.set_modified(old).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), format!("{HIDDEN_MAIN}\n// edit\n")).unwrap();
    let (_, second) = outcome(&directory, &[("LSC_BUILD_CACHE_MAX_BYTES", "1")]);
    assert_eq!(hidden_trees(&second), (stored, 0), "the second build read it: {second}");
    let renewed = hidden
        .iter()
        .filter(|entry| std::fs::metadata(entry.with_extension("meta")).unwrap().modified().unwrap() > old)
        .count();
    assert_eq!(renewed, entries, "the read renewed the hidden trees' and util's times");
    std::fs::write(directory.join("main.lsc"), format!("{HIDDEN_MAIN}\n// edit 2\n")).unwrap();
    let (_, third) = outcome(&directory, &[]);
    assert_eq!(hidden_trees(&third), (stored, 0), "the prune at 1 byte kept them: {third}");
}

#[test]
fn an_entry_found_present_has_its_time_renewed() {
    let directory = scratch("present-renew");
    program(&directory);
    let (_, first) = outcome(&directory, &[]);
    assert_eq!(trees(&first), (0, 0), "{first}");
    let entries = tree_entries(&directory);
    assert_eq!(entries.len(), 1, "the first build stored util's tree");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    let meta = std::fs::File::options().write(true).open(entries[0].with_extension("meta")).unwrap();
    meta.set_modified(old).unwrap();
    // Without the import memo the loader parses `util` again, so its tree
    // is found present, not read, and the build stores nothing.
    std::fs::remove_file(directory.join("cache/lsc/build/imports-memo-2")).unwrap();
    edit_root(&directory, 1);
    let (bytes, second) = outcome(&directory, &[("LSC_BUILD_CACHE_MAX_BYTES", "1")]);
    assert!(bytes == fresh(&directory), "the second build gave other bytes");
    assert_eq!(trees(&second), (0, 0), "the loader parsed util, so none was read: {second}");
    assert_eq!(tree_entries(&directory), entries, "the same one entry, kept by the prune");
    let time = std::fs::metadata(entries[0].with_extension("meta")).unwrap().modified().unwrap();
    assert!(time > old, "the build that found it present renewed its time");
}

/// tests/programs/secret-shadowed-stdio-modules.lsc's case, with `util`
/// for its import: its own `stdio` keeps `output.writeSecret` its own, so
/// the link runs again without the hidden `secret` module's write half
/// (link.lsc, `linkLoadedReusing`).
const SECRET_MAIN: &str = "import util

struct Out:
  tag: str

  fn writeSecret(self, s: Secret<Bytes>) -> str:
    f'${self.tag} ${s}'

struct Io:
  output: Out

fn main[log]():
  stdio = Io(output: Out(tag: \"local\"))
  _ <= log.out(stdio.output.writeSecret(Secret(\"x\".bytes())))
  _ <= log.out(util.greeting())
";

#[test]
fn the_secret_relink_counts_and_stores_each_hidden_tree_once() {
    let directory = scratch("secret-relink");
    program(&directory);
    std::fs::write(directory.join("main.lsc"), SECRET_MAIN).unwrap();
    let (bytes, first) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the first build gave other bytes");
    // The kept link's one hidden module is `secret` without its write
    // half; the first pass's `secret`, with the half joined into its text,
    // has another key. With no memo yet the loader parsed `util` itself,
    // and its tree is stored too: two entries, the kept link's and
    // `util`'s. Without the relink's fresh count these would be (0, 2), 3
    // and (2, 0).
    assert_eq!(hidden_trees(&first), (0, 1), "the kept link's one hidden tree: {first}");
    assert_eq!(tree_entries(&directory).len(), 2, "the kept link's entry and util's");
    std::fs::write(directory.join("main.lsc"), format!("{SECRET_MAIN}\n// edit\n")).unwrap();
    let (_, second) = outcome(&directory, &[]);
    assert_eq!(hidden_trees(&second), (1, 0), "the second build read the one tree: {second}");
}

const CODEC_MAIN: &str = "import lsc/json

struct P:
  name: str

fn main[log]() -> null | json.JsonError:
  _ <= log.out(json.encode<P>(P(name: \"ada\")))
";

/// The log's `tree cache codecs: <read|parsed...>` line's rest, or "".
fn codec_tree(log: &str) -> String {
    log.lines().find_map(|line| line.strip_prefix("lsc build: tree cache codecs: ")).unwrap_or("").to_string()
}

/// `CODEC_MAIN`'s text with an edit of its own at its end, so no build
/// is served whole by the build cache.
fn edit_codecs(directory: &Path, base: &str, n: usize) {
    std::fs::write(directory.join("main.lsc"), format!("{base}\n// edit {n}\n")).unwrap();
}

#[test]
fn the_codecs_tree_is_stored_then_read_until_a_type_it_reads_changes() {
    let directory = scratch("codecs");
    std::fs::write(directory.join("main.lsc"), CODEC_MAIN).unwrap();
    let (bytes, first) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the first build gave other bytes");
    assert_eq!(codec_tree(&first), "parsed", "the first build parsed the codecs: {first}");
    edit_codecs(&directory, CODEC_MAIN, 1);
    let (bytes, second) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the second build gave other bytes");
    assert_eq!(codec_tree(&second), "read", "the second build read the codecs' tree: {second}");
    edit_codecs(&directory, CODEC_MAIN, 2);
    let (_, verify) = outcome(&directory, &[("LSC_CODEC_TREE", "verify")]);
    assert_eq!(codec_tree(&verify), "compared", "LSC_CODEC_TREE=verify compared it: {verify}");
    edit_codecs(&directory, CODEC_MAIN, 3);
    let (_, sources_verify) = outcome(&directory, &[("LSC_SOURCES_CACHE", "verify")]);
    assert_eq!(
        codec_tree(&sources_verify),
        "compared",
        "LSC_SOURCES_CACHE=verify compared it: {sources_verify}"
    );
    // An unchanged program under either `verify` still links, so still
    // compares, and the skipped lookup names the variable that set it.
    let (_, again) = outcome(&directory, &[("LSC_SOURCES_CACHE", "verify")]);
    assert_eq!(
        codec_tree(&again),
        "compared",
        "LSC_SOURCES_CACHE=verify skipped the kept executable: {again}"
    );
    assert!(
        again.contains("lsc build: cache lookup skipped: LSC_SOURCES_CACHE=verify"),
        "the skip names LSC_SOURCES_CACHE: {again}"
    );
    let (_, again) = outcome(&directory, &[("LSC_CODEC_TREE", "verify")]);
    assert_eq!(codec_tree(&again), "compared", "LSC_CODEC_TREE=verify skipped the kept executable: {again}");
    assert!(
        again.contains("lsc build: cache lookup skipped: LSC_CODEC_TREE=verify"),
        "the skip names LSC_CODEC_TREE: {again}"
    );
    edit_codecs(&directory, CODEC_MAIN, 4);
    let (bytes, off) = outcome(&directory, &[("LSC_SOURCES_CACHE", "off")]);
    assert!(bytes == fresh(&directory), "LSC_SOURCES_CACHE=off gave other bytes");
    assert_eq!(codec_tree(&off), "", "LSC_SOURCES_CACHE=off neither read nor stored it: {off}");
    edit_codecs(&directory, CODEC_MAIN, 5);
    let (bytes, codec_off) = outcome(&directory, &[("LSC_CODEC_TREE", "off")]);
    assert!(bytes == fresh(&directory), "LSC_CODEC_TREE=off gave other bytes");
    assert_eq!(codec_tree(&codec_off), "", "LSC_CODEC_TREE=off neither read nor stored it: {codec_off}");
    edit_codecs(&directory, CODEC_MAIN, 6);
    let refused = build_with(&directory, &[("LSC_CODEC_TREE", "of")]);
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "LSC_CODEC_TREE=of built: {err}");
    assert!(err.contains("LSC_CODEC_TREE=of is not a mode"), "{err}");
    // A field added to `P` changes the codec's source: a miss, then a read.
    let changed = CODEC_MAIN.replace("  name: str\n", "  name: str\n  age: int = 0\n");
    std::fs::write(directory.join("main.lsc"), &changed).unwrap();
    let (bytes, third) = outcome(&directory, &[]);
    assert!(bytes == fresh(&directory), "the changed type's build gave other bytes");
    assert_eq!(codec_tree(&third), "parsed", "a changed type parsed the codecs again: {third}");
    edit_codecs(&directory, &changed, 7);
    let (_, fourth) = outcome(&directory, &[]);
    assert_eq!(codec_tree(&fourth), "read", "then read the new tree: {fourth}");
}

/// The key the codec pointer in `directory/cache` names: its entry's meta
/// file's first line is `lsc2-codec-pointer 1` (tree_cache.lsc).
fn codec_pointer_key(directory: &Path) -> String {
    let dir = directory.join("cache/lsc/build");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
        if path.extension().is_none() && text(&meta).lines().next() == Some("lsc2-codec-pointer 1") {
            return text(&std::fs::read(&path).unwrap()).trim().to_string();
        }
    }
    panic!("no codec pointer in {}", dir.display());
}

#[test]
fn verify_fails_a_kept_codec_tree_that_is_not_the_parse() {
    let directory = scratch("codecs-wrong");
    let build = directory.join("cache/lsc/build");
    // The tree of `CODEC_MAIN`'s codecs, under its key.
    std::fs::write(directory.join("main.lsc"), CODEC_MAIN).unwrap();
    let (_, first) = outcome(&directory, &[]);
    assert_eq!(codec_tree(&first), "parsed", "{first}");
    let old = codec_pointer_key(&directory);
    // Another type's codecs, under another key, which the pointer names.
    let changed = CODEC_MAIN.replace("  name: str\n", "  name: str\n  age: int = 0\n");
    std::fs::write(directory.join("main.lsc"), &changed).unwrap();
    let (_, second) = outcome(&directory, &[]);
    assert_eq!(codec_tree(&second), "parsed", "{second}");
    let new = codec_pointer_key(&directory);
    assert_ne!(old, new, "the changed type's codecs have another key");
    // The new key's entry made to hold the old tree, whole and sealed: a
    // kept tree that is not the parse of the text its key names. Moved, not
    // copied, so its meta file still names the program's size, inode and
    // time (cache.lsc, `programIdentity`), as a whole entry's does.
    std::fs::rename(build.join(&old), build.join(&new)).unwrap();
    std::fs::rename(build.join(format!("{old}.meta")), build.join(format!("{new}.meta"))).unwrap();
    edit_codecs(&directory, &changed, 1);
    let output = build_with(&directory, &[("LSC_CODEC_TREE", "verify")]);
    let err = text(&output.stderr);
    assert!(!output.status.success(), "verify built over a wrong kept tree: {err}");
    assert!(err.contains("the kept tree of the json codecs differs from their parse"), "{err}");
}

#[test]
fn the_codecs_tree_survives_the_prune() {
    let directory = scratch("codecs-prune");
    std::fs::write(directory.join("main.lsc"), CODEC_MAIN).unwrap();
    let (_, first) = outcome(&directory, &[]);
    assert_eq!(codec_tree(&first), "parsed", "the first build parsed the codecs: {first}");
    std::fs::write(directory.join("main.lsc"), format!("{CODEC_MAIN}\n// edit\n")).unwrap();
    let (_, second) = outcome(&directory, &[("LSC_BUILD_CACHE_MAX_BYTES", "1")]);
    assert_eq!(codec_tree(&second), "read", "the second build read it: {second}");
    std::fs::write(directory.join("main.lsc"), format!("{CODEC_MAIN}\n// edit 2\n")).unwrap();
    let (_, third) = outcome(&directory, &[]);
    assert_eq!(codec_tree(&third), "read", "the prune at 1 byte kept the tree and its pointer: {third}");
}

/// The log's `codecs tree read: <early|in place>` line's rest, or "".
fn codec_read(log: &str) -> String {
    log.lines().find_map(|line| line.strip_prefix("lsc build: codecs tree read: ")).unwrap_or("").to_string()
}

/// The codecs' kept tree is read in a task the build starts
/// before its tree fill (`LSC_CODEC_TREE_EARLY`, on unset), and the link
/// takes that read: the log says `codecs tree read: early`, for a build of
/// one file and for one of several files (a loaded program, `buildLoaded`).
/// With `off`, or with 4 workers, the link reads in place and says so. Either way an edit
/// build reads the kept tree and gives the same bytes as a build with no
/// cache.
#[test]
fn the_codec_tree_read_early_or_in_place_gives_the_same_bytes() {
    // Workers set, as the runtime sizes them, so the case holds on any
    // host: 8 starts the read early, 4 reads in place as on main
    // (`codecTreeEarlyMinWorkers`).
    for (early, workers, said) in [("", "8", "early"), ("off", "8", "in place"), ("", "4", "in place")] {
        for several in [false, true] {
            let directory = scratch(&format!("codecs-early-{early}-{workers}-{several}"));
            std::fs::write(directory.join("main.lsc"), CODEC_MAIN).unwrap();
            let mut vars: Vec<(&str, &str)> = vec![("LSC_CPU_WORKERS", workers)];
            if !early.is_empty() {
                vars.push(("LSC_CODEC_TREE_EARLY", early));
            }
            let build = |directory: &Path, vars: &[(&str, &str)]| -> (Vec<u8>, String) {
                if !several {
                    return outcome(directory, vars);
                }
                std::fs::write(directory.join("other.lsc"), "fn other() -> int:\n  1\n").unwrap();
                let mut command = Command::new(lsc2());
                command
                    .current_dir(directory)
                    .env("XDG_CACHE_HOME", directory.join("cache"))
                    .env("LSC_BUILD_CACHE_LOG", "1")
                    .env_remove("LSC_BUILD_CACHE")
                    .env_remove("LSC_SOURCES_CACHE")
                    .env_remove("LSC_CODEC_TREE")
                    .env_remove("LSC_RUN_CACHE_MAX_BYTES")
                    .env_remove("LSC_BUILD_CACHE_MAX_BYTES");
                for (name, value) in vars {
                    command.env(name, value);
                }
                let output = output_of(command.args(["build", "main.lsc", "other.lsc", "-o", "out"]));
                let err = text(&output.stderr);
                assert!(output.status.success(), "the build of two files ({vars:?}) failed: {err}");
                (std::fs::read(directory.join("out")).unwrap(), err)
            };
            let (_, first) = build(&directory, &vars);
            assert_eq!(
                codec_tree(&first),
                "parsed",
                "{early:?} {workers} {several}: the first build parsed the codecs: {first}"
            );
            assert_eq!(
                codec_read(&first),
                said,
                "{early:?} {workers} {several}: the first build's read: {first}"
            );
            edit_codecs(&directory, CODEC_MAIN, 1);
            let (bytes, second) = build(&directory, &vars);
            assert_eq!(
                codec_tree(&second),
                "read",
                "{early:?} {workers} {several}: the edit build read the kept tree: {second}"
            );
            assert_eq!(
                codec_read(&second),
                said,
                "{early:?} {workers} {several}: the edit build's read: {second}"
            );
            let mut off = vars.clone();
            off.push(("LSC_BUILD_CACHE", "off"));
            let (fresh_bytes, _) = build(&directory, &off);
            assert!(bytes == fresh_bytes, "{early:?} {workers} {several}: the edit build gave other bytes");
        }
    }
}

/// A build refused after the early read has started and before
/// the link takes it ends with its refusal and writes nothing: the task
/// that reads the codecs' tree is waited for, and nothing hangs on its
/// channel, with the read early or in place, and on a second, cached run.
/// The refusal is the read-overrides list's that does not parse, which
/// `buildFrom` gives before `buildLinked` (`overridesRefusalIn`), so the log
/// has no `codecs tree read:` line. (A list entry whose effects differ is
/// refused by the check, after the link.) A task that never ended would
/// end the build as the runtime's `deadlock: every task is waiting`.
#[test]
fn a_build_refused_before_the_link_ends_with_the_codec_read_waited() {
    let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/catalog/shop");
    for early in ["", "off"] {
        let directory = scratch(&format!("codecs-early-refused-{early}"));
        std::fs::create_dir_all(directory.join("orders")).unwrap();
        std::fs::copy(shop.join("main.lsc"), directory.join("main.lsc")).unwrap();
        std::fs::copy(shop.join("orders/orders.lsc"), directory.join("orders/orders.lsc")).unwrap();
        std::fs::write(directory.join("catalog-read-overrides.toml"), "[[override]]\nop = orders.rate\n")
            .unwrap();
        // 8 workers, so the read starts early on any host (`codecTreeEarlyMinWorkers`).
        let mut vars: Vec<(&str, &str)> = vec![("LSC_CPU_WORKERS", "8")];
        if !early.is_empty() {
            vars.push(("LSC_CODEC_TREE_EARLY", early));
        }
        for round in 0..2 {
            let got = build_with(&directory, &vars);
            let err = text(&got.stderr);
            assert_eq!(got.status.code(), Some(1), "{early:?} round {round}: {err}");
            assert!(err.contains("lsc build: cache miss"), "{early:?} round {round}: no cache miss: {err}");
            assert!(
                err.contains("catalog-read-overrides.toml"),
                "{early:?} round {round}: not the list's refusal: {err}"
            );
            assert!(!err.contains("deadlock"), "{early:?} round {round}: a task never ended: {err}");
            assert_eq!(codec_read(&err), "", "{early:?} round {round}: the build reached the link: {err}");
            assert!(!directory.join("out").exists(), "{early:?} round {round}: a refused build wrote out");
        }
    }
}
