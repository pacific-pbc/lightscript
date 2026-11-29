---
kind: behaviour
fix: none
pr: 24634
---

# A program's default CPU workers are at most 64, and at most `PICK_JOBS` under a host reservation

From CI's lib_harnesses test, whose builds hit their 120 s CPU limit
on the 256-CPU hosts with 256 workers each (Nov 24 2026).

1. What changed. With no `LSC_CPU_WORKERS`, a native program starts one
   CPU worker per CPU it may use, capped by its cgroup's CPU quota, as
   before, and now also by `PICK_JOBS` (the jobs of a host reservation, a
   whole number from 1 to 8192) and by a ceiling of 64
   (runtime/tasks.lsc, `workersCeiling`), never below 2 unless the CPUs
   are fewer. `LSC_CPU_WORKERS` still sets the count, over every cap.
2. What they see. On a host with more than 64 CPUs, or under a host reservation with
   fewer jobs than CPUs, a program runs on fewer workers. On the 256-CPU
   CI hosts lsc building compiler/lsc2 after an edit took the same
   time at 64 as at 256, with about a third less CPU; a large application's build after
   an edit took up to about 16% longer there in two of three rounds,
   and no longer on a quieter host (per-run data was kept). `LSC_CPU_WORKERS_LOG=1`'s line ends with
   `pick_jobs=<n|none> ceiling=64`.
3. Who it hits. A CPU-bound program that keeps more than 64 tasks busy
   at once on a host with more than 64 CPUs, or one run under a host reservation
   with fewer jobs than CPUs.
4. What to do. Nothing, usually. A program that needs more workers sets
   `LSC_CPU_WORKERS=<n>` in its environment.

## Behaviour change

A native program's default CPU workers are at most 64, and at most
`PICK_JOBS` where a host reservation set it (next release). It started one
per CPU it may use, capped only by the cgroup quota: 256 on the 256-CPU
hosts. `LSC_CPU_WORKERS=<n>` still sets the count. tests/cpu_workers.rs,
`pick_jobs_caps_the_default`, holds the `PICK_JOBS` cap, and its three
tests that read the log line check its `ceiling=64`.

Not loud: ☑️ the count is a runtime default no source names, so no
compile error can catch it; programs run as before, on fewer threads,
and `LSC_CPU_WORKERS_LOG=1` says the count and both caps (the language team
asked for it on by default with `LSC_CPU_WORKERS` as the escape, Nov 25
2026).
