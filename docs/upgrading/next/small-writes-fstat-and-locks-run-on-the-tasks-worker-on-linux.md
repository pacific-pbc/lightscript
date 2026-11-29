---
kind: behaviour
fix: none
pr: 27463
---

# Small writes, fstat and locks that never wait run on the task's worker on Linux

From the sqlite library's commits-per-second work (the language team, Nov 26), after the earlier change to reads.

1. What changed. Natively on Linux, a `FileHandle.writeAt` of 64 KiB or
   less is a plain `pwrite` on the calling task's worker; `size`,
   `linked` and `info` (fstat) run there too, and so do `lock` and
   `unlock` (F_SETLK, which never waits) and `flock` and `unflock` (always
   LOCK_NB). Before, each handed off to an I/O thread and back, about
   20 µs. A lock or unlock that finds another thread in the lock table, or
   whose change of the file's count could close a descriptor held back for
   the locks, still takes an I/O thread, as does every larger write and every
   `sync` (runtime/files.lsc, `writeChunk`, `statusOn`, `setLock`).
   macOS keeps the hand-off.
2. What they see. Speed. Nothing that compiled stops compiling, and the
   results are the same. A buffered write can stall on the kernel's
   dirty-page throttling; while one does, the other tasks on that worker
   wait for it. A task writing in a loop still lets them run between
   writes.
3. Who it hits. Programs that write files in small pieces or lock them
   through a handle, such as lib/sqlite_disk.
4. What to do. Nothing. `LSC_IO_DIRECT_WRITE=off` keeps writes on the I/O
   threads (any other value but `on` writes one line on standard error,
   `lsc: LSC_IO_DIRECT_WRITE is not on or off; small writes stay direct`); `LSC_IO_DIRECT=off` keeps every call there.
   `LSC_IO_DIRECT_LOG=1` (only `1`) writes one line on standard error at
   exit, in a program that used a FileHandle,
   `lsc: io direct slow-writes=<n> slowest-us=<µs>`: the writes on the
   worker that took over 1 ms, and the slowest.

## Behaviour change

Natively on Linux, a small `writeAt`, an fstat and a lock that never
waits run on the calling task's worker (next release; point 1 above).

Not loud: ☑️ which thread runs a call is the runtime's doing, the results
are the same, and no compile error can see it, as for the small `readAt`
(docs/upgrading/next/a-small-readat-runs-on-the-tasks-worker-on-linux.md).
