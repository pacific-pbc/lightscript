---
kind: behaviour
fix: none
pr: 9980
---

# `LSC_TEST_PAIR_BUILD_START=fail` injects a build-start failure only where `LSC_TEST_COMPILER` is set

From a security follow-up.

1. What changed. The test hook `LSC_TEST_PAIR_BUILD_START=fail` of
   `lsc run` and `lsc test` (compiler/lsc2/run.lsc, `pairChildOrRefused`,
   which `lsc2Pair` calls for both) refuses to start the build child only
   where `LSC_TEST_COMPILER` is set and not empty, as CI and Bazel set
   it for the test suites. Alone, it does nothing.
2. What they see. With `LSC_TEST_PAIR_BUILD_START=fail` and
   `LSC_TEST_COMPILER` unset or empty, a native cache miss of `lsc run`,
   and the native build of `lsc test`, checks and builds as usual, and
   the program or the tests run if both pass. Before this change they
   failed with "cannot start lsc2: refused for a test
   (LSC_TEST_PAIR_BUILD_START)".
3. Who it hits. Only a run with that test variable set by mistake, or a
   test that set it without `LSC_TEST_COMPILER`: tests/compiler_lsc2_run.rs
   now sets both.
4. What to do. A test that wants the injected failure sets
   `LSC_TEST_COMPILER` too.

## Behaviour change

When `LSC_TEST_COMPILER` is unset or empty, `LSC_TEST_PAIR_BUILD_START=fail`
no longer injects a build-start failure into `lsc run` or `lsc test`;
normal checking and building decide whether the program or the tests run
(next release).

Not loud: ☑️ it is a run-time reading of two environment variables, which
no compile error can see.
