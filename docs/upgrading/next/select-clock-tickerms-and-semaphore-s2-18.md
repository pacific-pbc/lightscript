---
kind: break
fix: lsc fix
pr: 1014
---

# `select:`, `clock.tickerMs` and `Semaphore` (S2-18)

Branch `lsc/stdlib-select`, reverted and re-landed from
`lsc/select-reland`; on main, not in an RC yet.

1. What changed. `select:` waits on several channels, tasks, sleeps,
   Tickers and Semaphores at once and runs one arm; `clock.tickerMs(n)`
   makes a `Ticker`, and `Semaphore(permits: n)` a counting semaphore
   whose waiters get permits in the order they came and whose permits
   belong to the function call that took them, going back when it
   returns however it returns (a stop included), or, taken in a loop's
   body, when that pass ends (`lsc doc tasks`, items 10 to 12;
   docs/m7-tasks.md, "Select", item 9). `xs.parallelMap(f, limit: n)` runs at most `n` calls at
   once, and its closure may wait (item 13). A channel's capacity may now
   be set at run time: `Channel<T>(capacity: n)` takes any `int` proven
   in 1..1,000,000, not only a literal (`lsc doc tasks`, item 5).
2. What they see.
   1. A line `select:` followed by an indented block is now a `select`
      statement. A local, a parameter, a field or a method named
      `select` keeps working: `select = 3`, `select: int = 3` and
      `q.select(x)` parse as before.
   2. `Ticker` and `Semaphore` are built-in names, which a program's own
      top-level item, in any module, may not take:

      ```
      error: `Semaphore` is a built-in name, so your `fn Semaphore` cannot take it: rename yours
      ```

      `lsc fix` renames one `MyTicker` or `MySemaphore`, with every use
      (docs/upgrading/next/builtin-names-reserved.md). No consumer has
      such an item ("Who it hits", below).
   3. Native tasks are 280 bytes, up from 248 (runtime/tasks.lsc): a
      runtime object linked from an older compiler does not mix with
      this one, as for any runtime change.
   4. A channel capacity that is not a positive literal is no longer a
      parse error. `Channel<int>(capacity: n)` compiles when `n` is
      proven in 1..1,000,000; otherwise the error is the checker's, as
      for a ranged argument:

      ```
      error: cannot prove that the value fits in `int in 1..1000000`: it is in ...
      ```

      The other messages:

      ```
      error: a channel capacity must be at least 1           (a literal 0; was: a channel's capacity must be an integer literal of at least 1)
      error: a channel takes its capacity, as `capacity: n`  (no label, or another)
      ```

      A literal over 1,000,000 says what it said. Only a tool that
      matched the old text sees a change.
   5. `parallelMap` takes a `limit:` label. A call that wrote another
      label there, as `xs.parallelMap(f, max: 4)`, was refused before and
      is still refused, now with a help line for `limit:`.
   6. Only for code written against this branch before its third review
      (Nov 5): a permit now goes back as the call or the loop pass that
      took it ends, not when its task ends. A release with no take of the
      same semaphore before it in the function, in a scope still open,
      and a take or a release in a closure or a generator, are compile
      errors:

      ```
      error: `s.release()` gives back a permit that this function took, and it takes none of `s`'s before here
      error: a closure cannot call `tryAcquire` on a `Semaphore`
      error: a generator cannot call `acquire` on a `Semaphore`
      ```

      Take the permit in the function that releases it. A dispatcher
      that took permits for the handler tasks it started bounds them
      with `xs.parallelMap(f, limit: n)` instead, or each handler takes
      its own. `lsc fix` has no rewrite: where the permit should go is
      the program's choice, and no consumer has a Semaphore ("Who it
      hits").
   7. Only for code written against this branch before its fourth
      review (Nov 5): a take in one arm of a `select`, or one branch of an
      `if` or a `|>`, no longer counts for a release in
      another, since only one runs per pass and the permit went back at
      the end of the pass that took it. A loop pass that takes a permit
      and starts a task that a `tasks.all:` or `tasks.settle:`
      block around the loop waits for is refused (N40), as is a take
      in a function that returns a task: each permit would go back before
      the task it was meant to bound ends. A Semaphore method in a
      service's field initializer is refused too (on node it crashed at
      run time).

      ```
      error: `s.release()` has no permit to give back: this function takes `s`'s only in another arm or branch, which does not run with this one
      error: this task runs on after its pass of the loop gives back the permit of `s` that the pass took
      error: a function that returns a task cannot call `acquire` on a `Semaphore`
      error: a service's field cannot call `tryAcquire` on a `Semaphore`
      ```

      Each help line names what to write: take and release the permit in
      one arm or branch, have the task take its own permit (`await
      s.acquire()` in the function it runs), or bound the work with
      `xs.parallelMap(f, limit: n)`. `lsc fix` has no rewrite, for the
      reason point 6 gives.
3. Who it hits. No consumer: a `git grep` on Nov 4 of the `.lsc` files
   of five downstream projects at their HEADs
   found no `select:` line and no `Ticker` or `Semaphore`, and no tool of
   theirs matches the old channel capacity message.
4. What to do. Nothing, unless an item of yours is named `Ticker` or
   `Semaphore`: run `lsc fix`, which renames it. A loop that
   polled with `ch.receive(timeout_ms: t)` and a sleep can now wait on
   both in one `select`.
