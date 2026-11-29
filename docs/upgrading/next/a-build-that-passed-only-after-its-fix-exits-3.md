---
kind: behaviour
fix: none
pr: 23925
---

# A build or check that passes only after its own `lsc fix` exits 3, and `lsc test` never fixes

1. What changed. A failed `lsc build` or `lsc check` that runs `lsc fix
   --errors-only` itself and then passes exits 3, not 0, and its last
   line says so: "lsc build: built only after `lsc fix` edited the
   source, so it exits 3; run it again to build the source as written".
   The binary is written as before, and the next build of the edited
   source exits 0. `lsc test` no longer runs the fix at all, whatever
   `LSC_FIX` says: a test that does not build fails, with the line that
   names `lsc fix`. `lsc run` is unchanged: it fixes and exits with the
   program's status.
2. What they see. `lsc build main.lsc -o main && ./main` on a source the
   build repaired now stops at the build, with status 3; before, it ran
   the binary and could go green on source that fails as written.
3. Who it hits.
   1. A script or runner that treats any nonzero status as a failure: it
      now fails once after a fix, and passes on the next run. That is the
      point for a test runner.
   2. A harness that wants the fixed build: read 3 with a binary present
      as built, or run the build again.
   3. Anyone who ran `lsc test` to have it fix their tests: run `lsc fix`
      or `lsc build` first.
4. What to do. `--no-fix` or `LSC_FIX=off` turns the build's fix off, and
   with it exit 3.

## Behaviour change

A build or check that passes only after its own fix edited the source
exits 3 where it exited 0, and `lsc test` never fixes where it fixed and
tested again.

Not loud: ☑️ no program that built before changes; only a run whose
source the build itself edited sees the new status, and its last line
says why (tests/fix_on_build.rs holds the new behaviour).
