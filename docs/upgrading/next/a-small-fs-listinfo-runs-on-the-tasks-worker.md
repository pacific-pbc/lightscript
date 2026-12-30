---
kind: behaviour
fix: none
pr: 37283
---

# A small `fs.listInfo` runs on the task's worker

From a follow-up to the `fs.list` change, after `fs.list`
(docs/upgrading/next/a-small-fs-list-runs-on-the-tasks-worker.md).

1. What changed. Natively, `fs.listInfo` of a small directory runs on
   the calling task's worker, with each entry's lstat, as a small
   `fs.list` already does, instead of handing off to the I/O threads and
   back. Small means what it means for `fs.list`: the first 4 KiB
   directory read leaves room for another entry and the second finds the
   end (about 117 names of 10 bytes). A bigger directory is handed on to
   an I/O thread after one or two reads, before any entry's lstat, and
   listed there whole (runtime/io.lsc, `listSmallCall`, `statsOf`). The
   earlier entry's sentence that `fs.listInfo` stays on the I/O threads
   no longer holds.
2. What they see. Speed. Nothing that compiled stops compiling, and the
   entries, their order, their info and the errors are the same. While a
   small listing runs on the worker, the other tasks that wait for that
   worker wait for it too: for up to about 157 lstats (names of up to 4 bytes; about 117 of
   10 bytes) on a local disk,
   microseconds, but on a stalled network file system as long as the
   stall, where an I/O thread held it before.
3. Who it hits. Every program that calls `fs.listInfo` on small folders;
   none is known to rely on which thread runs it.
4. What to do. Nothing.

## Behaviour change

Natively, `fs.listInfo` of a small directory runs on the calling task's
worker (next release; point 2 above), so on a stalled network file
system the other tasks that wait for that worker wait for the stall too.

Not loud: ☑️ which worker runs a call is the runtime's doing, and only
its timing under a stalled file system changes, which no compile error
can see, as for `fs.list` and `fs.info` (docs/upgrading/2026-11.md, item
29).
