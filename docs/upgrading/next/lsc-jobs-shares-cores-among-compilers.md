---
kind: behaviour
fix: none
pr: 25797
---

# `LSC_JOBS` sets the cores `lsc test` and `lsc check` use, and shares them among their compilers

From a report of a 48-core host at load 254 (Nov 25 2026), when 8-job PR-runner leases ran `lsc test`.

1. What changed. Where `LSC_JOBS` holds a whole number from 1 to 1,024,
   `lsc test`, `lsc check` and `lsc check --each` size their jobs from
   it as they do from `PICK_JOBS`, and it wins over `PICK_JOBS`; the
   runtime's own worker count still reads `PICK_JOBS` only. `lsc test`
   and `lsc check --each` also run no more compiler children at once
   than its cores, a given `--jobs` too, and give each `LSC_CPU_WORKERS`
   set to its share of the cores, at least 1, so all of them stay within
   its cores. Unset or invalid (not a whole number, or under 1), nothing
   changes. The host picker's `ssh` sets it to the run's reserved cores,
   never the host's idle count, and leaves it unset for a run of every
   core of the host, so every run is held to its reserved cores; the PR
   runner sets it to a job's leased cores where nothing else does.
2. What they see. `lsc test --verbose` names the source, and a cap:

   ```
   lsc test: --jobs 32, LSC_JOBS, the 32 jobs this run was given (the default); 46 to run, 32 at a time
   lsc test: --jobs 64, as given; 100 to run, 8 at a time, capped at 8, no more than LSC_JOBS's cores at once
   ```

   Each host-picker `ssh` run that sets it says so on stderr (a quiet
   host's run prints nothing): one line naming the host, the value (say
   `LSC_JOBS=117`, the run's 117 reserved cores) and the host's idle and
   reserved cores at the pick (240 idle of 256, 16 reserved).
3. Who it hits. Runs under the host picker's `ssh` or the PR runner, or
   anyone who sets `LSC_JOBS`: a run reserved for fewer than every core
   runs at most its reserved cores at once, on a quiet host too; a run
   of every core is unchanged.
4. What to do. Nothing in code. To opt a run out of the worker share, set
   `LSC_CPU_WORKERS` yourself, which the children then inherit as it is.

## Behaviour change

Under `LSC_JOBS`, `lsc test` and `lsc check --each` run at most its
cores' worth of compiler children at once, each with `LSC_CPU_WORKERS` set
to its share of the cores (at least 1, so within the cores in all), and `--jobs`'s default and the check's jobs come from it before
`PICK_JOBS`.

Not loud: ☑️ the limit is an environment setting of the run, not anything
a program's source says, so no compile error can catch it; the tests and
checks run as before, only how many at a time changes, and a caller's own
`LSC_CPU_WORKERS` sets the worker share back. compiler/lsc2/tester.test.lsc,
"LSC_JOBS", holds it.
