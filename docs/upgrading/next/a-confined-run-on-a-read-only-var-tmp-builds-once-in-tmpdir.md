---
kind: behaviour
fix: none
pr: 40708
---

# A confined `lsc run` whose `/var/tmp/lsc-<uid>` is on a read-only file system builds once in a private `TMPDIR` folder

Found under Bazel's linux-sandbox, which
mounts the host read-only but for the action's own folders and a
`TMPDIR`.

1. What changed. A confined `lsc run --os-sandbox` that can't write the
   account's own lsc folder builds in `/var/tmp/lsc-<uid>`. Where that
   folder is this uid's, mode 0700, but on a read-only file system, the
   new build folder's make failed with EROFS and the run refused ("cannot
   create `/var/tmp/lsc-<uid>/lsc-run-<hex>`: I/O failed: read-only file
   system (EROFS)"). Now it builds once in a fresh private folder in
   `TMPDIR`, else /tmp, as it already did where `/var/tmp/lsc-<uid>` is
   missing and can't be made; the checks refuse a program or grants
   changed there before the start (compiler/lsc/run.lsc,
   `buildScratchDir`, `confinedScratchFallsBack`).
2. What they see. Those runs run where they failed.
3. Who it hits. Confined runs on a host or sandbox that mounts `/var/tmp`
   read-only while `/var/tmp/lsc-<uid>` already exists, such as Bazel's
   linux-sandbox.
4. What to do. Nothing.

## Behaviour change

A confined run builds in a private `TMPDIR` folder where
`/var/tmp/lsc-<uid>` is on a read-only file system, where it refused; a
`/var/tmp/lsc-<uid>` that another account or a link holds, or of another
mode, or that takes no new folder for any other reason, is still refused
(next release).

Not loud: ☑️ whether `/var/tmp/lsc-<uid>` is on a read-only file system
is a fact of the host at run time, which no compile error can see; a run
that worked before works the same, and one that failed now runs
(found in a Bazel linux-sandbox test run, Dec 12 2026).
