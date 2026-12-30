---
kind: behaviour
fix: none
pr: 37130
---

# A small `fs.list` or `fs.listRaw` runs on the task's worker

From goal 6's testrunner_affected row (a walk that lists every folder of
a tree).

1. What changed. Natively, `fs.list` and `fs.listRaw` of a small
   directory run on the calling task's worker, as `fs.info` already does
   (docs/upgrading/next/n52-faster-small-calls-and-fs-listinfo-in-one.md,
   point 1.3, whose sentence that `fs.list` stays on the I/O threads this
   entry supersedes), instead of handing off to the I/O threads and back.
   Small means the first 4 KiB directory read leaves room for another
   entry and the second finds the end: about 117 names of 10 bytes, 16 of
   200 bytes. A bigger directory is handed on to an I/O thread after one
   or two reads and read there whole, so the worker never holds more than
   two such reads. A DirHandle's `list` stays on the I/O threads; a small
   `fs.listInfo` later moved to the worker too
   (docs/upgrading/next/a-small-fs-listinfo-runs-on-the-tasks-worker.md).
   On a benchmark host, testrunner_affected took 3.1% less time (269.9 to
   261.4 ms; futex calls for three rounds 5,085 to 688), and read_files,
   which lists a 1,000-name folder 20 times a round, ran 0.4% to 0.85%
   slower, from the one extra read on the worker (runtime/io.lsc,
   `listSmallCall`).
2. What they see. Speed. Nothing that compiled stops compiling, and the
   names, their order and the errors are the same. While a small listing
   runs on the worker, the other tasks that wait for that worker wait for
   it too: microseconds on a local disk, but on a stalled network file
   system as long as the stall, where an I/O thread held it before.
3. Who it hits. Every program that lists small folders lists them
   faster; none is known to rely on which thread runs them.
4. What to do. Nothing.

## Behaviour change

Natively, `fs.list` and `fs.listRaw` of a small directory run on the
calling task's worker (next release; point 2 above), so on a stalled
network file system the other tasks that wait for that worker wait for
the stall too.

Not loud: ☑️ which worker runs a call is the runtime's doing, and only
its timing under a stalled file system changes, which no compile error
can see, as for `fs.info` (docs/upgrading/2026-11.md, item 29).
