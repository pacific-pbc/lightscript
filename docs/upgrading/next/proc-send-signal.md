---
kind: new
fix: none
pr: 5143
---

# `proc.sendSignal(p, name)` sends SIGHUP or SIGINT to a child, never to a reused pid

1. What is new (`lsc doc processes`): `proc.sendSignal(p, "hup")` sends
   SIGHUP to the child `p`, and `proc.sendSignal(p, "int")` SIGINT, as
   `null | IoError`. It sends only while the runtime has not reaped the
   child, checking and sending under the lock the reaper takes, so the
   signal never reaches a process that took the child's pid after its
   reap, as `/bin/kill -s HUP <pid>` after `p.tryWait()` can.
   A reaped child gives `NotFoundError("not found")` and nothing is
   sent; a narrowing of `proc` gives `SandboxError("permission
   denied")`; a kill(2) that fails gives the system's error. The name is a String literal: "term" and "kill" do not
   compile, with help that says `now p.kill()` and
   `now p.kill(force: true)`, which already send them. It needs `proc`
   and does not wait, natively and on node.
2. What they see. Nothing that compiled changes: `proc.sendSignal` was
   "unknown capability operation". A local or parameter named `proc`
   still hides the capability, so its own method of that name is still
   the one called.
3. Who it hits. No one.
