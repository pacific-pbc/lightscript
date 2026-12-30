---
kind: behaviour
fix: none
pr: 39793
---

# On macOS, `p.identity` and `proc.attach` by pid or by child work, by a kqueue exit watch

1. What changed. On Apple Silicon macOS:
   1. `p.identity` of a child `Process` is
      `macos:<kern.bootsessionuuid>:<p_uniqueid>:<start s.µs>`, where it
      was null: the boot session's UUID as sysctl gives it, the decimal
      unique id that proc_pidinfo's PROC_PIDUNIQIDENTIFIERINFO reads, a
      number the kernel gives each new process once per boot and keeps
      across `exec`, and the start time the kern.proc sysctl gives, in
      seconds and six digits of microseconds, set once at fork. `proc.start` reads it before the reaper can see the child
      exit, so a child that exits at once still has it, and it is kept
      after `p.wait()`. A read that fails leaves it null, which still
      means unknown, never "ended" or "no child".
   2. `proc.attach(pid, identity: i)` and `proc.attach(p)` give a
      `proc.Handle`, where they were `UnsupportedError`. The handle is a
      kqueue holding an EVFILT_PROC NOTE_EXIT watch, so `h.wait` gives
      `null` when that exact process exits and never for a later one at
      its pid. A string `i` holds only the process it names; another
      process at the pid is `NotFoundError`, as on Linux.
   3. Where macOS differs from Linux: a process that has exited and is
      not reaped is `NotFoundError` for `proc.attach(pid, identity: i)`
      and for each read through a handle (macOS refuses an exit watch
      on any zombie); `proc.attach(p)` of an own child that has
      exited and is not reaped is an ended handle; a pid that names a
      new process at each of 16 tries is `OtherIoError`.
   4. Still `UnsupportedError` on macOS: `proc.attach(s)` (its message
      now says macOS gives no handle that pins the peer) and
      `proc.sendSignal(h, name)`.
2. What they see. Code that compiled before compiles unchanged. A macOS
   run that took `UnsupportedError` from `proc.attach(pid, ...)` or
   `proc.attach(p)`, or null from `p.identity`, now gets a handle or a
   string.
3. Who it hits. A macOS program that treated that `UnsupportedError`
   or null as "not on this system" and took another route; it now takes
   the attach route. Linux and node are unchanged.

## Behaviour change

On macOS, `p.identity` is
`macos:<kern.bootsessionuuid>:<p_uniqueid>:<start s.µs>` where it was null, and `proc.attach(pid, identity: i)` and
`proc.attach(p)` give a kqueue-held `proc.Handle` where they were
`UnsupportedError`; `proc.attach(s)` and a held process's
`proc.sendSignal` stay `UnsupportedError`.

Not loud: ☑️ the change is in what a macOS run answers, not in any type
or name: `UnsupportedError` and null were already in the result types,
so no compile error can tell a program that relied on them (the
language team, Dec 6).
