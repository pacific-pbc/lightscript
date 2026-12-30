---
kind: behaviour
fix: none
pr: 40132
---

# A `parallelMap(f, limit: n)` worker that stops stops its caller

1. What changed. When a call of `f` in `xs.parallelMap(f, limit: n)`
   stops while the caller was not asked to stop, as when `f` waits for a
   task that another task cancelled, or calls a service method that
   stopped, the task that called `parallelMap` now stops too, with the
   other workers, as a task that waits for a task that stopped does
   (docs/m7-tasks.md, Cancellation, item 5). None of the caller's code
   after the call runs; `h.cancel()` on it gives `Cancelled` and
   `within` gives `TimedOut`. Before, the caller went on with a list
   that held no result where no call ran: natively a zero, which a
   `List<int in 1..10>`, a `List<str>` or a list of structs can't hold,
   and on node a hole.
2. A closure that never waits now runs for every element when the
   caller is asked to stop, as a `map` closure does; the caller stops
   at its next wait, as before. Workers that a stopping caller starts
   still run, since they take no stop, and fill the list. Before,
   natively, its workers checked for a stop before each element, so
   they stopped between calls or took none, and the caller went on with
   the list with zeros where no call ran.

## Behaviour change

A `parallelMap(f, limit: n)` call whose closure stops by itself now
stops its caller instead of giving it a list with zeros or holes, and a
closure that never waits runs for every element even when the caller is
asked to stop.

Not loud: ☑️ the program compiles unchanged and only a run where a call stopped differs; it used to read a value no call stored, which no compile error could announce, and now stops as a wait for a stopped task already does.
