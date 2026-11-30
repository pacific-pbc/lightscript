---
n: 40
kind: break
fix: lsc fix, lsc migrate
pr: lsc/loud-changes
---

# Task blocks say what a failure does: `tasks.all:` and `tasks.settle:`

1. What changed. `await:` stopped meaning what it did in the 2026-11
   release (N1, N2) and still compiled. A task block now names its group,
   as a block call with no keyword (N40 first wrote it after a keyword,
   `with`, which point 2.3 retires):
   1. `tasks.all:` asks the block's other tasks to stop once a `!`
      leaves the block, a `task f(x)!` fails, or a grouped wait's `!`
      element fails. It is N1 and N2's behaviour, and structured
      concurrency as Trio's nurseries and Swift's task groups have it.
   2. `tasks.settle:` lets every task end first: a `!` that leaves
      it returns its error once the block's tasks end, as `await:` did in
      the 2026-11 release. A `task f(x)!` there is an error ("needs
      `tasks.all:`"), since nothing would stop the others.
   3. A grouped wait, `[a, b] <= [f()!, g()!]`, stops its other elements
      only inside `tasks.all:`. Outside any block, and in
      `tasks.settle:`, each element ends before the `!` returns, as in the
      2026-11 release.
   4. A `!` that leaves a `tasks.settle:` block nested in a
      `tasks.all:` one stops the outer block's tasks only; the inner
      block's run to their end.
   5. Both groups wait for their tasks at the block's end, as `await:`
      did, and both take `{ ... }` as well as `:` and a block.
2. What they see. Each old form is an error that names both groups:

   ```
   error: `await:` is now `tasks.all:` or `tasks.settle:`, which say what a failure does to the block's other tasks: run `lsc migrate` to rewrite code written for an older lsc
     help: `tasks.settle:` lets every task end before a `!` leaves the block, as `await:` did in the 2026-11 release; `tasks.all:` asks the others to stop once a `!` leaves it or a `task f(x)!` fails. lsc-89a37e35's `lsc migrate` wrote `tasks.settle:` where a `!` can leave the block, else `tasks.all:`, and moved a loop's header into the block
   ```

   1. `await {`, M18's `tasks:` and `tasks {` get the same error.
   2. `await for x in xs:` and `await while c:` are now "a `for` loop
      inside `tasks.all:` or `tasks.settle:`". The loop shorthand is
      gone: write the loop inside the block. The maintainers' call, from
      the counts: loops are 14 of the 85 task blocks in this
      repository's tests, tools and benchmarks (16%), 5 of 34 in the CI
      host's copies of the nine consumers (15%), and 1 of 23 in
      project F's and project Q's pinned checkouts (4%), all under
      the third that would have kept the shorthand.
   3. N40 was first drafted with a keyword before the group, `with
      tasks.all:` or `with (tasks.all):`. Trailing blocks make scoped
      forms block calls, so `with` is gone: `with tasks.all:` is "`with
      tasks.all:` is now `tasks.all:`: run `lsc fix` to rewrite it", and
      `with` followed by anything else is "`with` is gone: a scoped block
      is a block call, as `tasks.all:` or `tasks.settle:`". `with` is not
      reserved, so a name may be spelt `with` again. A group name other
      than `all` or `settle` is "`tasks.any` is not a task group".
3. Who it hits.
   1. Project F: 12 task blocks, 1 of them an `await for`. None has a
      `!` that can leave it, so lsc-89a37e35's `lsc migrate` writes
      `tasks.all:` for each, which waits as the release did. Two files
      use `with` as a name: `tools/ci-run/lib.lsc` (a local, on 3 lines)
      and its gate tool's `tests/checks.lsc` (a local, on 2 lines). The
      struct field `with:` in `tools/ci-run/lib.lsc` stays.
   2. Project Q: 11 task blocks, 10 of them in its app's tests with
      a `!` that can leave the block (N1, point 1.2), for which
      lsc-89a37e35's `lsc migrate` writes `tasks.settle:`, and one
      with `tasks.all:`.
   3. The CI host's RC2 copies: project N 3 blocks, project S 1, project E 4 `await
      for` loops. Project P, project C, project Z and project T have none.
4. What to do. Run lsc-89a37e35's `lsc migrate` (`--from 2026-11`, or the
   lsc the code was written for, where the project has no
   `lightscript.migrated`). Its `task-groups` rule writes `tasks.settle:`
   for a block where a `!` can leave it (in its header, its body or a
   nested block) and no `task f(x)!` statement was written for the stops;
   else `tasks.all:`. Both keep the 2026-11 release's behaviour for code
   written for it. It moves a loop's header into the block, one level
   in with its body (a multiline string moves whole, so its value
   stays). Where a task must stop on a failure, change `settle` to `all`
   by hand. `lsc fix` leaves an `await:`, since on code written today
   which group it means is a guess, and says to run `lsc migrate`; it
   does drop the `with` of N40's first spelling and move a group's loop
   into its block (`task-group-call`), which have one answer.
   1. lsc-89a37e35's `lsc migrate --wait-on-error` still rewrites a `!`
      that leaves a `tasks.all:` block as a test that returns after the
      block's waits (N1, point 1.3); `tasks.settle:`, which
      lsc-89a37e35's plain `lsc migrate` writes, does the same with
      less change, and is the one to use for code written for the
      release.
