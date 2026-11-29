---
kind: new
fix: none
pr: 18118
---

# `proc.sendSignal(h, name)` on a `proc.Handle` also sends SIGSTOP and SIGCONT

1. What is new (`lsc doc processes`, item 13): on a handle from
   `proc.attach`, `proc.sendSignal(h, "stop")` pauses the held process
   and `proc.sendSignal(h, "cont")` lets it go on, through its pidfd, so
   neither reaches a process that took its pid later. While it
   is stopped, "kill" ends it at once, and so do "hup", "int", "term",
   "usr1" and "usr2" when it neither catches, ignores nor blocks them; a
   signal it catches, and "quit", wait until "cont". A process being
   traced by a debugger still ends at once on "kill"; the others wait
   until its debugger, not "cont", resumes it. Linux only, as the
   handle's other sends.
2. What they see. Nothing that compiled changes: those names were a
   compile error, `proc.sendSignal` has no signal "stop" (or "cont").
3. Who it hits. No one.
