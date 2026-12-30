---
kind: behaviour
fix: none
pr: 1324
---

# Every Linux program lsc2 builds runs `main` on stack segments, as lsc's do

1. What changed. lsc2 ran `main` on the operating system's stack, with
   no stack checks, in a program that starts no task and uses no
   capability of the core, tasks, files, file-locks or watch unit. A
   recursion deeper than `ulimit -s` then ended in SIGSEGV, and
   `--stack` did not reach `main`. Now lsc2 runs every Linux program's
   `main` as lsc does: as the scheduler's first task, on stack segments
   that grow within `--stack`, with a checked entry on each function that
   is not a leaf. A recursion that `--stack` cannot hold stops with one
   line that names the budget, as `lsc: out of memory: the stack budget
   (1 MiB) ran out; build with a larger --stack` does for `--stack
   1_mib`, and SIGKILL (exit 137). arm64 macOS programs still run `main`
   on the operating system's stack, until lsc2 has a scheduled start
   there. And a scheduled program that lsc2 builds now reads
   `LSC_CPU_WORKERS` and `LSC_CPU_WORKERS_LOG`, as lsc's do: it ignored
   them, and started a worker for each CPU.
2. What else such a program does now, each as lsc's programs do:
   1. It ignores SIGPIPE. A write to a closed pipe is an `IoError`, and a
      lost line of standard output gives exit status 141 through the
      record of failed writes. So `prog | head -1` used to die by the
      signal and now exits 141: a shell shows 141 either way, but
      `waitpid` reports an exit, not a signal.
   2. It can stop at its start, with one line on stderr and exit status
      1: where the `--memory` or `--stack` budget cannot be reserved, or
      where its first worker does not start, as under a limit on
      processes (`lsc: cannot start a thread: pthread_create: EAGAIN`).
      Where its first I/O thread does not start, it stops the same way at
      the first call that needs one
      (docs/upgrading/next/threads-start-when-work-needs-them.md).
   3. It runs its tasks on worker threads, up to one for each CPU, and up
      to four I/O threads, each with an 8 MiB stack, started when work
      needs them (docs/upgrading/next/threads-start-when-work-needs-them.md): a program that
      spawns no task and makes no blocking call holds two threads.
   4. A call of a function that is not a leaf runs its stack check
      first. Code that calls closures in a hot loop runs up to 1.6 times
      slower (bench/efficiency's closure_map); most code runs as before.
3. Who it hits. Programs that lsc2 built for Linux before this fix and
   that started no task. Each is now about 84 KB larger and takes a few
   seconds longer to build. A program run under a small address-space
   limit (`ulimit -v`) needs room for the scheduler's threads too. Set
   `LSC_CPU_WORKERS=1` to start one worker only.
4. What to do. Nothing. Without `--stack`, the stacks grow with no
   budget, as in lsc's programs. A build with `--stack` now holds `main`
   to that budget too. A script that told a SIGPIPE death from exit 141
   by `waitpid`'s status should take exit 141 as the same.

## Behaviour change

Every Linux program lsc2 builds runs `main` on stack segments, as lsc's
do: a program that starts no task used to run `main` on the
operating system's stack, so a deep recursion ended in SIGSEGV and
`--stack` did not reach it. Now a recursion runs within `--stack`, and
one deeper stops with lsc's stack-budget line and SIGKILL. The program
also runs on the scheduler's threads, started when work needs them (up
to one worker per CPU and four I/O threads), which matters under `ulimit
-v`, and reads `LSC_CPU_WORKERS`, which lsc2's scheduled programs
ignored. It ignores SIGPIPE, so a write to a closed pipe exits 141
rather than dying by the signal. It stops at its start with exit status
1 where its budgets or its first worker cannot be had, and at the first
call that needs an I/O thread where that thread cannot start.

Not loud: ☑️ where `main`'s stack lives, which threads start, which
environment variables a program reads, that a write to a closed pipe
exits 141 rather than dying by SIGPIPE, and that a program whose budgets
or first worker cannot be had stops at its start with exit status 1 are
its doing at run time, which no compile error can flag (the maintainers,
Nov 6; the last two added from a review).
