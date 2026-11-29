# M14: fast task handoffs

steady moves about 7 MiB/s each way. A profile of its proxy shows the time
in condition-variable waits (8,359 samples) and mutex waits (1,171), with
330 samples in steady's own code. A channel ping-pong between two tasks
takes 12.5 s for 100,000 round trips: about 62 µs per handoff, most of it
waking a sleeping worker thread through a condition variable.

## Goal

1. 100,000 round trips between two tasks over two channels of capacity 1
   take under 2 s on the CI machines (tests/m14.rs). Today: 12.5 s.
2. No regression elsewhere: the idle-CPU limit (tests/m7_review.rs),
   deadlock detection, services, the stack budget, and every other test.

## Design (suggested; the goal and the tests decide)

1. A "run next" slot per worker, as in Go's scheduler: when a task wakes
   another and then blocks or yields, the woken task runs next on the same
   worker, without a cross-thread wake-up.
2. A worker that runs out of work spins briefly (bounded, for example
   a few microseconds, with a pause instruction) before it parks on its
   condition variable, so a task woken by another thread a moment later
   is picked up without a sleep and wake.
3. Wake a parked worker only when there is work no running worker will
   pick up soon.
4. The global scheduler lock is held for as little as possible; per-worker
   queues where it helps.

## Tests

1. tests/m14.rs: the ping-pong program above, 100,000 round trips, under
   2 s; and a fan-out of 8 producers to 1 consumer, 800,000 messages,
   under 4 s.
