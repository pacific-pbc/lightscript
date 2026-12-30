---
kind: behaviour
fix: none
pr: 38006
---

# A release whose clock can't be read drops no output

Without this change, a program's output was lost while its reader was
still reading, and the program exited 0.

1. What changed. A timed release (for example the one before a read of
   standard input with `timeout_ms:`) stops at once when the monotonic
   clock can't be read, and the read fails with "the monotonic clock
   could not be read". This is unchanged. Without this change, that
   release also dropped, unwritten, the partial line the scrub held on
   standard output or standard error, wherever it could take that
   descriptor's print mutex. That line is bytes a write already took
   from the program; since step B it is usually a Stream write's
   (`stdio.output.write`). Now the release drops nothing: what is held
   stays held and what is owed stays owed, for the next write, release
   or the exit, which needs no clock (runtime/stdio-status.lsc,
   `releaseBefore`).
2. What they see. Every byte a write took comes out, in order, once the
   reader reads. A held partial line that used to vanish after the clock
   error now goes out with the next line end, a later release or the
   exit. The exit's 2 s stall bound on a nonblocking descriptor nobody
   reads is unchanged.

## Behaviour change

A timed release (as before a read of standard input with `timeout_ms:`)
that finds the monotonic clock unreadable keeps standard output's and
standard error's held partial line for the next write, release or the
exit, where it dropped it unwritten (next release).

Not loud: ☑️ the change is in which bytes a running program writes after
a run-time clock failure, which no compile error can see (the
maintainers' call, Dec 2).
