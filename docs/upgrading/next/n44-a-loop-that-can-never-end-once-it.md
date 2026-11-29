---
n: 44
kind: break
fix: none
pr: lsc/tasks-loops
---

# A loop that can never end once it starts is an error

From the loops-with-no-exit design.

1. What changed. A `while cond:` loop, in a task block or not, is a
   compile error, in lsc and in lsc2, when all of these hold: `cond` is
   not the literal `true`; it reads only names, fields, indexes,
   literals, operators, `not`, `and`, `or` and type tests, with no call,
   method call or wait; every name it reads is a local or a parameter of
   the function; the body changes none of them (no `now` whose target
   starts with one, as `now x = ...`, `now x.f = ...`, `now x ?= ...`,
   `now x <= ...` or `now x.m()`, and no `mut x` argument); and the body
   has no way out: no `break` of this loop (one inside a nested loop
   leaves that loop), no `return`, no `!`, no `yield` and no `asm`, in a
   statement or inside an expression, as in `?: break` or
   `?: return e`. Such a loop either never runs or never ends.
   `while true:` stays legal, with or without a way out: it is how a
   program says a loop runs until the program stops. A call in the
   condition, a service's state and a module's constants (which are
   functions) pass, since a call may read state that changes elsewhere.
2. What they see:

   ```
   app.lsc:8:3: error: this loop never ends once it starts: nothing in it changes `i`, and nothing leaves it
     help: change `i` in the loop, or leave it with `break` or `return`; for a loop meant to run until the program stops, write `while true:` inside an `if` with this condition
   ```

   A condition of literals alone, as `while 1 < 2:` or `while false:`,
   says "its condition reads no binding" in place of the names.
3. Who it hits. No consumer's own code, as of Nov 5: four downstream
   projects, project C, project S, project Z, project E and project T.
   Two scans: `lsc check --dev` of each `.lsc` file and package (most
   stop at an earlier error when checked alone, as an import of a
   package they are not built in), and a text scan of every `while` line for a
   condition with no call whose body has no `now` or `mut` of its names
   and no `break`, `return`, `!`, `yield` or `asm`. In this repository
   the only hits were `while false {}` in the formatter's empty-blocks
   fixtures and one of its unit tests, which now loop on a call.
4. What to do. Most such loops are a bug: a condition meant to change
   that nothing changes, as a counter the body forgot to step. Change the
   binding in the loop:

   ```lsc-fragment
   let i = 0
   while i < n:
     log.out(i)
     now i = i + 1
   ```

   Where the loop is meant to run until the program stops, or until a
   cancellation unwinds it, say so, and keep the test the condition made
   once, before the loop started:

   ```lsc-fragment
   if not job.done:
     while true:
       await serve(job)
   ```

   That keeps what the program does. `lsc fix` does not write it: an
   automatic rewrite would hide the bug in the more common case, a
   condition that was meant to change. A `while false:` loop never runs:
   delete it.
