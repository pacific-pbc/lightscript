---
kind: behaviour
fix: none
pr: 25624
---

# On node, a signal that comes during a sleep is heard within 100 ms

From a follow-up (Nov 25 2026) for the language lead, found in CI triage.

1. What changed. On node, the scheduler blocks the thread for a `clock.sleepMs`. Node hands a SIGHUP, SIGINT, SIGTERM or SIGQUIT to the program's listeners only on a turn of its event loop. The scheduler used to go on from the wait at once, so a program whose sleep ended `main` exited 0 with the signal never heard. Now, while one of those signals has a listener, the scheduler cuts the wait into slices of at most 100 ms and goes on after each only once node's loop has polled, so the signal is heard within 100 ms of its coming, whether the sleep began in the program's first run or after a read or write had called back.
2. What they see.
   - A node program that holds a partial output line (scrub-on-write) and gets SIGTERM during a sleep now ends by the signal within 100 ms, its held line released first. Before, it ended only when the sleep did, and if that sleep ended `main`, it exited 0.
   - A program with `signals` and no task waiting in `signals.next()` has an event that came during its sleep queued before it goes on. A waiting `signals.next()` already kept the scheduler on node's loop, so it is unchanged.
   - Native is unchanged: it hears the signal at once. On node it is heard within 100 ms.
   - A node program that listens for a signal wakes 10 times a second while it sleeps. One that listens for none keeps a single wait.
3. Who it hits. Node programs with `signals`, or with held output, that get a signal while they sleep.
   On a host that put accessors on `Array.prototype`'s numeric slots after the program loaded, node can't run the turn, so the scheduler goes on at once there, as before.
4. What to do. Nothing in code.

## Behaviour change

On node, a signal that comes while the program blocks in `clock.sleepMs` reaches its listeners within 100 ms. Before, it waited for the sleep's end, and a sleep that ended `main` ended the program with status 0 and the signal unheard.

Not loud: ☑️ whether a signal comes during a sleep is a matter of timing at run time, which no compile error can see.
