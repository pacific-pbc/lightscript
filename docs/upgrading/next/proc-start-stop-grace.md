---
kind: new
fix: none
pr: 10053
---

# `stop_grace_ms:` on `proc.start` and `proc.output`: SIGTERM before SIGKILL

1. What is new (`lsc doc processes`, items 1.10 and 3.7):
   `proc.start(path, args: [...], stop_grace_ms: 5000)` gives the child
   5 s to end cleanly when the task that started it stops while it runs:
   it gets SIGTERM (its group with `group:`), then SIGKILL if it still
   runs once the grace has passed, never after the runtime reaped it.
   `proc.output(..., stop_grace_ms: n)` makes its own timeout and
   too-much-output kills the same way. `n` is 0 to 600000; a literal
   outside does not compile, and a value outside gives an `InvalidError`.
   A positive grace with `contain: true` returns `UnsupportedError`; zero
   remains supported. After `p.killGroup()`, or `p.kill()` on a child
   that leads no group, cancellation sends no additional SIGTERM. It
   uses the first TERM's deadline while the clock remains available; an
   unknown TERM timestamp or a later failed clock read causes prompt
   escalation. Once a stop has begun its grace, from its own SIGTERM or
   from an earlier `p.kill()` or `p.killGroup()`, a `p.kill()` or
   `p.killGroup()` without `force: true` sends nothing more; with
   `force: true` it still sends SIGKILL. On
   `--target node` it is a compile error unless it is the literal `0`.
2. What they see. The grace is opt-in. Existing calls whose nonempty
   input feeder starts after its deadline now stop the child instead of
   potentially waiting indefinitely
   (docs/upgrading/next/proc-output-expired-feeder-stops.md).
3. Who it hits. Existing proc.output callers with nonempty input can be
   affected.
