---
n: 1
kind: break
fix: lsc migrate
pr: lsc/waits-cancel-3
---

# A `!` that leaves a function stops its tasks (S1-13)

N40 makes this loud: `await:` no longer compiles, and its error says to
write `tasks.all:`, which stops the tasks as this item says, or
`tasks.settle:`, which waits for them as the 2026-11 release did.
lsc-89a37e35's `lsc migrate` writes `tasks.settle:` where a `!`
can leave the block. The text below describes `tasks.all:`.

1. A `!` that leaves a function asks the tasks it started and has not
   waited for to stop, then waits for them. The 2026-11 release, like RC2,
   waits for them to end. A task asked to stop stops at its next wait (a
   sleep, a channel, I/O, a child's wait), so what it would have done
   after that wait (a log line, a write, a send) no longer happens. A
   plain `return`, and a block's end, still wait for the tasks to end, so
   `x!` and `if x is IoError: return x` now differ while a task runs. For
   example:

   ```lsc
   fn fails[clock, task]() -> int | IoError:
     tasks.all:
       task slow(1)
       bad: int | IoError = IoError(message: "boom")
       bad!
     1
   ```

   With the 2026-11 release, `slow(1)` runs to its end before `fails`
   returns the error. In the next release it stops at its sleep, on
   native and node alike.
   1. Which `!`: only one inside a `tasks.all:` block (an
      `await:`, `await for` or `await while` block before N40), after a
      task of that block starts, whether its
      handle is dropped (`task f()`) or kept (`h = task f()`), up to the
      block's end. A task started outside a block is waited for before
      any `!` already, since RC2 refuses a `!` between `h = task f()` and
      its `<= h` (``the task is never waited``). A generator's `!` is
      not affected: it gives the error as the generator's last item, and
      its end waits for its tasks, as before.
   2. Which projects: only one downstream app's tests. On a copy of it pinned
      to one revision, `lsc fix --wait-on-error` (item 1.3; now
      `lsc migrate --wait-on-error`) rewrites 206 such
      `!`s at 204 places in 6 files
      (9, 19, 50, 30, 94 and 2 of them; one file's 50 include a name's
      three `!`s on one line). It counts each `!` that a task of the block
      may still be running at, so some of them run after the task has
      ended, where nothing changes. Most are a `check(...)!` or
      `expect(...)!`, or a file read or write with `!`, while a stub
      provider, a child's wait or a concurrent call that the test started
      still runs. A failing check now stops that task where the release
      lets it run to its end; that matters only where the task's
      remaining work is needed after the failure. None in the other
      projects: a scan of the RC1 scan's copies for a `!` on a line after
      a block's `task`, before the block's end, finds them only in these 6
      files.
   3. What to do: where a task must finish even when the function fails,
      wait for it before the `!` (`r <= h`), or return the error with
      `if x is IoError: return x`.
      `lsc migrate --from 2026-11 --wait-on-error main.lsc` does the
      second for every such `!` outside a generator: `x = f()!`
      becomes `v = f()`, `if v is E: return v` and `x = v`, which keeps
      the release's waits. It leaves a `!` that it cannot move, as one
      that runs only on some paths through its line (after `and`, `or` or
      `?:`, or in a loop's or an `elif`'s condition), or one after a call
      or a wait of its line, and warns with its line and column: rewrite
      those by hand. On that copy it moves 203 places to bindings
      of their own and tests 1 name in place, leaves two, both after
      `and`, at line 782 column 88 and line 788 column 57 of one test file, every
      fixed entry passes `lsc check`, and a second run changes nothing.
      `lsc fix` does not do this, and `lsc migrate` does it only with
      `--wait-on-error`, since a `!` written for the next release usually
      means to stop the block's tasks. Until 2026-11-05 this was
      `lsc fix --wait-on-error`, which is now an error that says to run
      `lsc migrate --wait-on-error <source>...`.
      `lsc doc commands` item 10.2 has the rules.
      1. As every `lsc fix` since RC3 (item 19), it changes only the
         lines it rewrites and formats nothing: a test of a long error
         union, as `if v is a.AError | b.BError | c.CError: return v`,
         stays on one line longer than `lsc fmt` keeps. On that app, 3
         of the 6 files that were in `lsc fmt` form are not after it. Run
         `lsc fmt --write` afterwards.
      2. It places each `!` by the checker's types, so while a function
         has an error that `lsc fix` does not repair (item 19), it
         rewrites no `!`: its last line says so. Fix the error and run it
         again.
