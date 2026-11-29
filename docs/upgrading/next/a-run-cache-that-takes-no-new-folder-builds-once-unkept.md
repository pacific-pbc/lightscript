---
kind: behaviour
fix: none
pr: 26532
---

# `lsc run` and `lsc test` build once, keeping nothing, where the run cache takes no new folder; a confined run whose `/var/tmp/lsc-<uid>` can't be made builds in a private `TMPDIR` folder

From a downstream CI report (an lsc build on its steps, under `PrivateTmp=true`
and `ProtectHome=read-only`).

1. What changed. Where the run cache opens but a miss can't make its build
   folder there (a read-only home whose cache folders an earlier run made),
   `lsc run` and `lsc test` said "cannot create a build directory: ..." and
   failed. Now they build once in a scratch folder and keep nothing, as with
   the cache off (compiler/lsc2/run.lsc, `runUnkept`; tester.lsc,
   `testBuildUnkept`). And a confined `lsc run --os-sandbox` whose
   `/var/tmp/lsc-<uid>` is missing and can't be made (a fresh `/var/tmp`
   that an older lsc's confined program closed to new entries) builds once
   in a fresh private folder in `TMPDIR`, else /tmp, where it refused;
   the checks refuse a program or grants changed there before the
   start (`buildScratchDir`).
2. What they see. Those runs and tests run, with "cannot keep the build"
   in the cache log (`LSC_RUN_CACHE_LOG=1`), where they failed; nothing is
   kept, so the next run builds again.
3. Who it hits. Read-only homes with an existing run cache, such as
   a CI runner's steps; and confined runs in a fresh `PrivateTmp` whose
   first confined program was started by an lsc from before this change.
4. What to do. Nothing; a lasting cache needs a writable home.

## Behaviour change

A run cache that can't make a build folder no longer fails the run or the
test: it builds once without keeping. A confined run builds in a private
`TMPDIR` folder where `/var/tmp/lsc-<uid>` can't be made, where it refused;
a `/var/tmp/lsc-<uid>` that another account or a link holds is still
refused (next release).

Not loud: ☑️ whether a host's run cache takes a new folder, and whether
`/var/tmp/lsc-<uid>` can be made, are facts of the host at run time, which
no compile error can see; a run that worked before works the same, and
one that failed now runs, saying "cannot keep the build" in the cache log
(the process-wait team, the downstream CI report, Nov 26 2026).
