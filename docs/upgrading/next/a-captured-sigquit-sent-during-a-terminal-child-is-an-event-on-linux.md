---
kind: behaviour
fix: none
pr: 9120
---

# A captured SIGQUIT sent during a `terminal:` child is a `signals` event on Linux; `signals.capture("int")` asks for SIGINT's

1. What changed. Natively on Linux, while a `proc.start(..., terminal:
   true)` child lives, a program that has run `signals.capture("quit")`
   (and not `signals.stop()`) now gets `"quit"` from `signals.next()` for
   a SIGQUIT that a process sends it, such as `kill -QUIT <pid>`. Until
   now it was ignored until the child's reap. New, and asked for:
   `signals.capture("int")` does the same for SIGINT, which a program
   that never calls it still ignores while the child lives, as before and
   as system(3) does. The terminal's own Ctrl-C and Ctrl-\ are still the
   child's alone and give no event: the runtime tells them apart by the
   siginfo's `si_code` (`SI_KERNEL` for the terminal's). macOS can't tell
   them apart, so nothing changes there; nor without `signals`, nor on
   node, where `signals.capture("int")` does nothing.
2. Who it hits. Only a program that captured SIGQUIT and runs a
   `terminal:` child; none in this repository does. A wrapper such as
   a payment tool that must pass a supervisor's SIGINT on to its interactive
   child calls `signals.capture("int")` and then passes
   the `"int"` event on with `proc.sendSignal(p, "int")`. A `kill` of the
   program's whole process group reaches the child directly and the
   program as an event, so passing that one on may give the child a
   second signal.
3. What to do. A program that captures SIGQUIT and runs a `terminal:`
   child: handle a `"quit"` that comes while the child lives, by passing
   it on or ignoring it.

## Behaviour change

Natively on Linux, a SIGQUIT a process sends to a program that has run
`signals.capture("quit")` while a `terminal:` child lives is the event
`"quit"` (next release; point 1 above). It used to be ignored until the
child's reap. The terminal's Ctrl-\ still gives no event, and SIGINT
changes only for a program that calls the new `signals.capture("int")`.

Not loud: ☑️ whether a signal arrives, and who sent it, is the doing of
another process at run time, which no program's source names; the
change is part of the bug fix for that wrapper, and no program in the
repository captures SIGQUIT (Nov 16 2026).
