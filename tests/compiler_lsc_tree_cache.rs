//! lsc's tree cache (compiler/lsc/tree_cache.lsc): an edit build reads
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
//!    the kept tree under the text's key is not the parse;
//!    `LSC_SOURCES_CACHE=off` and `LSC_CODEC_TREE=off` neither
//!    read nor store it, and another `LSC_CODEC_TREE` value is refused;
//!    the tree and its pointer survive a prune at one byte; each build
//!    whose bytes the test checks gives a build's with no cache.
//! 8. Another program that asks for the same json codecs, built next in
//!    the same cache, reads the codecs' tree the first one kept
//!    (`LSC_LINK_ACROSS`, `closure` unset) and gives a build's bytes with
//!    no cache; `off` parses; another value is refused. A program that
//!    asks for other codecs parses them, and the first program built again
//!    reads its own tree, each with a build's bytes with no cache.

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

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
/// lsc another test thread just wrote is busy for a moment (ETXTBSY).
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

/// `lsc build main.lsc -o out` in `directory`, its cache in
/// `directory/cache`, with the cache's log and `vars`.
fn build_with(directory: &Path, vars: &[(&str, &str)]) -> Output {
    build_in(directory, &directory.join("cache"), "main.lsc", vars)
}

/// `lsc build <program> -o out` in `directory`, its cache in `cache`,
/// with the cache's log and `vars`.
fn build_in(directory: &Path, cache: &Path, program: &str, vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", cache)
        .env_remove("LSC_LINK_ACROSS")
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_SOURCES_CACHE")
        .env_remove("LSC_CODEC_TREE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(["build", program, "-o", "out"]))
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
  log(util.greeting())
  log(util.twice(3))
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
  log(util.greeting())
  listed <= fs.listInfo(\".\")
  if listed is IoError: log(\"no list\")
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
  log(stdio.output.writeSecret(Secret(\"x\".bytes())))
  log(util.greeting())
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
  log(json.encode<P>(P(name: \"ada\")))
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

/// The key the codec pointers in `directory/cache` name: each pointer
/// entry's meta file's first line is `lsc2-codec-pointer 1`
/// (tree_cache.lsc). A cache one program built holds its own pointer and
/// the home pointer (`LSC_LINK_ACROSS=closure`), which must name one key.
fn codec_pointer_key(directory: &Path) -> String {
    let dir = directory.join("cache/lsc/build");
    let mut keys: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
        if path.extension().is_none() && text(&meta).lines().next() == Some("lsc2-codec-pointer 1") {
            keys.push(text(&std::fs::read(&path).unwrap()).trim().to_string());
        }
    }
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 1, "the codec pointers in {} name one key: {keys:?}", dir.display());
    keys.remove(0)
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
    // modification time (cache.lsc, `programIdentity`), as a whole entry's
    // does; the move sets its status change time, which the meta file is
    // made to name too, as a program that could write the cache could.
    std::fs::rename(build.join(&old), build.join(&new)).unwrap();
    std::fs::rename(build.join(format!("{old}.meta")), build.join(format!("{new}.meta"))).unwrap();
    {
        use std::os::unix::fs::MetadataExt;
        let info = std::fs::metadata(build.join(&new)).unwrap();
        let meta = build.join(format!("{new}.meta"));
        let kept = std::fs::read_to_string(&meta).unwrap();
        let mut lines: Vec<&str> = kept.splitn(3, '\n').collect();
        let named = format!(
            "{} {} {} {}",
            info.size(),
            info.ino(),
            info.mtime() * 1_000_000_000 + info.mtime_nsec(),
            info.ctime() * 1_000_000_000 + info.ctime_nsec()
        );
        lines[1] = &named;
        std::fs::write(&meta, lines.join("\n")).unwrap();
        // And its seal made for it, as such a program could (cache.lsc,
        // `cacheSealedWrite`).
        cache_seal::reseal_meta(&meta);
    }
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

/// The json-using module every program of
/// `a_program_reads_the_codecs_tree_another_program_kept` imports, whose
/// codecs are named by its own tag, so each program writes the same codec
/// source.
const SHAPES: &str = "import lsc/json

pub struct P:
  name: str

pub fn encoded() -> str:
  r = json.encode<P>(P(name: \"ada\"))
  if r is str: return r
  \"error\"
";

/// A program that imports `SHAPES`, with a function of its own (`n`), as
/// `p<n>.lsc` in a folder of its own, `directory/p<n>`, built under the
/// cache `cache`: so each is another program, at another path, that asks
/// for the same codecs. The bytes it wrote, its log, and the bytes the same
/// program gives built with no cache.
fn across_outcome(
    directory: &Path,
    cache: &Path,
    n: usize,
    vars: &[(&str, &str)],
) -> (Vec<u8>, String, Vec<u8>) {
    let folder = directory.join(format!("p{n}"));
    let program = format!("p{n}.lsc");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(folder.join("shapes")).unwrap();
    std::fs::write(folder.join("shapes/shapes.lsc"), SHAPES).unwrap();
    let source =
        format!("import shapes\n\nfn main[log]():\n  log(shapes.encoded())\n\nfn other() -> int:\n  {n}\n");
    std::fs::write(folder.join(&program), source).unwrap();
    let output = build_in(&folder, cache, &program, vars);
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build of program {n} ({vars:?}) failed: {err}");
    let bytes = std::fs::read(folder.join("out")).unwrap();
    let fresh = build_in(&folder, &folder.join("cache"), &program, &[("LSC_BUILD_CACHE", "off")]);
    assert!(fresh.status.success(), "the build of program {n} with no cache failed: {}", text(&fresh.stderr));
    (bytes, err, std::fs::read(folder.join("out")).unwrap())
}

/// Programs at other paths that ask for the same codecs, built one after
/// another in one cache: the first parses the codecs and stores their
/// tree; the next (`LSC_LINK_ACROSS` unset, `closure`) reads that tree,
/// though it never built before, says so, and gives a build's bytes with
/// no cache; `LSC_LINK_ACROSS=off` parses; `LSC_CODEC_TREE=verify`
/// compares the other program's tree with the parse; another
/// `LSC_LINK_ACROSS` value is refused. A program that asks for other
/// codecs parses them, though the cache holds the others' tree, and the
/// first program built again reads its own tree, though the last kept is
/// another's: both give a build's bytes with no cache.
#[test]
fn a_program_reads_the_codecs_tree_another_program_kept() {
    let directory = scratch("codecs-across");
    let cache = directory.join("cache");
    let (bytes, first, fresh) = across_outcome(&directory, &cache, 1, &[]);
    assert!(bytes == fresh, "the first program gave other bytes");
    assert_eq!(codec_tree(&first), "parsed", "the first program parsed the codecs: {first}");
    let (bytes, second, fresh) = across_outcome(&directory, &cache, 2, &[]);
    assert!(bytes == fresh, "the second program gave other bytes");
    assert_eq!(
        codec_tree(&second),
        "read, from another program",
        "the second program read the first one's tree: {second}"
    );
    let (_, closure, _) = across_outcome(&directory, &cache, 3, &[("LSC_LINK_ACROSS", "closure")]);
    assert_eq!(codec_tree(&closure), "read, from another program", "closure is the unset mode: {closure}");
    let (bytes, off, fresh) = across_outcome(&directory, &cache, 4, &[("LSC_LINK_ACROSS", "off")]);
    assert!(bytes == fresh, "LSC_LINK_ACROSS=off gave other bytes");
    assert_eq!(codec_tree(&off), "parsed", "LSC_LINK_ACROSS=off parsed the codecs: {off}");
    let (bytes, verify, fresh) = across_outcome(&directory, &cache, 5, &[("LSC_CODEC_TREE", "verify")]);
    assert!(bytes == fresh, "verify gave other bytes");
    assert_eq!(codec_tree(&verify), "compared, from another program", "verify compared it: {verify}");
    let p6 = directory.join("p6");
    std::fs::create_dir_all(&p6).unwrap();
    std::fs::write(p6.join("p6.lsc"), CODEC_MAIN).unwrap();
    let refused = build_in(&p6, &cache, "p6.lsc", &[("LSC_LINK_ACROSS", "of")]);
    let err = text(&refused.stderr);
    assert!(!refused.status.success(), "LSC_LINK_ACROSS=of built: {err}");
    assert!(err.contains("LSC_LINK_ACROSS=of is not a mode"), "{err}");
    // A program that asks for other codecs, with no tree of its own: the
    // tree the others kept is not its text's, so it parses, and gives a
    // build's bytes with no cache.
    let built = build_in(&p6, &cache, "p6.lsc", &[]);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build of p6 failed: {err}");
    let bytes = std::fs::read(p6.join("out")).unwrap();
    assert_eq!(codec_tree(&err), "parsed", "p6, whose codecs are other, parsed them: {err}");
    let alone = build_in(&p6, &p6.join("cache"), "p6.lsc", &[("LSC_BUILD_CACHE", "off")]);
    assert!(alone.status.success(), "p6 with no cache failed: {}", text(&alone.stderr));
    assert!(bytes == std::fs::read(p6.join("out")).unwrap(), "p6 gave other bytes than with no cache");
    // The first program edited and built again, the last tree kept now
    // p6's: it reads its own, and gives a build's bytes with no cache.
    let p1 = directory.join("p1");
    let source =
        "import shapes\n\nfn main[log]():\n  log(shapes.encoded())\n\nfn other() -> int:\n  1\n\n// edit\n";
    std::fs::write(p1.join("p1.lsc"), source).unwrap();
    let built = build_in(&p1, &cache, "p1.lsc", &[]);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the second build of p1 failed: {err}");
    let bytes = std::fs::read(p1.join("out")).unwrap();
    assert_eq!(codec_tree(&err), "read", "p1 read its own tree: {err}");
    let alone = build_in(&p1, &p1.join("cache"), "p1.lsc", &[("LSC_BUILD_CACHE", "off")]);
    assert!(alone.status.success(), "p1 with no cache failed: {}", text(&alone.stderr));
    assert!(bytes == std::fs::read(p1.join("out")).unwrap(), "p1 gave other bytes than with no cache");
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
                let mut command = Command::new(lsc_bound());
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
