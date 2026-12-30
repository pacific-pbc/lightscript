//! lsc's loader parses each file of a module of several alone, side by
//! side, and joins the trees (compiler/lsc/parse_parts.lsc). The joined
//! tree must be the one a parse of the module's joined text gives: the same
//! node ids, nodes, positions, names, spans and lines, in the same order.
//! And where a file does not parse alone, holds test blocks, or the joined
//! text does not parse, the module must go to that one parse, with its
//! result and its errors unchanged. `lsc --parse-parts <file>...` compares
//! the two at first line 1 and at line 1001 and exits 1 where they differ.
//!
//! 1. Every directory of this checkout with two or more module files
//!    (`.lsc` files but its package.lsc and deps.lsc, which lsc's loader
//!    leaves out: `module_file`): all of them, and all but its test files,
//!    each sorted. That covers compiler/lsc itself, a library folder
//!    (`FUZZED`), and the test fixtures, broken
//!    ones too. Each comparison must also be over
//!    a tree: one that says "same, 0 nodes" compared nothing and fails,
//!    unless `UNPARSED` lists its module as a fixture that does not parse
//!    on purpose, and a listed module that gives a tree fails too.
//! 2. `lsc --parse-parts --fuzz`: each two files side by side in a
//!    directory's list, with a change at the boundary between them: a doc
//!    comment, a comment or blank lines at the first one's end; a `.then`
//!    parameter's name in a comment, a doc comment and a string; a file
//!    between them that is empty, blank or only a comment; the second
//!    starting indented; the first ending in a block's `:`. The suite runs
//!    it over `FUZZED` (lib/sqlite/gen) and every
//!    fifth multi-file non-test directory (excluding `UNPARSED` fixtures and
//!    compiler/lsc, whose fuzz takes minutes), each
//!    without its test files, which always go to one parse, and enough of
//!    the changes must join;
//!    `LSC_PARSE_PARTS_ALL=1` runs it over every directory.
//!
//! 3. Modules written here for the edges: closures, fields and `.then`
//!    after the first file, whose expression ids the join moves on; the
//!    `<=` binds that `leBinds` adds after every item; a service; a file
//!    that does not parse alone; one that continues into the next; one that
//!    starts indented, inside the last item of the file before; a `.ul:`
//!    call on the receiver, which keeps its field's expression id; a doc
//!    comment at a file's end, which documents the next file's first item;
//!    a doc comment whose text looks like a `.then` name; a `#!`
//!    line in a later file; test blocks; a struct's fields carried on in
//!    the next file; a block's `:` at a file's end. Each says which way it
//!    went.
//! 4. `lsc check` of a program whose module has an error in its second
//!    file prints the error at that file's line and column, as before.
//!
//! 1 and 2 are split into shards (`MODULE_SHARDS`, `FUZZ_SHARDS`) of under
//! a minute each, so neither ends a pull run alone: each module at each
//! first line is an item (`lsc --parse-parts --at <line>`), and each
//! directory's list is fuzzed in windows that share their end files, so
//! each two files side by side are fuzzed once
//! (`the_shards_cover_every_module_line_and_fuzzed_pair_once`), and each
//! shard has its test (`each_shard_has_a_test`).

#[path = "support/lsc.rs"]
mod shared_lsc;

/// The bounded pool of tests/support (`each_bounded`, tested in
/// tests/support_workers.rs); this file uses only `each_bounded`.
#[path = "support/workers.rs"]
#[allow(dead_code)]
mod workers;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

/// `run` of each of `items`, side by side, returned in the items' order.
/// The two tests over the checkout's directories ran their lsc processes
/// one after another and took 204 s and 233 s in CI, past
/// 240 s on a loaded host. The items run on `workers::each_bounded`'s
/// pool (one thread per CPU at most, and no more than the jobs the host reserved), each holding one of the
/// run's slots while it runs (`shared_lsc::run_slot`). The shared lsc build comes first, on the
/// test's own thread and holding no slot, so a build that fails fails the
/// test once, not once per item. Where `run` panics, as `checked_output`
/// does where lsc cannot start or dies by a fault signal, every item still
/// runs, and then the first item's panic in order fails the test with its
/// message.
fn each_side_by_side<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let _ = lsc_bound();
    let results = workers::each_bounded(items, |item| {
        let _slot = shared_lsc::run_slot();
        run(item)
    });
    results.into_iter().map(|result| result.unwrap_or_else(|panic| panic!("{panic}"))).collect()
}

/// `each_side_by_side` gives every result in the items' order, runs every
/// item when some panic, and then fails with the first panic in order.
#[test]
fn side_by_side_keeps_order_and_the_first_panic() {
    let items: Vec<usize> = (0..40).collect();
    let doubled = each_side_by_side(&items, |n| n * 2);
    assert_eq!(doubled, items.iter().map(|n| n * 2).collect::<Vec<_>>());
    let ran = std::sync::atomic::AtomicUsize::new(0);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        each_side_by_side(&items, |&n| {
            ran.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // The delay gives item 30 a chance to panic before item 7, but
            // worker availability and run slots determine whether that
            // happens.
            match n {
                7 => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    panic!("item 7 failed")
                }
                30 => panic!("item 30 failed"),
                _ => n,
            }
        })
    }));
    let payload = caught.expect_err("a panicking item fails the call");
    let message = payload.downcast_ref::<String>().cloned().unwrap_or_default();
    assert_eq!(message, "item 7 failed");
    assert_eq!(ran.load(std::sync::atomic::Ordering::Relaxed), items.len(), "every item ran");
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `lsc --parse-parts` of `files`, from the checkout.
fn parse_parts(files: &[PathBuf]) -> Output {
    Command::new(lsc_bound())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("--parse-parts")
        .args(files)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output()
}

/// `lsc --parse-parts --at <line>` of `files`: the module at that first
/// line alone.
fn parse_parts_at(files: &[PathBuf], line: u32) -> Output {
    Command::new(lsc_bound())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--parse-parts", "--at"])
        .arg(line.to_string())
        .args(files)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output()
}

/// Whether a file named `name` is one of a module's files, as lsc's
/// loader takes them (compiler/lsc/modules.lsc, `moduleFilesWith`): a
/// `.lsc` file, but not one named `.lsc`, nor package.lsc or deps.lsc,
/// which are a package's and a folder's lists, never source. Taken into a
/// module, such a list stops its text parsing, so the comparison would
/// see no tree either way.
fn module_file(name: &str) -> bool {
    name.ends_with(".lsc") && name != ".lsc" && name != "package.lsc" && name != "deps.lsc"
}

/// Each directory under `dir` with its module files (`module_file`),
/// sorted; no `target`, `.git` or `node_modules` below it.
fn lsc_directories(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<PathBuf>>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if name == "target" || name == ".git" || name == "node_modules" {
                continue;
            }
            lsc_directories(&path, out);
        } else if module_file(name) {
            out.entry(dir.to_path_buf()).or_default().push(path);
        }
    }
}

/// Where `out` says a comparison differed or did not run.
fn failure(what: &str, out: &Output) -> Option<String> {
    failure_of(what, out, 2)
}

/// `failure`, for a run that prints `count` comparisons.
fn failure_of(what: &str, out: &Output, count: usize) -> Option<String> {
    let said = text(&out.stdout);
    let lines: Vec<&str> = said.lines().filter(|l| l.starts_with("parse-parts: ")).collect();
    if out.status.success() && lines.len() == count && lines.iter().all(|l| l.contains(": same, ")) {
        return None;
    }
    Some(format!("{what}: {:?}\n{said}{}", out.status, text(&out.stderr)))
}

/// The node count of each comparison `out` printed (`, <n> nodes`), or
/// `None` where a comparison's line gives no count (one that differs, or a
/// line this does not read), so no line is dropped without a word.
fn node_counts(out: &Output) -> Option<Vec<u64>> {
    text(&out.stdout)
        .lines()
        .filter(|l| l.starts_with("parse-parts: "))
        .map(|l| l.rsplit(", ").next()?.strip_suffix(" nodes")?.parse().ok())
        .collect()
}

/// The folders of the checkout whose files do not parse as one module on
/// purpose, as `<folder> (<set>)` and why: fixtures of errors, releases
/// of `lsc pkg diff`'s fixture package that use removed syntax or hold a
/// file that does not parse, and
/// folders of separate programs, a `#!` script among them, which no
/// module may hold but as its first line (`unitSyntax` leaves such a
/// module unparsed). Neither way gives a tree, and the comparison says
/// "same, 0 nodes". Any other module that compares 0 nodes compared
/// nothing, and fails: until this check, 102 modules did so unseen,
/// compiler/lsc and most of lib/ among them, because the walk took their
/// package.lsc, or tools/devplat's deps.lsc (since cut), into them (`module_file`). A
/// module listed here that gives a tree, or whose parts join, fails too, so
/// the list never hides one. Folders of tools the language does not ship
/// have their rows in `PRIVATE_UNPARSED` instead (`unparsed`).
const UNPARSED: &[(&str, &str)] = &[
    (
        "bench/efficiency/value-copy/cc (all)",
        "a package whose program, cc.lsc, starts with a `#!` line, which no module parse takes",
    ),
    ("tests/compiler_lsc_n7/probes (all)", "n7's probes: separate programs, some with errors on purpose"),
    // `lsc pkg diff`'s releases of lsc/json (tests/compiler_lsc_pkg_audit/
    // scripts.txt, "plain"), which diff reads file by file.
    (
        "tests/compiler_lsc_pkg_audit/plain/lsc/json/1.10.0/jsonparts (all)",
        "b.lsc's body is `...`, removed syntax that only `lsc fix` rewrites",
    ),
    (
        "tests/compiler_lsc_pkg_audit/plain/lsc/json/1.4.0 (all)",
        "`...`, then a declaration that does not parse, beside a test file that does not parse",
    ),
    ("tests/compiler_lsc_pkg_audit/plain/lsc/json/1.6.0 (all)", "api.dom.lsc does not parse, on purpose"),
    (
        "tests/compiler_lsc_pkg_audit/plain/lsc/json/1.9.0 (all)",
        "old.lsc's body is `...`, removed syntax that only `lsc fix` rewrites",
    ),
    ("tests/compiler_lsc_run (all)", "separate `#!` scripts"),
    ("tests/errors (all)", "error fixtures"),
    ("tests/errors (no tests)", "error fixtures"),
    (
        "tests/fix_docstrings/unparsed (all)",
        "lsc fix --docstrings' fixtures that do not parse, on purpose (twodocs, syntaxerr)",
    ),
    ("tests/fmt (all)", "the formatter's fixtures, some that do not parse"),
    ("tests/help (all)", "help fixtures, with errors on purpose"),
    ("tests/help (no tests)", "help fixtures, with errors on purpose"),
    ("tools (all)", "separate `#!` scripts"),
    ("tools/chrome-for-testing (all)", "separate programs, one a `#!` script"),
    ("tools/gpu-trace (all)", "separate `#!` scripts"),
    (
        "tools/token-eval (all)",
        "separate programs: main.lsc a `#!` script, runner.test.lsc its tests, which run it",
    ),
];

/// More rows of `UNPARSED`, for folders of tools the language does not
/// ship, which the public copy of the tree leaves out with this file: one
/// `<module>\t<why>` a line, `#` lines comments. The public copy, which
/// has none of those folders, needs none of the rows (`public_copy`).
const PRIVATE_UNPARSED: &str = "tests/compiler_lsc_parse_parts_private.txt";

/// Whether `root` is the public copy, which the export marks with
/// .public-copy: it leaves out `PRIVATE_UNPARSED`. Anywhere
/// else a missing one fails the test rather than skipping it.
fn public_copy(root: &Path) -> bool {
    root.join(".public-copy").exists()
}

/// `UNPARSED` and, outside the public copy, the rows of `PRIVATE_UNPARSED`.
fn unparsed(root: &Path) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> =
        UNPARSED.iter().map(|(m, why)| (m.to_string(), why.to_string())).collect();
    if public_copy(root) {
        return rows;
    }
    let text = std::fs::read_to_string(root.join(PRIVATE_UNPARSED))
        .unwrap_or_else(|e| panic!("{PRIVATE_UNPARSED}: {e}"));
    for line in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let (module, why) =
            line.split_once('\t').unwrap_or_else(|| panic!("{PRIVATE_UNPARSED}: no tab in {line:?}"));
        rows.push((module.to_string(), why.to_string()));
    }
    rows
}

/// The first lines each module is compared at (`lsc --parse-parts --at`).
const FIRST_LINES: [u32; 2] = [1, 1001];

/// How many `every_module_of_the_checkout_joins_as_it_parses_whole_shard_*`
/// tests the module comparisons are split over. Compared whole, one test,
/// they took 441 s of one CPU (a PR build host, Nov 22 2026) and finished last
/// in 9 of 109 pull runs; one tools folder's module (all) alone
/// took 83 s. Each (module, first line) is an item, so the largest is
/// about 38 s, and 12 shards took 25 to 45 s each of one CPU (a PR build host,
/// Nov 22 2026). 8 took up to 78 s on a loaded build host.
const MODULE_SHARDS: usize = 12;

/// One comparison: the module `what` (`<dir> (<set>)`), its files, at
/// `line`.
struct ModuleItem {
    what: String,
    files: Vec<PathBuf>,
    line: u32,
    /// False for a folder's "all" set that holds test files (a file with
    /// test blocks sends its module to one parse) and for an UNPARSED
    /// fixture: neither ever joins, so it counts in no shard's share of
    /// joins (`module_shard`).
    can_join: bool,
}

/// Every module of the checkout of two files or more, all of a folder's
/// `.lsc` files and, where it has test files, those without them, each at
/// each of `FIRST_LINES`, in the folders' sorted order.
fn module_items(root: &Path) -> Vec<ModuleItem> {
    let unparsed = unparsed(root);
    let mut dirs = BTreeMap::new();
    lsc_directories(root, &mut dirs);
    let mut items = Vec::new();
    for (dir, files) in &dirs {
        let lone: Vec<PathBuf> =
            files.iter().filter(|f| !f.to_string_lossy().ends_with(".test.lsc")).cloned().collect();
        for (set, list) in [("all", files), ("no tests", &lone)] {
            if list.len() < 2 || (set == "no tests" && list.len() == files.len()) {
                continue;
            }
            let what = format!("{} ({set})", dir.strip_prefix(root).unwrap_or(dir).display());
            let can_join = list.len() == lone.len() && !unparsed.iter().any(|(m, _)| *m == what);
            for line in FIRST_LINES {
                items.push(ModuleItem { what: what.clone(), files: list.clone(), line, can_join });
            }
        }
    }
    items
}

/// The bytes of `files`, the weight a shard's split balances.
fn bytes_of(files: &[PathBuf]) -> u64 {
    files.iter().map(|f| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0)).sum()
}

/// The shard of each item of `weights`, out of `shards`: each in turn, the
/// heaviest first (ties by order), goes to the shard that holds the least
/// so far (ties to the lowest). The same items give the same split, so a
/// shard's rerun runs the same items.
fn shard_split(weights: &[u64], shards: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by(|&a, &b| weights[b].cmp(&weights[a]).then(a.cmp(&b)));
    let mut held = vec![0u64; shards];
    let mut out = vec![0; weights.len()];
    for i in order {
        let least = (0..shards).min_by_key(|&k| (held[k], k)).unwrap();
        held[least] += weights[i];
        out[i] = least;
    }
    out
}

/// The joins a shard must see: its share of `least` for all of them, by
/// its count of `of` (items or pairs) out of `all`, halved, as the shares
/// of joins are not even, and at least 1 when it has any joinable items;
/// a shard with no joinable items has no join floor.
fn least_share(least: usize, of: usize, all: usize) -> usize {
    if of == 0 {
        // A shard holding only whole-parse comparisons cannot join any:
        // the two compiler/lsc (all) comparisons
        // each fill such a shard. Every comparison still checks its tree.
        0
    } else {
        (least * of / all.max(1) / 2).max(1)
    }
}

#[test]
fn only_a_shard_with_no_joinable_comparisons_has_no_join_floor() {
    assert_eq!(least_share(100, 0, 300), 0);
    assert_eq!(least_share(100, 0, 0), 0);
    assert_eq!(least_share(100, 1, 300), 1);
    assert_eq!(least_share(100, 60, 300), 10);
    assert_eq!(least_share(100, 300, 300), 50);
}

/// What one module comparison, `what`, gives its shard: whether it counts
/// as a join, and its failure, if any. `listed` is whether its module is in
/// UNPARSED. A comparison that joined counts as a join, failure or not,
/// but a listed fixture's never does (`ModuleItem.can_join`): one whose
/// parts join gives a tree, which the check below would also fail, so this
/// fails it first, naming the join, and leaves it out of the joins. A
/// comparison over no tree fails unless its module is listed, and a listed
/// one that gives a tree fails.
fn module_verdict(what: &str, listed: bool, out: &Output) -> (bool, Option<String>) {
    let joins = text(&out.stdout).contains(": parts: same");
    if joins && listed {
        return (
            false,
            Some(format!("{what}: listed in UNPARSED, but its parts joined (\"parts: same\"): take it out")),
        );
    }
    if let Some(f) = failure_of(what, out, 1) {
        return (joins, Some(f));
    }
    // Same, but over no tree: say so, unless the module is a fixture that
    // does not parse. The run at one first line makes one comparison, so
    // it gives exactly one count; a listed fixture's must be 0.
    let counts = node_counts(out);
    let Some(&[count]) = counts.as_deref() else {
        return (joins, Some(format!("{what}: not one node count ({counts:?}) in:\n{}", text(&out.stdout))));
    };
    let none = count == 0;
    if none && !listed {
        return (
            joins,
            Some(format!(
                "{what}: compared 0 nodes, so the comparison checked nothing: one of its files is \
                 not a module's (a deps.lsc?), or it does not parse; list it in UNPARSED only if it \
                 is a fixture that must not parse:\n{}",
                text(&out.stdout)
            )),
        );
    }
    if listed && !none {
        return (joins, Some(format!("{what}: listed in UNPARSED, but it gives a tree: take it out")));
    }
    (joins, None)
}

/// `module_verdict`: a listed fixture whose parts join fails, naming the
/// join, and counts as no join; the same comparison of a module not listed
/// is a join with no failure; a listed fixture that parsed whole over no
/// tree passes, and one not listed fails; a comparison whose node count
/// does not read fails either way.
#[test]
fn a_listed_fixture_whose_parts_join_fails_and_is_no_join() {
    use std::os::unix::process::ExitStatusExt;
    let out = |said: &str| Output {
        status: std::process::ExitStatus::from_raw(0),
        stdout: said.as_bytes().to_vec(),
        stderr: Vec::new(),
    };
    let joined = out("parse-parts: 2 files at line 1: parts: same, 5 nodes\n");
    let (joins, failure) = module_verdict("tests/x (all) at line 1", true, &joined);
    assert!(!joins, "a listed fixture's join is no join");
    let failure = failure.expect("a listed fixture whose parts join fails");
    assert!(failure.contains("listed in UNPARSED, but its parts joined"), "{failure}");
    assert_eq!(module_verdict("tests/x (all) at line 1", false, &joined), (true, None));
    let whole = out("parse-parts: 2 files at line 1: whole: same, 0 nodes\n");
    assert_eq!(module_verdict("tests/x (all) at line 1", true, &whole), (false, None));
    let (joins, failure) = module_verdict("tests/x (all) at line 1", false, &whole);
    assert!(!joins && failure.is_some_and(|f| f.contains("compared 0 nodes")));
    // A comparison whose count does not read is not dropped: listed or
    // not, it fails.
    let unread = out("parse-parts: 2 files at line 1: whole: same, many nodes\n");
    for listed in [true, false] {
        let (_, failure) = module_verdict("tests/x (all) at line 1", listed, &unread);
        assert!(failure.is_some_and(|f| f.contains("not one node count")), "listed {listed}");
    }
}

/// One module comparison of `module_shard`, and what it left out.
struct Compared {
    /// The comparison judged: over the files still there, if any had gone.
    out: Output,
    /// Listed files gone once the first parse returned.
    gone: Vec<PathBuf>,
    /// The first run, over every listed file, when the comparison ran again.
    first: Option<Output>,
}

/// `parse_parts_at` of `files`; and, when some of them are gone since the
/// listing (a file another test writes into the checkout for a moment, as a
/// generated entry point it removes once its build returns, which failed a
/// shard with "file I/O failed"), once more over the files still there, if
/// two or more are, the floor `module_items` lists. Such a file is no
/// module's source, so the comparison is of what the checkout holds.
fn compare_module(files: &[PathBuf], line: u32) -> Compared {
    let out = parse_parts_at(files, line);
    let gone: Vec<PathBuf> = files.iter().filter(|f| !f.exists()).cloned().collect();
    let kept: Vec<PathBuf> = files.iter().filter(|f| !gone.contains(f)).cloned().collect();
    if gone.is_empty() || kept.len() < 2 {
        return Compared { out, gone, first: None };
    }
    Compared { out: parse_parts_at(&kept, line), gone, first: Some(out) }
}

/// The file names of `paths`, for a log line.
fn names(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `compare_module`: a module of three files that loses one after the
/// listing compares again over the two left, which join, and names the one
/// gone; one of two files that loses one is not compared again and fails,
/// since one file alone is no module of `module_items`.
#[test]
fn a_file_gone_since_listing_is_compared_without() {
    let three = module("gone-of-three", &[("a.lsc", FIRST), ("b.lsc", SECOND), ("c.lsc", THIRD)]);
    std::fs::remove_file(&three[2]).unwrap();
    let compared = compare_module(&three, 1);
    assert_eq!(names(&compared.gone), "c.lsc");
    assert!(compared.first.is_some(), "a module that lost a file is compared again");
    let (joins, failure) = module_verdict("gone-of-three (all) at line 1", false, &compared.out);
    assert!(joins && failure.is_none(), "{failure:?}\n{}", text(&compared.out.stdout));
    let two = module("gone-of-two", &[("a.lsc", FIRST), ("b.lsc", SECOND)]);
    std::fs::remove_file(&two[1]).unwrap();
    let compared = compare_module(&two, 1);
    assert!(compared.first.is_none(), "one file left is not compared again");
    let (_, failure) = module_verdict("gone-of-two (all) at line 1", false, &compared.out);
    assert!(failure.is_some(), "a comparison that read a gone file fails");
}

/// The module comparisons of shard `shard` of `MODULE_SHARDS`: each joins
/// or parses whole as one parse does, at its first line, and compares a
/// tree, but a fixture listed in UNPARSED, which must compare none.
fn module_shard(shard: usize) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let all = module_items(&root);
    let unparsed = unparsed(&root);
    let split = shard_split(&all.iter().map(|i| bytes_of(&i.files)).collect::<Vec<_>>(), MODULE_SHARDS);
    let items: Vec<&ModuleItem> =
        all.iter().zip(&split).filter(|(_, k)| **k == shard).map(|(i, _)| i).collect();
    // The shard counts and the join bars below are sized for this
    // repository; the public copy, with far fewer modules, leaves some
    // shards empty and others with too few to join their share.
    if items.is_empty() && public_copy(&root) {
        eprintln!("skipped: module shard {shard} holds no comparison in the public copy");
        return;
    }
    assert!(!items.is_empty(), "module shard {shard} of {MODULE_SHARDS} holds no comparison");
    let outs = each_side_by_side(&items, |item| {
        let started = Instant::now();
        (compare_module(&item.files, item.line), started.elapsed())
    });
    let mut failures = Vec::new();
    let mut joined = 0;
    for (item, (compared, took)) in items.iter().zip(outs) {
        let what = format!("{} at line {}", item.what, item.line);
        eprintln!("compared {what}: {:.1} s", took.as_secs_f64());
        if !compared.gone.is_empty() {
            eprintln!("  {what}: gone since listing, compared without: {}", names(&compared.gone));
        }
        let listed = unparsed.iter().any(|(m, _)| *m == item.what);
        let (joins, failure) = module_verdict(&what, listed, &compared.out);
        let failure = failure.map(|f| match &compared.first {
            Some(first) => format!(
                "{f}\n  (compared again without {}, gone since listing; the first run: {:?}\n{})",
                names(&compared.gone),
                first.status,
                text(&first.stderr)
            ),
            None => f,
        });
        if joins {
            joined += 1;
        }
        failures.extend(failure);
    }
    assert!(
        failures.is_empty(),
        "{} of {} comparisons differ:\n{}",
        failures.len(),
        items.len(),
        failures.join("\n")
    );
    // 50 of the checkout's modules joined from their files, at each line,
    // when one test compared them all; each shard sees its share, by its
    // count of the comparisons that can join. A folder's "all" set with
    // test files goes to one parse, so it would only weigh a shard down
    // (the fuzz windows had the same weakness).
    let least = least_share(
        50 * FIRST_LINES.len(),
        items.iter().filter(|i| i.can_join).count(),
        all.iter().filter(|i| i.can_join).count(),
    );
    assert!(
        joined >= least || public_copy(&root),
        "module shard {shard}: only {joined} of {} comparisons joined, not {least}",
        items.len()
    );
}

/// A folder's deps.lsc and a package's package.lsc are lists, not module
/// files: the walk leaves them out, as the loader does, so the module of
/// the rest compares a tree. Taken in, as before, the module gave none
/// either way, and the comparison said "same" over 0 nodes.
#[test]
fn a_folder_s_lists_are_not_its_module_files() {
    for name in ["a.lsc", "a.test.lsc", "deps.lsc.lsc"] {
        assert!(module_file(name), "{name} is a module file");
    }
    for name in ["deps.lsc", "package.lsc", ".lsc", "a.lsc.txt"] {
        assert!(!module_file(name), "{name} is not a module file");
    }
    let files = module(
        "lists",
        &[
            ("a.lsc", FIRST),
            ("b.lsc", SECOND),
            ("deps.lsc", "[\n  Dep(name: \"train\", path: \"../train\")\n]\n"),
            ("package.lsc", "Package(\n  name: \"x/lists\"\n  version: \"0.1.0\"\n)\n"),
        ],
    );
    let dir = files[0].parent().unwrap().to_path_buf();
    let mut dirs = BTreeMap::new();
    lsc_directories(&dir, &mut dirs);
    let listed = dirs.get(&dir).cloned().unwrap_or_default();
    assert_eq!(listed, vec![dir.join("a.lsc"), dir.join("b.lsc")]);
    let out = parse_parts(&listed);
    assert_eq!(failure("lists", &out), None);
    let counts = node_counts(&out).unwrap_or_default();
    assert!(counts.len() == 2 && counts.iter().all(|&n| n > 0), "no tree:\n{}", text(&out.stdout));
    // The four files together, as the walk took them before: both
    // comparisons, at line 1 and line 1001, ran and gave no tree.
    let all = parse_parts(&files);
    assert_eq!(failure("lists, all four", &all), None);
    assert_eq!(node_counts(&all), Some(vec![0, 0]), "the lists parsed as a module:\n{}", text(&all.stdout));
}

/// The directory the suite fuzzes besides every tenth: a medium multi-file
/// module outside compiler/lsc, whose fuzz takes minutes (the module
/// shards compare compiler/lsc as it is).
const FUZZED: &str = "lib/sqlite/gen";

/// `lsc --parse-parts --fuzz` of `files`, from the checkout: how many of
/// the changed modules joined and how many went to one parse, or where it
/// found a change at a boundary that differs, or did not run.
fn fuzzed(what: &str, files: &[PathBuf]) -> Result<(u64, u64), String> {
    let out = Command::new(lsc_bound())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--parse-parts", "--fuzz"])
        .args(files)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();
    let said = text(&out.stdout);
    let lines: Vec<&str> = said.lines().filter(|l| l.starts_with("parse-parts fuzz: ")).collect();
    let counts = lines.first().and_then(|l| l.split(": same, ").nth(1)).and_then(|rest| {
        let words: Vec<&str> = rest.split(' ').collect();
        Some((words.first()?.parse().ok()?, words.get(3)?.parse().ok()?))
    });
    match counts {
        Some(counts) if out.status.success() && lines.len() == 1 => Ok(counts),
        _ => Err(format!("{what}: {:?}\n{said}{}", out.status, text(&out.stderr))),
    }
}

/// How many files a fuzz item takes: a window of a folder's files, the
/// next window starting at this one's last file, so each two files side by
/// side are fuzzed in exactly one window (`partsFuzzed` fuzzes each pair
/// alone). tools/ci/core's 248 files, then `FUZZED`, took 280 s of one CPU as one item
/// (a PR build host, Nov 22 2026); in windows of 12 the largest window of
/// any folder took 34 s (another PR build host). Windows of 24 left a shard
/// at 121 s.
const FUZZ_WINDOW: usize = 12;

/// How many `each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_*`
/// tests the fuzz items are split over: 701 s of one CPU in all, finishing
/// last in 56 of 109 pull runs as one test. 24 shards
/// took 18 to 40 s each of one CPU (a PR build host, Nov 22 2026).
const FUZZ_SHARDS: usize = 24;

/// The folders to fuzz, by their path from the checkout, and their files:
/// FUZZED, every fifth folder of several non-test files (excluding
/// `UNPARSED` fixtures and compiler/lsc, whose fuzz takes minutes; the module
/// comparisons compare compiler/lsc as it is), or, with LSC_PARSE_PARTS_ALL=1,
/// every such folder.
/// Filtering out `*.test.lsc` before counting `>= 2` and skipping `UNPARSED`
/// folders ensures adding a single-file tool + `.test.lsc` never shifts the
/// sample onto unparseable fixtures or drops the window count down to one
/// window per shard. A file with test blocks sends its module to one parse at
/// every change, so a pair with one joins nothing and only weighs down the
/// shard's share of joins (`least_share`): a folder of a module and its
/// tests side by side, as one tools folder is, gave a window of
/// test files alone: 0 changes joined, 143 whole (CI, at
/// 91fd21e7, shard 9), and main went red at fe3c973d the same way (shard
/// 6: two tools folders, 0 joined and 117 whole in one, 0 joined and 39
/// whole in the other). The module comparisons still take each folder with its tests.
fn fuzzed_folders(root: &Path) -> Vec<(String, Vec<PathBuf>)> {
    let mut dirs = BTreeMap::new();
    lsc_directories(root, &mut dirs);
    let every = std::env::var("LSC_PARSE_PARTS_ALL").as_deref() == Ok("1");
    let unparsed_dirs: std::collections::HashSet<String> = unparsed(root)
        .into_iter()
        .filter_map(|(m, _)| {
            m.strip_suffix(" (all)").or_else(|| m.strip_suffix(" (no tests)")).map(str::to_string)
        })
        .collect();
    let candidates: Vec<(String, Vec<PathBuf>)> = dirs
        .iter()
        .filter_map(|(dir, files)| {
            let name = dir.strip_prefix(root).unwrap_or(dir).to_string_lossy().into_owned();
            if unparsed_dirs.contains(&name) {
                return None;
            }
            let lone: Vec<PathBuf> =
                files.iter().filter(|f| !f.to_string_lossy().ends_with(".test.lsc")).cloned().collect();
            if lone.len() >= 2 { Some((name, lone)) } else { None }
        })
        .collect();
    let mut chosen = Vec::new();
    for (k, (name, lone)) in candidates.into_iter().enumerate() {
        if every || name == FUZZED || (k % 5 == 0 && name != "compiler/lsc") {
            chosen.push((name, lone));
        }
    }
    chosen
}

/// `files`' windows of at most `FUZZ_WINDOW`, each starting at the last
/// file of the one before.
fn windows(files: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut start = 0;
    while start + 1 < files.len() {
        let end = (start + FUZZ_WINDOW).min(files.len());
        out.push(files[start..end].to_vec());
        start = end - 1;
    }
    out
}

/// Every fuzz item: each fuzzed folder's windows, as `<folder> [<first>..]`.
fn fuzz_items(root: &Path) -> Vec<(String, Vec<PathBuf>)> {
    let mut items = Vec::new();
    for (name, files) in fuzzed_folders(root) {
        let mut at = 0;
        for window in windows(&files) {
            let len = window.len();
            items.push((format!("{name} [{at}..{}]", at + len), window));
            at += len - 1;
        }
    }
    items
}

/// The fuzz items of shard `shard` of `FUZZ_SHARDS`: each change at each
/// boundary joins as one parse does, or parses whole.
fn fuzz_shard(shard: usize) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let all = fuzz_items(&root);
    let split = shard_split(&all.iter().map(|(_, f)| bytes_of(f)).collect::<Vec<_>>(), FUZZ_SHARDS);
    let items: Vec<&(String, Vec<PathBuf>)> =
        all.iter().zip(&split).filter(|(_, k)| **k == shard).map(|(i, _)| i).collect();
    if items.is_empty() && public_copy(&root) {
        eprintln!("skipped: fuzz shard {shard} holds no window in the public copy");
        return;
    }
    assert!(!items.is_empty(), "fuzz shard {shard} of {FUZZ_SHARDS} holds no window");
    let mut failures = Vec::new();
    let mut joined = 0;
    let results = each_side_by_side(&items, |(name, files)| {
        let started = Instant::now();
        (fuzzed(name, files), started.elapsed())
    });
    for ((name, _), (result, took)) in items.iter().zip(results) {
        match result {
            Ok((j, w)) => {
                eprintln!("fuzzed {name}: {j} joined, {w} whole, {:.1} s", took.as_secs_f64());
                joined += j
            }
            Err(f) => failures.push(f),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} windows differ:\n{}",
        failures.len(),
        items.len(),
        failures.join("\n")
    );
    // The comparison says nothing of a change that sends the module to one
    // parse, so enough of them must join: 1,000 when one test fuzzed every
    // window (2,031 at main 14ce4de0); each shard sees its share, by pairs.
    let pairs = |items: &[&(String, Vec<PathBuf>)]| items.iter().map(|(_, f)| f.len() - 1).sum::<usize>();
    let least = least_share(1000, pairs(&items), pairs(&all.iter().collect::<Vec<_>>()));
    // The bar is sized for this repository's windows (the module shard's
    // note); in the public copy only the comparisons above must hold.
    assert!(
        joined as usize >= least || public_copy(&root),
        "fuzz shard {shard}: only {joined} changes joined, not {least}"
    );
}

/// The module written here, fuzzed: at each of its 2 boundaries, each
/// change joins but the four that leave an edge outside the allow-list
/// (`partEdgesKnown`): a doc comment at the end or alone in a file, an
/// indented start and a `:` at the end.
#[test]
fn the_fuzz_ids_module_joins_18_changes_and_parses_8_whole() {
    let ids = module("fuzz-ids", &[("a.lsc", FIRST), ("b.lsc", SECOND), ("c.lsc", THIRD)]);
    match fuzzed("fuzz-ids", &ids) {
        Ok((j, w)) => assert!(j == 18 && w == 8, "fuzz-ids: {j} joined and {w} whole, not 18 and 8"),
        Err(f) => panic!("{f}"),
    }
}

/// The shards cover what one test covered, each item once: every module
/// at each first line, and every two files side by side in each fuzzed
/// folder in exactly one window; and enough of each to compare, 100
/// modules and 15 folders as the one tests asked; and every UNPARSED
/// fixture is among the modules. Reads only the checkout's folders.
#[test]
fn the_shards_cover_every_module_line_and_fuzzed_pair_once() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let modules = module_items(&root);
    let mut seen = BTreeMap::new();
    for item in &modules {
        *seen.entry((item.what.clone(), item.line)).or_insert(0) += 1;
    }
    assert!(seen.values().all(|&n| n == 1), "a module and line twice");
    let names: std::collections::BTreeSet<&String> = modules.iter().map(|i| &i.what).collect();
    assert!(names.len() >= 100, "only {} modules to compare", names.len());
    assert_eq!(modules.len(), names.len() * FIRST_LINES.len(), "a module at fewer lines");
    // Every row, including the private file's where the checkout has it,
    // must name a compared module.
    for (listed, _) in unparsed(&root) {
        assert!(
            names.iter().any(|n| **n == listed),
            "{listed}: listed in UNPARSED, but no such module is compared"
        );
    }
    let folders = fuzzed_folders(&root);
    assert!(folders.len() >= 15, "only {} folders fuzzed", folders.len());
    // FUZZED is fuzzed everywhere, the public copy included.
    assert!(folders.iter().any(|(n, _)| n == FUZZED), "{FUZZED} is not fuzzed");
    let items = fuzz_items(&root);
    for (name, files) in &folders {
        let mut pairs = Vec::new();
        for (what, window) in &items {
            if what.split(" [").next() == Some(name.as_str()) {
                for w in window.windows(2) {
                    pairs.push((w[0].clone(), w[1].clone()));
                }
            }
        }
        let wanted: Vec<(PathBuf, PathBuf)> =
            files.windows(2).map(|w| (w[0].clone(), w[1].clone())).collect();
        assert_eq!(pairs, wanted, "{name}: its windows do not fuzz each two files side by side once");
    }
    assert!(shard_split(&[], 3).is_empty());
    assert_eq!(shard_split(&[5, 1, 9, 9, 3], 2), vec![0, 1, 0, 1, 1]);
}

macro_rules! shards {
    ($run:ident, $tests:ident: $($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that a test of this list runs, checked against the
        /// split's count in `each_shard_has_a_test`.
        const $tests: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                $run($shard);
            }
        )*
    };
}

shards!(
    module_shard, MODULE_SHARD_TESTS:
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_0: 0,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_1: 1,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_2: 2,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_3: 3,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_4: 4,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_5: 5,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_6: 6,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_7: 7,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_8: 8,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_9: 9,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_10: 10,
    every_module_of_the_checkout_joins_as_it_parses_whole_shard_11: 11,
);

shards!(
    fuzz_shard, FUZZ_SHARD_TESTS:
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_0: 0,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_1: 1,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_2: 2,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_3: 3,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_4: 4,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_5: 5,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_6: 6,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_7: 7,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_8: 8,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_9: 9,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_10: 10,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_11: 11,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_12: 12,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_13: 13,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_14: 14,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_15: 15,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_16: 16,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_17: 17,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_18: 18,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_19: 19,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_20: 20,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_21: 21,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_22: 22,
    each_change_at_a_file_boundary_joins_as_it_parses_whole_shard_23: 23,
);

/// A module written here: its files, by name and text, in order.
fn module(name: &str, files: &[(&str, &str)]) -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("parse_parts").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    files
        .iter()
        .map(|(file, source)| {
            let path = dir.join(file);
            std::fs::write(&path, source).unwrap();
            path
        })
        .collect()
}

const FIRST: &str = "fn first[fs.read](path: str) -> int:\n  if text <= fs.readText(path):\n    return text.length()\n  0\n\nservice Counter:\n  mut count: int = 0\n\n  fn add(mut self, n: int) -> int:\n    if seen <= self.peek():\n      return seen\n    now self.count = self.count.add(n, saturate)\n    self.count\n\n  fn peek(self) -> int:\n    self.count\n";

const SECOND: &str = "struct Point:\n  x: int\n  y: int = 2\n\nfn second(xs: List<int>) -> List<int>:\n  xs.map(x => x.add(1, saturate)).filter(x => x > 2)\n\nfn third(p: Point) -> int:\n  p.x.add(p.y, saturate)\n\nfn fourth[task](h: Task<int>) -> int:\n  if v <= h:\n    return v\n  0\n\nfn fifth(h: Task<List<int>>) -> Task<int>:\n  h.then.length()\n";

const THIRD: &str = "fn sixth(h: Task<int>) -> Task<int>:\n  h.then.map(v => v.add(1, saturate))\n\nfn seventh(xs: List<str>) -> str:\n  f'${xs.length()} ${xs.map(s => s.length()).length()}'\n";

/// An edge module: its name, its files (each a name and its text), and
/// the way it should go (`parts` or `whole`).
type Edge = (&'static str, Vec<(&'static str, &'static str)>, &'static str);

#[test]
fn the_edges_join_or_parse_whole_as_one_parse_does() {
    let cases: Vec<Edge> = vec![
        ("ids", vec![("a.lsc", FIRST), ("b.lsc", SECOND), ("c.lsc", THIRD)], "parts"),
        ("ids-reversed", vec![("a.lsc", THIRD), ("b.lsc", SECOND), ("c.lsc", FIRST)], "parts"),
        ("no-newline", vec![("a.lsc", "fn one() -> int:\n  1"), ("b.lsc", SECOND)], "parts"),
        ("empty-file", vec![("a.lsc", ""), ("b.lsc", SECOND), ("c.lsc", "\n\n")], "parts"),
        ("error-second", vec![("a.lsc", FIRST), ("b.lsc", "fn two() -> int:\n  (1 +\n")], "whole"),
        ("error-first", vec![("a.lsc", "fn two( -> int:\n  2\n"), ("b.lsc", SECOND)], "whole"),
        (
            "continues",
            vec![("a.lsc", "fn one() -> int:\n  max(1,\n"), ("b.lsc", "    2)\n\nfn two() -> int:\n  2\n")],
            "whole",
        ),
        (
            "indented-second",
            vec![
                ("a.lsc", "fn one() -> int:\n  let x = 1\n  x\n"),
                ("b.lsc", "  pass\n\nfn two() -> int:\n  2\n"),
            ],
            "whole",
        ),
        (
            "receiver-method",
            vec![
                ("a.lsc", SECOND),
                (
                    "b.lsc",
                    "fn page(label: str) -> int:\n  page = div(): label =>\n    .h1(label)\n    .ul: .li(label).text()!\n  0\n",
                ),
            ],
            "whole",
        ),
        (
            "doc-at-end",
            vec![
                ("a.lsc", "fn one() -> int:\n  1\n/// Documents two.\n"),
                ("b.lsc", "fn two() -> int:\n  2\n"),
            ],
            "whole",
        ),
        (
            "doc-then-text",
            vec![("a.lsc", "fn one() -> int:\n  1\n"), ("b.lsc", "/// $then0\nfn two() -> int:\n  2\n")],
            "parts",
        ),
        (
            "shebang-second",
            vec![("a.lsc", FIRST), ("b.lsc", "#!/usr/bin/env -S lsc run\nfn two() -> int:\n  2\n")],
            "whole",
        ),
        (
            "test-blocks",
            vec![
                ("a.lsc", SECOND),
                ("a.test.lsc", "describe \"second\":\n  it \"adds one\":\n    _ = second([1, 2])\n"),
            ],
            "whole",
        ),
        ("unclosed-string", vec![("a.lsc", "fn one() -> str:\n  \"one\n"), ("b.lsc", "\"\n")], "whole"),
        (
            "struct-continues",
            vec![("a.lsc", "struct A:\n  x: int\n"), ("b.lsc", "  fn two() -> int:\n    2\n")],
            "whole",
        ),
        ("colon-at-end", vec![("a.lsc", "fn one():\n"), ("b.lsc", "fn two():\n  pass\n")], "whole"),
    ];
    let mut failures = Vec::new();
    for (name, files, way) in &cases {
        let out = parse_parts(&module(name, files));
        if let Some(f) = failure(name, &out) {
            failures.push(f);
            continue;
        }
        let said = text(&out.stdout);
        if !said.lines().all(|l| l.contains(&format!(": {way}: same"))) {
            failures.push(format!("{name}: expected the {way} way:\n{said}"));
        }
        // The modules with no error must give a tree both ways, or the
        // comparison says nothing.
        let errs = ["error-second", "error-first", "shebang-second", "unclosed-string", "colon-at-end"];
        if !errs.contains(name) && said.contains(", 0 nodes") {
            failures.push(format!("{name}: expected a tree:\n{said}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn an_error_in_a_later_file_of_a_module_shows_at_its_place() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("parse_parts").join("check-error");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("main.lsc"), "import m\n\nfn main[log]():\n  log(f'${m.one()}')\n").unwrap();
    std::fs::write(dir.join("m/a.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    std::fs::write(
        dir.join("m/b.lsc"),
        "pub fn two() -> int:\n  2\n\nfn three() -> int:\n  (3 +)\n\nfn four() -> int:\n  4\n",
    )
    .unwrap();
    let out = Command::new(lsc_bound())
        .current_dir(&dir)
        .args(["check", "main.lsc"])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "lsc check passed a module that does not parse:\n{said}");
    // What lsc printed before the loader parsed a module's files alone
    // (main d356a08e).
    let want = "m/b.lsc:5:7: error: expected an expression, found `)`\n";
    assert!(said.starts_with(want), "lsc check's error is not {want:?}:\n{said}");
}

/// Each file of a module of several starts at a line slot of its own,
/// and what
/// lsc prints names each file's own lines: a check's error in the third
/// file of a module, and `callerLocation()` called from its second and
/// third files, in a built program.
#[test]
fn a_module_s_later_files_show_their_own_lines() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("parse_parts").join("line-slots");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("main.lsc"), "import m\n\nfn main[log]():\n  log(m.fromB())\n  log(m.fromC())\n")
        .unwrap();
    std::fs::write(dir.join("m/a.lsc"), "pub fn one() -> int:\n  1\n\nfn two() -> int:\n  2\n").unwrap();
    std::fs::write(
        dir.join("m/b.lsc"),
        "pub fn place() -> str:\n  callerLocation()\n\npub fn fromB() -> str: place()\n",
    )
    .unwrap();
    std::fs::write(dir.join("m/c.lsc"), "// the third file\n\npub fn fromC() -> str:\n  place()\n").unwrap();
    let out_file = dir.join("out");
    let built = Command::new(lsc_bound())
        .current_dir(&dir)
        .args(["build", "main.lsc", "-o"])
        .arg(&out_file)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();
    assert!(built.status.success(), "lsc build: {}{}", text(&built.stdout), text(&built.stderr));
    let ran = Command::new(&out_file).current_dir(&dir).checked_output();
    let said = text(&ran.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 2, "the program printed {said:?}");
    assert!(lines[0].ends_with("m/b.lsc:4"), "fromB's place: {said:?}");
    assert!(lines[1].ends_with("m/c.lsc:4"), "fromC's place: {said:?}");
    std::fs::write(
        dir.join("m/c.lsc"),
        "// the third file\n\npub fn fromC() -> str:\n  place()\n\nfn bad() -> int:\n  \"text\"\n",
    )
    .unwrap();
    let out = Command::new(lsc_bound())
        .current_dir(&dir)
        .args(["check", "main.lsc"])
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .checked_output();
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "lsc check passed a module that does not check:\n{said}");
    // At the string (line 7) or at its function's result (line 6): either
    // is c.lsc's own line, where a module in a row would print the same.
    assert!(
        said.starts_with("m/c.lsc:7:") || said.starts_with("m/c.lsc:6:"),
        "lsc check's error is not at m/c.lsc's line 6 or 7:\n{said}"
    );
}

/// Every shard of the splits has its test, so raising `MODULE_SHARDS` or
/// `FUZZ_SHARDS` without adding tests to `shards!` fails here rather than
/// leaving the extra shards' items unrun.
#[test]
fn each_shard_has_a_test() {
    assert_eq!(MODULE_SHARD_TESTS, (0..MODULE_SHARDS).collect::<Vec<_>>().as_slice());
    assert_eq!(FUZZ_SHARD_TESTS, (0..FUZZ_SHARDS).collect::<Vec<_>>().as_slice());
}
