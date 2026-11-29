---
kind: behaviour
fix: none
pr: 27245
---

# A small `readAt` runs on the task's worker on Linux

From the SQLite library's commits/s.

1. What changed. Natively on Linux, a `FileHandle.readAt` of 64 KiB or
   less runs on the calling task's worker as `preadv2` with RWF_NOWAIT,
   instead of handing off to an I/O thread and back. Where the data is
   not in the page cache, the call gives EAGAIN and that one read takes
   an I/O thread as before, so a read that would wait on the disk never
   holds a worker. Where the kernel or the file system refuses the call
   or the flag (EOPNOTSUPP, ENOSYS, or EPERM or EINVAL from a seccomp
   filter), the handle remembers it and reads on an I/O thread from then
   on. Writes, larger reads, syncs, locks and every other handle call
   stay where they were. On a CI host a cached 4 KiB `readAt` took about
   0.37 µs, where the hand-off made it about 21 µs
   (bench/efficiency/read_at; runtime/files.lsc, `readChunk`). macOS keeps
   the hand-off: it has no RWF_NOWAIT.
   This supersedes, for `readAt`, the sentence "a read of a file's bytes
   ... stay on the I/O threads" of
   docs/upgrading/next/a-reading-open-and-its-close-run-on-the-tasks-worker.md,
   point 1.
2. What they see. Speed. Nothing that compiled stops compiling, and the
   bytes read are the same. A task reading in a loop still lets the other
   tasks on its worker run, as before: the program yields before each
   waited call that does I/O, and the read gives way after it when
   another task waits.
3. Who it hits. Programs that read files in small pieces through a
   handle, such as lib/sqlite_disk: SQLite's shared commits/s rose 14 to
   17%.
4. What to do. Nothing. `LSC_IO_DIRECT=off` in a program's environment
   keeps every call on the I/O threads; any other value but `on` writes
   one line on standard error, `lsc: LSC_IO_DIRECT is not on or off;
   direct calls stay on`, and leaves it on.

## Behaviour change

Natively on Linux, a `readAt` of 64 KiB or less of cached data runs on
the calling task's worker (next release; point 1 above), and a program
whose environment sets `LSC_IO_DIRECT` to a value other than `on` or
`off` gets one line on standard error.

Not loud: ☑️ which thread runs a read is the runtime's doing, the bytes
are the same, and no compile error can see it, as for the reading open
(docs/upgrading/next/a-reading-open-and-its-close-run-on-the-tasks-worker.md).
