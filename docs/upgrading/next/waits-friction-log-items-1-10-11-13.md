---
kind: break
fix: lsc fix, lsc migrate
pr: 781
---

# Waits

From `lsc/fw-await`, on compiler and language ergonomics (W1 to W4). One
change can stop a program that compiled from compiling, and `lsc
migrate` migrates it. The rest accept more programs or move an error.

1. A `while x <:= f():` loop (or `while x := f():`) is a compile error
   when its body can go round again with an error in `x` that no code
   written for the error handled: "this loop goes round again after an
   error". `<:=` stops a loop only at `null`, so such a loop went on with
   the error in `x`, and a stream that kept failing spun. Each path
   through the body that goes round again must do one of these:
   1. Stop at the error: `if x is IoError: break`, `return x`, or an
      `| is IoError:` arm that leaves.
   2. Pass it up: `x!`, as in `now out = out + x!`.
   3. Go through a branch written for the error, which says the loop goes
      on after an error on purpose. That is a branch that `is` tests
      chose and where `x` can hold only errors: the then-branch of
      `x is IoError` or `x is TimedOut`, the `else:` of `x is Bytes`
      (also at the end of an `elif` chain), an `| is IoError:` arm, or an
      `| else:` arm after the success arms. A polling loop is fine as it
      is:

      ```lsc
      while v <:= ch.receive(timeout_ms: 5):
        if v is TimedOut: continue
        log.out(f'got ${v}')
      ```

      So is a loop that logs an error and keeps receiving, as
      `if a is IoError: log.out(a.message)` or
      `if a is int: ... else: log.out(a.message)`. An `if` whose value is
      used must have its `else:`, so that `else:`, or a pipe-case `if`'s
      `| else:`, counts only when it leaves the round with `continue`,
      `break` or `return`: `n = if a is int: a else: continue` skips the
      error, but `n = if a is int: a else: 0` gives a default whatever
      the error, so its loop is an error, as is the c10
      repro written with such a default for the text.
   4. Or put `!` in the head: `while x <:= s.read(max: n)!:`.

   Testing only the success type does not count: a loop whose body is
   `if chunk is Bytes: log.out(chunk.length())`, with no `else:`, is an
   error, since a read that keeps failing goes round forever. Neither does
   an `is` used as a value (`seen = x is IoError`), an `elif` with no
   `else:` after `x is Bytes` (an `else:` whose only line is an `if` is
   an `elif`), or a test that runs on only some paths: one inside a
   closure or an inner loop that may not run, on the right of `and` or
   `or`, or in one branch only. A `break` in an inner loop leaves only
   that loop, so `if x is IoError: break` inside an inner `while true:`
   counts, and the outer loop goes on after the error. A loop in a
   generic function that receives a `Channel<T>` is checked only for the
   error members its own code names, so a caller's `T` that holds an
   `IoError` is not caught there.
   1. What to do: decide what the loop does at an error, with one of
      those. lsc-89a37e35's `lsc migrate` (its `loops-go-on` migration;
      `lsc migrate main.lsc` for one program) writes each such loop as
      the loop it was, which goes on after an error: `while true:`,
      then `x <= f()` and `if x is null: break` (and
      `if not (more): break` for `while (x <:= f()) and more:`). It
      adds lines, in every module of the program, moves a head written
      over several lines one level deeper with the body. It leaves
      three kinds of loop, which keep their error for you to write by
      hand: one whose body is on the head's line, a bracketed head rule
      with its own `and`, as `while (x <= f() and more):`, and a
      bracketed head with a comment between the `(` and the name.
      `lsc fix` leaves such a loop, exits 1 and says to run
      `lsc migrate`.
   2. Which projects: none found. A text scan of three downstream projects (161, 10
      and 21 loops) finds 192 `while x <:= s.read(...)` loops,
      and each one's body stops at the error, returns it or passes it up,
      or its head has `!`. `lsc check --dev` of each of their 544 files
      with a `fn main` (294, 10, 57 and 183 files in four projects,
      copied on Nov 5) gives the same errors and warnings as before this
      change, and 239 check clean. In this repository,
      `examples/eye-contact/` and `bench/efficiency/steady/` check as
      before.
2. A function of your own waits when any path of its body may wait: a
   `<=`, an `await` or a `<:=` in a loop or a branch, a child's
   `code <= p.wait()`, or a call of a function that waits. `<=` and
   `await` on it are valid, where they were "nothing to wait for: `f`
   does not do I/O" when its only wait was conditional. A plain call of
   it is docs/upgrading/next/a-call-of-your-own-function-that-waits.md's error.
   1. `<=` or `await` on a function of your own that waits on no path, as
      after a change made it pure, is still that error. Each such call
      is reported, with its line without the wait, and `lsc fix` drops
      the wait (the `needless-wait` fix): `x <= f()` becomes `x = f()`,
      `x <= m.f()` becomes `x = m.f()`, `await f()` becomes `f()`, and a
      head binding
      (`if x <= f():`, item 4.2, or `if x <:= f():`) becomes
      `if x := f():`, or `if (x := f()) and x > 2:` before `and`. A
      method's needless wait is reported with them (docs/upgrading/next/a-call-of-your-own-function-that-waits.md).
      `lsc fix` drops a built-in's needless wait the same way, as
      `n <= xs.length()` becomes `n = xs.length()`; a built-in whose
      error says more, as `reader`'s, keeps its wait.
   2. Not changed: an interface's method, or a generic bound's, waits as
      its declaration's capabilities say, whatever its implementations
      do. `<=` on a `[clock]` interface method whose implementation
      sleeps is "nothing to wait for", as it was; call it plainly.
3. One check reports every call that is missing its `<=`, not only the
   first, each with a help line that rewrites its line: `x = f()` to
   `x <= f()`, `f()!` to `await f()!`, `if x := f():` to
   `if x <:= f():`, and a call inside a line to two lines,
   `result <= f()` and the line with `result` in that call's place.
   For a function of your own that returns nothing, the error itself
   says ``write `await f(...)` ``, where it said
   ``write `x <= f(...)` ``.
4. New forms:
   1. `return await f()` returns what `f()` gives.
   2. In a head, `if x <= f():` with no `x` in scope, where the body or
      the rest of the head reads `x` (or, for a pipe-case `if`, an
      `| is T:` or `| > 2:` arm reads the subject), is `if x <:= f():`.
      A name read nowhere, as a misspelling
      (`if threshhold <= ch.receive():` beside `threshold`), stays a
      comparison, so its error is still "unknown name `threshhold`" with
      "did you mean `threshold`?". A correctly spelled name that the body
      does not read gets that error too, with a help line, for a call
      that can wait: write `if x <:= f():`.
      - What the read-later check does not catch: a name the body reads
        that was meant to be in scope and is not. A helper moved out of a
        function without its `limit` parameter, with
        `if limit <= ch.receive(): log.out(limit)`, compiled to "unknown
        name `limit`" before this change; now `limit` is the value
        received, and the helper compiles and runs with no warning. Check
        a moved or renamed binding that a head compares with `<=`.
   3. As a block's last line, `a <= b` with `a` in scope and no call on
      the right compares, so `latest_ms <= at` ends a `-> bool` function.
5. "the task is never waited", for a task that a `!` or `return` can
   leave unwaited, is now at that `!` or `return`: "this `!` can return
   before the task `serving` is waited". That holds even when no path
   waits for the task, so wait for it, or start it in a `tasks.all:` or
   `tasks.settle:` block, before the exit the error names. A task
   that no early exit leaves, and that is never waited, keeps the error
   at its `task` line.
