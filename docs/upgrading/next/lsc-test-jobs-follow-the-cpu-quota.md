---
kind: behaviour
fix: none
pr: 6113
---

# `lsc test`'s default `--jobs` is half the CPUs lsc may use, so a cgroup's CPU quota lowers it

From a report from a downstream project's technical lead.

1. What changed. With no `--jobs`, `lsc test` builds and runs half as
   many tests at once as `env.cpuCount()` counts CPUs, and at least 1.
   That count is the CPUs this process may use: on Linux the smaller of
   its CPU affinity and its cgroup's CPU quota (docs/reference.md, "Host
   facts", item 6). It used to be half of what `/usr/bin/nproc` (or
   macOS's `sysctl hw.logicalcpu`) counted, which leaves the quota out,
   and 1 where neither ran. So under a container's `--cpus`, systemd's
   `CPUQuota=` or a build host's CPU grant, fewer tests run at once than
   before; where there is no quota, as on macOS and most desktops, the
   count is as before. `--jobs <n>` still sets it, as before. Each test's
   share of the check's jobs already followed the quota.
2. What they see. Under a 2-CPU quota on a 48-CPU host, `lsc test` ran
   24 tests at once and now runs 1. `lsc test --verbose` now says the
   count, and where it came from, on standard error before the tests run:

   ```
   lsc test: --jobs 1, half the 2 CPUs this process may use (the default); 6 to run, 1 at a time
   ```

3. Who it hits. A suite run by bare `lsc test` in a cgroup with a CPU
   quota: it takes longer by the clock where its tests wait on anything
   but the CPU, and no longer runs more processes at once than its CPUs
   can carry. GNU `nproc` also read `OMP_NUM_THREADS` and
   `OMP_THREAD_LIMIT`; `lsc test` reads neither now.
4. What to do. Nothing in code. To run more tests at once than half the
   CPUs the quota gives, pass `--jobs <n>`.

## Behaviour change

`lsc test` with no `--jobs` runs half as many tests at once as
`env.cpuCount()` counts CPUs, at least 1, so a cgroup's CPU quota lowers
the count; it was half of what `nproc` counted, which leaves the quota
out (24 at once under a 2-CPU quota on 48 CPUs, now 1). `--jobs <n>`
still sets it, and `lsc test --verbose` says it on standard error.
tests/compiler_lsc2_test.rs,
`the_default_jobs_follow_the_cgroup_cpu_quota`, holds it.

Not loud: ☑️ `--jobs`'s default is a command-line default of `lsc test`,
not anything a program's source says, so no compile error can catch it;
the tests run as before, only how many at a time changes, and `--jobs`
sets the old count back (the lsc2 lead's worker, Nov 12).
