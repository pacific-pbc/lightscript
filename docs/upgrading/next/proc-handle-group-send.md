---
kind: new
fix: none
pr: 18182
---

# `proc.sendSignal(h, name, group: true)` signals the process group a handle's process leads

1. What is new (`lsc doc processes`, item 13.4):
   `proc.sendSignal(h, "term", group: true)` sends the signal to the
   whole process group that the `proc.attach` handle `h`'s process
   leads, through its pidfd. A group whose id was taken by another
   group after this one ended never gets it, and the group's members
   still get it after the leader has been reaped. A handle on a process
   that does not lead its group is `InvalidError`; a narrowed
   `proc.signal.user(name)` is `SandboxError`. Linux only.
2. What they see. Nothing that compiled changes: a third argument to
   `proc.sendSignal` was a compile error.
3. Who it hits. No one. A program that shells out to `kill -SIG -<pgid>`
   after a process-table check can attach to the leader first, check it
   through the handle (`proc.args(h)`), then send with `group: true`.
   docs/reference.md item 13.7 still holds: rely on signalling through
   `proc.attach` once the group-send change's run is green.
