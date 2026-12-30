---
kind: behaviour
fix: none
pr: 25885
---

# Natively, a task woken from another worker while its own sleeps may run on the waker's worker

From bench/efficiency/select_fanin, where every value crossed threads:
main's select took a value, and the producer it served woke on its own
sleeping worker through a futex.

1. What changed. On Linux and macOS, when a task on one worker wakes a
   started task whose own worker sleeps, the woken task now takes the
   waker's worker as its own and runs next there, as a wake on the same
   worker always did. That happens for the wakes of a channel receive
   (the sender it served) and of a task's end (its joiner and its
   watcher), not for a send's, a close's, a Semaphore's or any other. A
   woken task whose own worker is running, or was just woken, or whose
   waker's worker already has other ready tasks queued, stays as before,
   and the root task (main) never moves; a program with one worker never
   moves a task. A task whose last run
   took more than 2 µs stays on its own worker, and a moved task whose
   run on its new worker takes more than 2 µs goes back to its old one
   if that one still sleeps, so two CPU-bound tasks coupled by a channel
   keep running in parallel. Bare
   metal is unchanged.
2. What they see. Producer and consumer pairs whose tasks run briefly
   between hand-offs settle on one worker once they are coupled:
   select_fanin on default workers takes about its one-worker time
   (28.2 ms against 58.5 ms before, on a benchmark host).
   bench/efficiency/pipeline_cpu, a CPU-heavy pair, keeps its time.
   Values, their order within a channel, the arms' fairness, spawn
   placement and the 1 ms and tick hand-offs are as before. A task that
   moves and gives back now and then shows as `wake moves=` and
   `give-backs=` under `LSC_SCHEDULER_LOG=1`.
3. What to do. Nothing. A program must not rely on which thread a task
   runs on. `LSC_WAKE_JOINS_WAKER=0` in a program's environment turns the
   change off for that program.

## Behaviour change

Natively, a task that a channel receive, a join or a watch wakes from
another worker while its own worker sleeps runs on the waker's worker,
unless its last run took more than 2 µs; one that then runs longer than
that goes back (next release). The root task never moves; bare
metal is unchanged; `LSC_WAKE_JOINS_WAKER=0` turns it off for a program.

Not loud: ☑️ which worker runs a task is scheduling, which no compile
error can see, and nothing a program computes changes (Nov 24).
