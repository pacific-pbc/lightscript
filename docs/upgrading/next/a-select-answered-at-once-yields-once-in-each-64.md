---
kind: behaviour
fix: none
pr: 22562
---

# Natively, a select answered at once yields once in each 64 channel operations, not every time

From bench/efficiency/select_fanin, where a producer feeding a select
loop parked and woke for each value.

1. What changed. A native `select` whose arm could go on at once let the
   worker's other tasks run every time, after it ran the arm's operation.
   Now it takes a channel turn, as a `send` or `receive` does
   (runtime/tasks.lsc, `taskChannelTurn`): one in each 64 operations on a
   worker yields, and the others go straight on. A Semaphore's acquire()
   and a Ticker's next() wait through the same select, so they change the
   same way. A select that waited, and one that found nothing ready and
   runs its `else:`, are as before.
2. What they see. A loop of selects that are always ready runs up to 64
   of them between yields, so a ready task on the same worker may wait up
   to two such budgets (128 selects) for its turn, where before it waited
   one or two. That task still runs within the budget, and at each
   preempting tick. Values, their order within a channel and the arms' fairness are
   as before. Programs whose producers feed a select run faster:
   select_fanin's producers no longer park once a value.
3. What to do. Nothing. A program must not rely on which task runs first
   when both are ready (docs/m7-tasks.md, Channels, 2.3).

## Behaviour change

Natively, a `select` answered at once yields once in each 64 channel
operations on a worker, as a `send` or `receive` does, not after every
select (next release). A loop of always-ready selects
still lets the worker's other tasks run within that budget and at each
preempting tick; a select with nothing ready that runs its `else:` still
yields every time.

Not loud: ☑️ which ready task runs first is scheduling, which no compile
error can see, and nothing a program computes changes (Nov 24, for the language team).
