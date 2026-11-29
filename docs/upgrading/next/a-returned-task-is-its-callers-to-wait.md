---
kind: behaviour
fix: none
pr: 15811
---

# A function or closure that returns a task no longer waits for it as it returns, so `xs.map(x => task f(x))` starts every task at once

From the CI speed lead's Nov 21 report: CI's 48 load reads, each
`task candidateRead(...)` in a `map`, ran one after another, about 45 s.

1. What changed. Every function that holds `task`, and every closure,
   waited as it returned for each task it had started that nobody had
   waited for, even when the task's handle was the value it returned. So
   `got <= xs.map(x => task f(x))` ran `f` to its end for each element
   before it started the next, and a helper `fn start() -> Task<int>:
   task f()` gave back a finished task. Now a function or closure whose
   result type holds a task (`Task<T>`, or a List, Set or union that
   holds one) leaves the tasks it started to its
   caller: the caller waits for the returned ones, as the checker already
   requires, and the caller's scope waits for any other at its end. A
   `tasks.all:` or `tasks.settle:` block that the return leaves still
   waits for its own tasks, and a stop still stops them all. Natively and
   on node. A program that splits `mem` (`mem.split(n)` in a capability
   list) keeps the old wait, since a task's copy of a split's link would
   not share its count.
2. What they see. The same values, sooner: 24 tasks that each wait 1 s on
   a child, through `map`, took 24 s and now take about 1 s. A task
   started by such a function may still run after the function returns,
   until its caller waits for it. Since it is now the caller's task, a
   stop of the caller, or a failure in the caller's `tasks.all:` block,
   stops it as it stops any task started there, so its side effects may
   not happen at all, where before it had finished as the helper
   returned.
3. Who it hits. Code that started tasks in a `map` closure or a helper
   that returns a task: 31 places in this repo (the design lists
   them), none of which relied on the old order. Tests that start two
   tasks through a `map` to race them now really race.
4. What to do. Nothing. Code that needs a task's work done before a
   helper returns waits for it in the helper (`v <= h`) and returns the
   value, not the task.

## Behaviour change

A function or closure whose result type holds a task no longer waits, as
it returns, for the tasks it started (next release). `xs.map(x => task f(x))` and a helper that returns
`task f()` now start every task before the first ends, instead of one at a
time; the caller, or its scope's end, waits for them. A task that runs to
its end gives the same values and errors; its side effects may now
happen after the helper returns, before the caller waits; and a stop of
the caller, or a failure in the caller's `tasks.all:` block, now stops
it as it stops any task started there, so they may not happen at all.

Not loud: ☑️ whether a program relied on a returned task's side effects
being done when the function that started it returned depends on the
schedule, or on a failure or stop at run time, which no compile error
can see; a mark on every task-returning call in a task block would mark
each correct use too; and a task that runs to its end gives the
same values and errors (Nov 21).
