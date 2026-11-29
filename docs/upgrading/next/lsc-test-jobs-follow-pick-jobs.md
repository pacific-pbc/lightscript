---
kind: behaviour
fix: none
pr: 21584
---

# `lsc test`'s default `--jobs` is `PICK_JOBS` where a build host's job reservation sets it

From a report of a 35.8 GiB `lsc test` driver on a CI host (Nov 24 2026).

1. What changed. With no `--jobs`, where `PICK_JOBS` holds a whole number
   from 1 to 1,024, `lsc test` builds and runs that many tests at once, at most the CPUs
   `env.cpuCount()` counts.
   Elsewhere the default is as before: half the CPUs `env.cpuCount()`
   counts, and at least 1. `--jobs <n>` still sets it.
2. What they see. In a 16-job reservation on a 256-CPU host,
   `lsc test` ran 128 tests at once and now runs 16. `lsc test --verbose`
   says so:

   ```
   lsc test: --jobs 16, PICK_JOBS, the 16 jobs this run reserved (the default); 695 to run, 16 at a time
   ```

3. Who it hits. A bare `lsc test` where a build host's job reservation or CI sets
   `PICK_JOBS`: fewer tests at once, so it no longer runs more processes
   than the reservation's cores can carry.
4. What to do. Nothing in code. To run more at once, pass `--jobs <n>`.

## Behaviour change

`lsc test` with no `--jobs` runs `PICK_JOBS` tests at once where that is
set to a whole number from 1 to 1,024, at most the CPUs `env.cpuCount()`
counts, else half as many as
`env.cpuCount()` counts CPUs.

Not loud: ☑️ `--jobs`'s default is a command-line default of `lsc test`,
not anything a program's source says, so no compile error can catch it;
the tests run as before, only how many at a time changes, and `--jobs`
sets any count back (the language team, Nov 24: "Use PICK_JOBS when set").
compiler/lsc2/tester.test.lsc, "lsc test --jobs under a reservation",
holds it.
