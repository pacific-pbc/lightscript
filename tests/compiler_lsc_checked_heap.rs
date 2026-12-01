//! lsc's `--checked-heap`: a
//! heap for test builds that stops a program at the count operation that
//! touches a freed block, or a block with no references, with one line on
//! standard error and SIGKILL, rather than letting it crash far away or
//! print another block's bytes (compiler/lsc/checked_heap.lsc).
//!
//! 1. `--plant-heap-bug <kind>`, a switch of lsc's own command line for
//!    this test only, puts a bug at the start of `main`: a block released
//!    twice, retained once it is freed, released with a drops word that is
//!    no function, or never released. Under `--checked-heap` each of the
//!    first three stops with the line that names the operation, the block,
//!    its size, and `main` with its file and line, then SIGKILL; a plain
//!    build of the first two runs to its end and never says a word, which
//!    is the class of bug the checked heap is for. The leak runs to its
//!    end and its leak check counts one more block live, and so does a
//!    block released with a runtime unit's drop callback set
//!    (`kept-callback`), which the stopgap heap keeps.
//! 2. Correct programs run under `--checked-heap` and under
//!    `--checked-heap=widen:<seed>` as their plain builds run: the same
//!    stdout, the same stderr but for the leak check's last line,
//!    `heap: <n> blocks live`, and the same exit status. They are
//!    `CORRECT`'s programs, which its doc lists: lists.lsc here, some
//!    tests/programs fixtures (among them blocks-shared.lsc,
//!    interface-wait-leak.lsc and the loop-unswitch ones, whose loops
//!    compiler/lsc/unswitch.lsc unswitches), and some programs of
//!    tests/compiler_lsc_n9/, most of them in tests/support/scheduled.rs's
//!    `SCHEDULED`, which share lists across tasks, drop channels that hold
//!    them, and start services. Each says `heap: 0 blocks live`, but those
//!    that `KNOWN_LEAKS` lists with the issue of their leak and those that
//!    `KEPT_BLOCKS` lists with the blocks they keep. The same holds for
//!    `FREES`, the leak fixtures of tests/compiler_lsc_n9.rs's `OWN`,
//!    whose loops would stop at a block freed early: each says `heap: 0
//!    blocks live`, but those that `KEPT_BLOCKS` lists with the blocks it
//!    keeps by design. And for optional-capability-temps.lsc, whose
//!    operations on optional capabilities, present and absent, give results
//!    that a parent reads in place or a binding takes and release their new
//!    arguments, run with an empty environment: `heap: 0 blocks live`.
//!    A block that a runtime unit released with its drop callback still
//!    set stays in memory, as lsc's stopgap heap runs no runtime unit's
//!    callback, and it stays in the leak check's count too
//!    (compiler/lsc/heap.lsc, `keptBlockOps`): before, it left the count,
//!    so the names lists of fs.list and fs.listInfo leaked while
//!    the check left the lists out: fs.list's leak, thousands of bytes a
//!    call, said `heap: 0 blocks live`, and fs.listInfo's counted only the
//!    names' string buffers it left behind, not the lists.
//!    `RUNTIME_CALLBACKS` runs such operations in loops and checks both
//!    the bytes they keep and the count.
//! 3. A checked build is not the plain build: the flag reaches the build's
//!    caches' keys (compiler/lsc/build_cache.lsc, lower_cache.lsc,
//!    units_cache.lsc), so a checked build after a plain one with the same
//!    cache gets checked code.
//! 4. `--no-traps` builds a checked program: its stop is SIGKILL, never a
//!    trap (tests/compiler_lsc_no_traps.rs).
//! 5. The flag's words: `--checked-heap=` takes only `widen:<seed>` with a
//!    whole number, each switch comes once, and only a dev build takes
//!    `--plant-heap-bug`.

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/comments.rs"]
mod comments;
#[path = "support/line_in.rs"]
mod line_in;
#[path = "support/lsc.rs"]
mod shared_lsc;

use line_in::line_of_main;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use shared_lsc::{cpu_limit, lsc};

/// The CPU time one build or one run may take. On a CI host on Nov 8 2026
/// at load 15, the slowest program here, `task-shared-buffers`, ran in
/// about 1 s under `--checked-heap=widen:1`.
const RUN_LIMIT: Duration = Duration::from_secs(60);

/// The program every part builds, relative to the repository: lists,
/// strings and maps that grow, share, copy and drop their blocks, on one
/// task and on several.
const LISTS: &str = "tests/compiler_lsc_checked_heap/lists.lsc";

/// Part 2's programs, by path in the repository: `LISTS`; those of
/// tests/support/scheduled.rs's `SCHEDULED` that are here, which are
/// programs of tests/compiler_lsc_n9/ and json-tree.lsc,
/// m25-iterators.lsc and many-pushes.lsc of tests/programs; three of
/// tests/compiler_lsc_n9/ that are not in `SCHEDULED`: frees-borrows.lsc,
/// whose plain bindings borrow another binding's place,
/// coalesce-never-null.lsc, whose `?:` puts plain values into unions,
/// and frees-service-args.lsc, whose new arguments of service
/// methods a pin releases once the runner is done, so a second release
/// stops here; maps-borrowed-keys.lsc, whose sets and maps
/// retain a key only where they store a new entry (compiler/lsc/lower_maps.lsc,
/// `setEntry`); map-reserve.lsc, whose `reserve` on a map another place
/// holds copies it even where no room is needed (runtime/maps.lsc,
/// `mapReserve`); blocks-shared.lsc, whose shared blocks (lower_regions.lsc,
/// `SharedBlock`) release what they hold on each call's stop path;
/// drops-string-lists.lsc, whose lists of Strings and of
/// `Bytes` drop through heap.lsc's `dropBlocks` (compiler/lsc/heap.lsc,
/// `dropBlocksOps`) with elements shared with another list or a task,
/// literals and empty lists; drops-string-runs.lsc and
/// drops-string-runs-plain.lsc, whose lists hold runs of pieces of one
/// text, some kept past the drop by a binding or a task;
/// drops-string-runs-race.lsc, whose tasks and `main` drop runs of one
/// text's pieces at the same time while a task keeps two;
/// interface-wait-leak.lsc, whose waiting
/// interface calls leak
/// (in `KNOWN_LEAKS`); frees-capability-calls.lsc and
/// frees-literal-exits.lsc, a call naming its capabilities and a struct
/// literal left by a later field's `!` or `?: break`, which held service
/// handles before (probes on Nov 14 2026);
/// frees-literal-stops.lsc, a struct literal whose later field waits in a
/// task that is stopped there; release-outlined.lsc, whose big structs and
/// tuples release through `release.T` (compiler/lsc/lower_frees.lsc), and
/// whose one interface table `KEPT_BLOCKS` counts; retain-outlined.lsc,
/// whose big structs and tuples retain through `retain.T`
/// (compiler/lsc/lower_lists.lsc, `countRefs`), a task's atomic counts
/// among them; and the loop-unswitch programs
/// (compiler/lsc/unswitch.lsc): loop-unswitch.lsc and
/// loop-unswitch-shapes.lsc, whose kept arms release heap locals and
/// fresh values on every way out of a copied loop; loop-unswitch-rest.lsc,
/// whose rest lists take `regionsProgram`'s path; and loop-unswitch-linked.lsc,
/// linked with lsc's hash module. The kept arms of the last two hold only
/// int adds.
/// And tests/compiler_lsc_n9's ed25519-keys.lsc, whose key buffer lsc2's
/// heap keeps for its drop callback (`KNOWN_LEAKS`). And the fallible
/// allocations: tests/compiler_lsc_n9's
/// frees-try-push.lsc, whose `tryPush`es grow lists through `tryGrow`, a
/// shared one among them, which window widening spins after;
/// frees-try-push-refused.lsc, under a `--memory` budget that its lists
/// fill until the heap refuses, after which every push is refused; and
/// tests/programs' n3-try-with-capacity.lsc, whose `Bytes.tryWithCapacity`
/// blocks `tryAlloc` counts live, and frees, and whose refusals give
/// `null`.
const CORRECT: &[&str] = &[
    LISTS,
    "tests/computed_const/map-kept-mid-growth.lsc",
    "tests/programs/blocks-shared.lsc",
    "tests/programs/drops-string-lists.lsc",
    "tests/programs/drops-string-runs.lsc",
    "tests/programs/drops-string-runs-plain.lsc",
    "tests/programs/drops-string-runs-race.lsc",
    "tests/programs/eq-plain-str-branch.lsc",
    "tests/programs/frees-capability-calls.lsc",
    "tests/programs/frees-literal-exits.lsc",
    "tests/programs/frees-literal-stops.lsc",
    "tests/programs/field-take-wide.lsc",
    "tests/programs/frees-null-take.lsc",
    "tests/programs/interface-wait-leak.lsc",
    "tests/programs/json-tree.lsc",
    "tests/programs/m25-iterators.lsc",
    "tests/programs/list-reserve.lsc",
    "tests/programs/many-pushes.lsc",
    "tests/programs/map-reserve.lsc",
    "tests/programs/map-clone-whole.lsc",
    "tests/programs/maps-borrowed-keys.lsc",
    "tests/programs/release-outlined.lsc",
    "tests/programs/retain-outlined.lsc",
    "tests/compiler_lsc_n9/channel-drops.lsc",
    "tests/compiler_lsc_n9/coalesce-never-null.lsc",
    "tests/compiler_lsc_n9/deep-drop.lsc",
    "tests/compiler_lsc_n9/ed25519-keys.lsc",
    "tests/compiler_lsc_n9/frees-borrows.lsc",
    "tests/compiler_lsc_n9/frees-closure-tasks.lsc",
    "tests/compiler_lsc_n9/frees-service-args.lsc",
    "tests/compiler_lsc_n9/frees.lsc",
    "tests/compiler_lsc_n9/handle-drain.lsc",
    "tests/compiler_lsc_n9/head-handles.lsc",
    "tests/compiler_lsc_n9/maps.lsc",
    "tests/compiler_lsc_n9/services.lsc",
    "tests/compiler_lsc_n9/task-shared-buffers.lsc",
    "tests/compiler_lsc_n9/then-drops.lsc",
    "tests/programs/loop-unswitch.lsc",
    "tests/programs/loop-unswitch-linked.lsc",
    "tests/programs/loop-unswitch-rest.lsc",
    "tests/programs/loop-unswitch-shapes.lsc",
    "tests/compiler_lsc_n9/frees-try-push.lsc",
    "tests/compiler_lsc_n9/frees-try-push-refused.lsc",
    "tests/programs/n3-try-with-capacity.lsc",
];

/// The programs of `CORRECT` whose leak check counts blocks live, each
/// with its count, the same in every run on a CI host on Nov 8 2026; each other one must say `heap: 0 blocks live`,
/// or the count `KEPT_BLOCKS` gives it. A fix that changes a count
/// changes it here. interface-wait-leak's count is from a build host on Nov 14
/// 2026. ed25519-keys' count is from runs on a 64-core CI host,
/// Nov 14 2026. ed25519-keys makes one `Ed25519Key`, whose buffer lsc's
/// heap keeps for its drop callback by design (compiler/lsc/lower_ed25519.lsc,
/// `ed25519Key`), and which the leak check counts now, besides the
/// block that `ed25519.verify(made.sign(seedOf("73")), ...)` leaves live,
/// which it counted before (checked runs on a build host, Nov 15 2026).
const KNOWN_LEAKS: &[(&str, i64)] =
    &[("handle-drain", 2), ("interface-wait-leak", 1), ("m25-iterators", 1), ("ed25519-keys", 2)];

/// Part 2's leak fixtures, by path in the repository: the programs of
/// tests/compiler_lsc_n9.rs's `OWN` whose loops pass 200,000 new values
/// or more to each place that releases them, under the 8 MiB budget of
/// their `// build:` line (several changes and their
/// follow-ups), and coalesce-never-null-family.lsc, whose `?:` boxes a
/// new member as its family. tests/compiler_lsc_n9.rs runs their
/// plain builds, where a leak stops a loop at the budget; here a block
/// freed early stops the checked build at the count operation that
/// touches it, which a plain build may run past.
const FREES: &[&str] = &[
    "tests/compiler_lsc_n9/frees-code-point-text.lsc",
    "tests/compiler_lsc_n9/coalesce-never-null-family.lsc",
    "tests/compiler_lsc_n9/frees-family-bangs.lsc",
    "tests/compiler_lsc_n9/frees-family-boxes.lsc",
    "tests/compiler_lsc_n9/frees-family-calls.lsc",
    "tests/compiler_lsc_n9/frees-family-closures.lsc",
    "tests/compiler_lsc_n9/frees-family-compares.lsc",
    "tests/compiler_lsc_n9/frees-family-places.lsc",
    "tests/compiler_lsc_n9/frees-new-compares.lsc",
    "tests/compiler_lsc_n9/frees-new-given-back.lsc",
    "tests/compiler_lsc_n9/frees-new-searches.lsc",
    "tests/compiler_lsc_n9/frees-new-results.lsc",
    "tests/compiler_lsc_n9/frees-new-string-inputs.lsc",
    "tests/compiler_lsc_n9/frees-new-table-args.lsc",
    "tests/compiler_lsc_n9/frees-new-tests.lsc",
    "tests/compiler_lsc_n9/optional-calls-like-methods.lsc",
    "tests/compiler_lsc_n9/optional-parallel-map-limit.lsc",
    "tests/compiler_lsc_n9/optional-parallel-map.lsc",
];

/// The programs of `FREES` and `CORRECT` whose leak check counts blocks
/// that the program keeps for its whole run by design, each with its
/// count: the descriptor
/// of each error-family member that it boxes, with its table for each
/// family the member joins, which lsc makes at the member's first box and
/// a data cell holds from then on (compiler/lsc/lower_families.lsc,
/// `lowerFamilyDescriptor`, where the Rust lsc had constants), and the
/// table of each type made into an interface value, made once
/// (lower_interfaces.lsc). In the `FREES` entries none grows with
/// the passes: a leak of one block a pass would add 100,000 or more. A
/// `CORRECT` entry loops only a few times, so its exact count is what
/// catches a leak there. Each other one must say `heap: 0 blocks live`,
/// but the `CORRECT` programs that `KNOWN_LEAKS` lists. A change that
/// frees them or keeps more changes the count here.
const KEPT_BLOCKS: &[(&str, i64)] = &[
    ("coalesce-never-null-family", 2),
    ("frees-family-bangs", 2),
    ("frees-family-boxes", 2),
    ("frees-family-calls", 5),
    ("frees-family-closures", 4),
    ("frees-family-compares", 2),
    ("frees-family-places", 4),
    ("frees-new-table-args", 1),
    // `Tag as Labeled`'s table; main's lsc keeps it too.
    ("release-outlined", 1),
    // The kept constant map's buffer, entries and index, static for good;
    // a growth record and other index left inside it would make 5.
    ("map-kept-mid-growth", 3),
];

/// Part 2's runtime operations whose runtime unit makes and releases
/// blocks with a drop callback: fs.list of more than 64 names, which
/// outgrows its names list, fs.listInfo, and proc.output, each in a loop
/// (`runtime_callback_blocks_are_freed`).
const RUNTIME_CALLBACKS: &str = "tests/compiler_lsc_checked_heap/runtime-callbacks.lsc";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-checked-heap")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The flags of a program file's `// build:` or `# build:` lines, such as
/// `--memory 8_mib`, which lsc takes before the path, as
/// tests/compiler_lsc_n9.rs reads them (`build_flags` there).
fn build_flags(source: &str) -> Vec<String> {
    flags_of(&std::fs::read_to_string(root().join(source)).unwrap_or_default())
}

/// The flags of `text`'s `// build:` or `# build:` lines.
fn flags_of(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| comments::directive(line, " build:"))
        .flat_map(|flags| flags.split_whitespace().map(str::to_string))
        .collect()
}

#[test]
fn build_lines_take_either_comment_marker() {
    for marker in ["//", "#"] {
        let text = format!("{marker} A program.\n{marker} build: --memory 8_mib\nfn main():\n  pass\n");
        assert_eq!(flags_of(&text), ["--memory", "8_mib"], "{text}");
    }
}

/// lsc's build of `source`, relative to the repository, into `out` with
/// `words` before the source, as tests/compiler_lsc_n9.rs builds its
/// scheduled programs, its `// build:` flags after `--scheduled`, with its
/// own build cache in `cache`.
fn build(cache: &Path, words: &[&str], source: &str, out: &Path) -> Output {
    build_as(cache, true, words, source, out)
}

/// `build`, as a dev build (`--dev`) or, with `dev` false, a prod one.
fn build_as(cache: &Path, dev: bool, words: &[&str], source: &str, out: &Path) -> Output {
    let mut command = Command::new(lsc());
    command
        .current_dir(root())
        .stdin(Stdio::null())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", cache)
        .arg("--scheduled");
    // A dev build: the programs print, which lsc's own form, a prod build
    // without `--dev`, refuses.
    if dev {
        command.arg("--dev");
    }
    command
        .args(build_flags(source))
        .args(["--target", "x86_64-linux"])
        .args(words)
        .arg(source)
        .arg("-o")
        .arg(out);
    let what = format!("lsc {} {source}", words.join(" "));
    cpu_limit::run(&mut command, RUN_LIMIT).unwrap_or_else(|error| panic!("{what} {error}"))
}

/// `build`, which must succeed.
fn built(cache: &Path, words: &[&str], source: &str, out: &Path) {
    let output = build(cache, words, source, out);
    assert!(
        output.status.success(),
        "lsc {} {source}: {:?}\n{}",
        words.join(" "),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A run of `program` within `RUN_LIMIT`, with no stdin.
fn run(program: &Path) -> Output {
    cpu_limit::run_group(Command::new(program).stdin(Stdio::null()), RUN_LIMIT)
        .unwrap_or_else(|error| panic!("{} {error}", program.display()))
}

/// lists.lsc's `main` line, read once for the whole test binary.
fn lists_main_line() -> usize {
    static LINE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LINE.get_or_init(|| line_of_main(&std::fs::read_to_string(root().join(LISTS)).unwrap()))
}

/// Whether `line` is the checked heap's stop for an operation `verb`
/// ("retain" or "release") on a block of 8 bytes that is `what` ("a
/// freed block", say) in `main` of lists.lsc, at the line where `main`
/// starts (`line_of_main`, read from the file, since a docstring above it
/// moves it), the file named from the program's folder: `lsc: checked heap: release of a freed block
/// 0x00007f0012345670 (8 bytes) in main (lists.lsc:<line>)`, where
/// `<line>` is `main`'s line (22 today). With `drops`, the size is followed
/// by the drops word that is not code, which the line names on its own:
/// `release of a block 0x… (8 bytes) whose drops word 0x…
/// is not code in main (…)`.
fn is_stop_line(line: &str, verb: &str, what: &str, drops: bool) -> bool {
    let main = lists_main_line();
    let start = format!("lsc: checked heap: {verb} of {what} 0x");
    // The file from the program's folder.
    let end = format!(" in main (lists.lsc:{main})");
    let hex = |text: &str| {
        text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    };
    let Some(rest) = line.strip_prefix(&start) else { return false };
    let Some(rest) = rest.strip_suffix(&end) else { return false };
    let Some((address, rest)) = rest.split_once(" (8 bytes)") else { return false };
    if !drops {
        return rest.is_empty() && hex(address);
    }
    let Some(word) = rest.strip_prefix(" whose drops word 0x").and_then(|r| r.strip_suffix(" is not code"))
    else {
        return false;
    };
    hex(address) && hex(word)
}

/// Part 1: each planted bug stops a checked build at once, with one line,
/// by SIGKILL; a plain build of a count bug runs as if nothing were wrong;
/// and a planted leak adds one to the leak check's count.
#[test]
fn each_planted_bug_stops_a_checked_build() {
    let directory = scratch("planted");
    let cache = directory.join("cache");
    let expected = run_plain_lists(&directory, &cache);
    for (kind, verb, what) in [
        ("release-twice", "release", "a freed block"),
        ("retain-freed", "retain", "a freed block"),
        ("bad-drops", "release", "a block"),
        // Found in `grow`'s release, three frames below `main`: the line
        // still names `main`.
        ("grow-freed", "release", "a freed block"),
    ] {
        let checked = directory.join(format!("{kind}-checked"));
        built(&cache, &["--checked-heap", "--plant-heap-bug", kind], LISTS, &checked);
        let output = run(&checked);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.signal(), Some(9), "{kind}: {:?}\n{stderr}", output.status);
        assert!(output.stdout.is_empty(), "{kind}: {}", String::from_utf8_lossy(&output.stdout));
        let lines: Vec<&str> = stderr.lines().collect();
        assert!(
            lines.len() == 1 && is_stop_line(lines[0], verb, what, kind == "bad-drops"),
            "{kind}: {stderr}"
        );
        // A plain build of a drops word that is no function calls it, and a
        // plain `grow` of a freed block reads its stale words.
        if kind == "bad-drops" || kind == "grow-freed" {
            continue;
        }
        let plain = directory.join(format!("{kind}-plain"));
        built(&cache, &["--plant-heap-bug", kind], LISTS, &plain);
        let output = run(&plain);
        assert!(output.status.success(), "{kind}, plain: {:?}", output.status);
        assert_eq!(output.stdout, expected.stdout, "{kind}, plain");
        assert!(output.stderr.is_empty(), "{kind}, plain: {}", String::from_utf8_lossy(&output.stderr));
    }
    let checked = directory.join("lists-checked");
    built(&cache, &["--checked-heap"], LISTS, &checked);
    let own = run(&checked);
    let leaked = directory.join("leak-checked");
    built(&cache, &["--checked-heap", "--plant-heap-bug", "leak"], LISTS, &leaked);
    let output = run(&leaked);
    assert!(output.status.success(), "leak: {:?}", output.status);
    assert_eq!(output.stdout, expected.stdout, "leak");
    let (rest, live) = leak_check(&String::from_utf8_lossy(&output.stderr));
    let (_, own_live) = leak_check(&String::from_utf8_lossy(&own.stderr));
    assert!(rest.is_empty(), "leak: {rest}");
    // lists.lsc leaks nothing of its own, and says so: a build that printed
    // no count would leave `own_live` empty.
    assert_eq!(own_live, Some(0), "lists.lsc's own count: {}", String::from_utf8_lossy(&own.stderr));
    assert_eq!(live, Some(1), "leak: one block more than lists.lsc's own");
    // A block released with a runtime unit's drop callback set stays in
    // memory, so it stays in the count (compiler/lsc/heap.lsc,
    // `keptBlockOps`); before, the release took it out, and fs.list's
    // outgrown names lists, 1,072 bytes a listing of 100 names, never
    // showed.
    let kept = directory.join("kept-callback-checked");
    built(&cache, &["--checked-heap", "--plant-heap-bug", "kept-callback"], LISTS, &kept);
    let output = run(&kept);
    assert!(output.status.success(), "kept-callback: {:?}", output.status);
    assert_eq!(output.stdout, expected.stdout, "kept-callback");
    let (rest, live) = leak_check(&String::from_utf8_lossy(&output.stderr));
    assert!(rest.is_empty(), "kept-callback: {rest}");
    assert_eq!(live, Some(1), "kept-callback: one block more than lists.lsc's own");
    let _ = std::fs::remove_dir_all(&directory);
}

/// `stderr` of a checked run without its leak check's line, the last,
/// `heap: <n> blocks live`, and `n`; or all of it and None where the
/// last line is not that.
fn leak_check(stderr: &str) -> (String, Option<i64>) {
    let body = stderr.strip_suffix('\n').unwrap_or(stderr);
    let (rest, last) = match body.rfind('\n') {
        Some(at) => (&stderr[..at + 1], &body[at + 1..]),
        None => ("", body),
    };
    let count = last.strip_prefix("heap: ").and_then(|tail| tail.strip_suffix(" blocks live"));
    match count.and_then(|n| n.parse::<i64>().ok()) {
        Some(n) if stderr.ends_with('\n') => (rest.to_string(), Some(n)),
        _ => (stderr.to_string(), None),
    }
}

/// lists.lsc's plain build and run, which must succeed.
fn run_plain_lists(directory: &Path, cache: &Path) -> Output {
    let plain = directory.join("lists-plain");
    built(cache, &[], LISTS, &plain);
    let output = run(&plain);
    assert!(output.status.success(), "lists.lsc: {:?}", output.status);
    output
}

/// The name of `source`, a path: its file's stem.
fn name_of(source: &str) -> String {
    Path::new(source).file_stem().unwrap().to_string_lossy().into_owned()
}

/// Part 2's check of `source`, the `index`th of its list: it runs under
/// `--checked-heap` and under window widening with two seeds as its plain
/// build does, and each run's leak check counts `live` blocks. Each way it
/// does not is a line of `failures`.
fn runs_as_its_plain_build(
    directory: &Path,
    cache: &Path,
    index: usize,
    source: &str,
    live_expected: i64,
    failures: &mut Vec<String>,
) {
    let name = name_of(source);
    let plain = directory.join(format!("{index}-{name}-plain"));
    built(cache, &[], source, &plain);
    let expected = run(&plain);
    for words in [&["--checked-heap"][..], &["--checked-heap=widen:1"], &["--checked-heap=widen:7"]] {
        let out = directory.join(format!("{index}-{name}-{}", words[0].replace(['=', ':'], "-")));
        built(cache, words, source, &out);
        let got = run(&out);
        let (rest, live) = leak_check(&String::from_utf8_lossy(&got.stderr));
        let same = got.stdout == expected.stdout && rest.as_bytes() == expected.stderr;
        if !same || got.status != expected.status {
            failures.push(format!(
                "{name} with {}: exits {:?}, plain {:?}\nstderr:\n{}",
                words[0],
                got.status,
                expected.status,
                String::from_utf8_lossy(&got.stderr)
            ));
        }
        if live != Some(live_expected) {
            failures.push(format!(
                "{name} with {}: the leak check says {live:?}, not {live_expected} blocks live",
                words[0]
            ));
        }
    }
}

/// Part 2: each of `CORRECT` runs under `--checked-heap` and under window
/// widening with two seeds as its plain build does.
#[test]
fn correct_programs_run_as_their_plain_builds_do() {
    let directory = scratch("correct");
    let cache = directory.join("cache");
    let mut failures = Vec::new();
    for (index, source) in CORRECT.iter().enumerate() {
        let name = name_of(source);
        let known = KNOWN_LEAKS.iter().find(|(leaky, _)| *leaky == name);
        let kept = KEPT_BLOCKS.iter().find(|(keeper, _)| *keeper == name);
        let live = known.map(|(_, count)| *count).or(kept.map(|(_, count)| *count)).unwrap_or(0);
        runs_as_its_plain_build(&directory, &cache, index, source, live, &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    let _ = std::fs::remove_dir_all(&directory);
}

/// Part 2 for `FREES`: each runs under `--checked-heap` and under window
/// widening with two seeds as its plain build does, with no block freed
/// early and no block live at exit but those `KEPT_BLOCKS` names.
#[test]
fn leak_fixtures_run_as_their_plain_builds_do() {
    let directory = scratch("frees");
    let cache = directory.join("cache");
    let mut failures = Vec::new();
    for (index, source) in FREES.iter().enumerate() {
        let name = name_of(source);
        let kept = KEPT_BLOCKS.iter().find(|(keeper, _)| *keeper == name);
        let live = kept.map_or(0, |(_, count)| *count);
        runs_as_its_plain_build(&directory, &cache, index, source, live, &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    let _ = std::fs::remove_dir_all(&directory);
}

/// Part 2 for optional-capability-temps.lsc: operations on optional
/// capabilities, each with the capability present and absent, whose new
/// results a parent reads in place or a binding takes, and whose new
/// arguments the call releases, run under `--checked-heap` and under
/// window widening as the plain build does, with no block freed early and
/// none live at exit (compiler/lsc/lower_optional.lsc,
/// `lowerOptionalCapabilityCall`; lower_frees.lsc, `readsKid`;
/// lower_lists.lsc, `freshIn`; lower_bytes.lsc, `drawsBytes`; lower_io.lsc,
/// `givesHandle`). Each run gets an empty environment: the startup copy
/// that `env` and `args` read keeps a block for each of its variables to
/// the end, 26 on one CI host, so its count would differ by host. At an
/// earlier head, fd752e1b, `--checked-heap` crashed (SIGSEGV) in the first
/// absent loop. On main at 3b1212d4, which released no new argument of
/// these calls and took no result as new, 8,000 blocks were live: 3,000
/// of them the new arguments (`env?.get` gives null here). At this PR
/// with only `readsKid`'s method-only line restored, 3,000.
#[test]
fn optional_capability_arguments_and_results_run_as_their_plain_builds_do() {
    let directory = scratch("optional-temps");
    let cache = directory.join("cache");
    let plain = directory.join("plain");
    built(&cache, &[], OPTIONAL_TEMPS, &plain);
    let expected = run_with_no_environment(&plain);
    assert!(expected.status.success(), "plain: {:?}", expected.status);
    assert_eq!(
        String::from_utf8_lossy(&expected.stdout),
        "temps present 2000\ntemps absent 0\nlists present 2000\nlists absent 0\nbinds present 4000\nbinds absent 0\n"
    );
    for words in [&["--checked-heap"][..], &["--checked-heap=widen:1"], &["--checked-heap=widen:7"]] {
        let out = directory.join(words[0].replace(['=', ':'], "-"));
        built(&cache, words, OPTIONAL_TEMPS, &out);
        let got = run_with_no_environment(&out);
        let stderr = String::from_utf8_lossy(&got.stderr);
        let (rest, live) = leak_check(&stderr);
        assert_eq!(got.status, expected.status, "{}: {stderr}", words[0]);
        assert_eq!(got.stdout, expected.stdout, "{}: {stderr}", words[0]);
        assert_eq!(rest.as_bytes(), expected.stderr, "{}", words[0]);
        assert_eq!(live, Some(0), "{}: {stderr}", words[0]);
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// The program that `optional_capability_arguments_and_results_run_as_their_plain_builds_do`
/// runs, relative to the repository.
const OPTIONAL_TEMPS: &str = "tests/compiler_lsc_checked_heap/optional-capability-temps.lsc";

/// A run of `program` with an empty environment, within `RUN_LIMIT`, with
/// no stdin.
fn run_with_no_environment(program: &Path) -> Output {
    cpu_limit::run_group(Command::new(program).env_clear().stdin(Stdio::null()), RUN_LIMIT)
        .unwrap_or_else(|error| panic!("{} {error}", program.display()))
}

/// Part 3: with one cache, a checked build after a plain build of the
/// same source writes other bytes, and a plain build after it the plain
/// bytes again.
#[test]
fn a_checked_build_is_not_the_cached_plain_build() {
    let directory = scratch("cached");
    let cache = directory.join("cache");
    let read = |path: &Path| std::fs::read(path).unwrap();
    let first = directory.join("first");
    built(&cache, &[], LISTS, &first);
    let checked = directory.join("checked");
    built(&cache, &["--checked-heap"], LISTS, &checked);
    let widened = directory.join("widened");
    built(&cache, &["--checked-heap=widen:3"], LISTS, &widened);
    let again = directory.join("again");
    built(&cache, &[], LISTS, &again);
    assert_ne!(read(&first), read(&checked), "the checked build is the plain one");
    assert_ne!(read(&checked), read(&widened), "the widened build is the checked one");
    assert_eq!(read(&first), read(&again), "a plain build after a checked one differs");
    let _ = std::fs::remove_dir_all(&directory);
}

/// Part 4: `--no-traps` finds no trap in a checked build, widened or not,
/// and the build still stops a planted bug.
#[test]
fn no_traps_builds_a_checked_program() {
    let directory = scratch("no-traps");
    let cache = directory.join("cache");
    let out = directory.join("widened");
    built(&cache, &["--no-traps", "--checked-heap=widen:5"], LISTS, &out);
    let planted = directory.join("planted");
    built(&cache, &["--no-traps", "--checked-heap", "--plant-heap-bug", "release-twice"], LISTS, &planted);
    let output = run(&planted);
    assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
    let _ = std::fs::remove_dir_all(&directory);
}

/// Part 5: the words lsc refuses, each with what its message says.
#[test]
fn the_flag_refuses_other_words() {
    let directory = scratch("refusals");
    let cache = directory.join("cache");
    let out = directory.join("out");
    for (words, expected) in [
        (vec!["--checked-heap=fast"], "`--checked-heap=` takes `widen:<seed>`, not `fast`"),
        (vec!["--checked-heap=widen:x"], "takes a whole number as its seed, not `x`"),
        (vec!["--checked-heap", "--checked-heap=widen:1"], "`--checked-heap` is given twice"),
        (
            vec!["--plant-heap-bug", "spill"],
            "`--plant-heap-bug` takes one of release-twice, retain-freed, bad-drops, leak, grow-freed, kept-callback, borrow-writes, borrow-owned, not `spill`",
        ),
    ] {
        let output = build(&cache, &words, LISTS, &out);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc {} builds", words.join(" "));
        assert!(stderr.contains(expected), "lsc {}: {stderr}", words.join(" "));
        assert!(!out.exists(), "lsc {} wrote {}", words.join(" "), out.display());
    }
    // A planted bug is a dev build's only, with the checked heap or
    // without it: a prod build refuses the flag before it
    // reads the program, so lists.lsc's `print`s don't matter.
    for words in
        [vec!["--plant-heap-bug", "release-twice"], vec!["--checked-heap", "--plant-heap-bug", "leak"]]
    {
        let output = build_as(&cache, false, &words, LISTS, &out);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "lsc {} builds without --dev", words.join(" "));
        assert!(
            stderr.contains("`--plant-heap-bug` is a dev build's: add `--dev`"),
            "lsc {}: {stderr}",
            words.join(" ")
        );
        assert!(!out.exists(), "lsc {} wrote {}", words.join(" "), out.display());
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// Part 2 for `RUNTIME_CALLBACKS`: in its plain build every call succeeds
/// and each operation keeps under its bound of bytes a call, each line
/// saying `true`; its checked build's calls all succeed too, and it counts
/// no block live at exit. Before
/// that fix the plain build kept 1,072 bytes a listing of 100 names with
/// fs.list and 38,928 for 300 with fs.listInfo; and before the checked heap
/// counted a kept block (compiler/lsc/heap.lsc, `keptBlockOps`), its leak
/// check left the kept lists out: fs.list's leak said `heap: 0 blocks
/// live`, and fs.listInfo's counted only the names' string buffers, not
/// the lists that held them (a probe on
/// a CI host, Nov 14: 135 blocks live, then 20,535 after 200 listings of
/// 100 names with the names fix taken out).
#[test]
fn runtime_callback_blocks_are_freed() {
    let directory = scratch("runtime-callbacks");
    let cache = directory.join("cache");
    let plain = directory.join("plain");
    built(&cache, &[], RUNTIME_CALLBACKS, &plain);
    let expected = run(&plain);
    let stdout = String::from_utf8_lossy(&expected.stdout);
    assert!(expected.status.success(), "plain: {:?}\n{stdout}", expected.status);
    let mut wanted = Vec::new();
    for names in [60, 100, 300] {
        for how in ["fs.list", "fs.listInfo"] {
            wanted.push(format!(
                "{how} of {names} names: each call gave {names} and kept under 256 bytes: true"
            ));
        }
    }
    wanted.push("proc.output of echo: each call gave 6 and kept under 256 bytes: true".to_string());
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        wanted,
        "plain: a call failed or kept memory:\n{}",
        String::from_utf8_lossy(&expected.stderr)
    );
    // The checked build's `mem.taken()` counts what its quarantine lets go
    // of, so its lines' byte bounds are not read here: only that every call
    // succeeded and its leak check.
    let checked = directory.join("checked");
    built(&cache, &["--checked-heap"], RUNTIME_CALLBACKS, &checked);
    let got = run(&checked);
    let stderr = String::from_utf8_lossy(&got.stderr);
    assert!(got.status.success(), "checked: {:?}\n{stderr}", got.status);
    assert!(!stderr.contains("calls did not give"), "checked: calls failed:\n{stderr}");
    let (_, live) = leak_check(&stderr);
    assert_eq!(live, Some(0), "checked: the leak check counts blocks live:\n{stderr}");
    let _ = std::fs::remove_dir_all(&directory);
}
