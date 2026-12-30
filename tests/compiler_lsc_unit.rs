//! lsc's own unit tests: the `describe` and `it` blocks of every test file
//! of compiler/lsc, `*.test.lsc`, which build with the folder's other
//! files and so see its private functions (docs/l10-test-tool.md). Each
//! test file says what it covers in its own top comment, so adding one
//! needs no line here. Every other build of compiler/lsc, lsc's and
//! lsc2's own, leaves the test files out.
//!
//! The `lsc` under test (`lsc_test_compiler::path()`) builds and runs them,
//! with a cache home of the test's own, so the build of all of lsc leaves
//! the user's run cache alone. Its `lsc test --list` must name, for each
//! test file the folder holds, at least as many tests as the file has lines
//! that open an `it` block (`unlisted`), so a run that leaves out a test
//! file, or some of its tests, fails.
//!
//! The same runs for compiler/lscinstall, the install library that
//! the installer and `lsc update` share: `lsc update`
//! takes its manifest parser, layout, lock, checks and helpers, and is
//! to share the rest. It is a
//! manifest package, whose tests are the package-less folder
//! compiler/lscinstall/tests, which takes the package by its deps.lsc and
//! sees its `pub` names.
//!
//! Beside them, a guard reads compiler/lsc's sources: every string that
//! says `yet` is a refusal at a gap of lsc2's own, with the gap's mark,
//! ` [lsc gap]`, or a stand-aside, or is listed with why it is neither
//! (`NOT_GAPS`), so a new refusal of something lsc has not ported cannot
//! miss the mark and pass for an error in the user's program: a marked
//! error passes through as it is, mark and all, and `stoodAside`
//! (compiler/lsc/front.lsc) counts it as lsc's gap, apart from the
//! stand-aside lines that `lsc` rewrites as `lsc does not support <what>
//! yet`. The guard on the heap's `grow` helper read the Rust parser's syntax trees, and went
//! with the Rust lsc's sources.

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;
#[path = "support/docstrings.rs"]
mod docstrings;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cpu_limit::CheckedOutput;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// `lsc test <args> <targets>` from the repository, with `cache` as its
/// cache home: a folder, or some of its test files.
fn lsc_test(root: &Path, cache: &Path, args: &[&str], targets: &[String]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg("test")
        .args(args)
        .args(targets)
        .current_dir(root)
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .env_remove("LSC_RUN_CACHE_READ")
        .checked_output()
}

/// compiler/lsc's test files run in eight shards, each with its own
/// cold cache and build. The Dec 29 2026 build-host measurement found
/// 781 s of file execution and a 67 s build for the whole folder. The
/// longest file took 217.2 s in the later cold-shard profile (205.7 s
/// in the whole-folder run). More shards cannot split that file, but each
/// would pay for another compiler test build.
/// Kill switch: `LSC_UNIT_SHARDS=whole` runs the whole folder in shard 0,
/// as before, and the other shards pass with nothing to do. For our CI
/// that is a line `LSC_UNIT_SHARDS = "whole"` in .cargo/config.toml's
/// `[env]`, which nextest reads where our CI runs it: a commit, landed as
/// any other; locally, set it in the shell.
const LSC_UNIT_SHARDS: usize = 8;

/// File execution seconds, rounded up, from `lsc test --file-times` on
/// eight-core Linux PR reservations, Dec 29 2026. The whole-folder profile
/// uses default workers; canonical_instance_name, lsco_v2_cli,
/// stdio_inherited and query_stdio use the later cold-shard 6/7 profile
/// with CI's two workers and one check job. That profile exposes compiler
/// builds that the whole-folder run's shared cache had warmed. Files below
/// 1.5 s keep weight one. `lsc_unit_share` deals longest first to the least
/// loaded share. These exclude the test-program build each shard also pays.
const LSC_UNIT_SLOW: &[(&str, u32)] = &[
    ("canonical_instance_name.test.lsc", 218),
    ("lsco_v2_cli.test.lsc", 134),
    ("stdio_inherited.test.lsc", 92),
    ("query_stdio.test.lsc", 78),
    ("check_file.test.lsc", 65),
    ("waits_declared.test.lsc", 62),
    ("compile_cli.test.lsc", 56),
    ("check_file_json_encode.test.lsc", 45),
    ("coverage_cli.test.lsc", 38),
    ("append_chains.test.lsc", 20),
    ("fix_unplaced.test.lsc", 18),
    ("check_file_json.test.lsc", 16),
    ("sym_arena_tree.test.lsc", 16),
    ("checked_codec.test.lsc", 11),
    ("proc_pipes.test.lsc", 9),
    ("daemon_intradir_deps.test.lsc", 8),
    ("embedded_units.test.lsc", 8),
    ("server.test.lsc", 7),
    ("union_unify.test.lsc", 7),
    ("falsifier_switches.test.lsc", 6),
    ("query.test.lsc", 6),
    ("release_outline.test.lsc", 6),
    ("check_file_proc_hash.test.lsc", 5),
    ("reach.test.lsc", 5),
    ("retain_outline.test.lsc", 5),
    ("static_if.test.lsc", 5),
    ("type_ref.test.lsc", 5),
    ("assign_in_place.test.lsc", 4),
    ("cache_prune.test.lsc", 4),
    ("link_patch.test.lsc", 4),
    ("run_flight.test.lsc", 4),
    ("append_rest.test.lsc", 3),
    ("bind_batch.test.lsc", 3),
    ("fix_inline_contracts.test.lsc", 3),
    ("query_confinement.test.lsc", 3),
    ("source_units.test.lsc", 3),
    ("fix_waits_sig.test.lsc", 2),
    ("method_kinds.test.lsc", 2),
    ("operation_lists.test.lsc", 2),
    ("run_build_cache.test.lsc", 2),
];

/// The test files of compiler/lsc that shard `shard` of `shards` runs:
/// the files of `files` dealt longest first (`LSC_UNIT_SLOW`, else one
/// second), each to the share with the least time so far, ties to the
/// lowest share, names in order within a weight.
fn lsc_unit_share(files: &[String], shard: usize, shards: usize) -> Vec<String> {
    share_by_weight(files, LSC_UNIT_SLOW, shard, shards)
}

/// `lsc_unit_share` with its weights given: `slow`'s files weigh their
/// seconds, every other file one.
fn share_by_weight(files: &[String], slow: &[(&str, u32)], shard: usize, shards: usize) -> Vec<String> {
    let weight = |name: &str| slow.iter().find(|(f, _)| *f == name).map_or(1, |(_, s)| *s);
    let mut order: Vec<&String> = files.iter().collect();
    order.sort_by(|a, b| weight(b).cmp(&weight(a)).then(a.cmp(b)));
    let mut load = vec![0u32; shards];
    let mut mine = Vec::new();
    for name in order {
        let to = (0..shards).min_by_key(|&k| (load[k], k)).unwrap();
        load[to] += weight(name);
        if to == shard {
            mine.push(name.clone());
        }
    }
    mine.sort();
    mine
}

/// One shard of compiler/lsc's unit tests (`LSC_UNIT_SHARDS`).
fn lsc_unit_shard(shard: usize) {
    let dir = "compiler/lsc";
    let scratch = format!("compiler_lsc_unit_shard_{shard}");
    if std::env::var("LSC_UNIT_SHARDS").as_deref() == Ok("whole") {
        if shard == 0 {
            unit_tests_pass(dir, &scratch);
        }
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let all: Vec<String> = test_files(&root.join(dir)).into_iter().map(|(name, _)| name).collect();
    let mine = lsc_unit_share(&all, shard, LSC_UNIT_SHARDS);
    if mine.is_empty() {
        return;
    }
    unit_files_pass(dir, &scratch, &mine);
}

macro_rules! lsc_unit_shards {
    ($($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that the `the_lsc_unit_tests_pass_shard_*` tests take.
        const LSC_UNIT_LISTED: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                lsc_unit_shard($shard);
            }
        )*
    };
}

lsc_unit_shards!(
    the_lsc_unit_tests_pass_shard_0: 0,
    the_lsc_unit_tests_pass_shard_1: 1,
    the_lsc_unit_tests_pass_shard_2: 2,
    the_lsc_unit_tests_pass_shard_3: 3,
    the_lsc_unit_tests_pass_shard_4: 4,
    the_lsc_unit_tests_pass_shard_5: 5,
    the_lsc_unit_tests_pass_shard_6: 6,
    the_lsc_unit_tests_pass_shard_7: 7,
);

/// The shards take every compiler test file exactly once, no shard is
/// empty, and each weight names an existing file once with positive time.
/// The longest file stays alone; other weighted files may share a shard.
#[test]
fn the_lsc_unit_shards_take_each_test_file_once() {
    assert_eq!(LSC_UNIT_LISTED, (0..LSC_UNIT_SHARDS).collect::<Vec<_>>());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut all: Vec<String> =
        test_files(&root.join("compiler/lsc")).into_iter().map(|(name, _)| name).collect();
    all.sort();
    let mut taken: Vec<String> =
        (0..LSC_UNIT_SHARDS).flat_map(|k| lsc_unit_share(&all, k, LSC_UNIT_SHARDS)).collect();
    taken.sort();
    assert_eq!(taken, all);
    for (name, _) in LSC_UNIT_SLOW {
        assert!(
            all.iter().any(|f| f == name),
            "LSC_UNIT_SLOW names {name}, which compiler/lsc does not hold"
        );
    }
    let shards: Vec<Vec<String>> =
        (0..LSC_UNIT_SHARDS).map(|k| lsc_unit_share(&all, k, LSC_UNIT_SHARDS)).collect();
    assert!(shards.iter().all(|share| !share.is_empty()), "an empty compiler unit shard");
    let mut weighted: Vec<&str> = LSC_UNIT_SLOW.iter().map(|(name, _)| *name).collect();
    weighted.sort_unstable();
    weighted.dedup();
    assert_eq!(weighted.len(), LSC_UNIT_SLOW.len(), "a file is weighted twice");
    assert!(LSC_UNIT_SLOW.iter().all(|(_, seconds)| *seconds > 0), "a zero execution weight");
    let longest = LSC_UNIT_SLOW.iter().max_by_key(|(_, seconds)| seconds).unwrap().0;
    let longest_share = shards.iter().find(|share| share.iter().any(|name| name == longest)).unwrap();
    assert_eq!(longest_share, &[longest]);
}

/// The dealing: longest first, each to the least loaded share. With `a`
/// at 5 and the rest at 1 over 2 shares, `a` goes alone, where a deal by
/// name alone would give `[a, c, e]` and `[b, d]`; with no weights it is
/// that deal by name.
#[test]
fn lsc_unit_share_deals_by_weight() {
    let files: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect();
    let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let weighted: Vec<Vec<String>> = (0..2).map(|k| share_by_weight(&files, &[("a", 5)], k, 2)).collect();
    assert_eq!(weighted, [names(&["a"]), names(&["b", "c", "d", "e"])]);
    let plain: Vec<Vec<String>> = (0..2).map(|k| share_by_weight(&files, &[], k, 2)).collect();
    assert_eq!(plain, [names(&["a", "c", "e"]), names(&["b", "d"])]);
}

#[test]
fn the_lscinstall_unit_tests_pass() {
    unit_tests_pass("compiler/lscinstall/tests", "compiler_lscinstall_unit");
}

/// `lsc test` of `dir` passes with a cache home of its own, under
/// `scratch`, and `lsc test --list` leaves out no test of its files
/// (`unlisted`).
fn unit_tests_pass(dir: &str, scratch: &str) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cache = target_tmpdir().join(scratch).join("cache");
    let _ = std::fs::remove_dir_all(&cache);
    std::fs::create_dir_all(&cache).unwrap();
    let target = [dir.to_string()];
    let run = lsc_test(&root, &cache, &["--timeout", "10m"], &target);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "lsc test {dir}:\n{stdout}{stderr}");
    let listed = lsc_test(&root, &cache, &["--list"], &target);
    let names = String::from_utf8_lossy(&listed.stdout);
    let files = test_files(&root.join(dir));
    assert!(!files.is_empty(), "{dir} holds no *.test.lsc file");
    let missed = unlisted(dir, &files, &names);
    assert!(
        missed.is_empty(),
        "lsc test --list {dir} leaves out tests of these test files:\n{}\nIts output:\n{names}{}",
        missed.join("\n"),
        String::from_utf8_lossy(&listed.stderr)
    );
}

/// `unit_tests_pass` for some of `dir`'s test files (`names`): `lsc test`
/// of those files passes with a cache home of its own, and `lsc test
/// --list` of them names each one's tests.
fn unit_files_pass(dir: &str, scratch: &str, names: &[String]) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cache = target_tmpdir().join(scratch).join("cache");
    let _ = std::fs::remove_dir_all(&cache);
    std::fs::create_dir_all(&cache).unwrap();
    let targets: Vec<String> = names.iter().map(|name| format!("{dir}/{name}")).collect();
    let run = lsc_test(&root, &cache, &["--timeout", "10m"], &targets);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "lsc test {}:\n{stdout}{stderr}", targets.join(" "));
    let listed = lsc_test(&root, &cache, &["--list"], &targets);
    let listing = String::from_utf8_lossy(&listed.stdout);
    let files: Vec<(String, usize)> =
        test_files(&root.join(dir)).into_iter().filter(|(name, _)| names.contains(name)).collect();
    assert_eq!(files.len(), names.len(), "{dir} does not hold each of {names:?}");
    let missed = unlisted(dir, &files, &listing);
    assert!(
        missed.is_empty(),
        "lsc test --list {} leaves out tests of these test files:\n{}\nIts output:\n{listing}{}",
        targets.join(" "),
        missed.join("\n"),
        String::from_utf8_lossy(&listed.stderr)
    );
}

/// Whether `line`, of a test file, opens an `it` block: it starts, after its
/// indentation, with `it` and a String literal (docs/l10-test-tool.md, "A
/// test file").
fn opens_it(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix("it") else {
        return false;
    };
    rest.trim_start().starts_with(['"', '\''])
}

/// How many lines of `source`, a test file, open an `it` block (`opens_it`).
fn it_blocks(source: &str) -> usize {
    source.lines().filter(|line| opens_it(line)).count()
}

/// The test files of `dir`, `*.test.lsc`, sorted, each with how many `it`
/// blocks it opens (`it_blocks`).
fn test_files(dir: &Path) -> Vec<(String, usize)> {
    let mut files: Vec<(String, usize)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".test.lsc"))
        .map(|name| {
            let blocks = it_blocks(&std::fs::read_to_string(dir.join(&name)).unwrap());
            (name, blocks)
        })
        .collect();
    files.sort();
    files
}

/// Each of `files` (`test_files`) whose tests `listing`, the standard output
/// of `lsc test --list <dir>`, leaves out, as a line that says so: one it
/// names no test of, or fewer than the file's `it` blocks. The listing
/// names a test `<dir>/<file>:<line> <name>`.
fn unlisted(dir: &str, files: &[(String, usize)], listing: &str) -> Vec<String> {
    let mut missed = Vec::new();
    for (name, blocks) in files {
        let place = format!("{dir}/{name}:");
        let listed = listing.lines().filter(|line| line.starts_with(&place)).count();
        if listed == 0 || listed < *blocks {
            missed.push(format!("{dir}/{name}: {listed} of its {blocks} `it` blocks listed"));
        }
    }
    missed
}

/// The check of `lsc test --list` (`unlisted`): a listing that leaves out a
/// test file, or some of its tests, fails, naming the file; one that names
/// each file's tests passes. `it_blocks` counts the lines that open a test,
/// not a comment's or another name's.
#[test]
fn the_list_check_names_a_test_file_whose_tests_are_not_listed() {
    let source = concat!(
        "describe \"a\":\n",
        "  it \"one\":\n",
        "    item = it\n",
        "    // it \"in a comment\"\n",
        "  it 'two':\n",
        "    pass\n",
    );
    assert_eq!(it_blocks(source), 2);
    let files = [("a.test.lsc".to_string(), 2), ("b.test.lsc".to_string(), 1)];
    let a = "compiler/lsc/a.test.lsc:2 a one\ncompiler/lsc/a.test.lsc:5 a two\n";
    let b = "compiler/lsc/b.test.lsc:3 b one\n";
    assert!(unlisted("compiler/lsc", &files, &format!("{a}{b}")).is_empty());
    assert_eq!(
        unlisted("compiler/lsc", &files, a),
        ["compiler/lsc/b.test.lsc: 0 of its 1 `it` blocks listed"]
    );
    assert_eq!(
        unlisted("compiler/lsc", &files, &format!("compiler/lsc/a.test.lsc:2 a one\n{b}")),
        ["compiler/lsc/a.test.lsc: 1 of its 2 `it` blocks listed"]
    );
    // Another file's name that ends with this one's lists none of its tests.
    assert_eq!(
        unlisted("compiler/lsc", &files[1..], "compiler/lsc/ab.test.lsc:3 ab one\n"),
        ["compiler/lsc/b.test.lsc: 0 of its 1 `it` blocks listed"]
    );
    // A test file that opens no `it` block is still named at least once.
    assert_eq!(
        unlisted("compiler/lsc", &[("c.test.lsc".to_string(), 0)], a),
        ["compiler/lsc/c.test.lsc: 0 of its 0 `it` blocks listed"]
    );
}

/// Every string of compiler/lsc that says `yet`, as in "lsc has no
/// `rt.x` yet", and that the front door does not already count as lsc2's
/// (`marked`), with why it carries no gap's mark: the file, a piece of the string, and the
/// reason. A refusal of lsc2's at a gap of its own (the program is valid,
/// but lsc has no code for it yet) ends with ` [lsc gap]`, made by
/// `gapText(...)` (compiler/lsc/front.lsc): it passes through as it is,
/// and `stoodAside` (front.lsc) counts it as lsc2's gap; an internal error
/// of lsc2's, a broken invariant, has no mark and fails loudly. Neither
/// belongs here. This list holds the rest: lsc's own refusals, which the
/// Rust lsc gave word for word (each reason cites its file as it was at
/// 46bff09fc4, compiler/lsc/README.md, "Cites of the Rust lsc's
/// sources"); stand-asides that reach `fxAside` through a name or a
/// helper; and text that is no refusal.
const NOT_GAPS: &[(&str, &str, &str)] = &[
    (
        "lower_io.lsc",
        "macOS can't signal a process bound to its identity yet",
        "the runtime's refusal text (runtime/io.lsc, `heldRefused`), not lsc's gap",
    ),
    (
        "blocks.lsc",
        "a block function cannot take a `mut` parameter yet",
        "the Rust lsc refused it too: src/check/blocks.rs",
    ),
    (
        "blocks.lsc",
        "a block function cannot hold `task` yet",
        "the Rust lsc refused it too: src/check/blocks.rs",
    ),
    (
        "blocks.lsc",
        "a builder that changes in place is not decided yet",
        "the Rust lsc's help line too: src/check/blocks.rs",
    ),
    (
        "catalog.lsc",
        "is designed for the serialization milestone S1 and not built yet",
        "the Rust lsc refused it too: src/catalog.rs",
    ),
    (
        "catalog_serve.lsc",
        "which Catalog does not serve for an enum yet",
        "the Rust lsc refused it too: src/catalog/serve.rs",
    ),
    (
        "catalog_serve.lsc",
        "which Catalog does not serve yet",
        "the Rust lsc refused it too: src/catalog/serve.rs",
    ),
    ("check_tool.lsc", "native has no `lsc caps` yet", "the Rust lsc refused it too: src/main.rs"),
    (
        "check_tool.lsc",
        "this program does not build for node yet",
        "the Rust lsc refused it too: src/main.rs",
    ),
    (
        "doc_topics.lsc",
        ": not yet on the node target",
        "no refusal: the test of the Rust lsc's node refusals, src/doc.rs",
    ),
    (
        "doc_topics.lsc",
        "has no JSON form yet: money",
        "no refusal: a topic's key for the Rust lsc's message, src/doc.rs",
    ),
    ("js.lsc", ": not yet on the node target", "the Rust lsc refused it too: src/jsgen.rs, `unsupported`"),
    ("js.lsc", "is not available on node yet", "the Rust lsc refused it too: src/check/gpu_host.rs"),
    (
        "js.lsc",
        "node cannot start a child in a process group of its own yet",
        "the Rust lsc's help line too: src/jsgen.rs",
    ),
    ("js.lsc", "cross a library export yet", "the Rust lsc refused it too: src/jsgen/capabilities.rs"),
    ("js.lsc", " interfaces cannot be renamed yet)", "the Rust lsc refused it too: src/jsgen.rs"),
    ("js_gen.lsc", "not yet on the node target", "the Rust lsc refused it too, and read it: src/jsgen.rs"),
    (
        "json_codec.lsc",
        "has no JSON form yet: a JSON list may repeat an element",
        "the Rust lsc refused it too: src/json_codec.rs",
    ),
    (
        "json_codec.lsc",
        "has no JSON form: a tuple has none yet",
        "the Rust lsc refused it too: src/json_codec.rs",
    ),
    (
        "json_codec.lsc",
        "has no JSON form yet: money will travel as a string",
        "the Rust lsc refused it too: src/json_codec.rs",
    ),
    (
        "json_codec.lsc",
        "has no JSON form yet: it mixes cases with other types",
        "the Rust lsc refused it too: src/json_codec.rs",
    ),
    (
        "launch_grants.lsc",
        "is no launch grant yet",
        "the Rust lsc refused it too: src/check/launch_grants.rs",
    ),
    (
        "launch_grants.lsc",
        "which a grant cannot do yet",
        "the Rust lsc refused it too: src/check/launch_grants.rs",
    ),
    (
        "launch_grants.lsc",
        "one capability over several paths is not built yet",
        "the Rust lsc's help line too: src/check/launch_grants.rs",
    ),
    ("lexer.lsc", "units on floats are not supported yet", "the Rust lsc refused it too: src/lexer.rs"),
    (
        "measures.lsc",
        "a `unit` declaration cannot use one yet",
        "the Rust lsc refused it too: src/check/units.rs",
    ),
    ("measures.lsc", "rates of money are not built yet", "the Rust lsc's help line too: src/check/units.rs"),
    ("packages.lsc", "which a manifest cannot check yet", "the Rust lsc refused it too: src/manifest.rs"),
    ("parser.lsc", "has no narrowings yet, so", "the Rust lsc refused it too: src/parser.rs"),
    ("parser.lsc", "to write only where nothing is yet", "the Rust lsc's help line too: src/parser.rs"),
    (
        "pin.lsc",
        "a release with a break fails validation on code not yet migrated",
        "the Rust lsc refused it too: src/update/pin.rs",
    ),
    (
        "refactor.lsc",
        "does not tell a type parameter from a type of its name yet",
        "the Rust lsc refused it too: src/refactor.rs",
    ),
    ("refactor_files.lsc", "is planned, not built yet", "the Rust lsc refused it too: src/refactor_files.rs"),
    (
        "refactor_files.lsc",
        "lsc refactor does not check that module yet",
        "the Rust lsc refused it too: src/refactor_files.rs",
    ),
    ("refusals.lsc", "has nothing to switch on yet", "the Rust lsc refused it too: src/check/camera.rs"),
    (
        "rewrite_builtin.lsc",
        "this rule cannot yet tell",
        "no refusal: a line of compiler/lsc/rules/fluent.lscq's doc comment, which lsc carries as text",
    ),
    (
        "target_flag.lsc",
        "which `--target dom` cannot build yet",
        "the Rust lsc refused it too: src/main.rs, `DOM_ED25519`",
    ),
    (
        "typer.lsc",
        "units on floats are not supported yet",
        "the Rust lsc refused it too: src/check/unit_ops.rs",
    ),
    (
        "typer.lsc",
        "a JS function's parameters and result cannot be functions yet",
        "a rule of the language: lsc has no JS function fields to build",
    ),
    (
        "typer.lsc",
        "there is no cube root yet",
        "the Rust lsc's help line too: src/check/floats.rs, `not_yet_math`",
    ),
    (
        "typer.lsc",
        "there is no `log1p` yet",
        "the Rust lsc's help line too: src/check/floats.rs, `not_yet_math`",
    ),
    (
        "typer.lsc",
        "there is no `expm1` yet",
        "the Rust lsc's help line too: src/check/floats.rs, `not_yet_math`",
    ),
    (
        "typer.lsc",
        "does not yet use a comparison between two names",
        "a help line on lsc's own overflow refusal, no gap: the program is refused because nothing proves the \
         operation cannot overflow, and the line says how to bound it (docs/reference.md, integers)",
    ),
    (
        "types.lsc",
        "is not built yet: money is an `int` count of minor units",
        "the Rust lsc refused it too: src/types.rs",
    ),
    ("types.lsc", "a range on `${}` is not built yet", "the Rust lsc refused it too: src/types.rs"),
    ("types.lsc", "units on floats are not supported yet", "the Rust lsc refused it too: src/types.rs"),
    (
        "unit_typing.lsc",
        "units on floats are not supported yet",
        "the Rust lsc refused it too: src/check/unit_ops.rs",
    ),
    ("update.lsc", "no release is promoted for lsc update yet", "the Rust lsc refused it too: src/update.rs"),
    ("update.lsc", "current: none (no install yet)", "no refusal: `lsc update`'s status line"),
    (
        "node_tools.lsc",
        "not yet on node (a later J2 slice)",
        "no refusal: `lsc caps`'s status line, as the Rust lsc's src/main.rs gave it",
    ),
    (
        "migrate.lsc",
        "lsc migrate renames snake_case functions, and this lsc does not yet",
        "counted already: the message ends with lsc's last Rust release (`migrateLastRustRelease`), which `stoodAside` reads",
    ),
    (
        "migrate.lsc",
        "which lsc migrate respells `${}` and this lsc does not yet",
        "counted already: the message ends with lsc's last Rust release (`migrateLastRustRelease`), which `stoodAside` reads",
    ),
    (
        "fix_fmt.lsc",
        "where formatting may change the program",
        "a stand-aside: `fxAside(fxFmtChanged(file))`",
    ),
    (
        "usage.lsc",
        "refuses each construct the node target does not take",
        "no refusal: lsc's usage text, as the Rust lsc's src/main.rs, `USAGE`, gave it",
    ),
];

/// Whether `text` holds the word `yet`.
fn says_yet(text: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices("yet")
        .any(|(at, _)| !word(text[..at].chars().next_back()) && !word(text[at + 3..].chars().next()))
}

/// A string literal of an .lsc file: the line it starts on, its text with
/// each `${...}` of an f-string as `${}`, the calls it is an argument of,
/// innermost last ("" for a bracket that is no call), and the top-level
/// function it is in.
struct Literal {
    line: usize,
    text: String,
    calls: Vec<String>,
    function: String,
}

/// The name just before `bytes[at]`: letters, digits and `_`.
fn word_before(bytes: &[u8], at: usize) -> String {
    let mut start = at;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    String::from_utf8_lossy(&bytes[start..at]).into_owned()
}

/// Whether a comment starts at `bytes[at]`: a `//`, or a `#` where a token
/// can start, so not right after a name's character, a `'` or another `#`
/// (the hashes of `raw#'...'#` start none).
fn comment_at(bytes: &[u8], at: usize) -> bool {
    match bytes[at] {
        b'/' => bytes.get(at + 1) == Some(&b'/'),
        b'#' => {
            let before = if at == 0 { b'\n' } else { bytes[at - 1] };
            !(before.is_ascii_alphanumeric() || matches!(before, b'_' | b'\'' | b'#'))
        }
        _ => false,
    }
}

/// A walk over LightScript source, at byte `at` of line `line`, with the
/// strings inside the f-strings' `${...}` it has passed, each with its line
/// and the calls it is an argument of inside its `${...}`, innermost last,
/// and `opened`, the calls open inside the `${...}` the walk is in.
struct Walk<'a> {
    bytes: &'a [u8],
    at: usize,
    line: usize,
    inner: Vec<(usize, String, Vec<String>)>,
    opened: Vec<String>,
}

impl Walk<'_> {
    /// The text of the quoted literal at `at`, `"..."`, `f'...'`,
    /// `char'...'`, `raw'...'` or `raw#'...'#`, and moves past it.
    fn quoted(&mut self) -> Result<String, String> {
        let quote = self.bytes[self.at];
        let mut hashes = 0;
        while self.at > hashes && self.bytes[self.at - 1 - hashes] == b'#' {
            hashes += 1;
        }
        let prefix = word_before(self.bytes, self.at - hashes);
        let raw = prefix == "raw";
        let interpolates = quote == b'\'' && prefix == "f";
        let opened = self.line;
        self.at += 1;
        let mut text = Vec::new();
        loop {
            let Some(&c) = self.bytes.get(self.at) else {
                return Err(format!("line {opened}: a string that never closes"));
            };
            let closes = c == quote
                && (!raw
                    || self.bytes[self.at + 1..].iter().take(hashes).filter(|b| **b == b'#').count()
                        == hashes);
            if closes {
                self.at += 1 + if raw { hashes } else { 0 };
                return Ok(String::from_utf8_lossy(&text).into_owned());
            }
            if c == b'\n' {
                self.line += 1;
            }
            if c == b'\\' && !raw {
                if let Some(&escaped) = self.bytes.get(self.at + 1) {
                    if escaped == b'\n' {
                        self.line += 1;
                    }
                    // The escape's character, as the compiler reads it, so
                    // `yet\n` ends a word (`says_yet`) rather than reading
                    // as `yetn`.
                    if escaped == b'u' && self.bytes.get(self.at + 2) == Some(&b'{') {
                        // `\u{X}`: the code point's UTF-8, as the lexer
                        // reads it (lexer.lsc, strings and char literals).
                        let start = self.at + 3;
                        let end = (start..self.bytes.len()).find(|i| self.bytes[*i] == b'}');
                        if let Some(end) = end {
                            let hex = std::str::from_utf8(&self.bytes[start..end]).unwrap_or("");
                            if let Some(c) = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                                let mut buf = [0u8; 4];
                                text.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                                self.at = end + 1;
                                continue;
                            }
                        }
                    }
                    text.push(match escaped {
                        b'n' => b'\n',
                        b't' => b'\t',
                        b'r' => b'\r',
                        // A char literal's `\0` (a string refuses it).
                        b'0' => 0,
                        other => other,
                    });
                }
                self.at += 2;
                continue;
            }
            if interpolates && c == b'$' && self.bytes.get(self.at + 1) == Some(&b'{') {
                self.at += 2;
                self.interpolation()?;
                text.extend_from_slice(b"${}");
                continue;
            }
            text.push(c);
            self.at += 1;
        }
    }

    /// Moves past an f-string's `${...}`, from just after its `${` to just
    /// after its `}`, and keeps each string inside it in `inner`, with the
    /// calls inside the `${...}` it is an argument of. A `//` or `#`
    /// comment there is skipped, as `literals` skips one outside.
    fn interpolation(&mut self) -> Result<(), String> {
        let opened = self.line;
        let outer = self.opened.len();
        let mut depth = 1;
        while let Some(&c) = self.bytes.get(self.at) {
            match c {
                b'"' | b'\'' => {
                    let line = self.line;
                    let text = self.quoted()?;
                    self.inner.push((line, text, self.opened.clone()));
                    continue;
                }
                b'/' | b'#' if comment_at(self.bytes, self.at) => {
                    while self.bytes.get(self.at).is_some_and(|c| *c != b'\n') {
                        self.at += 1;
                    }
                    continue;
                }
                b'(' => self.opened.push(word_before(self.bytes, self.at)),
                b'[' => self.opened.push(String::new()),
                b')' | b']' => {
                    if self.opened.len() == outer {
                        return Err(format!(
                            "line {}: a `{}` that closes nothing in a `${{`",
                            self.line, c as char
                        ));
                    }
                    self.opened.pop();
                }
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        if self.opened.len() != outer {
                            return Err(format!("line {opened}: a `${{` that closes before its brackets do"));
                        }
                        self.at += 1;
                        return Ok(());
                    }
                }
                b'\n' => self.line += 1,
                _ => {}
            }
            self.at += 1;
        }
        Err(format!("line {opened}: a `${{` that never closes"))
    }
}

/// The string literals of `source`, LightScript, outside its comments; or
/// why the walk lost its way, as a bracket that never closes.
fn literals(source: &str) -> Result<Vec<Literal>, String> {
    // A docstring's prose is no string literal: its `'''` and apostrophes
    // would mislead the walk.
    let blanked = docstrings::blank_docstrings(source);
    let source = blanked.as_str();
    let bytes = source.as_bytes();
    let mut walk = Walk { bytes, at: 0, line: 1, inner: Vec::new(), opened: Vec::new() };
    let mut found = Vec::new();
    let mut calls: Vec<String> = Vec::new();
    let mut function = String::new();
    while let Some(&c) = bytes.get(walk.at) {
        if (walk.at == 0 || bytes[walk.at - 1] == b'\n') && source[walk.at..].starts_with("fn ") {
            function =
                source[walk.at + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        }
        match c {
            b'\n' => {
                walk.line += 1;
                walk.at += 1;
            }
            b'/' | b'#' if comment_at(bytes, walk.at) => {
                while bytes.get(walk.at).is_some_and(|c| *c != b'\n') {
                    walk.at += 1;
                }
            }
            b'"' | b'\'' => {
                let line = walk.line;
                let text = walk.quoted()?;
                found.push(Literal { line, text, calls: calls.clone(), function: function.clone() });
                // A string inside its `${...}`, an argument of the same
                // calls and of those inside the `${...}`.
                for (line, text, inside) in walk.inner.drain(..) {
                    let calls = calls.iter().chain(&inside).cloned().collect();
                    found.push(Literal { line, text, calls, function: function.clone() });
                }
            }
            b'(' | b'[' => {
                calls.push(if c == b'(' { word_before(bytes, walk.at) } else { String::new() });
                walk.at += 1;
            }
            b')' | b']' => {
                if calls.pop().is_none() {
                    return Err(format!("line {}: a `{}` that closes nothing", walk.line, c as char));
                }
                walk.at += 1;
            }
            _ => walk.at += 1,
        }
    }
    if !calls.is_empty() {
        return Err(format!("{} brackets that never close", calls.len()));
    }
    Ok(found)
}

/// Whether the front door counts `literal` as lsc2's own gap or
/// stand-aside (front.lsc, `stoodAside`), or it says so itself: it is inside `gapText(...)`; it is what lsc stands aside at,
/// inside `aside(...)`, `fxAside(...)` or another call whose name ends
/// with `Aside`, or in a function so named; or its own words say lsc2
/// stands aside or name lsc's last Rust release (front.lsc, `stoodAside`).
fn marked(literal: &Literal) -> bool {
    let aside = |name: &str| name.to_ascii_lowercase().ends_with("aside");
    literal.calls.iter().any(|call| call == "gapText" || aside(call))
        || aside(&literal.function)
        || literal.text.contains("stands aside")
        || literal.text.contains("lsc's last Rust release")
}

/// The guard on the gap's mark: a refusal of lsc's for
/// something it has not ported yet that lacks the mark passes for an
/// error in the user's program, where `stoodAside` (front.lsc) would count
/// a marked one as lsc's gap. So every string of compiler/lsc that says `yet` is marked (`marked`) or listed in
/// `NOT_GAPS` with its reason, and every entry there still names one.
#[test]
fn every_yet_refusal_of_lscs_carries_the_gap_mark() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".lsc") && !name.ends_with(".test.lsc"))
        .collect();
    names.sort();
    let mut used = vec![false; NOT_GAPS.len()];
    let mut gaps = 0;
    let mut unmarked = Vec::new();
    for name in &names {
        let source = std::fs::read_to_string(dir.join(name)).unwrap();
        let found = literals(&source).unwrap_or_else(|why| panic!("compiler/lsc/{name}: {why}"));
        for literal in found {
            if !says_yet(&literal.text) {
                continue;
            }
            if literal.calls.iter().any(|call| call == "gapText") {
                gaps += 1;
            }
            if marked(&literal) {
                continue;
            }
            // NOT_GAPS names lsc's checker as typer.lsc, whichever of its
            // files holds the string.
            let listed_as = if name.starts_with("typer_") { "typer.lsc" } else { name.as_str() };
            match NOT_GAPS
                .iter()
                .position(|(file, piece, _)| *file == listed_as && literal.text.contains(piece))
            {
                Some(at) => used[at] = true,
                None => unmarked.push(format!("compiler/lsc/{name}:{}: {}", literal.line, literal.text)),
            }
        }
    }
    assert!(
        unmarked.is_empty(),
        "these strings say `yet` with no gap's mark. Where the program is valid and lsc has no code for it \
         yet, wrap the message in `gapText(...)` (compiler/lsc/front.lsc), so it ends with the gap's mark and \
         the front door counts it as a gap. Where it is lsc's own refusal, word for word, or no refusal, add it to NOT_GAPS in \
         tests/compiler_lsc_unit.rs with its reason. Word an internal error of lsc's without `yet`.\n{}",
        unmarked.join("\n")
    );
    let stale: Vec<String> = NOT_GAPS
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|((file, piece, _), _)| format!("{file}: {piece}"))
        .collect();
    assert!(
        stale.is_empty(),
        "NOT_GAPS names strings compiler/lsc no longer has: drop them\n{}",
        stale.join("\n")
    );
    // The walk found the marked refusals, so it read the strings.
    assert!(
        gaps >= 50,
        "the walk found {gaps} strings in `gapText(...)` that say `yet`, where main has over 50"
    );
}

/// The guard's walk: a string inside an f-string's `${...}` is an
/// argument of the calls around the f-string and of those inside the
/// `${...}`, so `gapText` there marks it; and a `//` comment inside a
/// `${...}` is no code, whatever quotes or braces it holds.
#[test]
fn the_guards_walk_keeps_the_calls_inside_an_interpolation() {
    let source = "fn refuse() -> str:\n  outer(f'${gapText(\"not yet\")} and ${[plain(\"x\")]}')\n\nfn noted() -> str:\n  f'${pick(\n    // a \"quote\", a } and a ( in a comment\n    \"kept yet\"\n  )}'\n";
    let found = literals(source).unwrap();
    let calls = |text: &str| -> Vec<String> {
        let literal = found.iter().find(|l| l.text == text).unwrap_or_else(|| panic!("no literal {text:?}"));
        literal.calls.clone()
    };
    assert_eq!(calls("not yet"), ["outer", "gapText"]);
    assert_eq!(calls("x"), ["outer", "", "plain"]);
    assert_eq!(calls("${} and ${}"), ["outer"]);
    assert_eq!(calls("kept yet"), ["pick"]);
    assert_eq!(found.iter().find(|l| l.text == "kept yet").unwrap().line, 7);
    assert_eq!(found.iter().find(|l| l.text == "kept yet").unwrap().function, "noted");
    assert!(marked(found.iter().find(|l| l.text == "not yet").unwrap()));
    assert!(!found.iter().any(|l| l.text.contains("quote")), "a comment's quote was read as a string");
    assert_eq!(found.len(), 5);
}

/// The guard's walk reads an escape as the compiler does: `yet\n` is `yet` and a newline, so `says_yet`
/// sees the word, where reading the escaped letter alone made it `yetn`.
#[test]
fn the_guards_walk_reads_escapes_as_the_compiler_does() {
    let source = "fn refuse() -> str:\n  plain(\"not built yet\\n  help: x\")\n  plain(\"tab\\tyet\\tend\")\n  plain(\"quoted \\\"yet\\\" and a \\\\ slash\")\n  plain(\"not built yet\\u{2014}x\")\n";
    let found = literals(source).unwrap();
    let texts: Vec<&str> = found.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "not built yet\n  help: x",
            "tab\tyet\tend",
            "quoted \"yet\" and a \\ slash",
            "not built yet\u{2014}x"
        ]
    );
    assert!(found.iter().all(|l| says_yet(&l.text)), "{texts:?}");
}
