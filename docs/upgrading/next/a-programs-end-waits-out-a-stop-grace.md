---
kind: behaviour
fix: none
pr: 11154
---

# A program's end waits out a `stop_grace_ms:` grace still running, then sends its SIGKILL

1. What changed (`lsc doc processes`, item 1.10.2). A child started with
   `proc.start(..., stop_grace_ms: n)` whose task was stopped gets
   SIGTERM, then SIGKILL `n` ms later if it still runs. Before, when
   `main` returned during that grace, the SIGKILL was never sent: a
   child that outlasted its SIGTERM ran on, with its group, after the
   program. Now the program's end waits until each such child has ended
   (with `group:`, `session:` or `pty:`, until its leader has exited and no live
   member of its group is seen, when the group gets its SIGKILL anyway)
   or its grace has run out, and then sends the SIGKILL to the child or
   to what is left of its group. A stop asked of a task just before the
   end, which no pass had made yet, is made then too, with or without a
   grace: the SIGKILL where the grace is 0 or left out, or the SIGTERM
   that starts the grace.
2. What they see. A program that cancels a task holding a graced child
   and returns now ends when that child does, at most the rest of its
   grace later, instead of at once; the child no longer outlives it. A
   child whose task was asked to stop just before the end, which no pass
   had stopped yet, now gets its SIGKILL (or, with a grace, its SIGTERM)
   at the end instead of running on. Programs with no stop pending and
   no grace running at their end are unchanged. In a program that holds
   `signals`, SIGHUP, SIGINT and SIGTERM stay the program's to handle
   during that wait and do not cut it short; a signal that still ends
   the program by its default action, such as SIGKILL or an uncaptured
   SIGQUIT, does.
3. What to do. Nothing, unless a program relied on a graced child
   outliving it: start that child with `detach: true` instead, which no
   stop reaches. To end sooner, give a shorter grace.

## Behaviour change

A program that ends while a `stop_grace_ms:` grace runs now waits for
that child, at most the rest of its grace, and then sends it, or its
group, the SIGKILL (next release). Before, it ended at once and never
sent the SIGKILL, so a child that ignored or outlasted SIGTERM outlived
the program (the release team's ask (a)). A child whose task was
asked to stop just before the end, which no pass had stopped yet, is now
stopped then too, with or without a grace.

Not loud: ☑️ whether a grace is still running, or a stop still unmade,
when `main` returns depends on the child's and the scheduler's timing at
run time, which no compile error can see, and the old outcome was a
leaked process the program had asked to stop, not a result a program
could use.
