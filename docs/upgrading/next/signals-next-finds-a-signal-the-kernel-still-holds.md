---
kind: behaviour
fix: none
pr: 15192
---

# `signals.next` finds a signal sent before it, so `signals.next(timeout_ms: 0)` right after one is sent sees it, natively on Linux

1. What changed. Natively on Linux, `signals.next()`, with or without
   `timeout_ms:`, now also takes each event signal the kernel still holds
   for the program. Before, it read only what the runtime's delivery
   thread had already handled. Every other thread blocks the event
   signals, so a signal sent to the program waited in the kernel until
   that thread ran, and on a loaded host a zero-wait `next` could miss a
   signal sent just before it. The order: events the delivery thread
   already took come first, in the order it took them, then the kernel's,
   lowest number first (SIGHUP, SIGINT, SIGQUIT, SIGTERM). Only a signal
   that would have become an event is taken
   (docs/m13-signals.md, item 4.1). macOS, node and programs without
   `signals` are unchanged.
2. What they see. A `signals.next(timeout_ms: 0)` right after a signal
   was sent gives its name, where it could give "timed out" and leave the
   event for the next call. A CI host picker's carry check, which let a SIGINT
   through on a loaded CI host, now stops the run.
3. Who it hits. A program that polls with `signals.next(timeout_ms: 0)`
   (or a short timeout) and counted on finding a just-sent signal only on
   a later call. None in this repository does.
4. What to do. Nothing.

## Behaviour change

Natively on Linux, `signals.next()` also takes a signal the kernel still
holds for the program, so a zero-wait `next` right after a signal is sent
finds it (next release; point 1 above). It used to find only what the
runtime's delivery thread had already handled, and could miss one on a
loaded host.

Not loud: ☑️ when a signal reaches the program is a matter of timing at
run time, which no program's source names. The change fixes a race that
let a CI host picker's carry check miss a SIGINT (Nov 21 2026),
asked for in the runtime by the CI speed lead with the project lead's
yes.
