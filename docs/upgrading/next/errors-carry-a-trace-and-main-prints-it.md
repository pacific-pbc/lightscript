---
kind: behaviour
fix: none
pr: 1057
---

# Errors carry a trace, and `main` prints it (L3.3)

From `lsc/errors-traces` (L3.3).

1. What changed. Every error value carries a trace: where it was made,
   and each `!` that passed it up (docs/reference.md, "Error traces").
   When `main` returns an error, its report on standard error ends with
   one `  at function (file:line)` line per place, after the field lines
   (docs/m12-exit-status.md). `e.trace()` gives the places as a
   `List<String>`. Native, node and lsc2 give the same lines. An error
   family's value, such as an I/O error held as `IoError`, takes places
   as the member it holds does.
2. What a project sees. A program whose `main` returns an error writes
   more lines to standard error. Its exit status, its first line and its
   field lines are as they were. `print`, `debugText`, `==`, `hash`, Map
   keys and JSON ignore the trace. `lsc test` still shows a failed
   test's error in one line.
3. Who it hits. No consumer test compares that output in full (the
   scan of the nine consumers on Nov 5). Seven of them have 271 `main`
   functions that return an error; their tests check the first line, or
   use `contains`.
4. What to do. Where a test or a tool compares a failing program's
   standard error in full, compare the lines before the first `  at`, or
   take the new text.
5. Error values are a pointer larger, and an error with no field now
   holds one, so a small function that returns an error can be slower
   even when it succeeds. bench/efficiency/error_success.lsc makes 20
   million calls that succeed, each passed up with `!`. On an idle
   build host: `int | Bare`, an error with no field, took 158 ms against 48;
   `int | Bad`, with one String field, 279 against 162; `int.parse`,
   641 against 627. That is about 6 ns a call in the first two. The rest
   of bench/efficiency did not change beyond noise.
6. An error's own method `trace`, and a function `trace` of the same
   module that takes the error, keep the name: the built-in gives way to
   them. A `trace` function imported by name that takes the error does
   not: `e.trace()` beside it is a compile error, which says to
   write `trace(e)` (docs/upgrading/next/builtin-methods-win.md).
7. An `[irq]` function can no longer hold an error value, since making
   one allocates its trace: it is the compile error "a `Bad` value
   allocates". No consumer's `[irq]` function holds one.


## Behaviour change

When `main` returns an error, its report ends with the error's trace,
one `  at function (file:line)` line per place (next release, L3.3).
The status, the first line and the field lines are as they were. No
consumer test compares that output in full: 0 tests in the nine
consumers. Where a test or a tool does, compare the lines before the
first `  at`.

Not loud: ☑️ the new lines appear on standard error only when `main`
returns an error at run time, and what compares them is a test or a
tool outside the program, which no compile error can reach; the
program's source, its status and its first lines stay as they were (Nov
6).
