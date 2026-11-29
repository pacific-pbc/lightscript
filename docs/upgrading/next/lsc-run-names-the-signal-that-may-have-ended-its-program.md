---
kind: behaviour
fix: none
pr: 6747
---

# `lsc run` names the signal that may have ended its program

1. What changed. `lsc run` now prints one line on its standard error
   before it exits 1, as before, when its program ends with a status from
   131 to 192 other than 137, 141 and 143 (compiler/lsc2/run.lsc,
   `signalLine`). That range is how `p.wait()` gives a signal's end: 128
   plus the signal's number. The line reads:
   `lsc run: the program ended with status 139: signal 11 (SIGSEGV), unless it exited with 139 itself`.
   The name comes from the host's table, Linux's or macOS's, for signals
   1 to 31. Above 31 the line gives the number alone. There's no line for
   SIGHUP, SIGINT, SIGKILL, SIGPIPE or SIGTERM (129, 130, 137, 141 and
   143): those are stops someone asked for, or stops that say why
   themselves.
2. What they see. A crash under `lsc run` used to read as a quiet exit 1,
   like a test that failed (reported Nov 13 2026). Now it names
   the signal. A program that exits with such a status itself, as a
   `main` that returns 150 does, gets the same line. That's why it says
   "unless it exited with 150 itself": lsc2 can't tell the two apart
   until `p.end()` does (2026-11.md, "Behaviour changes that
   compile unchanged", item 10).
3. Who it hits. A script or test that matches all of `lsc run`'s
   standard error for a program that ends that way. The exit status
   doesn't change.
4. What to do. Usually nothing. A script that matches the whole of
   standard error should allow the line, or build the program with
   `lsc build` and run it itself.

## Behaviour change

`lsc run` prints a line naming the signal when its program ends with a
status from 131 to 192 other than 137, 141 and 143 (next release; point
1 above). It used to print nothing. Its exit status stays 1.

Not loud: ☑️ the change is one line on `lsc run`'s standard error, which
no compile error can see. The lsc2 signals team's call, Nov 13 2026,
after two reviews.
