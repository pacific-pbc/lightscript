---
kind: behaviour
fix: none
pr: 30779
---

# A `readAt` of pages found cached is a plain `pread64` on Linux

From read_at's gap to Rust (the language team, Nov 27).

1. What changed. Natively on Linux, a small `FileHandle.readAt` whose
   every 4 KiB page an earlier read on the same handle found in the page
   cache (`preadv2` with RWF_NOWAIT, on the task's worker) is a plain
   `pread64`, still on the worker. That costs about 185 ns less a read in
   the kernel. The handle keeps a map of those pages for the file's first
   64 MiB. A read of a page no earlier read found cached, a read past
   64 MiB, and the read after each 64 plain reads probe with RWF_NOWAIT as
   before; a probe's EAGAIN clears the map, and that read takes an I/O
   thread. So a plain read only ever reads a page found cached on that
   handle: one the system dropped since then waits on the disk on the
   worker once, and that read caches it again. On an aws-bench host a
   cached 4 KiB `readAt` went from about 1.12 µs to 0.97 µs, and a
   100-byte one from about 0.98 µs to 0.83 µs
   (bench/efficiency/read_at; runtime/files.lsc, `plainAfterProbe`).
   Random reads of a file not cached, or only half cached, took the same
   time within noise. macOS is unchanged.
2. What they see. Speed. The bytes read are the same, and nothing that
   compiled stops compiling.
3. Who it hits. Programs that read cached files in small pieces through a
   handle, such as lib/sqlite_disk.
4. What to do. Nothing. `LSC_IO_PLAIN_READ=off` in a program's environment
   makes every read probe again, as before; any other value but `on`
   writes one line on standard error, `lsc: LSC_IO_PLAIN_READ is not on or
   off; plain reads stay on`, and leaves it on. `LSC_IO_DIRECT=off` still
   keeps every call on the I/O threads. `LSC_IO_DIRECT_LOG=1`'s line at
   exit gains `slow-plain-reads=<n> slowest-plain-us=<µs>
   plain-drops=<n> timed-plain-reads=<n>`. With the line asked for, one
   plain read in 16 is timed, by the vDSO's clock (about 40 ns a timed
   read), so `slow-plain-reads` counts the timed plain reads over 1 ms,
   which is where one waited on the disk;
   `plain-drops` counts the probes that found a page the map held dropped
   again before any plain read reached it, which clears the map; and
   `timed-plain-reads` counts the plain reads timed.

## Behaviour change

Natively on Linux, a small `readAt` of pages an earlier read on the handle
found cached is a plain `pread64` on the task's worker (next release;
point 1 above), `LSC_IO_DIRECT_LOG=1`'s exit line has three more counts,
and
a program whose environment sets `LSC_IO_PLAIN_READ` to a value other than
`on` or `off` gets one line on standard error.

Not loud: ☑️ which system call reads the bytes is the runtime's doing,
the bytes are the same, and no compile error can see it, as for the
direct read (docs/upgrading/next/a-small-readat-runs-on-the-tasks-worker-on-linux.md).
