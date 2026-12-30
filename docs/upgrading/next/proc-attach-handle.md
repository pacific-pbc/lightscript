---
kind: new
fix: none
pr: 10453
---

# `proc.attach(pid, identity:)` holds a process by its identity, and `proc.sendSignal(h, name)` signals it through that hold

1. What is new (`lsc doc processes`; a design
   decision, part A):
   `h <= proc.attach(pid, identity: i)` holds the process `pid` on Linux
   through a pidfd and gives a `proc.Handle` with `h.pid` and
   `h.identity`, the text `linux:<boot id>:<pidfs inode>`, which names
   that one process for as long as the machine runs: a PID that is reused
   gets another identity. With `identity: null` it takes whatever runs at
   `pid` now; with a string it gives `NotFoundError` ("pid N is another
   process now") when that process has ended and another took its PID. A
   pid outside 1 to 2147483647 or an identity of the wrong form is
   `InvalidError`; no process at `pid` is `NotFoundError`. It needs
   `proc.read`. `proc.attach(p)` holds this program's own child `p`
   under the reaper's lock, so it is always that child, and needs no
   capability. `proc.info(h)`, `proc.args(h)`, `proc.cwd(h)` and
   `proc.files(h)` read the held process and give `NotFoundError` once it
   has been reaped, never another process's facts. `proc.sendSignal(h, name)`
   sends `hup`, `int`, `quit`, `term`, `kill`, `usr1` or `usr2` (a string
   literal) through the pidfd, so it can never reach a process that took
   the PID later; it needs the new capability `proc.signal`, which `proc`
   holds and `proc.read` does not, so a reaper can hold `proc.read` and
   `proc.signal` and start nothing. `h.wait(timeout_ms: t)`
   gives `null` once the process has ended (it reaps nothing) or
   `TimedOutError`; `now h.close()` lets the hold go. `proc.attach(p)` of a
   child that `p.wait()` already reaped is `NotFoundError` ("the child
   has been reaped"). `proc.signal.user(name)` signals only that user's
   processes, and `proc.only(path)` signals none (`SandboxError`). When
   this program's /proc belongs to another PID namespace than its own,
   attach is `UnsupportedError`, which names the cause. Under `lsc run
   --unstable-os-sandbox` on Linux, with Landlock active and no file
   system grant permitting the /proc reads attach needs, attach fails
   closed with `PermissionError`; `fs.read` can permit attachment (a process outside the sandbox that a /proc mounted with hidepid hides from it is still `NotFoundError`, as for `proc.info`).
   Without `proc`, Landlock ABI 6 or later keeps the signal scope even
   when `proc.signal` is granted. A /proc file of the program's own that
   is missing is an `OtherIoError` that says so, never `NotFoundError`.
   On macOS, `proc.sendSignal(h, "term")` returns `UnsupportedError` for
   now; `proc.attach(pid, identity: i)` and `proc.attach(p)` hold a
   kqueue exit watch there (docs/upgrading/next/macos-process-identity.md).
   On `--target node` each is a compile error: node has no pidfd.
2. What they see. Nothing that compiled changes: `proc.attach`,
   `proc.Handle` and `proc.signal` were unknown names, and
   `proc.sendSignal` of a `Process` keeps its checks and its `proc`
   capability.
3. Who it hits. No one: the repository and a large downstream project have no `proc`
   name of these, and no capability named `proc.signal`.
