---
kind: behaviour
fix: none
pr: 29476
---

# On Linux, `lsc test` ends every process a test started, outside its process group too, where it can give the test a cgroup

From a follow-up to the change that made `lsc test` contain what it starts.

1. What changed. `lsc test` starts each test in a process group of its
   own, as before, and now, where the system gives it a cgroup v2 it can
   write (as `proc.start`'s `contain: true` needs: Linux 5.14 and a
   delegated cgroup), in a cgroup of its own too
   (compiler/lsc2/tester.lsc, `startTest`). At the limit, and when the
   test ends, it kills the whole cgroup (`testKillAll`). So a process
   the test started in a group or session of its own (`group: true`,
   `session: true`, `detach: true`, `setsid`, a double fork) ends with
   the test. Before, it outlived the run, and if it held the test's
   output open, `lsc test` waited 2 s for it and printed "the output was
   still open after the test ended".
2. What they see. A test that starts `/bin/sleep 600` with
   `group: true` and ends: before, the sleep ran on after `lsc test`
   exited; now `lsc test` kills it when the test ends, so it is gone
   moments after (the kill doesn't wait for it), and the 2 s wait and its
   note are gone with it. A test that reads its own cgroup
   (`/proc/self/cgroup`, `cpu.max`, `memory.*`, `cgroup.procs`) now sees a
   cgroup of its own, `lsc-<pid>-<n>`, with no controller files, where it
   can contain; before, it saw the cgroup `lsc test` ran in. Where no such cgroup is given (no cgroup v2, a
   cgroup this user can't write, an older kernel, macOS), nothing changes.
3. Who it hits. A test that counts on a process it started outliving it,
   such as a daemon left for a later test or for a person to look at;
   and a test that reads its own cgroup's controller files, such as a
   host guard's end-to-end test (`cpu.max`) and a build guard's probe
   test. The test files that start children with `group:`, `session:` or
   `detach:` in lightscript (88) and three downstream projects (87 in
   all) gave the same results contained and under
   `LSC_TEST_CONTAIN=off`, so none of the tests that pass counts on a
   child outliving it; the tests that fail for their environment in both
   modes were not judged.
4. What to do. Nothing, for a test that cleans up after itself. A test
   that needs a process to outlive it should not: start what later tests
   need in each test, or outside `lsc test`. Meanwhile
   `LSC_TEST_CONTAIN=off` in `lsc test`'s environment, the kill switch,
   gives the old behaviour exactly: each test in its process group alone,
   and only the group killed.

## Behaviour change

On Linux, where the system gives it a writable cgroup, `lsc test` runs
each test in a cgroup of its own and kills it whole at the limit and at
the test's end, so a process the test started in another process group
or session ends with the test instead of outliving the run and holding
its output open for 2 s (next release). Elsewhere, as before,
only the test's process group is killed, and so it is everywhere under
`LSC_TEST_CONTAIN=off`.

Not loud: ☑️ whether a test's child outlives it is a run-time answer to
what the test started and where the system lets lsc contain it, which no
compile error can see (the language area owner's yes, Nov 27
2026; `LSC_TEST_CONTAIN=off` gives the old behaviour).
