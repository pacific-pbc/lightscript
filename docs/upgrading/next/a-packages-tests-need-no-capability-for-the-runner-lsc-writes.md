---
kind: new
fix: none
pr: 12568
---

# A package's tests need no capability for the runner lsc writes

From the follow-ups of a package-tests change.

1. What changed. A test build of a package, which `lsc test`, `lsc check
   --tests` and `lsc build --tests` make, held the runner lsc writes to
   the package's package.lsc. That runner is lsc's code, written from
   line 2^30 down: its `main` uses `args` and `log`, and its
   `test$failed` uses `log`. So a package whose own code uses neither
   could not test unless it declared them, and then a plain `lsc check`
   refused the package for declaring a capability no function uses. The
   build now holds only the package's own functions, each test's
   included, to package.lsc. What the runner uses still counts as a use
   of a capability the package declares, as before.
2. What they see. A test build of such a package, which was refused,
   builds and runs. These errors, from lsc dc36c563 on Nov 19, no longer
   come. The second is from a package that declared `log` to get past
   the first, which a plain `lsc check --lib` then refused for declaring
   a `log` that no function uses:

   ```
   pkg/lib.test.lsc:1073741847:1: error: `me/lib` uses `log` in `test$failed`, which its package.lsc does not declare: add `log` to capabilities in pkg/package.lsc
   pkglog/lib.test.lsc:1073741919:1: error: `me/liblog` uses `args` in `main`, which its package.lsc does not declare: add `args` to capabilities in pkglog/package.lsc
   ```

   Each came from the runner, at a line below every file of the
   program. `lsc migrate` checks such a package with its test files,
   where it stood aside (exit 2).
3. Who it hits. A package with a test file whose own code does not use
   both `args` and `log`. In this repo, compiler/lsc2's code uses both,
   so its tests built already.
4. What to do. Nothing. A test that names a capability its package does
   not declare is still refused, at its `it`: name only what the test
   uses, or declare it, as the error says.

## Behaviour change

A package's test build that was refused now builds, and `lsc migrate`
checks a package with test files where it stood aside: it exits 0, or 1
where a test file has an error, where it exited 2. Each function of the
package, each test included, is held to package.lsc as before; only the
runner, which no package author writes, is no longer held to it. On
native, nothing reads the runner's list once it is checked: no form of
a test build takes `--grant`, and `lsc test` runs it under no
OS sandbox
(docs/upgrading/next/a-test-builds-main-holds-the-capabilities-its-tests-name.md).
Not loud: ☑️ nothing that built before changes, and a migrate run that
stood aside recorded nothing, as one that fails records nothing
(Nov 19).
