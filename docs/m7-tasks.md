# M7: tasks, the scheduler, channels, and services

The design is
"LightScript v2: the concurrency model"
(tentatively gaveled; on the `<=` form: "nice, that is
starting to look really good to me!!"). Per the design principle, the
scheduler and growable stacks ship complete in this milestone.

## Tasks

1. `task f(args)` starts `f` as a new task and returns a handle of type
   `Task<T>`, where `T` is `f`'s return type. It needs the `task`
   capability in the enclosing function's list.
2. `x <= h` waits for the handle `h` and yields its value. A handle is
   waited at most once: a second wait is a compile error when the checker
   can see it (the same name, no reassignment), ``the task `h` is already
   waited``.
3. `[a, b] <= [f(x), g(y)]`: each element is a waiting call or a task
   handle. `<=` starts the calls at once, as tasks, and waits for all.
   The left side destructures the results in order.
4. `await:` followed by a block: every task started inside the block,
   directly, is waited at the end of the block. A handle not waited by then
   is waited there, and its value is dropped, unless the task was started
   as `task f(x)!` (S1-13, "Cancellation" item 6.2): then its error
   returns from the block's end.
5. A task that is started outside any `await:` block is owned by the
   enclosing function: if not explicitly waited, it is waited when that function
   returns. M18 requires a use along every path; this join remains a runtime
   safety net. Since S1-13, a return through `!` first asks such a task to
   stop ("Cancellation" item 6.3); a plain `return` waits for it to end
   (M18 has the code wait for such a task before any `!`, so only an
   `await:` block's tasks are still running at one: item 6.3.1). An
   explicit wait removes that ownership, so later scope joins skip the
   task. Completed stacks are reclaimed before the wait returns; the task
   record and packet are reclaimed when the last handle reference is released.
6. Arguments are copied into the task, like any call (value semantics).
   A `mut` argument cannot be passed to `task`: ``a task cannot take `mut`
   arguments``.
7. `main` runs as a task on the scheduler.
8. In a head, `name <:= call(...)` waits for the call and binds its
   result, with the walrus rules of M3c: `while v <:= ch.receive():`.
9. At statement level, `name <= call(...)` is a wait. Inside an
   expression, `a <= b` stays the comparison.
   1. A statement that starts `name <= e` waits and binds `name` when `e`
      is one operand: a call, a name, a field, an index, `task f()`, or a
      `.then` chain, each with an optional `!` and optional parentheses.
   2. When `e` has an operator at its top (`and`, `or`, `not`, a
      comparison, arithmetic, `is`), no wait can apply to its value, so the
      whole statement is the comparison: `a <= b and c` is
      `(a <= b) and c`, and `a <= b + 1` and `a <= (b + 1)` compare. An
      `if` condition, a `while` condition, and `return a <= b and c`
      already read it this way.
   3. To compare against one operand at the start of a statement, write
      `(a <= b)`. When `a` is already declared, the error for `a <= b`
      names both fixes: `(a <= b)` to compare, `now a <= b` to wait and
      reassign.
   4. A statement `a <= b + 1` that does not end its block drops its
      value, so it is an error that says `<=` waits only for one operand.

## Cancellation (S1-13)

S1-13 (Nov 3 2026) adds cooperative cancellation: a task can be asked to
stop, and stops at its next wait. Native and node behave the same, but for
the node differences in item 9.

```
fn fetch[net](host: str) -> Bytes | IoError:
  ...

fn main[net, clock, task, log]() -> null | IoError:
  h = task fetch("example.com")
  r <= h.cancel()
  if r is Cancelled: log("stopped")
  page <= within(ms: 5000, fetch("example.com"))
  if page is TimedOut: log("too slow")
  [a, b] <= [fetch("a.example")!, fetch("b.example")!]
  null
```

1. `r <= h.cancel()` asks the task `h` to stop and waits until it has. It
   gives `T | Cancelled`, `T` being the task's result (`null` for a task
   with none): the result when the task ended first, else
   `Cancelled(message: "cancelled")`. A task that has not started when it
   is asked to stop never runs, on both targets (natively, its run helper
   checks first). Whether it has started is the scheduler's: on node a
   task runs only once the task that started it waits, so a cancel right
   after `task f()` always finds it not started; natively another core can
   start it at once, and then it runs up to its first wait, or to its end
   if it never waits, and `h.cancel()` then gives its value, not
   `Cancelled` (on an idle multi-core machine this is the usual case). A
   task that a stopping task starts starts stopping, so it never runs.
   1. It is the handle's wait, as `x <= h` is (M18): a handle is waited
      once, so `h.cancel()` after `x <= h`, or `x <= h` after it, is
      ``the task `h` is already waited``. `await h.cancel()` drops the
      result; `task h.cancel()` runs it as a task of its own.
   2. It waits, so it takes `<=` or `await`:
      `x = h.cancel()` is
      ``` `cancel` waits for the task to stop; write `r <= h.cancel()` or `await h.cancel()` ```,
      and `now h.cancel()` is
      ``` `cancel` does not take `now`; write `r <= h.cancel()` ```.
   3. `h.stop()`, `h.abort()`, `h.kill()`, `h.terminate()` and
      `h.interrupt()` are unknown methods whose help names `h.cancel()`.
   4. A task's `cancel` is a built-in method, so it wins over a program's
      own function of its name: beside a `fn cancel(h: Task<int>)` in
      scope, `h.cancel()` is an error, and lsc-89a37e35's `lsc migrate`
      wrote `cancel(h)`, which calls yours as the 2026-11 release did.
      A task has no `stop`, so beside a `fn stop(h: Task<int>)`,
      `h.stop()` calls it. lsc does the same
      (tests/cancellation/own_names.lsc).
2. `r <= within(ms: n, f(x))` runs the call `f(x)` as a task for at most
   `n` milliseconds. It gives `T | TimedOut`, `T` being the call's result
   (`null` for none): the result when the call ended in time, else, once
   the call's task has stopped, `TimedOut(message: "timed out")`. With
   `n` 0 or less the call never runs, on both targets: its task starts
   stopping (natively `lsc_task_spawn_within`), and the result is
   `TimedOut`.
   1. It needs `task`, to start the call's task, and `clock`, for the
      deadline. The call is a function's, a method's or a wait's of its
      own, such as `clock.sleepMs(ms)` or `ch.receive()`.
   2. `within(ms: n, f(x))!` returns `TimedOut` and the call's errors
      through `!`; `within(ms: n, f(x)!)` is
      ``wait for the call before bubbling its error``.
   3. `task within(ms: n, f(x))` is a task of its own; cancelling it stops
      its call too. An outer `within` stops an inner one's call.
   4. The label is required: `within(5, f())` is ``unknown function `within` ``,
      whose help says to write `ms:`. `within` is a built-in name, so a
      program's own top-level function may not take it: `lsc fix` renames
      it `myWithin` (docs/reference.md, "Names: built-in names and your
      own").
   5. Design choice: the prelude's `TimedOut`, not `IoError` of kind
      `"timedOut"`. An I/O timeout (`timeout_ms:`) gives an `IoError`, as
      S1-12 ruled; `within` bounds a whole call, which may do no I/O, and
      the call's own errors may already include `IoError`.
3. A task asked to stop stops at its next wait: a sleep, a channel's send
   or receive (timed or not), a file's, a socket's or a child's I/O,
   `p.wait()`, `fs.lock`, a keychain call (S2-05: one already
   running finishes on the keychain's thread, docs/reference.md,
   "Keychain"), `h.cancel()` and `within`. A wait in progress ends at the
   request (natively within the I/O thread's 10 ms tick), and a wait that
   starts afterwards and has to park ends at once. The task then returns
   through every frame as `!` returns an error, with the same cleanup, and
   gives no result. Code that does not wait, such as a loop that only
   computes, runs on to its next wait: the stop is cooperative.
   1. A wait for another task's value (`x <= h`, a grouped wait, a
      function's join of its tasks) is not cut short: the stopping task
      asks the tasks it started to stop, the one it waits for included,
      waits for them, then stops. After `x <= h` it stops at the wait's
      check. After a join it stops at the join's end, on both targets:
      the end of an `await:`, `await for` or `await while` block, with
      `!` or without, a `break`, `continue` or `return` out of one, and a
      function's end. None of its code after the join runs, so not a
      callee's code before its first wait, nor a function that does not
      wait on that path, nor a generator's code, nor a `map` closure; it
      gives no result: `h.cancel()` gives `Cancelled` and `within`
      `TimedOut`. (S1-13 third review: a join took the child it waited
      for off the stopping task's list before it parked, natively and on
      node, so the stop never reached that child: a task stopped at a
      plain block's end waited for its newest child to end by itself, for
      ever for a loop; and on node a task that then returned gave its
      value. Fourth review: the task then ran on to its next wait, and
      the targets disagreed on where that was: natively a callee ran up
      to its first wait, while on node each new frame stopped before its
      first line, and a generator's code ran on node only.)
   2. A service call runs to its end, since the service serves other
      callers; the caller stops after it. A GPU dispatch is not
      interrupted either. A service method that waits for a task that
      stopped (Cancellation item 5), as for a task its caller passed
      it, stops there and gives no result: its caller stops in turn
      after the call, and the service serves its next request as
      before (the caller got a zero value, which crashed where
      its tag named an error family, and the service gave each later
      request a zero value, then ended, so a later caller waited for
      ever).
   3. ❗ A value taken as the stop comes is dropped. A wait that finds its
      value ready does not park: `ch.receive()` takes a value that is
      queued, `l.accept()` a connection that is pending, and a read the
      bytes that are buffered, even once the task was asked to stop; the
      check after the wait then stops the task, and the value goes with
      it (a connection closes). The same holds for a value that a sender
      hands a parked receiver just before the stop wakes it. A program
      that must not lose a message stops its reader by closing the
      channel, or by a message of its own, not by a cancel. A watch's
      `w.next()` is the exception (stdlib S2-02 third review): an event
      handed to the task as the stop came goes back to the watch, and a
      `w.next()` that gave its event lets the task run on to its next
      wait, so `next()` itself never drops an event for a stop. Once the
      task has it, its next stop point drops it as any value: its next
      wait, or natively the return from any function that can wait, the
      task's own call too, whose result `h.cancel()` discards
      (docs/m11-files.md, "Watching a path", item 4.3).
   4. A generator's code that waits ends at that wait when its task stops,
      as its `return` does; its reader (a `for` loop, `collect()`,
      `next()`) stops after the resume, before it uses an item. The tasks
      the generator started since its last item, with a kept handle or in
      an `await:` block of its body, are asked to stop with it and joined
      before its reader goes on stopping, as a function's are, on both
      targets. (S1-13 fifth review: on node the generator never resumed,
      so its joins never ran, and a reader that starts no task of its own
      ended with the generator's tasks still its children: the program
      aborted with "a task ended with an unjoined child task".)
   5. A stop while a closure of `map`, `filter`, `find`, `findIndex`,
      `any`, `all` or `count` waits ends the method too: it calls the
      closure for no other element, and the task returns from the
      method's caller. (S1-13 fourth review: natively the method went on
      calling the closure for each element left, each call running up to
      its first wait, and kept each call's zero result until the check
      after the method; on node the stop left the method at once.)
4. The stop reaches every task that the stopped task started and has not
   waited for, at once, the one a join waits for included, and their
   tasks in turn.
5. A task that waits for the value of a task that stopped (`x <= h`)
   stops in turn, as an error goes up through `!`. `main` is no
   exception: it ends as if it returned `Cancelled(message: "cancelled")`,
   writing `Cancelled: cancelled` on standard error, with status 1.
6. One failure stops the others (the await review's
   "an unhandled failure cancels the others"). `!` marks the failure that
   is not handled; without it, an error is a value, as anywhere else.
   1. In a grouped wait, `[a, b] <= [f(x)!, g(y)!]`, once an element with
      `!` ends with an error, the other elements' tasks are asked to stop
      and waited for, and the `!` returns that error. Elements without `!`
      give their errors as values and stop nothing.
   2. `task f(x)!` as a statement of an `await:` block (`await for` and
      `await while` included): the block's end waits for every task the
      block started; once one started with `!` has ended with an error,
      the others, with or without `!`, are asked to stop and waited for,
      and the block returns that error as `!` does (if several fail, one
      of them). The block's own code runs to the block's end first: the
      failure is seen at the end, which a server's endless accept loop
      never reaches. The error must fit the function's result, as for
      `!`: ``the function cannot return `IoError` from `f(x)!`; add it
      to the return type``. A task stopped while it waits at such a
      block's end asks the block's tasks to stop, waits for them, and
      stops there, giving no result, as at any other block's end (item
      3.1), on both targets.
      1. Only a statement that drops the task's handle bubbles: one of
         the block's statements, its last included, or a branch of a
         statement `if`, `elif` or `|` case, or a loop body's statement,
         whose value is dropped too (src/check.rs `block`, which sets
         `statement_task` only for a dropped statement). Where the handle
         is kept, as a binding's value (`h = task f(x)!`) or as the value
         of a branch that a binding takes
         (`h = if c: task f(x)! else: task g()`), the handle would claim
         the result without its errors while the task's packet holds
         them, so it stays ``wait for the task before bubbling its
         error``, whose help says to start it without `!` and write
         `r <= h`, then `r!` (S1-13 second review: the branch form was
         accepted, and natively lost the error or crashed).
         A dropped statement `if` or `|` case whose branches end with
         tasks of different types, as `if c: task f(x)! else: task f(x)`,
         is still `` `if` branches have different types ``, since a
         statement `if`'s branches give it one type; the help says that
         each branch's value is its task's handle and that `!` takes the
         errors out of one handle's type, and to give both tasks `!` or
         end a branch with `pass` (S1-13 third review:
         `task_branches_help`).
      2. Outside an `await:` block it stays ``wait for the task before
         bubbling its error``, whose help names this form. A task
         started without `!` gives its error to no one, as M18 allows.
      3. Design choice: the await review's chat example wrote
         `task m.send(text)` for "the first failed send is returned";
         that form now needs its `!`, so that no existing block that
         drops an error changes its meaning or stops compiling. Making
         every dropped error bubble is a later ruling's.
   3. A function that leaves through `!`, an `await:` block's included,
      asks the tasks it started and has not waited for to stop before it
      waits for them (M7 item 5's join). A plain `return` still waits for
      them to end, so `x!` and `if x is IoError: return x` differ while
      such a task runs: the first stops it, the second waits for it.
      1. Only a task of an `await:`, `await for` or `await while` block
         can still run at a `!`, with its handle kept or dropped, until
         the block's end. A task started outside a block must be waited
         for on each path (M18), so a `!` between `h = task f()` and its
         `x <= h` is ``the task is never waited``.
      2. A generator's `!` is the exception, on both targets: it gives
         the error as the generator's last item, and the generator's end
         waits for its tasks, as its `return` does
         (tests/cancellation/bang_waits). Design choice: a generator's
         `!` ends its items, not its reader, so it stops nothing.
      3. ❗ Before S1-13 (RC2), `!` waited for the tasks, as `return`
         does. `lsc migrate --wait-on-error` (until 2026-11-05,
         `lsc fix --wait-on-error`) keeps those waits: each `!`
         outside a generator that a block's task may still be running at
         moves to `v = e` (`v <= e` for a wait), then
         `if v is E: return v`, before its statement; a name's `x!` that
         cannot move becomes `(if x is E: return x else: x)`, or `x`
         where the checker sees that `x` holds no error. Another `!` that
         cannot move, as one on some paths of its line only (after `and`,
         `or`, `?:`, in a loop's or an `elif`'s condition) or one after
         a call or a wait of its line, stays, with a warning for a
         rewrite by hand. `task f(x)!` and `[f()!, g()!]` are S1-13's
         and stay (src/fix_bangs.rs; docs/reference.md, "Commands" item
         10.2). `lsc fix` does not do this, since most `!`s mean to
         stop. On a downstream project's tests (a copy pinned to one revision) it
         rewrites 206 `!`s in 6 files at 204 places, 203 moved and 1
         name tested in place, and leaves 2, after `and`
         (docs/upgrading/2026-11.md, "Next release" item 1). Like every
         `lsc fix` since RC3, it edits only what it rewrites: a long
         `if v is A | B | C: return v` stays one line until
         `lsc fmt --write` breaks it.
7. A stopped task's handles are cleaned up as a returning function's are:
   natively each file, socket, listener and child's pipe closes when its
   last reference goes. Each child process that the task started and that
   is still running is killed with SIGKILL, or, when it was started
   with `stop_grace_ms: n` above 0, gets SIGTERM and then SIGKILL `n` ms
   later unless the runtime has reaped it (docs/reference.md,
   Processes, item 1.10), with its whole process group when it leads
   one (`proc.start(..., group: true)`), so its grandchildren die too. A child that leads a group and has already
   exited while its `Process` is still held, as during a
   `proc.output(..., group: true)` call whose grandchild keeps the
   pipes, has what is left of its group killed the same way: the exited
   child stays a zombie until the `Process` is released, so the group's
   id is still its own (docs/m8-processes-sockets.md, "Process groups",
   item 3). A child started with `contain: true` has
   everything it started killed, by its cgroup, running or exited while
   its `Process` is held, so a `setsid` grandchild dies too
   (docs/m8-processes-sockets.md, "Process groups", item 3.5.9). A child started with `detach: true` is not killed.
8. `proc.output(..., group: true)` (docs/m8-processes-sockets.md,
   "Running a program for its output", item 10) starts the child in a
   process group of its own, and its timeout, too much output, a failed
   read, and a stop of the calling task each kill the whole group.
   Decided (the maintainers' ruling, Nov 3 2026): `group:` stays opt-in
   (`false` by default) until node has `group:` (S2-03), since a default
   of `true` would kill a grandchild natively and leave it running on
   node, which C7 forbids (docs/m8-processes-sockets.md item 5.6.1.2).
9. Node (docs/j1-js-backend.md, "S1-13: cancellation"):
   1. ❗ A stopped task's sockets, listeners and child pipes stay open
      until `close()` or the end of the program, as J1's slices C3 and C4
      keep them when their last reference goes.
   2. `proc.start`'s `group:` and `p.killGroup()` are not on node yet
      (S2-03), so a stop kills a node child alone, and
      `proc.output(..., group:)` other than the literal `false` is
      ``` `proc.output` with `group:`: not yet on the node target ```.
   3. A file system call already under way (`fs.readText`, `fs.list`,
      ...) runs to its end, since node gives no way to cut one; the task
      stops after it. A connect, its name lookup included, ends at the
      stop, as natively (`$netConnectCancel`). A connect with its own
      `timeout_ms:` stops its deadline's timer then, so that timer never
      fires into the stopped task (S1-13 second review: it did, and
      broke node's scheduler).
   4. Item 1's scheduling: node starts a task only once its parent waits,
      so the tasks that native's other cores may start early never do.
10. Implementation, native: the task record holds the request (offset
    224), whether the task stopped at a wait (228), its watcher (232),
    whether it failed (240) and its `task f(x)!` site (244)
    (runtime/tasks.lsc, "S1-13: cancellation").
    After each wait, and after each call of code that can wait
    (src/codegen/cancel.rs, `Waiting`), the code asks the runtime
    (`lsc.task_unwinding`); when the task must stop, it releases the
    result, asks its unwaited tasks to stop, joins them, and returns a
    zero, which each caller's check after its call does again. A task
    whose own frame is a wait, as `task clock.sleepMs(ms)`, checks after
    it in the task's run helper, which also checks before it calls, so a
    task asked to stop before it starts never runs. A generator's frame
    checks too, and ends as its `return` does; a resume of a generator
    or a `next` method whose code can wait checks after it
    (`may_unwind_resume`). A function whose result is a `Seq` returns an
    empty handle. An `await:` block with `task f(x)!` ends with
    `lsc_task_join_bubbling`, which watches its tasks as a grouped wait
    does and gives the first failed one's handle; the block's code reads
    its site and returns its error. A plain join (`lsc_task_join`)
    keeps the child it waits for on its owner's list, holding a
    reference of its own, so `cancelLocked` reaches it. The code checks
    after an `await:` block's join too, with `!` or without, and after a
    `break` or `continue` out of one (`leave_scopes`), so a task stopped
    while it waited there stops at the join's end; a `return` and a
    function's end return to a caller that checks after its call. `map`
    and the predicate methods check after each call of a closure that
    can wait (`stop_to`), and leave the loop with what they have, which
    the check after the method's call releases. Waits that park
    on an event wake at the request; the I/O runtimes (runtime-io.c on macOS,
    runtime/streams.lsc and runtime/processes.lsc on Linux) end a
    stopping task's pending request and kill the children it holds.
    Code that cannot wait pays nothing.
11. Implementation, node: a request sets the task's `stop`; the scheduler
    throws `$CANCEL` into the task's top generator frame at its next
    resume, and each frame's `finally` joins its tasks
    (src/jsgen-runtime-tasks.js, "S1-13: cancellation"). Each wait that
    parks registers how to end it early (`onCancel`): a sleep's timer, a
    channel's queue, a read, a write, an accept, a connect, a child's
    wait. `task within(...)` is `$spawnWithin`, whose `inner` link stops
    the call's task with it, also when the new task never ran; an
    `await:` block with `task f(x)!` ends with `$joinBubbling`, a join
    like `$join`. No stop cuts a join: its runtime frame starts and
    resumes `held`. Once it is over, the frame that joined resumes with
    no hold, so a task asked to stop gets `$CANCEL` at the join's end,
    which is a block's end, a `break`'s, a `continue`'s or a `return`'s
    out of one (the block's `finally`), or a function's end, as natively
    the check after the join or after the call stops it. A join that
    parks (`$joinWait`) keeps the child owned until it ends, so
    `$cancelTask` reaches it. A stopping task whose last frame returns
    ends `unwound`, as native's run helper drops the result. A waiting
    closure of `map` or a predicate method is a frame above the method's
    (`$listMapWaiting`, ...), so the stop leaves both. A waiting
    generator's request runs in a frame of its reader's task
    (`$seqSlow`); once `$CANCEL` reaches that frame, it throws `$CANCEL`
    into the generator object at its wait and goes on driving it,
    passing each join the generator asks for to the scheduler held, and
    throwing `$CANCEL` in again once the join is over, until the
    generator's frame has ended. So its `await:` blocks' `finally` joins
    run, and a generator that starts tasks has a `catch` for `$CANCEL`
    that runs `$cancelSince` and joins the tasks since its mark, as
    native's `unwind_exit` runs `cancel_unwaited(0)` and then
    `generator_end` (src/jsgen/generators.rs, `stop_catch`). A request
    that `$seqNext` passes to `$seqSlow` keeps the hold its join set, and
    the new frame starts held, so its first step always runs.
12. lsc's checker accepts and refuses what the Rust lsc's does: `h.cancel()`,
    `within(ms:)` and its misuse, which its parser refuses as the Rust lsc's does
    (`withinMisuse`), and `task f(x)!` in a `tasks.all:` block, with
    the help of item 6.2.1 (compiler/lsc/typer.lsc, `taskExpr`,
    `taskCancel`, `within`, `taskBranchesHelp`; compiler/lsc/uses.lsc).
    tests/compiler_lsc_n7's probes hold it to the Rust lsc on each error. Its
    node target wrote the Rust lsc's module for each program of
    tests/cancellation while tests/compiler_lsc_n13.rs compared them (that
    test is gone), but for the three whose streams it stands aside at
    (S2-06). Its native code is the Rust lsc's
    (compiler/lsc/lower_cancel.lsc): the check after each wait and each
    call of code that can wait, with shared stop exits; the stop before a
    task runs; `lsc.task_failed`; grouped waits with `!`
    (`lsc.task_wait_group`); a failure's exit that stops the tasks of
    each `tasks.all:` block it leaves; `task f(x)!`'s sites and the
    block's end (`lsc_task_join_bubbling`); `h.cancel()`, `within` and
    `task within(...)`; the closures of `map` and the list predicates;
    a generator's end and its reader's check; and `main`'s
    `Cancelled: cancelled`. tests/compiler_lsc_cancellation.rs runs
    tests/cancellation's programs through it, but for the three of
    S2-06 and `unrun` (item 14.2).
13. Tests: tests/cancellation.rs (native) and tests/node_cancellation.rs
    (native, node and node poisoned, byte for byte) run
    tests/cancellation/*.lsc: a sleeping task, one that ended first, one
    not started, a parent and its children, a receive, a send and a timed
    receive, a waiter of a stopped task, `task h.cancel()`, tasks whose
    frame is a sleep or a receive, `task within(...)`, stopped while it
    runs and before it ran; `within` past and within its deadline, with
    and without a result, at 0 and below with calls that would write
    first, with an error, through `!`, as a task, nested, on a sleep and
    a receive; grouped waits with `!`, an `await:` block's `!` exit, and
    `task f(x)!` in `await:`, `await for` and nested blocks and in a
    statement `if`, `elif` and `|` case, a kept handle's error through
    `r <= h` then `r!`, and a task stopped at such a block's end; a task
    stopped at the end of a plain, a bubbling, an `await for` and an
    `await while` block, whose 20 s sleeps and endless loops stop, a
    grandchild's included, through `h.cancel()` and `within`, and whose
    code after the block never runs: a return, a wait, a call of a
    function that writes before its wait and of one that does not wait,
    a `for` over a generator that writes before its wait, a waiting
    `map` and `filter` closure, after a bubbling block too, and after a
    `break` and a `return` out of a block (`joins`); a stop while a
    closure of `map`, `filter`, `find`, `findIndex`, `any`, `all` or
    `count` waits, which calls it for no other element (`closures`);
    the misuse cases
    refuse a kept `task f(x)!` handle, bound or a branch's value, and
    explain a dropped `if` whose branches end with tasks of different
    types; generators
    that wait, read by `for`, `collect()`, `next()`, a struct iterator
    and an erased one (`generators`); generators that start a task with a
    kept handle or in an `await:` block and wait on a sleep or a receive,
    read by `for`, `collect()` and `next()` in a task that starts none,
    each stopped by `h.cancel()` and by `within`, a nested one, a reader
    that joins its own tasks, one stopped at its own block's end with a
    kept handle, and a reader's task started after an error's last item,
    which nothing stops (`generator_tasks`); a connect to an address that takes
    no packets, ended by `within` and by a cancel, with and without its
    own `timeout_ms:`, and another after those deadlines (`connect`); `main`
    stopped; a stopped task's child and, natively, its group; natively,
    the tasks a stopping task starts, which never run (`unrun`), and
    eleven rounds of a stopped pipe read (with its child), accept and
    sleep that leave no descriptor open. Each sleeps 20 s or more, so a
    run within 15 s shows that each stop was prompt.
    tests/proc_output.rs covers `proc.output`'s `group:`.
14. Open:
    1. The `await:` block's failure is seen at its end (item 6.2): a
       block whose code never ends, as a server's accept loop, does not
       stop its tasks when one fails.
    2. In a program lsc builds, a task that computes without a wait
       holds `main` back until it waits, so tests/cancellation/unrun.lsc's
       spinner starts its children before `main` asks it to stop; lsc
       did the same before S1-13 (item 12).

    `proc.output`'s `group:` is not open: the maintainers ruled to keep it
    opt-in until node has `group:` (S2-03), for C7 (item 8).

## The scheduler

1. M:N: tasks run on a pool of OS threads, one per core by default. On
   Linux a cgroup v2 CPU quota caps the pool, and `LSC_CPU_WORKERS` sets
   it (docs/reference.md, "Tasks, channels and services", item 7).
2. A blocked `<=` parks its task until its handle, channel, service, or I/O
   completes. Idle CPU workers wait on a condition variable. Four I/O workers
   execute blocking system calls on fixed system stacks; other tasks can run
   while those workers wait. An idle I/O worker also waits on a condition variable.
3. Growable stacks: each task starts with a small stack segment (8 KB)
   taken from the stack budget, which is separate from the heap budget of
   M4 (Sep 25 2026: "you know your memory budget (and maybe call
   stack budget??)"). `lsc build --stack SIZE` sets it; the default is 16
   MiB, reserved at start like the heap budget, touched only on use, and
   refused above physical memory the same way. Every function prologue checks the stack
   limit; when the next frame does not fit, the runtime links a new
   segment, with a preferred size of `max(2 × current, required)`, and runs the callee on it, then
   returns to the old one (segmented stacks). Stack memory counts against
   the stack budget only, so a program with a tiny heap budget still runs. A C call from the runtime switches to a fixed system
   stack. `required` includes runtime space. If the preferred segment cannot
   fit, the runtime uses the largest available extent that fits the frame.
   Returned segments rejoin the free space, including the unused arena tail.
4. Stack exhaustion: when a new segment does not fit the stack budget, the
   process stops with `SIGKILL` after flushing output, the same last resort
   as a plain allocation. Before the
   kill it writes `lsc: out of memory: the stack budget (16 MiB) ran out;
   build with a larger --stack` to standard error ([M4](m4-strings-lists.md),
   "The memory budget", item 6.4). A proven depth
   bound is still reported at compile time where it exists.
5. Reference counts on shared buffers are atomic, because a copied value
   can reach another thread. The allocator is safe to call from any thread.
6. If every task waits and no I/O, timer, or child-process operation remains
   pending, the runtime flushes output, writes `deadlock: every task is waiting`
   to standard error, and stops with `SIGKILL`. Blocking operations use the
   I/O workers.

## Channels

1. `Channel<T>(capacity: n)` makes a channel; `n` is an `int` from 1
   through 1,000,000. S2-18: `n` may be set at run time, such as a
   parameter `size: int in 1..1000`; the checker proves it in range as it
   does a ranged parameter's argument. A literal of 0, or over 1,000,000,
   is a compile error with its own message, independently of the selected
   memory budget. The queue also must fit the heap budget; a run-time
   capacity whose queue does not is out of memory, as any allocation that
   does not fit.
2. `<= ch.send(v)` waits while the channel is full and yields
   `null | ChannelClosed`: `null` on success, or the prelude error struct
   `ChannelClosed` if the channel closes before the value enters its queue.
   A rejected send releases its copied value. `v <= ch.receive()`
   waits for a value and yields `T | null`; `null` once the channel is
   closed and empty. `now ch.close()` closes it.
   1. `v <= ch.receive(timeout_ms: t)` (S1-12, Nov 3 2026) yields
      `T | null | TimedOut`: also the prelude's `TimedOut` (message
      "timed out") when no value comes and the channel is not closed
      within `t` milliseconds; 0 or less checks once without waiting:
      an empty channel gives `TimedOut` at once, with no timer, as
      `ch.tryReceive()` gives null (see 2.3 for when the check runs).
      It needs `clock`: a deadline reads the clock, and a target with no
      clock has no deadline. A receive that timed out leaves no waiter
      behind, so a later send is kept for the next receive. Native: the
      scheduler's timed event wait (runtime/tasks.lsc,
      `lsc.event_wait_until`); node: a timer that the wake stops. The
      label is required: `ch.receive(5)` is an error.
      1. A timed receive is not I/O, so its timeout is `TimedOut`, not
         `IoError("timed out")` as the I/O waits give (the maintainers'
         ruling, Nov 3 2026). A channel of results, such as
         `Channel<str | IoError>`, keeps a received `IoError`, even one
         of kind `"timedOut"`, apart from the timeout, in a generic
         function too. Only a channel whose values can themselves be a
         `TimedOut` gives the two alike; to tell them apart there, send a
         struct that holds the value, such as
         `struct Done { result: str | TimedOut }`, on a
         `Channel<Done>`.
   2. `ok <= ch.trySend(v)` yields `bool | ChannelClosed`: true when the
      value entered the queue, false when it was full. `v <=
      ch.tryReceive()` yields `T | null | ChannelClosed`: a value, `null`
      when the channel is empty, or `ChannelClosed` once it is closed and
      empty. Neither waits; each is still a channel operation, written
      with `<=`, and runs in a task too.
   3. When they look (S1-12, Nov 3 2026). `receive(timeout_ms:)`,
      `trySend` and `tryReceive` check the channel first, and only then
      let other tasks run (native: `lsc.channel_receive_until`,
      `lsc.channel_try_send` and `lsc.channel_try_receive` yield after an
      answer they give at once; node's `$chanRecvUntil`, `$chanTrySend`
      and `$chanTryRecv` return `$YIELD`). What they answer at once is
      what the channel holds when they look, and which tasks have run by
      then depends on the target:
      1. On node, no other task runs before the check: after
         `h = task ch.send(1)` on an empty channel, however many tasks
         were started before it, `ch.tryReceive()` gives null and
         `ch.receive(timeout_ms: 0)` gives `TimedOut`; after
         `h = task ch.receive()` on a full one, `ch.trySend(v)` gives
         false.
      2. Natively, tasks started earlier may already be running on
         another worker thread: usually once two or more were started
         (starting a second moves the first to the shared run queue,
         where an idle worker takes it), and now and then with one under
         load. So the same calls may give the value, or true, and an
         answer given at once depends on scheduling.

      A program must not rely on either answer. One that needs another
      task's value waits for it (`receive()`, a positive deadline, or
      `x <= h`) rather than polls with a zero deadline. `send()` and
      `receive()` wait for their answer, so the order changes no
      result. Natively they let other tasks run first once in each 64
      operations on a worker (as tokio's budget does; RC1 yielded before
      each one), and before each one on bare metal; a wait gives the
      worker to the others too. On node each one goes to the back of the
      run queue every time. (S1-12
      fifth review, the maintainers' ruling: this item promised node's answers on both
      targets, and native gave a value after three tasks in 108 of 200
      runs on the Mac, 187 of 200 on a build host.)
3. A channel is a handle: copying it copies the handle, not the queue.
   This is the one shared, mutable object in M7, and every operation on it
   is atomic.

## Select (S2-18)

Stdlib S2-18 (Nov 4 2026) adds one wait among several, for a downstream app's
triggers: each source is a supervised task that polls or watches, backs
off, wakes early on a message and stops when it is cancelled, never
hanging or leaking (tests/select.rs, natively and on node; the
reference's "Tasks, channels and services", items 10 to 12).

```
select:
  v <= ch.receive():
    use(v)
  r <= out.send(x):
    if r is ChannelClosed: return
  r <= h:
    print(r)
  await clock.sleepMs(delay):
    poll()
  n <= ticker.next():
    tick(n)
  await permits.acquire():
    work()
  else:
    idle()
```

1. The syntax, and why (a design decision). Each arm is
   the wait the program would write on its own line, `v <= op` or
   `await op`, then `:` and a body; `else:` runs when no arm can go on at
   once. So an arm types as that line does, and a reader who knows `<=`
   knows the arms. The alternatives:
   1. Go's `select { case v := <-ch: ... default: ... }` is the model:
      one statement, arms that are channel operations, `default` for not
      waiting, and a uniformly random choice among the ready arms. A
      timeout is a `time.After` channel. LightScript takes the shape and
      the fairness, and writes a deadline as a sleep arm, since a sleep is
      already a wait here and needs no channel or timer task.
   2. tokio's `select!` polls futures, takes the first in random order by
      default (`biased;` for in order) and drops the losers, which can
      lose a value a loser had half taken (its cancel-safety rules). Here
      an arm's operation runs only when the select picks it, so no arm
      loses a value: there is nothing to drop.
   3. Kotlin's `select { ch.onReceive { ... }; onTimeout(ms) { ... } }`
      takes the first clause in order (`selectUnbiased` to shuffle) with
      clause objects per source. Its clause-per-type API (`onReceive`,
      `onSend`, `onAwait`) is what `v <= ch.receive()` says here without
      new names.
   4. Trio has no select: a nursery of tasks and a cancel scope, the
      first to finish cancelling the rest. LightScript has both
      (`tasks.all:`, `h.cancel()`, `within`), and they stay the way
      to race calls that are not one operation; `select` is for
      operations that can be taken atomically, so a lost race takes
      nothing.

   `select` is a keyword only where `select:` (or `select {`) starts a
   statement with its arms on the lines below: `select = 3`,
   `select: int = 3` and `q.select(x)` keep working.
2. What an arm can wait on: `ch.receive()`, `ch.send(x)`, a task handle
   by its name (`r <= h`; `r <= task f()` would start a task the select
   might never wait), `clock.sleepMs(n)`, a Ticker's `next()`, a
   Semaphore's `acquire()`, and natively a Watch's `next()` and
   `signals.next()`. An arm takes no `!` (bind it and bubble in the body)
   and no `timeout_ms:` (add a sleep arm); `trySend`, `tryReceive` and
   `tryAcquire` never wait, so they are refused with a pointer to
   `else:`. At most 32 arms: native shuffles them in a fixed buffer.
3. Order and fairness. The operands of every arm run first, once, in
   order, and a sleep's `n` counts from then. Then the select looks at
   the arms in a fresh random order each time (Fisher-Yates over a
   splitmix64 stream natively, each thread its own stretch of one Weyl
   sequence, so no two workers draw the same; xorshift32 on node), runs
   the first whose operation can go on, and then that arm's body; so
   among arms that are ready as often, each runs as often
   (tests/select/fairness.lsc: three always-ready channels, 1,500
   selects, each within 400 to 600; runtime/tests/select_draws.test.lsc:
   eight tasks on four workers, 20,000 selects each).
   Natively, a select that runs an arm at once takes a channel turn, as
   a `send` or `receive` does (`taskChannelTurn`): one in each 64 on a
   worker yields, so a loop of selects on a ready channel still lets
   other tasks run (runtime/tests/channel_turns.test.lsc). A select that
   finds nothing ready and runs its `else:` yields every time: a poll
   with nothing to do lets the producer run at once.
4. No lost values. The operation is the select's own: a receive takes a
   value only for the arm that runs, and a send's value moves only when
   its arm runs, so the losers keep theirs. Natively `lsc.select`
   (runtime/channels.lsc) tries each arm under the channel's lock, and
   parks with the keys of all its channels and tasks at once
   (`lsc.event_wait_any`, a task record's field 248) and the earliest
   deadline; any of them wakes it to look again. On node `$select`
   (jsgen-runtime-tasks.js) registers a watcher on each channel and task
   and a timer for the earliest deadline, and removes them all on its way
   out, however it leaves.
5. Cancellation (S1-13). A select is a stop point: a task asked to stop
   while it waits in one stops there and takes nothing. Once an arm has
   taken its value, that arm's body runs and the task stops at its next
   wait, so a taken value is never dropped. A task arm whose task stopped
   stops this one, as `r <= h` does.
6. The checker types each arm as its wait alone, and each body starts
   from the state before the select, as an `if`'s branches do; the state
   after joins them. A task handle that one arm waits stays unwaited in
   the others, so they must wait or cancel it too (must_use). In a loop,
   the arm that waits for the task leaves it with `break` (or `return`):
   a flag the loop tests, as in `while running:` with `now running =
   false` in that arm, does not tell the checker that the loop ends, so
   the next pass would wait for the handle again, which it refuses
   ("the task `h` is already waited"). A supervisor that waits for its
   child while it ticks:

   ```
   h = task child()
   t = clock.tickerMs(1000)
   while true:
     select:
       r <= h:
         log(f'child ended: ${r}')
         break
       n <= t.next():
         heartbeat(n)
   ```
7. An arm cannot wait on an optional call, `v <= ch?.receive():`: with
   `ch` null there is nothing to wait on (natively the
   whole select was dropped, and node's build panicked). Narrow it first,
   `if ch is null: return`, then `v <= ch.receive():`.
8. Tickers. `clock.tickerMs(n)` gives a `Ticker` whose tick `k` is due
   `k * n` ms after its start; `n <= t.next()` waits for the next one
   and gives the ticks due since the one taken last, at most
   1,000,000,000. A late `next` so takes the missed ticks at once, and
   the next tick stays on the start's grid: work between ticks does not
   add up, and a ticker does not drift (tests/select/limits.lsc). Native:
   a 32-byte object (start, period, last tick taken); node: `$Ticker`.
9. Semaphores. `Semaphore(permits: n)` keeps the permits free and a
   queue of the acquires that wait, oldest first (natively 40 bytes in
   runtime/channels.lsc, on node a `$Sem`).
   1. Fair hand-off (a releaser that acquired again took
      the permit back before the waiters it woke ran, so one task of
      eight got none in a second on node, and natively one got 1 to 2
      where another got 312 to 417). A release gives its permit straight
      to the first waiter, so a task that releases and acquires again
      queues behind those that wait, and while one waits no permit is
      free: `tryAcquire` cannot take one first either. Go's
      `x/sync/semaphore`, tokio's `Semaphore` and Trio's
      `CapacityLimiter` hand off in the same FIFO order. Each select or
      acquire waits on a waiter of its own (24 bytes in its frame
      natively), which a release wakes alone; an acquire arm that loses,
      or a stop, leaves the queue, and passes on a permit it was given
      meanwhile, so none is lost (tests/select/permits.lsc: eight tasks
      on one permit, each gets at least half the mean).
   2. A permit belongs to the function call that took it (a design decision
      made after a review found a blocker). An earlier version gave each
      permit to its task, which gave back whatever it held when it
      ended. That covered a stop, but not an early exit: a helper that
      took a permit and left by `!`, by `return err` or by `break` before
      its release kept it as long as its task ran, and a trigger source,
      a `parallelMap(limit:)` worker or a service runner runs for good.
      Two errors in a source with two permits made every later acquire
      in it wait forever, and with any other task alive (a heartbeat) no
      deadlock was reported. Now:
      1. A permit goes back by itself when the function call that took it
         returns, however it returns: a `return`, `!`, the end of its
         body or a stop. Taken in the body of a `while` or `for` loop (a
         `select` arm included), it goes back when that pass of the loop
         ends: its end, `continue` or `break`. Taken before the loop or in
         its condition, it is the call's. `s.release()` gives one back
         sooner. So a permit never outlives the call that took it
         (tests/select/scoped.lsc: sources whose helper leaves by `!`, by
         a `return` or with no release, passes that leave by `continue`
         or `break`, a source beside a heartbeat task, and
         `parallelMap(limit: 4)` over agent calls that fail before their
         release).
      2. The compilers place it. A call that takes or releases a permit
         notes its task's permit count as it starts, and a loop's pass
         that takes one does too (`check::permit_use`). Natively every
         exit already runs the scope cleanup that `!`, `return`, `break`
         and a stop share (`cleanup_from`), which now also gives back each
         permit numbered from the outermost mark it crosses
         (`lsc.permits_to`), after the scope's tasks are joined. On node
         the call's body and the pass's body are a `try` whose `finally`
         calls `$permitsTo`; a stop throws `$CANCEL` into the frame, so
         the `finally` runs then too.
      3. Each task keeps its permits as a list, newest first, each
         numbered by the task's count of the permits it has taken
         (natively the task record's fields 264 and 272, so a record is
         280 bytes; on node `t.permits` and `t.permitCount`). A mark is
         that count, so the permits taken since a mark are the list's head
         however others came and went below it. `s.release()` gives back
         the newest of `s`'s numbered from the call's mark, and `true`,
         or `false` when the call holds none; a task's end still gives
         back any left, as a backstop.
      4. The checker keeps the rule visible. A release needs a take of the
         same semaphore (`path_text`: a name or a field path) earlier in
         the function, in a scope still open: the function's body, or a
         loop pass not yet over. Without one the release could only be
         meant for another call's or another task's permit, which it
         would not give back, so it is a compile error, with a help line.
         That makes the hand-off of Go and Kotlin (a dispatcher acquires,
         the handler task releases) and a release after the loop whose
         passes took the permits loud at once, where an earlier version returned a
         `false` that a statement dropped. A take or a release in a
         closure or a generator is a compile error too: a closure's
         permit would go back as it returned, and a generator's would stay
         taken while its reader kept it.
         1. Arms and branches (a select-loop state
            machine, one arm taking a permit and starting a request and a
            later pass's reply arm releasing it, kept 20 requests in
            flight with 2 permits, and all 20 releases gave nothing back;
            a take in `if phase == 0` with its release in the `else` did
            the same). Only one arm of a `select`, or one branch of an
            `if` or a `|>`, runs at a time, so a take in one is
            not before a release in another: in a loop the other ran in an
            earlier pass, whose end gave the permit back. A take there,
            an acquire arm's own included, counts only for the rest of its
            arm or branch, and, after the whole construct, for the rest of
            the call or pass, from each branch that goes on (one that ends
            in `return`, `break` or `continue` does not). A release whose
            only take is in another arm or branch is a compile error whose
            help says to take and release in one arm or branch, have the
            task that does the work take its own permit, or count the work
            in flight. Only one arm or branch runs per pass, so the rule
            refuses no release whose take is in the arm's or branch's own
            body. It does refuse two that could give a permit back, as a
            loud follow-up: a take in a `select` arm's operand,
            which runs as the select starts, whatever arm it picks, and one
            in a `|>` case's condition, which runs before the later cases
            are tried.
         2. Tasks that outlive the pass (Go's acquire-then-spawn
            in `await while` or `await for`, now a loop inside
            `tasks.all:`, ran 20 handlers at once with 2 permits). A pass
            that takes a permit and starts a task that a task block outside
            the pass owns (a `tasks.all:` or `tasks.settle:` block
            around the loop) is refused at the task: the block waits for it
            only when the loop ends, after the pass's permit went back. The
            rule is coarse: it refuses such a task even where the pass
            waits for it itself (`r <= h`); start it in a task block inside
            the pass, or take the loop out of the block, instead. A plain
            loop's pass must wait for its tasks anyway
            (`check::must_use`), so its tasks end within it. A function
            that returns a task cannot take a permit either: the task runs
            on after the call gives the permit back.
         3. A service's field initializer cannot take or release a permit
            (on node it crashed with `$pmark is not defined`):
            no call of the program's own sets the fields, so none could
            hold it. Take it in one of the service's methods.
         4. Still silent (follow-ups): a take whose
            permit goes back before anything it guards runs, as a helper
            `fn enter(s) -> bool: s.tryAcquire()` used as `if enter(s):`,
            or a retry loop that takes in its pass and `break`s to do the
            work after the loop. Neither has a release for the rule to
            check. One more: a take in an `if`
            condition counts in its `else` too, where `s.tryAcquire()`
            gave `false`, so `if s.tryAcquire(): ... else: s.release()`
            compiles, and its release gives back nothing.
      5. The alternatives. Go writes `defer s.Release(1)`, scoped to the
         function and easy to forget; Kotlin `s.withPermit { }` and Trio
         `async with s:` scope a permit to a block; tokio scopes it to
         the guard `acquire()` returns, and `acquire_owned()` moves it to
         another task. A block form (`hold s:` with a body) would be
         explicit, but every `acquire` outside one would still leak on an
         early exit, so both would have to stay, or the plain form go.
         A checker rule alone (every path from an acquire to an exit
         passes a release) would refuse `!` between them, the common
         case. Scoping to the call and the loop pass is Go's `defer` that
         nobody can forget, and fixes its classic bug (a `defer` in a
         loop holds until the function returns). Its cost: a function
         cannot take a permit for its caller, and a loop cannot take
         several to hold after it; both are compile errors at the
         release. No hand-off: a task takes its own permit, and a
         dispatcher bounds its handlers with `parallelMap(f, limit: n)`
         or `n` worker tasks on a channel. A block form may come later
         with trailing `:` blocks: `s.hold:` with a
         body would scope a permit to a block, beside the call and pass
         scoping.
   3. A permit taken outside any task (a library's plain export on node)
      belongs to the runtime's own list, and goes back as its call
      returns, as any other. Plain `parallelMap` ranges and `limit:`
      workers keep no permits beyond the calls their closure makes.
   4. `r <= s.acquire(timeout_ms: t)` is a select of the acquire and a
      sleep, in that order, giving `null` or `TimedOutError`; `s.tryAcquire()`
      never waits. Natively `TimedOutError()` is built only on the branch that
      timed out (built for every acquire and then not chosen,
      it leaked about 55 bytes each time the permit came;
      tests/select/supervisor.lsc now takes 120,000 timed permits under
      its memory checks).
10. Native and node (C7). Every arm but a Watch's and the signals' runs on
    both; those two are a compile error on node, whose `select` has no
    form for them yet (its `w.next()` and `signals.next()` run alone). A
    Watch's or the signals' arm keeps its own queue outside the events, so
    a select with one looks again every 10 ms: such a select can answer
    a channel arm up to about 20 ms late, since a signals look can block
    for one 10 ms readiness tick (tests/select.rs, natively on Linux and
    macOS).
11. lsc parses `select` and `xs.parallelMap(f, limit: n)` as the Rust lsc does
    (tests/compiler_lsc_n6.rs). Its checker checks a `select`,
    `clock.tickerMs`, a `Ticker`, a `Semaphore` with the permit
    rules, a channel capacity set at run time and `parallelMap` with
    `limit:` as the Rust lsc's does (compiler/lsc/select.lsc and typer.lsc;
    tests/compiler_lsc_n7.rs). Its node target wrote the Rust lsc's
    module for each tests/select program, byte for byte, while
    tests/compiler_lsc_n13.rs compared them (that test is gone). Its native code generators build a
    channel whose capacity is set at run time, `select:` with receive,
    send, task, sleep, Ticker, acquire, Watch and signals arms and `else:`,
    a `Ticker`, a `Semaphore` with the permit marks, and
    `parallelMap` with `limit:` (compiler/lsc/lower_select.lsc and
    lower_tasks.lsc; tests/compiler_lsc_n9.rs runs each tests/select
    program but blocks as the Rust lsc's builds). They
    stand aside at blocks' block calls.
12. A channel's capacity may be set at run time (Channels, item 1):
    `Channel<T>(capacity: n)` takes any `int` proven in 1..1,000,000, on
    both targets (tests/select/limits.lsc).
13. `ys = xs.parallelMap(f, limit: n)` runs at most `n` calls of `f` at
    once, and `f` may wait (for I/O, a channel, a sleep), as a `map`
    closure may; `n` is an `int` proven in 1..1,000,000. `min(n,
    length)` worker tasks each take the next element's index from a
    shared counter and store `f`'s result at it, so the results keep the
    list's order whatever order the calls end in. A worker of a closure
    that can wait checks for a stop after each call, as `map` does; a
    stop of the caller asks the workers to stop and waits for them, and
    the caller then stops, so none of its code after the call runs. A
    worker that stops by itself, as when `f` waits for a task another
    task cancelled, asks the caller to stop in turn, with the other
    workers, as a wait for a task that stopped asks its waiter (Cancellation, item 5): the list it leaves
    holds no result where no call ran, so the caller never gets it
    (before, natively, the caller went on with a zero there, which
    a `List<int in 1..10>` or a `List<str>` can't hold, and on node with
    a hole). A closure that never waits runs each call to its end, as a
    `map` closure does: its workers take no stop, and a caller asked to
    stop stops at its next wait after the call. Natively, workers that a
    stopping caller starts start stopping, but since they take no stop
    they still run and take elements until none is left, so the list is
    always whole; before, they checked for a stop first, took none, and
    the caller went on with zeros there. After the join the caller makes
    any result no worker made, one call at a time, which finds none.
    Natively the result list starts zeroed and the workers fill it; on
    node each worker is a `$Task` running `$pmapWorker`. A closure that
    never waits runs on node in the caller, one worker taking each
    element in turn, which is one of native's schedules
    (tests/select/pmap.lsc). Plain `parallelMap(f)` keeps its rule: its
    closure may not wait.

## Services

```
service Counter:
  let count: int in 0..1_000_000 = 0

  fn add[](n: int in 0..10) -> int:
    k = count
    if k <= 999_990:
      now count = k + n
    count
```

1. `service Name:` declares state (fields with initial values) and
   methods. A field is `let` (replaced with `now x = ...`), `mut` (changed
   in place, as in `now entries[id] = v` or `now items.push(x)`) or `let
   mut` (both), as a local binding is; `mut` applies to a struct, List,
   Map, Set or Bytes (Nov 4 2026: only `let`
   was accepted, so `now entries[id] = v` said to declare it `mut`, and
   `mut` said "expected `let`, found `mut`").
2. `Name()` starts the service as a task and returns a handle. Copying the
   handle copies the reference. It needs no capability, though its runner
   is a task: the runner is the service's own, as `proc.output`'s reader
   tasks are the call's (Nov 4 2026: it needed
   `task`).
3. A method call on a handle waits: `v <= counter.add(3)`. The methods of
   one service run one at a time, in arrival order, so the state needs no
   lock.
4. A method sees the state fields as bindings, `let`, `mut` or `let mut`
   as each is declared (`now count = ...`). A `mut` field changes in place
   natively; on node the method's binding is the state's own value, which
   it writes back when it returns, and a value it gives out is a copy.
5. Service runners do not keep the program alive. After `main` and its owned
   tasks finish, the scheduler closes every service queue and joins its runner.
   A service can hold its own handle without preventing shutdown.
6. A method of service `S` cannot call a method on a value of type `S`.
   The compile error is `a service method cannot call its own service`.
   This conservative check also rejects calls to a distinct instance of `S`.
   Calls hidden inside helper functions or cycles across different services
   escape this check. They can deadlock; the global deadlock rule applies
   when no other task or external operation can make progress.

## Closures and `parallelMap`

1. `x => expr` is a closure of one parameter. It may read the enclosing
   constants; it cannot assign to them. Its type is inferred from use.
2. `xs.map(f)` and `xs.parallelMap(f)` apply a closure to each item of a
   list and return a new list. Natively, `parallelMap` splits the list into
   up to 16 runs of neighbouring items, one task each; on node it calls the
   closure on each item in order, in the caller. It needs the `task`
   capability; the closure must not wait. Natively a run's task maps its
   whole run even when the caller was asked to stop before the call, since
   it takes no stop, so the caller, which stops at its next wait, never
   sees a place no call wrote.

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines, the
   same on every run (programs print only after their tasks are waited).
2. Every program in tests/errors/ fails with its `// error:` text.
3. `lsc fmt` prints the new forms and keeps its guarantees.
