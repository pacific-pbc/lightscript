---
kind: new
fix: none
pr: 18067
---

# `proc.sendSignal(p, name)` also sends SIGQUIT, SIGUSR1, SIGUSR2, SIGSTOP and SIGCONT to a child

1. What is new (`lsc doc processes`): `proc.sendSignal(p, name)` takes
   "quit", "usr1", "usr2", "stop" and "cont" beside "hup" and "int", so
   `proc.sendSignal(p, "stop")` pauses the child `p` and
   `proc.sendSignal(p, "cont")` lets it go on, with no `kill -STOP` shelled
   out. Each goes as its number on the build's target (SIGUSR1,
   SIGUSR2, SIGSTOP and SIGCONT differ between Linux and macOS), only
   while the runtime has not reaped the child, as "hup" and "int" do: a
   reaped child gives `NotFoundError("not found")` and nothing is sent.
   "term" and "kill" still do not compile; `now p.kill()` and
   `now p.kill(force: true)` send them. While the child is stopped,
   `now p.kill(force: true)` ends it at once, and so do `now p.kill()`
   (SIGTERM) and "hup", "int", "usr1" and "usr2" when the child neither
   catches, ignores nor blocks them; a signal it catches, and "quit", wait
   until "cont". A child being traced by a debugger still ends at once on
   `now p.kill(force: true)`; the others wait until its debugger, not
   "cont", resumes it.
2. What they see. Nothing that compiled changes: those names were
   `proc.sendSignal` has no signal "…".
3. Who it hits. No one.
