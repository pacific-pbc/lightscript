---
kind: behaviour
fix: none
pr: 36375
---

# lsc's usage errors are their message alone

1. What changed. A usage error from `lsc` (bare `lsc`, a flag given
   twice, `lsc version now`, a build with no `-o`) prints its message
   alone on standard error, as `usage: lsc ...` or
   ``"`--tests` is given twice"``, and exits 1.
2. Before, lsc left it to the runtime's report of an error `main`
   returns: a first line `Usage: usage: lsc ...` (the error's name before
   a message that already says `usage`), then a trace line into lsc's own
   source, such as `  at mainCommand (main.lsc:309)`. The status was 1
   then too.
3. A command a build server serves (`lsc server`) gives the same: its
   usage error exited 2, and now exits 1, as the same command run
   directly does.
4. What to do. Nothing, unless a script matched `Usage: ` or a trace
   line in lsc's output, or a served build's status 2: match the message
   itself and status 1.

## Behaviour change

A usage error from `lsc` prints its message alone on standard error,
with no `Usage: ` before it and no `  at` trace line, and exits 1; a
served build's usage error exits 1 where it exited 2.

Not loud: ☑️ it is lsc's own output and exit status, read by scripts
outside any program, so no compile error can catch it.
