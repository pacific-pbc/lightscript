---
kind: behaviour
fix: none
pr: 8127
---

# A native program starts its worker and I/O threads when work needs them, so `main` can run before a thread start fails

From `lsc2-lazy-pool`.

1. What changed. A native program used to start a CPU worker per CPU and
   four I/O threads as it began: the supervisor held the scheduler's
   lock until the first worker and the first I/O thread had started, and
   only then let `main` run. Now it starts the first worker for `main`,
   another only when a task is ready and no worker is idle, the first
   I/O thread before a second worker or at the first blocking call, and
   more I/O threads only when blocking calls outnumber them (up to four).
   The caps (docs/reference.md, the tasks section, item 14) are
   unchanged.
2. What they see. Where the process can't start an I/O thread (a cgroup's
   `pids.max`, `RLIMIT_NPROC` or memory for its stack), a program used to
   stop before `main` ran, with `lsc: cannot start a thread:
   pthread_create: EAGAIN` (or the error it got) and exit status 1. Now
   `main` runs, and its tasks with it, on the one worker, until the first
   call that needs an I/O thread, such as a `crypto` engine,
   `stdio.readSecret` or a printed line that can't be written at once
   (`fs` calls run on the worker and need none); there it stops
   with the same line and status. Its earlier output and other effects
   have happened by then. A program that makes no such call runs to its
   end. With room for a worker and an I/O thread it runs as before.
   A program that reads its own thread count (/proc/self/status) sees
   fewer threads: 2 for one that spawns no task and makes no blocking
   call, against a worker per CPU plus five before.
3. Who it hits. Programs run where threads are scarce, such as a
   container with a low `pids.max`, and tests that count a process's
   threads.
4. What to do. Nothing in code. A wrapper that took the startup stop as
   "the program did nothing" must allow for a program that ran part of
   `main` first. A test that counts threads should start the work it
   needs first, as tests/select/supervisor.lsc's `warmPool` does, or
   count no threads at all.

## Behaviour change

A native program starts its worker and I/O threads when work needs them,
not all as the program begins (next release). Where no I/O thread can
start, the program used to stop before `main` ran, with `lsc: cannot
start a thread` and status 1; now `main` runs on its one worker until its
first call that needs an I/O thread, then stops with the same line and
status, after any output or other effects it made by then. A program
that counts its own threads sees fewer of them.

Not loud: ☑️ whether a thread starts depends on the host's limits when
the program runs, which no compile error can see, and a program that
fits them runs as before (the maintainers' call, Nov 14).
