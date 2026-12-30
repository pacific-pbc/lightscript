//! A program counts its buffers plainly only where it links no export that makes a task
//! (compiler/lsc/lower_lists.lsc, `plainCounts`). That list must name every runtime export that
//! reaches `taskCreate` (runtime/tasks.lsc), or a program with a second task would count plainly
//! and race. This test finds each such export from the runtime's sources, following calls within a
//! file and across `@extern` names, and fails when one is missing from `taskMakingExports`, so a
//! new way to make a task gets a look at the decision.

#[path = "support/code_mask.rs"]
mod code_mask;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A top-level function of a runtime unit: its name, the symbol it exports
/// (or the one it is the `@extern` of), and its body's text.
struct Function {
    file: String,
    name: String,
    export: Option<String>,
    extern_of: Option<String>,
    body: String,
}

fn quoted(line: &str) -> Option<String> {
    let start = line.find('"')? + 1;
    let end = start + line[start..].find('"')?;
    Some(line[start..end].to_string())
}

fn functions() -> Vec<Function> {
    let mut out = Vec::new();
    let mut entries: Vec<_> =
        std::fs::read_dir(root().join("runtime")).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.extension().is_none_or(|e| e != "lsc") {
            continue;
        }
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        // Comments and `'''` docstrings are blanked (`mask_comments`, which
        // keeps literals and stops the test on what it can't read), so one
        // between an `@export` and its `fn`, or a bare docstring line at
        // column 0, clears nothing.
        // Whether a line is top-level is read with literals blanked too
        // (`mask_code`), so a multi-line literal's column-0 line is none.
        let source = std::fs::read_to_string(&path).unwrap();
        let text = code_mask::mask_comments(&source);
        let code = code_mask::mask_code(&source);
        assert_eq!(text.lines().count(), code.lines().count(), "{file}: both masks keep every line");
        let mut export = None;
        let mut extern_of = None;
        let mut current: Option<Function> = None;
        for (line, code_line) in text.lines().zip(code.lines()) {
            // A multi-line signature closes at column 0 (`) -> Addr:`); it
            // is still the function's.
            let top = !code_line.starts_with(' ') && !code_line.is_empty() && !code_line.starts_with(')');
            if top {
                if let Some(f) = current.take() {
                    out.push(f);
                }
                if line.starts_with("@export(") {
                    export = quoted(line);
                } else if line.starts_with("@extern(") {
                    extern_of = quoted(line);
                } else if let Some(rest) = line.strip_prefix("fn ") {
                    let name: String =
                        rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    current = Some(Function {
                        file: file.clone(),
                        name,
                        export: export.take(),
                        extern_of: extern_of.take(),
                        body: String::new(),
                    });
                } else if !line.starts_with('@') {
                    export = None;
                    extern_of = None;
                }
            } else if let Some(f) = current.as_mut() {
                f.body.push_str(line);
                f.body.push('\n');
            }
        }
        if let Some(f) = current.take() {
            out.push(f);
        }
    }
    out
}

fn calls(body: &str, name: &str) -> bool {
    let needle = format!("{name}(");
    body.match_indices(&needle).any(|(at, _)| {
        at == 0 || !body[..at].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
    })
}

/// The symbols the runtime exports whose functions reach `taskCreate`.
fn task_making_exports() -> BTreeSet<String> {
    exports_reaching("taskCreate")
}

/// The symbols the runtime exports whose functions reach `target`, calling
/// it directly, through a function of the same file, or through another
/// file's export by its `@extern` name. Its scope stops there: a call by
/// name to another file of the same unit, or a function handed over as
/// `rt.function(...)`, is not followed. For threads,
/// `every_thread_the_runtime_starts_is_audited` checks the call sites
/// instead, which no path to them can miss.
fn exports_reaching(target: &str) -> BTreeSet<String> {
    let all = functions();
    // Each symbol's local name in each file that declares it `@extern`.
    let mut makes: BTreeSet<(String, String)> = BTreeSet::new();
    let mut symbols: BTreeSet<String> = BTreeSet::new();
    loop {
        let before = makes.len();
        for f in &all {
            if f.extern_of.is_some() {
                continue;
            }
            let key = (f.file.clone(), f.name.clone());
            if makes.contains(&key) {
                continue;
            }
            let direct = calls(&f.body, target);
            let local = all.iter().any(|g| {
                g.file == f.file
                    && makes.contains(&(g.file.clone(), g.name.clone()))
                    && calls(&f.body, &g.name)
            });
            let external = all.iter().any(|g| {
                g.file == f.file
                    && g.extern_of.as_ref().is_some_and(|s| symbols.contains(s))
                    && calls(&f.body, &g.name)
            });
            if direct || local || external {
                makes.insert(key);
                if let Some(s) = &f.export {
                    symbols.insert(s.clone());
                }
            }
        }
        if makes.len() == before {
            break;
        }
    }
    symbols
}

/// The strings in lower_lists.lsc's `taskMakingExports`.
fn listed() -> BTreeSet<String> {
    let text = std::fs::read_to_string(root().join("compiler/lsc/lower_lists.lsc")).unwrap();
    let start = text.find("fn taskMakingExports()").expect("lower_lists.lsc: no taskMakingExports");
    let rest = &text[start..];
    let end = rest.find("\n\n").unwrap_or(rest.len());
    rest[..end].lines().filter_map(quoted).collect()
}

#[test]
fn every_export_that_makes_a_task_turns_plain_counts_off() {
    // `lsc_scheduler_run` makes `main`'s own task, the one every program has.
    let mut found = task_making_exports();
    found.remove("lsc_scheduler_run");
    // The parse above still finds the ones the audit names.
    for known in ["lsc_task_spawn", "lsc_task_spawn_then", "lsc_service_spawn"] {
        assert!(found.contains(known), "runtime: {known} not found among {found:?}");
    }
    let listed = listed();
    // And every export the list names, so a parse that finds fewer (one
    // that reads too little of the runtime) fails here too: the list and
    // the parse name the same set.
    let unfound: Vec<&String> = listed.iter().filter(|s| !found.contains(*s)).collect();
    assert!(
        unfound.is_empty(),
        "the runtime parse found no task-making export {unfound:?} that taskMakingExports lists; it found {found:?}"
    );
    let missing: BTreeMap<_, _> =
        found.iter().filter(|s| !listed.contains(*s)).map(|s| (s.clone(), ())).collect();
    assert!(
        missing.is_empty(),
        "exports that make a task but leave plain counts on (add each to taskMakingExports in compiler/lsc/lower_lists.lsc): {:?}",
        missing.keys().collect::<Vec<_>>()
    );
}

/// The runtime exports that start an OS thread, as the thread audit (and the comment on
/// `plainCounts` in compiler/lsc/lower_lists.lsc) knows them: the
/// scheduler's workers and I/O threads, the readiness thread, the signal
/// thread and the cleanup thread. The keychain thread is macOS's alone
/// (`@target("macos-arm64")`), where every count stays atomic.
const THREAD_STARTING_EXPORTS: &[&str] = &[
    // The scheduler's workers and I/O threads (runtime/tasks.lsc).
    "lsc_scheduler_run",
    // The readiness thread (runtime/streams.lsc, `readinessMain`).
    "lsc_io_wake_fd",
    // The signal thread (runtime/signals.lsc, `signalMain`).
    "lsc_signals_init",
    // The cleanup thread (runtime/cleanups.lsc, `catchMain`).
    "lsc_cleanups_init",
    // Not here: scrub-on-write's `lsc_cleanups_init_scrub` starts no thread
    // at a program's start. It hands `catchStartLazy` to the scrub as a
    // hook (`rt.function`, which this walk does not follow), and the scrub
    // starts the same cleanup thread before its first held byte
    // (runtime/scrub.lsc, `catchStart`). Its one call site,
    // `catchThreadStart`, is in AUDITED_THREADS.
    // macOS only (runtime/keychain.lsc, `keychainMain`).
    "lsc_keychain_start",
];

#[test]
fn the_exports_that_start_a_thread_are_the_audited_ones() {
    // Every Linux thread the runtime starts comes from `threadCreate`
    // (runtime/linux.lsc; runtime/darwin.lsc on macOS).
    let found = exports_reaching("threadCreate");
    let audited: BTreeSet<String> = THREAD_STARTING_EXPORTS.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        found, audited,
        "the runtime exports that start an OS thread changed. A thread that counts a program buffer while the program's one task runs would race with plain counts. Check the new or gone thread against the thread audit in `plainCounts`' comment (compiler/lsc/lower_lists.lsc), update that comment, then set THREAD_STARTING_EXPORTS here to what this test found"
    );
}

/// Each place the runtime starts an OS thread: the file, the function that calls `threadCreate`
/// there, and the entry it hands over (`rt.function(<entry>)`), one item per call, so a second call
/// of one site shows. A call that passes a local (the scheduler's `entry`) gives one item for each
/// `rt.function(...)` that the function assigns to that local.
fn thread_sites() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for f in functions() {
        if f.extern_of.is_some() {
            continue;
        }
        for line in f.body.lines() {
            if !calls(line, "threadCreate") {
                continue;
            }
            // This reads one line a call, so a call split over lines would show no entry.
            assert!(
                !line.trim_end().ends_with("threadCreate("),
                "{}: `{}` splits a threadCreate call over lines; keep each call on one line so this audit reads it",
                f.file,
                f.name
            );
            let named = function_refs(line);
            if !named.is_empty() {
                for entry in named {
                    out.push((f.file.clone(), f.name.clone(), entry));
                }
                continue;
            }
            // The third argument names a local: each function the body
            // assigns to it.
            let args = &line[line.find("threadCreate(").unwrap() + "threadCreate(".len()..];
            let local = argument(args, 2);
            let assigned: Vec<String> = f
                .body
                .lines()
                .filter(|l| l.trim_start().starts_with(&format!("{local} =")))
                .flat_map(function_refs)
                .collect();
            assert!(
                !assigned.is_empty(),
                "{}: `{}` passes `{local}` to threadCreate, and no `{local} = ` line names an rt.function",
                f.file,
                f.name
            );
            for entry in assigned {
                out.push((f.file.clone(), f.name.clone(), entry));
            }
        }
    }
    out.sort();
    out
}

/// Each `rt.function(<name>)` on `line`, in order.
fn function_refs(line: &str) -> Vec<String> {
    line.match_indices("rt.function(")
        .map(|(at, _)| {
            line[at + "rt.function(".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect()
        })
        .collect()
}

/// Argument `n` (from 0) of a call whose arguments start `args`, split at
/// the commas outside parentheses.
fn argument(args: &str, n: usize) -> String {
    let mut depth = 0usize;
    let mut index = 0;
    let mut current = String::new();
    for c in args.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                if index == n {
                    break;
                }
                index += 1;
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    current.trim().to_string()
}

/// The threads the thread audit covers (`plainCounts`'
/// comment in compiler/lsc/lower_lists.lsc).
const AUDITED_THREADS: &[(&str, &str, &str)] = &[
    // The scheduler's workers and I/O threads, which the supervisor starts
    // when work needs them (`startWanted`; `startIo` for an I/O thread).
    // Each touches the program's buffers only while its one task is
    // parked, as when they all started at once.
    ("tasks.lsc", "startIo", "ioMain"),
    ("tasks.lsc", "startWanted", "workerMain"),
    // The readiness thread.
    ("streams.lsc", "initialize", "readinessMain"),
    // The signal thread, at `signalsInit` or again in a `proc.fork()`
    // child (`forkSignalsChild`), both through `signalThreadStart`.
    ("signals.lsc", "signalThreadStart", "signalMain"),
    // The cleanup thread, at a start with cleanups (`cleanupsInit`) or,
    // for scrub-on-write, before the first held byte (`catchStartLazy`).
    ("cleanups.lsc", "catchThreadStart", "catchMain"),
    // The line of a sleep whose clock failed, one raw write of a
    // permanent table; it counts no buffer.
    ("streams.lsc", "sleepWarn", "sleepWarnMain"),
    // macOS only, where every count stays atomic.
    ("keychain.lsc", "startThread", "keychainMain"),
    // Darwin tracked containment's reaper owns retained containment
    // handles and child records; registry/handle locks protect hand-offs.
    // macOS only: the program's inline counts and shared runtime counts
    // stay atomic.
    ("processes.lsc", "macContainReaperStart", "macContainReaperMain"),
    // The tie thread of a `tied:` start (Linux): it runs `spawn`'s
    // raw system calls on addresses the starting call holds while that
    // call waits for its answer, and counts no buffer.
    ("processes.lsc", "tieStart", "tieMain"),
    // The stop test's thread, only in a build with the test-only `--test-clock-hook` and with
    // LSC_TEST_STOP_SUBMIT set. It submits one read of its own pipe (its request and result in permanent
    // tables, its handle and buffer made by `stopTestStart` and never freed), writes one byte on that pipe
    // and stores its outcome in a permanent table; it counts no buffer.
    ("streams.lsc", "stopTestStart", "stopTestMain"),
    // The I/O lock's hold test thread, only in a build with the
    // test-only `--test-clock-hook` and with LSC_TEST_HOLD_IO set. It takes
    // and releases the I/O lock and reads the clock; it counts no buffer.
    ("streams.lsc", "holdTestStart", "holdTestMain"),
];

#[test]
fn every_thread_the_runtime_starts_is_audited() {
    // However a program reaches it, a thread starts at one of these sites,
    // so a new site is a new thread for the audit.
    let found = thread_sites();
    let mut audited: Vec<(String, String, String)> =
        AUDITED_THREADS.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
    audited.sort();
    assert_eq!(
        found, audited,
        "the runtime's threadCreate sites changed. A thread that counts a program buffer while the program's one task runs would race with plain counts. Check each new site's thread against the audit in `plainCounts`' comment (compiler/lsc/lower_lists.lsc), update that comment, then set AUDITED_THREADS here to what this test found"
    );
    // Program code never starts a thread of its own: lsc emits no call of
    // the runtime's thread export.
    let mut stack = vec![root().join("compiler/lsc")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "lsc") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !text.contains("\"lsc.thread_create\""),
                    "{} names lsc.thread_create: a program-started thread needs the plain-counts audit",
                    path.display()
                );
            }
        }
    }
}
