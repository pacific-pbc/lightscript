---
kind: behaviour
fix: none
pr: 1145
---

# A failed write of standard output or standard error makes the exit status nonzero

1. What changed. The runtime records the first failed write of standard
   output or standard error, by any route: `print`, `log.out`,
   `log.err`, a Stream's write, a Writer's call, or its write at exit.
   It does this natively (lsc and lsc2) and on node. No failed write
   stops the program, and each call still gets its `IoError`. At exit,
   a nonzero status or an error from `main` wins. Otherwise a recorded
   broken pipe gives 141 and any other failure gives 1, after one line
   on standard error. A write whose `timeout_ms:` runs out counts.
   Before, only a Writer's write at exit set the status.
2. What to do. Nothing in code. A shell script or a parent process that
   expects status 0 from a program whose reader left early, as in
   `prog | head -1` under `set -o pipefail`, now sees 141. Read all of
   the output, or check the program's own status (`PIPESTATUS`).

## Behaviour change

A failed write of standard output or standard error makes the exit
status nonzero, by any route (next release). Before, only a Writer's write at exit did;
`print`, `log.out`, `log.err`, a Stream's write and a Writer's call
lost the bytes and left the status 0. Now, when `main` gives no status
of its own, the first failure gives 141 for a broken pipe (EPIPE),
with nothing written, the status a shell shows for a program that
SIGPIPE ended, or 1 for any other, after one line on stderr: `a write
to standard output failed: IoError: I/O failed`. A write with
`timeout_ms:` that runs out is such a failure too, since its output is
lost: status 1, after `... failed: IoError: timed out`. A Writer of
standard output or error whose write at exit fails with an error
other than a broken pipe now gives that one line too, where it wrote
three (`a Writer's held bytes at exit: IoError: ...`, its `kind:` and
a `help:` line); another Stream's Writer still writes the three. The
call still gets its `IoError`, `print` and `log.out` still lose the
line, and the program runs on to the end: handling the error does not
clear the status. So `prog | head -1` ends `prog` with 141 once `head` has gone,
and under `set -o pipefail` the whole pipeline fails, as it does for a
C program that SIGPIPE ends. Where only the reader's status matters,
read all of the output (`prog | sed -n 1p`) or check `PIPESTATUS`
rather than the pipeline's status. A shell test that checked `$?`
after a pipe into a closed reader, or a parent that ran such a child,
sees the new status. A nonzero status or an error that `main` returns
wins, and a socket's or a child's `p.stdin`'s broken pipe is that
Stream's alone (docs/reference.md, "Program shape", item 6).

Not loud: ☑️ whether a write fails is the doing of the reader or the
device at run time, a closed pipe or a full disk, which no program's
source names, and the status is what a shell or a parent sees after the
program ends (Nov 6).
