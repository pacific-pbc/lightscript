---
kind: behaviour
fix: none
pr: 2118
---

# A stopped task kills what is left of an exited group child's group

From the runtime follow-up of a review
(a downstream tool's SIGTERM stops its tick and any aws call it is
making).

1. What changed. A child started with `group: true`, `session: true` or
   `pty:` that exits is no longer reaped at once. Its exit is seen without
   reaping it, so `p.wait()` and `p.tryWait()` give its status as
   before, but it stays a zombie until its `Process` is released, and
   its pid, which is its group's id, stays its own until then
   (runtime/processes.lsc, `reapLeader`). Two things follow:
   1. A task asked to stop now kills what is left of such a child's
      group after the child has exited, while its `Process` is held. A
      `proc.output(..., group: true)` call whose child had exited, and
      whose grandchild kept the pipes, as aws's `credential_process`
      did, used to leave the grandchild running when its task was
      stopped. Now the grandchild gets SIGKILL with the rest of the
      group, as it would have had the child still been running.
   2. `p.killGroup()` after the child has exited can no longer reach a
      group whose id another process took after the pid space wrapped.
2. What they see. `proc.alive(p.pid)`, `kill -0`, `ps` and `pgrep -g`
   find the exited child, as a zombie, until `p` is released (the end
   of the function that holds it, or the `proc.output` call). A loop
   that polls `proc.alive(p.pid)` while it holds `p` runs until it
   gives `p` up, and a check that the group is empty after `p.wait()`
   finds the child itself still in it: a camera runner's check,
   `pgrep -g` after the kill, did, until it left the child's own pid
   out. A child started without `group:`, `session:` or `pty:`, or
   with `detach:`, is reaped as it exits, as before.
3. What to do. To watch a child, wait for it (`p.wait()` or
   `p.tryWait()`), as docs/reference.md says. To check that nothing
   is left in its group once `p.wait()` has given its status, leave the
   child's own pid, the group's id, out of what `pgrep -g` or `ps`
   lists. A program
   that keeps many exited `group:` children's `Process` values keeps as
   many zombies: let each go once it is done with it.

## Behaviour change

A child started with `group:`, `session:` or `pty:` stays a zombie from
its exit until its `Process` is released (next release). A
task asked to stop now kills what is left of its group after it has exited,
so a grandchild that kept a `proc.output(..., group: true)` call's pipes
dies with the stop, and `p.killGroup()` never signals a group whose id
another process took. `proc.alive(p.pid)` reads `true` for the exited
child until `p` is released; `p.wait()` and `p.tryWait()` give its
status as it exits, as before.

Not loud: ☑️ when the runtime reaps a child, and which processes a stop
kills, are run-time events that no compile error can reach; the change
is a fix that makes a stop do what docs/m7-tasks.md item 7 promised, at
the cost of a zombie that lives no longer than its `Process`.
