---
n: 3
kind: new
fix: none
pr: lsc/waits-cancel-3
---

# Deadlines, `h.cancel()` and `within` (S1-12, S1-13)

1. New, and no program that compiled with the 2026-11 release changes:
   `timeout_ms:` on `ch.receive`, `net.connect`, `l.accept`, `w.next`,
   `signals.next` and `fs.lock` (required there); `h.cancel()`,
   `within(ms: n, f(x))`, and `proc.output(..., group: true)`
   (`lsc doc tasks`, `lsc doc capabilities`, `lsc doc processes`). A timed
   I/O wait gives `IoError` of kind `"timedOut"`; `ch.receive` gives
   `TimedOut`.
   1. Your own names. `within` joins `print`, `debugText` and
      `callerLocation` as a built-in function, so a top-level function of
      your own named `within` is an error, which `lsc fix` repairs by
      renaming it `myWithin` (docs/upgrading/next/builtin-names-reserved.md). A method of your own named
      `cancel` or `stop` still works, and so does a function of your own
      named `stop` called with method syntax on a task. Beside
      `fn cancel(h: Task<int>)`, `h.cancel()` is an error, since the
      task's own `cancel` wins
      (docs/upgrading/next/builtin-methods-win.md), and
      lsc-89a37e35's `lsc migrate` writes `cancel(h).await`, which
      calls yours as the release did
      (tests/cancellation/own_names.lsc, native and node).
   2. `ch.receive(5)`, and a `timeout_ms:` label on a method of your own,
      are errors, as they were.
   3. The RC2 sweep's 1,308 `lsc check` lines, run over the same copies
      (with `fs.readTextLossy(`) with RC2 and with `lsc/waits-cancel-3`
      merged onto RC2, give the same verdict, first error and warnings on
      every line. That sweep was not run again on RC3 with this branch
      merged.
2. A deadline of 0 or less checks once and does not wait. On node no
   other task runs before that check. Natively, a task started earlier
   may already be running on another worker, so whether it has sent or
   received yet depends on scheduling. Do not count on such a check to
   see what a task you just started does: wait for it, or give a deadline
   above 0.
3. `TimedOut` and `Cancelled`, which RC1 added for a program's own use,
   now also come from the runtime: `within` gives
   `TimedOut(message: "timed out")` and `h.cancel()` gives
   `Cancelled(message: "cancelled")`. A `main` that waits for a stopped
   task writes `Cancelled: cancelled` and exits 1. A program's own
   `TimedOutError` or `CancelledError`, the names these take in
   docs/upgrading/next/ioerror-is-a-family-of-members-timedout-and.md, is
   an error (docs/upgrading/next/builtin-names-reserved.md), and `lsc fix`
   renames it `MyTimedOutError` or `MyCancelledError`, so `TimedOutError`
   in every module means the built-in that `within` gives. Project F's five
   `struct TimedOut {}` are its own and stay.
4. A Reader's call (`r.readLine()` and the rest) that a stop ends,
   under `within` or in a task that `h.cancel()` or a failing sibling
   stops, gives the Reader back before the task stops, and keeps the
   bytes it read for the next call, on native and node
   (docs/reference.md, "Streams: reading and writing lines", item 10). A
   Writer's call and a prompt do the same (N11, point 5). Code that
   compiled with the release meets a stop only through N1 and N2. (Fixed
   after the review of bbae4abd: each such call left the Reader taken, so
   its next call waited for ever and the program ended with
   `deadlock: every task is waiting`, exit 137.)
