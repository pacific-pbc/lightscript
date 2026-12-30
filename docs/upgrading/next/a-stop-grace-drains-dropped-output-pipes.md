---
kind: behaviour
fix: none
pr: 41236
---

# Cancelling a task keeps a `stop_grace_ms:` child's dropped output pipes drained through the grace

1. What changed (`lsc doc processes`, item 1.10). When a task that
   started a child with `proc.start(..., stop_grace_ms: n)` (`n > 0`) is
   cancelled, the child (or its process group with `group: true`) gets
   SIGTERM and `n` ms of grace before SIGKILL. Before, dropping the
   task's `Process` and pipe `Stream`s closed the parent's read ends of
   `stdout`, `stderr`, `pty`, and child-to-parent `pipes:` entries at
   once, so a child that wrote during its grace (or `/bin/sh` under
   `group: true` writing `"Terminated\n"` to `stderr` after its
   foreground child died) hit `EPIPE` / `SIGPIPE` before its SIGTERM
   handler could finish. Now, when cancellation drops the last reference
   to a child-to-parent pipe or pty `Stream` while the child is stopping
   within its `stop_grace_ms:` grace, the runtime keeps that descriptor
   open and discards what the child writes until EOF, child exit, or the
   grace's end.
2. What they see. Children started with `stop_grace_ms: > 0` that write
   to `stdout`, `stderr`, `pty`, or child-to-parent `pipes:` during
   their SIGTERM cleanup now finish cleanly instead of dying by SIGPIPE
   or staying blocked on a full pipe (the runtime reads up to 64 KiB
   from each such pipe on every 10 ms pass). `stdin` still closes on
   drop, explicit
   `s.close()` still closes immediately, another task that still holds
   the `Process` or `Stream` keeps reading as before, and
   `stop_grace_ms: 0` (the default) is unchanged.
3. What to do. Nothing. Give `stdout:` or `stderr:` file paths if you
   want to keep what the child writes after cancellation.

## Behaviour change

When task cancellation releases the last reference to a child-to-parent
pipe or pty `Stream` of a child with `stop_grace_ms: > 0`, the runtime
now keeps that descriptor open and drains it until EOF, child exit, or
the grace's end instead of closing it and delivering `SIGPIPE` / `EPIPE`
during the grace (next release).

Not loud: ☑️ whether a child writes to a pipe after its task is
cancelled and drops the last `Stream` reference is runtime behaviour
that no compile error can catch, and the previous outcome broke SIGTERM
cleanup with `SIGPIPE`.
