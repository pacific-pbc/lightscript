---
kind: behaviour
fix: none
pr: 34656
---

# A cancelled task's children hold no descriptor once `cancel()` returns

Counts of `/proc/self/fd` taken straight
after a cancel saw one descriptor too many for each cancelled child.

1. What changed. On Linux 5.3 and later, each running child has an exit
   watch, a pidfd, so the runtime reaps it as it ends. That descriptor
   used to close only at the reap, on the readiness thread, after the
   stop's kill had landed: up to about 3 ms after `h.cancel()` returned
   (measured: 57–79% of cancels exact at once, the rest within 3 ms). It
   now closes when the child's `Process` is released, if the child has
   ended or its task is stopping. A cancelled task releases its children's
   Processes as it unwinds, so their descriptors are closed when
   `cancel()` returns. The child is then reaped by its own pid on the
   readiness thread's 10 ms pass, for the few passes until the kill lands,
   or its `stop_grace_ms:` grace runs out (runtime/processes.lsc,
   `releaseWatch`). A released child that runs on, and one whose task is
   not stopping, keeps its watch until its reap, as before.
2. What they see. A count of `/proc/self/fd` or `/dev/fd` right after
   `cancel()` is back where it was before the task started its child,
   with `group:` or without, with pipes or files. A program that only
   waits, kills or releases children sees nothing new, except that a
   child released after it ended, such as a waited `group:` leader, has
   its descriptor closed at the release, not on the next pass.
3. Who it hits. Tests that count descriptors after a cancel, such as one
   that polls for up to 2 s for the count to settle. That poll now ends on
   its first read; it can stay, or go.
4. What to do. Nothing. A settle loop like that may be removed.

## Behaviour change

A cancelled task's children hold no descriptor of this program once
`cancel()` returns, where up to about 3 ms passed before. To find code that
relied on the old delay, look for a descriptor count or a `/proc/self/fd`
listing straight after `cancel()`; none relies on it in the other direction.

Not loud: ☑️ a count that was briefly too high is now
exact; nothing that compiled stops compiling, and nothing waits longer.
