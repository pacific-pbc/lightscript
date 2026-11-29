---
kind: behaviour
fix: none
pr: 7365
---

# A reading open, and a reading handle's close, run on the task's worker

From the lsc2 speed work (a cached `lsc run`'s hit, Nov 13).

1. What changed. Natively, an open that only reads (`fs.open`,
   `fs.openDir` and `d.open`, without `write: true` or `create: true`,
   and `d.openDir` on a handle that does not write), `d.infoAt`, and the
   close of a handle that does not write, run on the calling task's
   worker, as `fs.info` already does
   (docs/upgrading/next/n52-faster-small-calls-and-fs-listinfo-in-one.md,
   point 1.3), instead of handing off to the I/O threads and back. A
   write, a create, a read of a file's bytes, a sync, a lock and a writing
   handle's close stay on the I/O threads, and a close on the worker
   goes to an I/O thread too where another thread holds the lock table's
   guard, as across a slow close of a written file. On a CI host, one
   strace -c of a cached `lsc run` of the Claude hook, which opens and
   closes each of its 338 sources to check it can still be read, counted
   6,634 futex calls in all on main, and about 250 in the manifest check with this change
   (runtime/files.lsc, `workerCall`). A hit of
   `lsc run` also reads each folder its manifest lists through the
   folder held open (compiler/lsc2/run_manifest.lsc, `dirBlock`), not by
   paths resolved from the root again for each name.
2. What they see. Speed. Nothing that compiled stops compiling, and the
   results are the same. While such an open or close runs in place, the
   other tasks that wait for that worker wait for it too: microseconds on
   a local disk, but on a stalled network file system as long as the
   stall, where an I/O thread held it before.
3. Who it hits. Every program that opens files to read them runs its
   opens faster; none is known to rely on which thread runs them.
4. What to do. Nothing.

## Behaviour change

Natively, an open that only reads, `d.infoAt` and the close of a handle
that does not write run on the calling task's worker (next release;
point 2 above), so on a stalled network file system the other tasks that
wait for that worker wait for the stall too.

Not loud: ☑️ which worker runs a call is the runtime's doing, and only
its timing under a stalled file system changes, which no compile error
can see, as for `fs.info` (docs/upgrading/2026-11.md, item 29).
