//! S1-13: cooperative cancellation (docs/m7-tasks.md, "Cancellation (S1-13)"), natively.
//! `r <= h.cancel()` asks a task to stop and waits until it has; a task
//! stops at its next wait, its children with it, and gives `CancelledError`;
//! `r <= within(ms: n, f(x))` stops `f(x)` past `n` milliseconds and gives
//! `TimedOutError`; a grouped wait whose `!` element fails stops the others,
//! and so does a `!` exit from a task block; a stopped task closes
//! what it held and kills the children it started, with their group when
//! they lead one. tests/node_cancellation.rs runs the programs on node.
//!
//! The programs are in tests/cancellation/, each with its expected output
//! beside it (`.out`). Each sleeps 20 s or more where it stops a task, so
//! a run within `support::LIMIT` shows the stops are prompt.

#[path = "cancellation/support.rs"]
mod support;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/kernel_release.rs"]
mod kernel_release;

#[path = "support/key_value.rs"]
mod key_value;

use std::process::Command;
use support::*;

/// A sleeping task, a task not started yet, a parent with its children, a
/// receive, a send and a timed receive each stop at once; a task that
/// ended first gives its value; a task waiting for a stopped task's value
/// stops too; `task h.cancel()` runs as a task.
#[test]
fn a_task_stops_at_its_next_wait() {
    let (exe, expected) = build("cancel");
    expect(&exe, &[], &expected);
}

/// `within` gives the call's value within the deadline, `TimedOutError` past
/// it (`null` for a call with no result), stops the call at once with 0,
/// takes `!` after the wait, runs as a task, and nests.
#[test]
fn within_bounds_a_call() {
    let (exe, expected) = build("within");
    expect(&exe, &[], &expected);
}

/// A task in `within` that is asked to stop just after its call ends, and
/// before it runs again, ends; its deadline wakes nothing later.
#[test]
fn a_within_stopped_after_its_call_ended_leaves_no_timer() {
    let (exe, expected) = build("within_stopped");
    expect(&exe, &[], &expected);
}

/// Once a grouped wait's `!` element fails, its other elements stop, with
/// or without their own `!`; when none fails, each gives its value. A `!`
/// exit from a task block stops the task it did not wait for.
#[test]
fn a_failure_stops_the_other_tasks() {
    let (exe, expected) = build("grouped");
    expect(&exe, &[], &expected);
}

/// A task stopped while it waits at the end of a task block or
/// `await while` block stops the block's tasks at once, 20 s sleeps and
/// endless loops, a grandchild included (S1-13 third review), and then
/// stops at the block's end: no code after it runs, a callee's, a
/// generator's or a `map` closure's included, nor after a `break` or a
/// `return` out of a block; it gives `CancelledError` or `TimedOutError` (fourth
/// review).
#[test]
fn a_stop_reaches_the_tasks_a_block_end_waits_for() {
    let (exe, expected) = build("joins");
    expect(&exe, &[], &expected);
}

/// A task stopped while a closure of `map`, `filter`, `find`, `findIndex`,
/// `any`, `all` or `count` waits stops there: the method calls the closure
/// for no other element (S1-13 fourth review).
#[test]
fn a_stop_ends_a_list_methods_closure_calls() {
    let (exe, expected) = build("closures");
    expect(&exe, &[], &expected);
}

/// A generator whose code waits ends at its wait when its task stops, and
/// its reader stops after the resume: a `for` loop, `collect()`, `next()`,
/// a struct iterator and an erased one. None goes on with an empty item.
#[test]
fn a_generator_stops_with_its_task() {
    let (exe, expected) = build("generators");
    expect(&exe, &[], &expected);
}

/// A waiting generator that starts tasks, with a kept handle or in a
/// task block of its body, ends at its wait when its reader's task
/// stops: it asks its tasks to stop and joins them, and the reader, which
/// starts none of its own, gives `CancelledError` or `TimedOutError`. Read by `for`,
/// `collect()` and `next()`, waiting on a sleep or a receive, stopped by
/// `h.cancel()` and by `within`; through a nested generator, a reader that
/// joins its own tasks, and at the generator's own block's end. A task the
/// reader starts after an error's last item is not stopped (S1-13 fifth
/// review).
#[test]
fn a_generator_stops_the_tasks_it_started() {
    let (exe, expected) = build("generator_tasks");
    expect(&exe, &[], &expected);
}

/// A 60 s sleep cancelled while a child runs, and `within(ms: 60000, f())`
/// whose call runs a short child, gives up a timed read, or waits for a
/// child and then sleeps: each ends at once, and so does the program
/// (S1-13 sixth review; tests/node_cancellation.rs times node's runs).
#[test]
fn a_stopped_or_met_deadline_holds_nothing() {
    let (exe, expected) = build("deadlines");
    expect(&exe, &[], &expected);
}

/// A service method that waits for a task that stopped, here the child
/// its caller handed it before `h.cancel()` or `within` stopped the
/// caller, stops, and the caller stops in turn; the service then serves
/// the calls queued after it, and later ones, with their own values. The
/// methods' results hold an error family, an `IoError` and an error
/// struct at tag 0. Before the fix the program crashed with SIGSEGV,
/// at the caller's trace place, and a later caller got a zero value, then
/// waited for ever once the service's task had ended.
#[test]
fn a_service_method_that_stops_stops_its_caller() {
    let (exe, expected) = build("services");
    expect(&exe, &[], &expected);
}

/// A `parallelMap(f, limit: n)` worker whose call stops while the
/// caller is not asked to stop asks the caller to stop, with the other
/// workers, so the caller never goes on with the zeros the result list
/// starts as; a closure that never waits runs each call to its end when
/// the caller is asked to stop. Before the fix the caller gave "1, 0, 0"
/// for a `List<int in 1..10>`, and waited 20 s for the other worker.
#[test]
fn a_parallel_map_worker_that_stops_stops_its_caller() {
    let (exe, expected) = build("parallel_map_stop");
    expect(&exe, &[], &expected);
}

/// A `parallelMap(f)` call, without `limit:`, whose caller is asked to
/// stop before the call or during it: each range task fills its whole
/// range, so the caller, which has no check for a stop after the call,
/// never goes on with a place no call wrote in the list, which starts
/// unwritten, of `int`s, `str`s or structs.
#[test]
fn a_parallel_map_whose_caller_stops_fills_its_list() {
    let (exe, expected) = build("parallel_map_unrun");
    expect(&exe, &[], &expected);
}

/// service_procs.lsc: a child an earlier request left in a service's state
/// runs on when a later request's method stops; before the fix that
/// stop killed every child the service's runner held.
#[test]
fn a_stopping_service_request_leaves_an_earlier_request_s_child_running() {
    let (exe, expected) = build("service_procs");
    expect(&exe, &[], &expected);
}

/// bang_waits/main.lsc, built as it is, prints before.out: S1-13's `!` stops
/// its `tasks.all:` block's task, but a generator's waits for it, as with
/// RC2. `lsc fix` leaves every `!`, and `lsc fix --wait-on-error` says to run
/// `lsc migrate`, which `lsc_migrate_wait_on_error_keeps_rc2s_waits` runs.
#[test]
fn bang_waits_runs_as_s1_13_says_and_lsc_fix_leaves_each_bang() {
    let (dir, original, _, before, _) = bang_waits();
    let main = dir.join("main.lsc");
    let main = main.to_str().unwrap();
    let exe = dir.join("before");
    let out = lsc(&["build", "--dev", main, "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    let out = run(Command::new(&exe), LIMIT);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), before);
    let plain =
        Command::new(lsc_test_compiler::path()).current_dir(&dir).args(["fix", "main.lsc"]).output().unwrap();
    assert!(plain.status.success(), "lsc fix: {}", text(&plain.stderr));
    assert_eq!(std::fs::read_to_string(main).unwrap(), original, "lsc fix without the flag");
    let refused = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["fix", "--wait-on-error", "main.lsc"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("run `lsc migrate --wait-on-error <source>...`"),
        "{}",
        text(&refused.stderr)
    );
    assert_eq!(std::fs::read_to_string(main).unwrap(), original, "lsc fix --wait-on-error");
}

/// A task asked to stop before it starts never runs: the tasks a stopping
/// task starts write nothing.
#[test]
fn a_task_stopped_before_it_starts_never_runs() {
    let (exe, expected) = build("unrun");
    expect(&exe, &[], &expected);
}

/// `within` and a cancel each end a connect to an address that takes no
/// packets at once.
#[test]
fn a_stop_ends_a_connect() {
    let (exe, expected) = build("connect");
    expect(&exe, &[], &expected);
}

/// `main` that waits for a stopped task's value stops: `CancelledError:
/// cancelled` on standard error, and status 1.
#[test]
fn main_stops_as_cancelled() {
    let (exe, expected) = build("main");
    let out = run(Command::new(&exe), LIMIT);
    assert_eq!(text(&out.stdout), expected);
    assert_eq!(text(&out.stderr), "CancelledError: cancelled\n");
    assert_eq!(out.status.code(), Some(1));
}

/// A stopped task's child is killed; its background grandchild lives on.
#[test]
fn a_stopped_task_kills_its_child() {
    let (exe, expected) = build("kill");
    expect(&exe, &[], &expected);
}

/// With `group:`, the child's whole group is killed, grandchild included
/// (docs/m8-processes-sockets.md, item 10.1).
#[test]
fn a_stopped_task_kills_its_childs_group() {
    let (exe, expected) = build("kill_group");
    expect(&exe, &[], &expected);
}

/// A `group:` child that has exited, and whose wait has
/// ended, while a grandchild in its group runs on and holds its standard
/// output. The stop kills the grandchild too: the child stays a zombie
/// while its Process is held, so its pid, the group's id, is still its
/// own, and it is reaped once the stopped task lets the Process go.
#[test]
fn a_stopped_task_kills_an_exited_childs_group() {
    let (exe, expected) = build("kill_group_exited");
    expect(&exe, &[], &expected);
}

/// Tasks stopped in a pipe read, an accept and a sleep hold no descriptor
/// after them, and their children are reaped.
#[test]
fn a_stopped_task_holds_no_descriptor() {
    let (exe, expected) = build("leaks");
    let port = free_port().to_string();
    expect(&exe, &[descriptor_dir(), &port], &expected);
}

/// A cancel and `within` each end a task's wait in `w.next()` and in
/// `w.next(timeout_ms:)` at once, on a watch the task started and on one it
/// shares; the shared watch gives events after, and the stopped tasks hold
/// no descriptor (S2-02 second review: the wait never returned). `fs.watch`
/// runs natively on Linux and on macOS on arm64 (docs/m11-files.md,
/// "Watching a path", item 6).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_stop_ends_a_wait_on_a_watch() {
    let (exe, expected) = build("watch");
    let dir = fresh("watched");
    expect(&exe, &[dir.to_str().unwrap(), descriptor_dir()], &expected);
}

/// A Reader's and a Writer's call that a stop ends while it waits for its
/// Stream, by `within`, `h.cancel()` and a failing `!` sibling, gives the
/// Reader or the Writer back: the next calls read the lines the child
/// writes later, and write and flush, and a Writer's bytes are written at
/// exit (stdlib S1-16 and S2-06 with S1-13: each call waited for ever, and
/// the program ended `deadlock: every task is waiting`).
#[test]
fn a_stopped_stream_call_gives_its_reader_or_writer_back() {
    let (exe, expected) = build("streams");
    expect(&exe, &[], &expected);
}

/// A prompt that a stop ends, by `within`, `h.cancel()` and a failing `!`
/// sibling, gives the prompts' turn back, and the next prompt reads on from
/// the part of the line it read: `ab`, then `c` 1 s later, is `abc`.
#[test]
fn a_stopped_prompt_gives_its_turn_and_its_line_back() {
    let (exe, expected) = build("prompt");
    let out = run_fed(Command::new(&exe), PROMPT_FIRST, PROMPT_LATER, LIMIT);
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), PROMPT_QUESTIONS);
    assert!(out.status.success(), "{:?}", out.status);
}

/// A Writer's write of a slow pipe, `(sleep 3; ...)`, that a failing `!`
/// sibling stops keeps the bytes it did not write, none of them for a full
/// pipe, and a later flush, or the write at exit, writes them: every line
/// whose `writeLine` returned arrives, whole and in order. First a child's
/// standard input, then a flush; then the program's own standard output
/// and the write at exit (the review of 5ccf8321: the stopped write dropped
/// every byte the Writer held: 656 of 1,310 accepted lines arrived on a Mac).
#[test]
fn a_stopped_writer_write_keeps_the_bytes_it_did_not_write() {
    let (exe, expected) = build("writer_stop");
    expect(&exe, &[], &expected);
    expect_every_accepted_line(Command::new(&exe), "native", LIMIT);
}

/// The first error line of `lsc check` on `source`, and its first help.
fn check_error(source: &str) -> (String, String) {
    let dir = fresh("check");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", src.to_str().unwrap()]);
    assert!(!out.status.success(), "{source} checked");
    let stderr = text(&out.stderr);
    let error = stderr.lines().find(|l| l.contains(": error: ")).unwrap_or("").to_string();
    let error = error.split(": error: ").nth(1).unwrap_or("").to_string();
    let help = stderr.lines().find_map(|l| l.trim().strip_prefix("help: ")).unwrap_or("").to_string();
    (error, help)
}

/// Each misuse says what to write instead.
#[test]
fn misuse_says_what_to_write() {
    const WORK: &str = "fn work[clock](n: int in 0..100000) -> int:\n  await clock.sleepMs(n)\n  n\n\n";
    const KEPT: &str = "a `tasks.all:` block's end returns the error of a `task f(x)!` only when the statement drops its handle; to keep the handle, write `h = task f(x)`, then `r <= h` and `r!`";
    let cases: &[(&str, &str, &str)] = &[
        (
            "fn main[clock, task]():\n  h = task work(5)\n  x = h.cancel()\n",
            "`cancel` waits for the task to stop; write `r <= h.cancel()` or `await h.cancel()`",
            "",
        ),
        (
            "fn main[clock, task]():\n  h = task work(5)\n  now h.cancel()\n",
            "`cancel` does not take `now`; write `r <= h.cancel()`",
            "",
        ),
        (
            "fn main[clock, task]():\n  h = task work(5)\n  x <= h.cancel(1)\n",
            "`cancel` takes no arguments, found 1",
            "write `r <= h.cancel()`: it stops the task at its next wait and waits for it",
        ),
        (
            "fn main[clock, task]():\n  h = task work(5)\n  x <= h.stop()\n",
            "unknown method `stop` for `Task<int>`",
            "`r <= h.cancel()` asks the task to stop at its next wait and waits until it has: its result, or `CancelledError`",
        ),
        (
            "fn main[clock, task]():\n  x = within(ms: 5, work(5))\n",
            "`within` waits for its call; write `r <= within(ms: n, f(x))`",
            "",
        ),
        (
            "fn main[clock, task]():\n  x <= within(ms: 5, 3)\n",
            "`within` bounds a function call",
            "write `r <= within(ms: n, f(x))`: `f(x)` runs for at most `n` milliseconds",
        ),
        (
            "fn main[clock, task]():\n  x <= within(ms: 5, work(5)!)\n",
            "wait for the call before bubbling its error",
            "write `r <= within(ms: n, f(x))!`",
        ),
        (
            "fn main[clock, task]():\n  x <= within(5, work(5))\n",
            "unknown function `within`",
            "`r <= within(ms: n, f(x))` runs `f(x)` for at most `n` milliseconds: write the `ms:` label",
        ),
        (
            "fn main[task]():\n  x <= within(ms: 5, work(5))\n",
            "`within` needs `clock`; `main` does not hold it",
            "list it in `main`'s declaration: `fn main[task, clock]():`",
        ),
        (
            "fn main[clock]():\n  x <= within(ms: 5, work(5))\n",
            "`within` needs the `task` capability; `main` does not hold it",
            "list it in `main`'s declaration: `fn main[clock, task]():`",
        ),
        (
            "fn main[clock, task]():\n  x <= within(ms: 5)\n",
            "`within` takes 2 arguments, found 1",
            "write `r <= within(ms: n, f(x))`: `f(x)` runs for at most `n` milliseconds",
        ),
        (
            "fn main[clock, task]():\n  x <= within(timeout_ms: 5, work(5))\n",
            "`within` takes its deadline as `ms:`, not `timeout_ms:`; write `r <= within(ms: n, f(x))`",
            "",
        ),
        (
            "fn main[clock, task]():\n  x <= within(work(5), ms: 5)\n",
            "`within` takes `ms:` first, before the call; write `r <= within(ms: n, f(x))`",
            "",
        ),
        (
            "fn main[clock, task]():\n  xs = [1, 2].map(x => within(ms: 5, work(x)))\n",
            "`within` waits for its call, and a closure cannot hold `<=`",
            "write a function whose body waits, `r <= within(ms: n, f(x))`, and call that function from the closure",
        ),
        (
            "fn main[clock, task]():\n  h = task work(5)!\n",
            "wait for the task before bubbling its error",
            "wait for it first, as in `r <= h` then `r!`, or start it as a statement of a `tasks.all:` block, `task f(x)!`, whose end returns its error",
        ),
        // S1-13 second review: in a task block, a `task f(x)!` whose
        // handle is kept, bound or as a branch's value, is refused: the
        // handle would claim the result without its errors.
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn main[clock, task]() -> null | IoError:\n  tasks.all:\n    h = task fails()!\n",
            "wait for the task before bubbling its error",
            KEPT,
        ),
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn pick[clock, task](flag: bool) -> int | IoError:\n  tasks.all:\n    h = if flag:\n      task fails()!\n    else:\n      task work(7)\n    r <= h\n  0\n\nfn main[clock, task]():\n  _ = pick(true)\n",
            "wait for the task before bubbling its error",
            KEPT,
        ),
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn pick[clock, task](n: int in 0..9) -> int | IoError:\n  tasks.all:\n    h = if n:\n      | > 1: task fails()!\n      | else: task work(1)\n    r <= h\n  0\n\nfn main[clock, task]():\n  _ = pick(3)\n",
            "wait for the task before bubbling its error",
            KEPT,
        ),
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn pick[clock, task](flag: bool) -> int | IoError:\n  tasks.all:\n    if flag:\n      h = if flag: task fails()! else: task work(7)\n      r <= h\n  0\n\nfn main[clock, task]():\n  _ = pick(true)\n",
            "wait for the task before bubbling its error",
            KEPT,
        ),
        // S1-13 third review: a dropped statement `if` whose branches end
        // with tasks of different types still needs one type; the help
        // says so, and that `pass` ends a branch with no value.
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn pick[clock, task](flag: bool) -> int | IoError:\n  tasks.all:\n    if flag: task fails()! else: task fails()\n  0\n\nfn main[clock, task]():\n  await pick(true)\n",
            "`if` branches have different types: `Task<int>` and `Task<IoError | int>`",
            "each branch's last statement gives the `if` its value, here a task's handle, and `!` takes the errors out of one handle's type; give both tasks `!`, or end a branch with `pass`",
        ),
        (
            "fn words[clock]() -> str:\n  await clock.sleepMs(1)\n  \"w\"\n\nfn pick[clock, task](n: int in 0..9) -> int:\n  tasks.all:\n    if n:\n      | > 1: task work(1)\n      | else: task words()\n  0\n\nfn main[clock, task]():\n  await pick(3)\n",
            "`if` branches have different types: `Task<int>` and `Task<str>`",
            "each branch's last statement gives the `if` its value, here a task's handle, and the handles' types differ; end a branch with `pass`",
        ),
        (
            "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn main[clock, task]():\n  tasks.all:\n    task fails()!\n",
            "the function cannot return `IoError` from `fails()!`; add it to the return type",
            "end `main`'s declaration with `-> null | IoError:`, as in `fn main[clock, task]() -> null | IoError:`; `lsc fix` makes this edit",
        ),
    ];
    for (body, error, help) in cases {
        let source = format!("{WORK}{body}");
        let (got_error, got_help) = check_error(&source);
        assert_eq!(&got_error, error, "{source}");
        assert_eq!(&got_help, help, "{source}");
    }
}

/// The form the help above names: a branch that ends with `pass` drops its
/// handle, and its `task f(x)!` still returns its error at the block's end.
#[test]
fn a_branch_that_ends_with_pass_checks() {
    let dir = fresh("pass-branch");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn fails[clock]() -> int | IoError:\n  await clock.sleepMs(1)\n  OtherIoError(message: \"boom\")\n\nfn pick[clock, task](flag: bool) -> int | IoError:\n  tasks.all:\n    if flag:\n      task fails()!\n      pass\n    else:\n      task fails()\n  0\n\nfn main[clock, task, log]():\n  r <= pick(true)\n  if r is IoError: log(r.message)\n",
    )
    .unwrap();
    let out = lsc(&["run", src.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), "boom\n", "{}", text(&out.stderr));
}

/// A function of its own named `within` is refused, since `within` is a
/// built-in name, and `lsc fix` renames it and its calls,
/// which then run as before.
#[test]
fn a_function_named_within_keeps_its_calls() {
    let dir = fresh("own-within");
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn within(ms: int in 0..100) -> int:\n  ms + 1\n\nfn main[log]():\n  log(f'${within(41)}')\n",
    )
    .unwrap();
    let out = lsc(&["run", src.to_str().unwrap()]);
    assert!(
        text(&out.stderr).contains("`within` is a built-in name, so your `fn within`"),
        "{}",
        text(&out.stderr)
    );
    let out = lsc(&["fix", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(std::fs::read_to_string(&src).unwrap().contains("log(f'${myWithin(41)}')"));
    let out = lsc(&["run", src.to_str().unwrap()]);
    assert_eq!(text(&out.stdout), "42\n", "{}", text(&out.stderr));
}

#[cfg(target_os = "linux")]
fn linux_has_pidfd() -> bool {
    kernel_release::kernel_release() >= (5, 3) && std::path::Path::new("/proc/self/fd").exists()
}

#[cfg(target_os = "linux")]
fn watch_close_race_run(hooked: bool) -> (std::process::ExitStatus, Vec<String>, String) {
    let dir = fresh(if hooked { "watch-close-hook" } else { "watch-close-plain" });
    let src = dir.join("main.lsc");
    std::fs::write(
        &src,
        "fn openCount[fs]() -> int:\n\
         \x20\x20listed <= fs.list(\"/proc/self/fd\")\n\
         \x20\x20if listed is IoError: return -1\n\
         \x20\x20listed.length()\n\
         \n\
         fn warmUp[fs, proc]():\n\
         \x20\x20w <= proc.start(\"/bin/true\", args: [], stdin: \"/dev/null\", stdout: \"/dev/null\", stderr: \"/dev/null\", group: true)\n\
         \x20\x20if w is Process: _ <= w.wait()\n\
         \x20\x20_ <= fs.exists(\"/proc/self/stat\")\n\
         \x20\x20_ <= openCount()\n\
         \n\
         fn hold[proc](ready: Channel<int>, park: Channel<int>) -> null | IoError:\n\
         \x20\x20p <= proc.start(\"/bin/true\", args: [], stdin: \"/dev/null\", stdout: \"/dev/null\", stderr: \"/dev/null\")\n\
         \x20\x20if p is IoError:\n\
         \x20\x20\x20\x20_ <= ready.send(-1)\n\
         \x20\x20\x20\x20return p\n\
         \x20\x20_ <= ready.send(p.pid)\n\
         \x20\x20_ <= park.receive()\n\
         \x20\x20_ <= p.wait()\n\
         \x20\x20null\n\
         \n\
         fn main[fs, proc, task, clock, log]():\n\
         \x20\x20await warmUp()\n\
         \x20\x20before <= openCount()\n\
         \x20\x20ready = Channel<int>(capacity: 1)\n\
         \x20\x20park = Channel<int>(capacity: 1)\n\
         \x20\x20h = task hold(ready, park)\n\
         \x20\x20got <= ready.receive()\n\
         \x20\x20pid = got ?: -1\n\
         \x20\x20let reaped = false\n\
         \x20\x20let waited = 0\n\
         \x20\x20while waited < 5000:\n\
         \x20\x20\x20\x20there <= fs.exists(f'/proc/${pid}')\n\
         \x20\x20\x20\x20if there is bool and not there:\n\
         \x20\x20\x20\x20\x20\x20now reaped = true\n\
         \x20\x20\x20\x20\x20\x20break\n\
         \x20\x20\x20\x20t0 = clock.monoMs()\n\
         \x20\x20\x20\x20while clock.monoMs().sub(t0, saturate) < 1: pass\n\
         \x20\x20\x20\x20now waited = waited.add(1, saturate)\n\
         \x20\x20t1 = clock.monoMs()\n\
         \x20\x20while clock.monoMs().sub(t1, saturate) < 50: pass\n\
         \x20\x20t_cancel = clock.monoMs()\n\
         \x20\x20_ <= h.cancel()\n\
         \x20\x20cancel_ms = clock.monoMs().sub(t_cancel, saturate)\n\
         \x20\x20at_once <= openCount()\n\
         \x20\x20log(f'reaped=${reaped}')\n\
         \x20\x20log(f'exact=${at_once == before}')\n\
         \x20\x20log(f'before=${before}')\n\
         \x20\x20log(f'at_once=${at_once}')\n\
         \x20\x20log(f'cancel_ms=${cancel_ms}')\n",
    )
    .unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build", "--dev"];
    if hooked {
        args.push("--test-clock-hook");
    }
    args.extend([src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    let built = lsc(&args);
    assert!(built.status.success(), "build: {}", text(&built.stderr));
    let mut cmd = Command::new(&exe);
    cmd.env("LSC_TEST_WATCH_CLOSE_PAUSE", "1");
    let out = run(cmd, LIMIT);
    let lines = text(&out.stdout).lines().map(str::to_string).collect();
    (out.status, lines, text(&out.stderr))
}

/// Regression test for the `releaseWatch`/`closeWatch` race in
/// `runtime/processes.lsc`: with `--test-clock-hook` and
/// `LSC_TEST_WATCH_CLOSE_PAUSE=1`, `closeWatch` pauses 500 ms after clearing
/// `child.offset(60)` to -1 and before `systemClose(fd)`. Because both
/// functions close the pidfd while holding `guard()`, `h.cancel()` ->
/// `processDrop` -> `releaseWatch` waits for `closeWatch`'s `close(2)` to
/// finish before returning, so `/proc/self/fd` has the exact baseline count at
/// once after `h.cancel()`. Without closing under `guard()`, `releaseWatch`
/// observes -1 immediately and `h.cancel()` returns with the pidfd still open.
#[cfg(target_os = "linux")]
#[test]
fn cancel_waits_for_a_reaped_childs_watch_close() {
    if !linux_has_pidfd() {
        return;
    }
    let (status, lines, stderr) = watch_close_race_run(true);
    assert!(status.success(), "{status:?}: {lines:?} stderr={stderr}");
    assert_eq!(key_value::field(&lines, "reaped"), "true", "{lines:?}");
    assert_eq!(key_value::field(&lines, "exact"), "true", "{lines:?}");
    let cancel_ms: u64 = key_value::field(&lines, "cancel_ms").parse().unwrap();
    assert!(cancel_ms >= 200, "expected cancel() to wait for closeWatch pause: {lines:?}");
}

/// A plain build without `--test-clock-hook` ignores
/// `LSC_TEST_WATCH_CLOSE_PAUSE`.
#[cfg(target_os = "linux")]
#[test]
fn a_plain_build_ignores_the_watch_close_pause() {
    if !linux_has_pidfd() {
        return;
    }
    let (status, lines, stderr) = watch_close_race_run(false);
    assert!(status.success(), "{status:?}: {lines:?} stderr={stderr}");
    assert_eq!(key_value::field(&lines, "reaped"), "true", "{lines:?}");
    assert_eq!(key_value::field(&lines, "exact"), "true", "{lines:?}");
    let cancel_ms: u64 = key_value::field(&lines, "cancel_ms").parse().unwrap();
    assert!(cancel_ms < 200, "plain build should not pause: {lines:?}");
}
