---
kind: behaviour
fix: none
pr: 13419
---

# `lsc test` runs each test with `LSC_CPU_WORKERS` set to the CPUs it may use, from 2 to 32, where its caller set none

From the project lead's ask (Nov 20), after the change that set a test's CPU workers.

1. What changed. Where `lsc test`'s own environment has no
   `LSC_CPU_WORKERS`, or an empty one, each test now runs with it set
   to the CPUs `env.cpuCount()` counts for `lsc test` (its affinity and
   its cgroup's CPU quota), at least 2 and at most 32
   (compiler/lsc2/tester.lsc, `testCpuWorkers`), however many tests run
   at once. Where the caller set one, each test gets that value as
   before.
2. What they see. A test's own program, and each LightScript program it
   starts with its environment (`inherit: true`, or an `inherit:` list
   that names `LSC_CPU_WORKERS`), start that many CPU workers at most. On
   32 CPUs or fewer that is the count they started before; on a 256-CPU
   host it is 32, not 256, so a test's child `lsc build` stays inside the
   test's 8 GiB data limit (`ulimit -d`), which it shares. A test that
   reads `LSC_CPU_WORKERS` finds it set.
3. Who it hits. A test that reads `LSC_CPU_WORKERS` to tell whether a
   caller set it; and, on a host of more than 32 CPUs, a test whose speed
   needs more than 32 workers. CI's own `lsc test` steps set no `LSC_CPU_WORKERS` and run the
   stage-2 lsc2 of the tree they test, so their tests take this count from
   this change on. A child started with an `inherit:` list that leaves the
   variable out still gets none, and starts one worker per CPU, as
   before.
4. What to do. Nothing in code. To give tests another count, set
   `LSC_CPU_WORKERS` in `lsc test`'s environment, and each test gets it
   as it is.

## Behaviour change

`lsc test` runs each test with `LSC_CPU_WORKERS` set to the CPUs it may
use, from 2 to 32, where its caller set none; a caller's own value still
reaches each test as it is. A test's programs, and the children that
inherit the variable, start at most that many CPU workers: on 2 to 32 CPUs,
as before; on a 256-CPU host, 32 where they started 256.
tests/compiler_lsc2_test.rs,
`each_test_runs_with_the_cpu_workers_capped_unless_the_caller_set_them`,
holds it.

Not loud: ☑️ the count is an environment variable `lsc test` sets when a
test starts, not anything a program's source says, so no compile error
can catch it; the tests run as before, with fewer workers on a host of
more than 32 CPUs, and setting `LSC_CPU_WORKERS` gives the old count back
(the project lead, Nov 20).
