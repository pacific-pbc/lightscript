# M18: must-use tasks, `await:` and `await for`

This milestone carries out two decisions of Sep 27 and 28 2026:
the concurrency review's `await:` blocks and `await for` in place of
`tasks:`, and the collections and task lists review's "tasks both" (the
must-use rule). Cancellation, and the list form's
cancel-on-failure, came later, with S1-13 (docs/m7-tasks.md,
"Cancellation (S1-13)"); this milestone keeps M7's rule that a scope waits
for its tasks, which S1-13 keeps for every exit but `!`.

## Must-use tasks

1. A `Task<T>` value must be used. A use is one of:
   1. a wait: `x <= h`, `h.await`, `[a, b] <= [h, g]`, and S1-13's
      `r <= h.cancel()`;
   2. `.then` on it (M17);
   3. returning it, passing it as an argument, or storing it in a list
      discharged under "Where a task may live" below;
   4. starting it directly inside an `await:` block, which waits for it.
2. A task whose handle is dropped is a compile error:
   ``the task is never waited: wait for it with `<=`, or start it inside an `await:` block``.
   This covers `task f()` as a statement outside an `await:` block, a
   binding that is never read, and a binding reassigned before a use.
3. The checker applies the rule per function, along every path: a
   handle waited on one branch of an `if` and not the other is an error on
   the other branch.
4. A function's lexical join (M7 item 5) stays as the runtime's safety net.

## `await:` and `await for`

1. `await:` replaces `tasks:`, with M7's rules for `tasks:` (item 4): every
   task started directly inside the block is waited at the end of the
   block. `tasks:` becomes a compile error:
   ``write `await:` in place of `tasks:` ``.
2. `await for x in xs: body` is `await:` around `for x in xs: body`: every
   task the body starts is waited when the loop ends. The same for
   `await while cond: body`.
3. A task started inside an `await:` block may be dropped (rule 1.4).
   Since S1-13, `task f(x)!` as a statement of the block that drops its
   handle has the block's end return its error, once it has asked the
   block's other tasks to stop (docs/m7-tasks.md, "Cancellation (S1-13)"
   item 6.2); a kept handle (`h = task f(x)!`) is refused.

## `lsc fix`

Not in this milestone. Migrate the repository's own `tasks:` uses by hand
(tests/programs, steady/, docs of built syntax such as docs/m7-tasks.md;
not design docs).

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines.
2. Every program in tests/errors/ fails with its `// error:` text, with
   at least: a dropped `task f()` statement; an unread binding; a
   reassignment before use; a wait on one branch only; `tasks:`.
3. Positive cases: every use in rule 1, `await for`, `await while`, and
   nested `await:` blocks.

## Implementation choices

1. `await` remains a contextual word before a block, `for`, or `while`.
   Brace blocks work too. Both loop forms lower to one scope around the
   whole loop; they do not join after each iteration.
2. An alias preserves the original obligation. A list literal or `push`
   moves its tasks into a whole-list obligation. A wait, argument transfer,
   return, or complete `for` iteration discharges it. A read such as `length`
   does not. A push adds an obligation to the updated list; waiting on an
   earlier copy does not discharge the added task. Empty literals and tasks
   started directly in an `await:` scope introduce no pending tasks.
   Struct fields and maps cannot contain tasks, even through aliases or lists.
   Index reads, `get`, and list destructuring cannot copy handles:
   ``a task cannot be copied out of a list``. `pop` leaves the list obligation
   and creates an obligation for the removed task. `tryPush` does not transfer a
   pending task, since a full list could drop it.
3. Passing an argument transfers the obligation when the call starts,
   after evaluating its arguments and capability restrictions. Functions
   check parameters with a known task-bearing type. Generic function calls
   cannot bind any type parameter to a task-bearing type, including through
   `List<T>`. The list-element exception applies to the built-in `List` type.
   Generic bodies remain opaque; they do not require specialization.
4. The analysis keeps branch alternatives separate. It conservatively checks
   both outcomes of nonconstant conditions and a possible zero iterations
   for ordinary loops. It does not prove relationships between separate
   Boolean tests or require a loop to terminate.
5. A closure checks its own body and parameters. It does not inherit the
   `await:` scope at its definition. Only parser-generated `.then` closures
   may capture tasks; explicit `.then.map` callbacks follow the capture ban.
   A handle returned by a helper also
   remains subject to must-use inside an `await:` block: the helper did not
   start it directly in that block.
6. A task-list loop rejects a return, an error bubble, or a break that exits
   that loop. A break in a nested ordinary loop does not stop the task-list
   loop. A continue is valid only after using the current element.
7. A list wait returns an ordered `List<T>`. If `T` itself contains tasks,
   the result carries a new must-use obligation.

## Where a task may live (review of Sep 28 2026)

The first build let a handle escape the rule through a list, a map, a
struct, a closure or a generic parameter. These rules close each escape
by restriction; the runtime's lexical join stays as the safety net.

1. A `Task<T>` may live only in a local binding, a parameter, a return
   value, a list literal, or a `List<Task<T>>` binding.
2. It may not be stored in a struct field or a map value, captured by a
   closure (the desugaring of `.then` is exempt), or bound to a generic
   type parameter other than a list's element type. Each is a compile
   error: ``a task cannot be stored in a struct field``, ``... in a map``,
   ``a closure cannot capture a task``, ``a task cannot be passed as a
   generic `T` ``.
3. A `List<Task<T>>` binding is must-use as a whole. It is discharged only
   by:
   1. a wait on the list: `results <= handles` or `handles.await`, which
      waits for every element;
   2. passing it as an argument or returning it;
   3. `for h in handles:` whose body uses `h` on every path. A `break` or
      a `return` inside such a loop is a compile error:
      ``a loop over tasks cannot stop early: every task must be waited``.
4. `now handles.push(task f())` moves the task's obligation into the
   list; it discharges nothing.
5. Other reads of the list, such as `handles.length()` or an index read,
   discharge nothing. An index read `handles[0]` is a compile error, since
   it would copy one handle out of the list.
