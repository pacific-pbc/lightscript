---
kind: behaviour
fix: none
pr: 8329
---

# `main`'s error report takes standard error's lock and retries its writes

With scrub-on-write switched off.

1. What changed. A native program whose `main` returns an error writes
   its report through the runtime's error route (`lsc_main_error`), as
   every hosted build now does: the report takes standard error's print
   mutex, as a printed line does, and its writer retries a short write
   and EAGAIN until the line is out, recording a failed write for the
   exit status. Before, the report was raw system calls, which took no
   lock. Previously, raw syscall results were ignored: a short write
   lost that piece's unwritten suffix, and EAGAIN lost that piece;
   subsequent pieces were still attempted. So a report no longer
   interleaves with another thread's printed line, and no longer loses
   bytes to a full nonblocking standard error. A full nonblocking stderr
   pipe now makes the report wait for room instead of dropping rejected
   bytes; a full blocking pipe could already block the old report.
2. What to do. Nothing in code. A program whose standard error is a
   nonblocking pipe that may stay full when `main` fails, such as one
   whose reader stops early, should have that reader keep reading, or
   close it so the write fails (EPIPE) rather than waits.

## Behaviour change

With scrub-on-write disabled (next release; scrub-on-write's unit 3c),
native main-error reports now take stderr's mutex and retry short writes
and EAGAIN: the report is whole and never interleaved with a printed
line, and a failed write is recorded for the exit status. A full
nonblocking stderr pipe now makes the report wait for room instead of
dropping rejected bytes; a full blocking pipe could already block the
old report.

Not loud: ☑️ what changes is how the report's bytes reach standard error
at run time (its lock and its retries), which depends on the descriptor
and its reader, not on anything a program's source names; the code that
compiled before compiles and reports the same text.
