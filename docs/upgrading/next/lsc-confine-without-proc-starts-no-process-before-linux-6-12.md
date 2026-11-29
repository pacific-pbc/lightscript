---
kind: behaviour
fix: none
pr: 23136
---

# Without `proc`, a confined program starts no new process before Linux 6.12

1. What changed. A program that `proc.start(..., confine: grants)` or
   `lsc run --os-sandbox` starts without `proc`, on a kernel before
   Linux 6.12 (Landlock ABI below 6), can no longer fork. `fork`,
   `vfork` and `clone` without `CLONE_THREAD` are refused (EPERM), and
   `clone3` answers ENOSYS, so glibc's `pthread_create` falls back to
   `clone` and threads still start. Before this change, a forked child
   kept the filter, whose own-pid signal checks name its parent: it
   could signal its parent and not itself. Once the parent had ended,
   it could signal any process of the user that later took the
   parent's pid.
2. What they see. A native program without `proc` that forks gets
   EPERM from `fork` on those kernels. A LightScript program can't
   start a process without `proc`, and its threads are unaffected. From
   Linux 6.12, Landlock's scope holds a forked child's signals, so
   nothing changes there. A `proc.start` from a program confined
   without `proc`, which always failed, now fails with EPERM (the
   refused `clone`) rather than EACCES (the refused `exec`) on those
   kernels.
3. What to do. Grant `proc` to a confined program that must fork.

## Behaviour change

Before Linux 6.12, a confined program without `proc` gets EPERM from
`fork`, `vfork` and `clone` without `CLONE_THREAD`, and ENOSYS from
`clone3` (next release).

Not loud: ☑️ only native code that forks sees it, at run time, as an
errno no compile error can see (tests/os_sandbox.rs,
`without_proc_a_signal_reaches_only_the_programs_own_process`).
