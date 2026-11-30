---
n: 35
kind: break
fix: none
pr: lsc/ship-run
---

# `lsc run` refuses `--opt-level` and `LSC_UNIT_CACHE`, and ignores the clang variables

From `lsc/ship-run`. It comes
with the release that ships lsc2, the self-hosted compiler, as `lsc`.

1. What changed. lsc2 builds with its own code generator, which runs no
   clang and has no optimization levels, and keeps no IR cache of the runtime
   units, as the Rust lsc did (its `LSC_UNIT_CACHE`; lsc2 keeps the units' ops
   in `lsc/build/` instead, with the build cache). So `lsc run --opt-level
   <n>`, or `--opt-level=<n>`, before the program's source is an error; after
   the source it is a word of the program's, as before. `LSC_UNIT_CACHE`, set
   to anything,
   makes `lsc run` an error. `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`,
   which capped the Rust lsc's clang links and timed its wait for a
   slot, have nothing to cap or wait for: set to anything, they are
   ignored, with one warning line (item 2), and the run is otherwise as
   without them. lsc2 refused `LSC_CLANG_JOBS` too until the maintainers'
   call of Nov 12, so that one
   environment serves both compilers while a consumer's pin moves from
   the Rust lsc to lsc2. Nothing replaces them: lsc2 shares no slots
   between processes, so nothing waits for one. Within one `lsc`
   process, `LSC_CPU_WORKERS` sets the runtime's CPU workers
   (docs/reference.md; every LightScript program reads it, so under
   `lsc run` the program gets it too), and `LSC_CHECK_JOBS` sets the
   checker's jobs (compiler/lsc2/check_cache.lsc, `checkJobs`), which
   `lsc test` otherwise shares out among the tests it builds at once.
   The run cache is as it was: its place, its modes, its `lsc run:
   cache hit`, `cache miss`, `cache off` and `building without the
   cache` lines, and `LSC_RUN_CACHE`, `LSC_RUN_CACHE_LOG` and
   `LSC_RUN_CACHE_MAX_BYTES`. lsc2's entries sit beside the Rust lsc's in
   the same directory, under keys of their own. What else differs, until
   lsc2 catches up:
   1. `--timings` prints lsc2's phases, `lsc timing: build <ms> ms` (or
      `parse` on a cache hit) and `lsc timing: run <ms> ms`, not lsc's
      finer ones.
   2. `--test-gpu-max-length`, a flag for lsc's own tests, is refused.
   3. A usage error prints lsc2's usage line.
   4. A `catalog-read-overrides.toml` that cannot be read still stops the
      run, as `cannot read <file>`, without the system's reason after it.
      So do `check`, `caps`, `test` and `build`, native or node.

   Items 10 to 13 of "Behaviour changes that compile unchanged" are the
   run-time differences, these two among them.
2. What they see:

   ```
   error: `--opt-level` is gone: lsc builds with its own code generator, which has no optimization levels; drop the flag
   error: LSC_UNIT_CACHE is gone: it set the Rust lsc's lsc/units/ cache of the runtime units' IR, which lsc no longer keeps (lsc keeps their ops with the build cache, in lsc/build/); unset it
   ```

   Each on standard error, with exit status 1, before anything is
   built. With `LSC_CLANG_JOBS` or `LSC_CLANG_WAIT_SECS` set, the run
   goes on after one warning line on lsc's standard error, which names
   the variables set and comes before anything else, the cache's line
   and the program's own standard error among them:

   ```
   warning: LSC_CLANG_JOBS is ignored: lsc runs no clang; unset it
   warning: LSC_CLANG_JOBS and LSC_CLANG_WAIT_SECS are ignored: lsc runs no clang; unset them
   ```

   A program's standard error is lsc's, so a test that compares the
   standard error of an `lsc run` byte for byte sees the line.
3. Who it hits. No consumer passes `--opt-level` to `lsc run`, and none
   sets `LSC_UNIT_CACHE`. One large consumer: its CI pipeline
   sets `LSC_CLANG_JOBS: "8"`, and `app/remote/testing/runner.lsc` and
   `tools/test-runner.lsc` pass `LSC_CLANG_JOBS` to each `lsc run` they
   start, which their tests check; they get the warning. In this
   repository, `.cargo/config.toml` set `LSC_CLANG_JOBS=auto` for
   cargo's tests until a later change dropped it.
4. What to do. Drop `--opt-level`, and stop setting `LSC_UNIT_CACHE`.
   Unset `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS` once no Rust lsc
   reads the same environment, to drop the warning.
