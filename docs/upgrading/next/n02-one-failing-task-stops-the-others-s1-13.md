---
n: 2
kind: break
fix: lsc migrate
pr: lsc/waits-cancel-3
---

# One failing `!` task stops the others (S1-13)

N40 makes this loud too, and narrows it: a grouped wait stops its
other elements only inside `tasks.all:`. Outside any block, and in
`tasks.settle:`, each element ends before the `!` returns, as in
the 2026-11 release, so code written for the release keeps its waits.

1. What changed. A grouped wait with `!` on its elements,
   `[a, b] <= [f(x)!, g(y)!]`: once an element with `!` ends with an
   error, the other elements' tasks are asked to stop and waited for, and
   the `!` returns that error. The 2026-11 release waited for every
   element to end first. New with it, `task f(x)!` as a statement of a
   `tasks.all:` block (an `await:` block before N40), which the release
   refused ("wait for the task before bubbling its error"), follows the
   same rule at the block's end. What the wait or the block gives is the
   same as before: the failing element's error, which `!` returns. This
   is structured concurrency as Trio's nurseries, Swift's task groups and
   Kotlin's `coroutineScope` have it: a failure stops the work started
   beside it. There is no flag to keep the old waits (docs/m7-tasks.md,
   "Cancellation", item 6; `lsc doc tasks`).
2. What they see. A sibling task stops at its next wait (a sleep, a
   channel, I/O, a child's wait), so what it would have done after that
   wait (a log line, a write, a send) no longer happens:

   ```lsc
   fn run[clock, task, log]() -> null | IoError:
     [a, b] <= [slow(300)!, bad(10)!]
     log.out(f'${a} ${b}')
     null
   ```

   With `slow(ms)` logging "slow 300 ended" after its sleep and `bad`
   failing after 10 ms, the release logs "slow 300 ended" before `run`
   returns `bad`'s error; the next release returns the same error at once,
   and `slow` logs nothing. Native and node alike.
3. Who it hits. No consumer: the scan finds 200 grouped waits (project F
   174, project P 12, project Q 14), none with `!` on an element,
   and no `task f(x)!`.
4. What to do. Where a task must finish even when another fails, leave
   `!` off the elements and test each value after the wait:
   `[a, b] <= [f(x), g(y)]`, then `a!` and `b!`, which waits for both, as
   the release did.
5. A sibling stopped while it writes through a Writer loses no byte the
   Writer took: the write that the stop ends keeps the bytes it did not
   write, and the next flush or the write at exit writes them
   (docs/reference.md, "Writers", item 9). A `!` producer writing lines
   into `(sleep 3; wc -l)` while a sibling fails gets every line its
   `writeLine` accepted to `wc`. (Fixed after the review of 5ccf8321,
   which dropped the bytes the Writer held: 656 of 1,310 accepted lines
   arrived.)
