# M13: signals as events

A camera app found that `ssh` sends its `ProxyCommand` SIGHUP when it exits.
The proxy must then send `Close` and exit cleanly; the default action of
SIGHUP kills it first, and the session never learns that the client left.
More generally, the design rule is that only SIGKILL should end a program
abruptly; a program that holds this capability decides what a hangup or
an interrupt means.

Tentatively decided by the project lead, Sep 26 2026; it can be overruled
(sent to a Mac as a decision).

## The capability

1. `signals` is a capability. A program whose `main` holds it receives
   SIGHUP, SIGINT and SIGTERM as events instead of their default actions,
   from the start of the program, except one it started with ignored
   (item 8).
   1. SIGQUIT is an event only once the program asks with
      `signals.capture("quit")` (Nov 14 2026), from that call until
      `signals.stop()`; until then it keeps its default action, so Ctrl-\
      still ends a program that holds `signals` and never asks. Natively
      the runtime blocks SIGQUIT with the other three from the start, so
      only the delivery thread takes it, by its default action until the
      capture; one the program started with ignored or blocked stays so,
      and the capture changes nothing for it (native only). While
      a `terminal:` child lives the terminal's SIGQUIT is the child's
      (dropped natively, passed by on node), and the capture starts in
      full at the last reap; natively on Linux, a captured SIGQUIT that a
      process sends is still an event meanwhile, and so is a SIGINT once
      `signals.capture("int")` has run (docs/m8-processes-sockets.md, "A
      child on this program's terminal", item 5.4). `signals.capture("int")`
      asks only for that: SIGINT is an event from the start otherwise. `signals.stop()` ends event delivery at once; while a
      terminal child remains, SIGINT and a captured SIGQUIT are ignored,
      and their default actions come back at the last reap.
      docs/reference.md's row for `signals.capture` has the rest,
      `stdio.readSecret`'s protection included.
2. `sig <= signals.next()` waits for the next one and yields its name:
   `"hup"`, `"int"` or `"term"`, or `"quit"` once asked, as
   `String | null`.
   1. `sig <= signals.next(timeout_ms: t)` (S1-12, Nov 3 2026) yields
      `String | null | IoError`: also `IoError("timed out")`, of kind
      `"timedOut"`, when no signal comes within `t` milliseconds. A signal
      that comes later is kept for the next call (item 4). The deadline
      is checked on the runtime's 10 ms tick. The label is required:
      `signals.next(5)` is an error (`lsc_signals_next_timeout`).
3. `signals.stop()` ends the watch: every waiting and every later
   `signals.next()` yields `null`. A program stops its signal watcher this
   way before it returns, because returning from `main` joins every task
   (M7), and a watcher blocked in `next()` would otherwise never end.
   After `stop()` the default actions come back: a later SIGHUP, SIGINT
   or SIGTERM ends the program as it would one without the capability,
   and so does SIGQUIT where `signals.capture("quit")` took it. SIGHUP
   and SIGTERM get their defaults at once; for SIGINT and a captured
   SIGQUIT that waits for the last `terminal:` child's reap.
   One the program started with ignored stays ignored (item 8).
   Signals that arrived before `stop()` and were not read are dropped. Added Sep 26 2026, when a camera app's
   proxy needed to exit on the end of its input with no signal pending.
4. Signals that arrive while nobody waits are kept, in order, one entry
   per kind at most: a second SIGHUP before the first is read is merged
   into it.
   1. A `next`, waiting or not, finds a signal sent before it (Nov 21
      2026). Natively every thread but the delivery thread blocks the
      event signals, so one sent to the process waits in the kernel until
      that thread runs its handler, which writes it to the pipe `next`
      reads. Before, `next` read only that pipe, so on a loaded host a
      `signals.next(timeout_ms: 0)` could miss a signal the sender had
      already sent: a CI tool's carry check let a SIGINT through
      (an end-to-end test). Now, on Linux, each `next` first takes the pipe's
      events, then each event signal the kernel still holds for the
      process (rt_sigtimedwait with no wait; runtime/signals.lsc,
      `takeKernelPending`). tests/m13_stop.rs holds the delivery thread
      still to check it (Tests, item 3).
      1. **Which signals:** only one whose action now is the capture, or
         the terminal filter, which keeps one a process sent (item 1).
         One at another action, a secret read's included, is left to it,
         and so are SIGINT and SIGQUIT once a secret read has marked the
         program as ending.
      2. **The order:** the pipe's events first, in the order the handler
         took them, then the kernel's, lowest number first (SIGHUP,
         SIGINT, SIGQUIT, SIGTERM), then any the delivery thread wrote to
         the pipe meanwhile (a second drain). A kind already queued keeps
         its place. A signal the kernel handed to the delivery thread
         after the take, whose handler has not written it to the pipe by
         the second drain, is in neither place; that window is the
         handler's few instructions, and the event reaches the next call.
      3. **macOS:** nothing is taken. xnu marks a signal sent to the
         process pending on the one thread it picks, here the delivery
         thread, so no other thread can see or take it, and macOS has no
         sigtimedwait. There a `next` that doesn't wait finds a signal
         only once that thread has run, as before; a program that must
         see one sent just before asks with a short wait, such as
         `signals.next(timeout_ms: 10)` (☑️ a reading of xnu's
         bsd/kern/kern_sig.c, untested on a Mac).
5. A program whose `main` does not hold `signals` keeps the actions it
   started with, the operating system's defaults unless its parent
   changed them, as before.
   1. L3.5 (Nov 5 2026): one that registers a cleanup
      (`fs.removeOnExit`, `p.stopOnExit()`; docs/reference.md,
      "Cleanups") catches the three from its start, runs its cleanups on
      the first, then puts back the default action and sends the signal
      again, so it still ends by that signal. Natively the three are
      blocked in every thread but the runtime's cleanup thread, which
      starts with them unblocked (main makes it before blocking them) and
      waits on its handler's pipe; one already pending at the start is
      taken on the main thread and handed over
      (runtime/cleanups.lsc, `lsc_cleanups_init`). A signal it inherited
      ignored, as `nohup`'s SIGHUP, stays ignored. A program that holds
      `signals` runs its cleanups when `main` returns.
6. SIGKILL and SIGSTOP cannot be caught; nothing changes for them.
7. Signals are not inherited: a child process started with `proc.start`
   gets the default actions and an empty signal mask. The exception
   (Nov 5 2026): a signal this program started with ignored, as
   `nohup` starts it with SIGHUP or a shell starts a background job with
   SIGINT and SIGQUIT, stays ignored in the child, as exec keeps it
   (native only).
   SIGPIPE, which the runtime ignores itself, and SIGCHLD always get
   their defaults.
8. A signal the program started with ignored stays ignored in the
   program too: `signals` takes no event for it, and `stop()`
   leaves it ignored. On node this is not so yet.

## On node

Since Nov 5 2026 the node target runs `signals` too, through node's signal
listeners, with the same events, merging, deadline and `stop()`, and
since a later change `signals.capture("quit")` (a SIGQUIT listener)
(docs/j1-js-backend.md, "signals, and generators with a `mut` parameter"),
except item 8, and a SIGINT (once `signals.capture("int")` has
run) or captured SIGQUIT a process sends during a `terminal:` child,
which is an event only natively on Linux (item 1.1); node's
`signals.capture("int")` does nothing.
The deadline is a host timer there, not the 10 ms tick. Two signals of
one kind that reach node in the same event-loop turn while a task waits
merge into one.

## Tests

1. tests/m13.rs: a program holding `signals` prints each signal the test
   sends, in order, and exits by its own choice; the same program without
   the capability dies by the signal; a child of a `signals` program dies
   by SIGTERM as usual.
2. tests/errors/signals-needs-capability.lsc.
3. tests/m13_stop.rs, Linux: with the signal thread held in a ptrace stop,
   a SIGHUP, SIGINT and SIGTERM arrive and `stop()` runs; when the thread
   runs again, none of them ends the program. Native `stop()` sets
   `SIG_IGN` before `SIG_DFL`, which discards a signal still pending.
   With the thread held, a waiting `next` takes a SIGTERM sent before it
   began, and after a SIGTERM and then a SIGHUP, three zero-wait `next`
   calls give `hup`, `term` and none (item 4.1). A zero-wait `next` leaves
   a SIGQUIT at its default, which ends the program once the thread runs,
   and takes a SIGINT a process sent while a `terminal:` child lives and
   the program asked for "int" (item 4.1.1).
4. tests/bounded_waits.rs: `signals.next()` and
   `signals.next(timeout_ms:)` (S1-12). tests/compiler_lsc2_bounded_waits.rs,
   on x86_64 Linux, runs the same programs built by lsc2: its start calls
   `lsc_signals_init` after `lsc.start` and `lsc_stdio_fill`, and before
   `lsc.init`, as the Rust lsc's `main` does (compiler/lsc2/heap.lsc,
   `startOps`), and
   runtime/linux.lsc's `lsc_signal_return`, an `asm` block that a handler
   returns into, gets no frame (compiler/codegen/ops.lsc, `frameless`), so
   its `rt_sigreturn` reads the kernel's frame.
5. tests/cleanups.rs, Linux and macOS: SIGTERM, SIGINT and SIGHUP each
   run a program's cleanups and then end it by that signal.
