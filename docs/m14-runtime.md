# M14 runtime: fast task handoffs

The scheduler keeps task handoffs local and wakes only workers that can use
the new work. M14 left channel operations, their yield points, and their
locks unchanged (a later change altered when `send` and `receive` yield:
docs/m7-tasks.md, Channels, item 2). The maintained source is `runtime/tasks.lsc`, which lsc compiles
for each target (docs/m7-runtime.md). It replaced `src/runtime-tasks.c` and
the platform modules that `lsc run tools/generate-runtime.lsc task` generated
from it: the hosted ones on Oct 12 2026 (plan item 5.7), and the bare-metal
one on Oct 13 2026 (plan item 5.8.1).

## Task selection and parallel progress

Each CPU worker has one run-next slot beside its FIFO. A new task occupies
the spawning worker's slot. A wake from that same worker can also occupy it.
Replacing the slot moves its previous task into the appropriate FIFO:
the shared FIFO for an unstarted task, or its owning worker's FIFO otherwise.
Yields append to the FIFO, so the task that caused a wake does not replace
the task it just woke.

At most eight consecutive selections use the slot before the worker checks
the FIFOs. FIFO selections alternate local and shared priority. Thus a chain
of local handoffs cannot indefinitely defer an older local or shared task.
If both FIFOs are empty, the slot still runs immediately.

A child must also progress when its parent never yields and another CPU is
idle. The supervisor gives retained unstarted tasks a one-millisecond grace
period. Afterward, it moves them into the shared FIFO and signals idle workers.
A spawn that joins an existing grace period can receive less than one millisecond.
Unrelated notifications do not extend the deadline. This hand-off moves only
tasks that never ran. Since the started-tasks-move change, a started
task can move too, at the 10 ms preemption tick: a worker whose task ran a
whole tick gives the tasks that wait for it alone to the shared FIFO, at most
as many as idle workers can take: those that sleep, are on their way or may
start, less the tasks the shared FIFO already holds (`shareWaiting`). That room
is split among the busy workers whose tasks wait (each one the tick's walk
reaches takes what is left divided among those not reached yet, rounded up),
and the walk starts one worker further on each time (`preemptTick`), so a
ready task reaches an idle worker within about a tick while its worker's share
of the idle workers outnumbers the tasks ahead of it, and otherwise as fast as
idle workers take them. lsc2 reads
each thread-local's address at its use, so a saved stack holds none.
`LSC_SHARE_STARTED=0` turns it off. Bare metal keeps its own rules.

The deadline uses a monotonic clock. Darwin uses a relative condition wait;
Linux configures the supervisor condition to use `CLOCK_MONOTONIC` and waits
until an absolute deadline. If no unstarted slot tasks remain, the supervisor
returns to an ordinary condition wait. An already armed timeout can expire
once after its task starts. CPU workers never spin or poll for work.

## Wakeups and exclusive execution

All queues, slots, worker sleep flags, and scheduler counts remain protected
by the same scheduler mutex. A worker checks its queues and sets its sleep
flag before its condition wait releases that mutex: `pthread_cond_wait` on
macOS, atomically; on Linux, runtime/heap.lsc's futex wait, which sleeps only
if no signal came after the release. An enqueue holds the same mutex and
signals the exact owning worker if it is asleep. There is no gap between the
empty check and registration of the sleep.

Unstarted shared work signals one idle worker. The signal clears that worker's
sleep flag under the mutex, so subsequent enqueues can select other sleepers.
Each awakened worker checks its predicates again, including after spurious
wakes. Each ready task occupies exactly one queue or slot, and dequeue binds an
unstarted task to its worker before releasing the mutex. A started task goes
back to its own worker after I/O or signal delivery, and changes workers at
the tick's hand-off above, at a give-back (below), or as a task on another
worker wakes it while its
own worker sleeps, by a channel receive that served it or by the end of a task
it joins or watches: it then takes the waker's worker as its own and goes into
its next slot, under the same mutex as the sleep flag it read, so its own
worker cannot wake and find it too
(the spawn placement design).
Only a task whose last run took R (2 µs) or less moves this way: one with
work of its own to split with the waker stays. Nor does a task move onto a
waker whose worker already has ready tasks queued (its next slot aside), or
in a program with one worker. Its runs are
timed, at each switch in and out, only from the first wake that would have
moved it, which keeps it in place. A moved task whose run on its new worker
then takes longer than R goes back to its old worker at that switch-out, if
that worker still sleeps (the give-back): still ready, it is queued there
and wakes it; parked, it only wakes there later. A task given back does not
move again until 8 of its runs in a row take R or less, and a moved task
keeps its mark until it is given back or ends, so one that runs short for a
while and then turns long still goes back. The root task
never moves this way, and `LSC_WAKE_JOINS_WAKER=0` turns it off for one
program.

The I/O pool has its own condition. An I/O enqueue signals one I/O worker;
ordinary channel handoffs no longer wake that pool or the supervisor. Shutdown
wakes every sleeping CPU worker and all I/O workers. Workers unregister their
condition under the mutex before destroying it on their fixed system stack.

Channel, service, and join waits retain the notification-generation protocol.
A waiter snapshots the generation before checking its predicate. After saving
its task context, the worker either parks it under the mutex or observes a
changed generation and enqueues it for another check. A notification cannot
be lost between the predicate check and suspension. Non-task event waiters
retain their own count and receive broadcasts on the supervisor condition.

## Deadlock detection, readiness, and lifetime

`ready_tasks` includes both FIFOs and every run-next slot. Transfers between
them preserve its total. Dispatch decrements it and increments `running_tasks`
under the mutex. Workers keep their running count through readiness registration
and final task release. Immediate readiness completion can therefore enqueue
a saved task without creating a false instant of global deadlock.

The existing `io_pending` and `external_pending` counts retain their meanings.
Readiness and signal delivery decrement external activity and enqueue the task
in one locked transition. Reaping the last child wakes the supervisor if all
progress counts reach zero. Each worker checks that condition after completing
its state transition. Task completion also wakes the supervisor, so root
completion still triggers service shutdown even when other work remains.

The deadlock predicate is unchanged: live tasks with no ready tasks, running
tasks, pending I/O, or external activity. A retained unstarted task is ready
work, including while its grace period runs. No task completion becomes visible
before its final stack segment returns to the arena. Task references, packet
cleanup, segmented stacks, and heap/stack budgets retain their existing rules.

## Regression coverage

The unchanged M14 acceptance tests measure channel round trips and fan-in.
Native scheduler regressions also check a single child beside a non-yielding
parent and a chain of local spawns beside older shared work. Existing tests
cover single-worker channels, parallel CPU execution, reference counts, parked
idle CPU, deadlock, services, stack reuse, readiness, and signals.
