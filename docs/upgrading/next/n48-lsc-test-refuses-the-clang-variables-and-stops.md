---
n: 48
kind: break
fix: none
pr: 989
---

# `lsc test` refuses `LSC_UNIT_CACHE`, ignores the clang variables, and stops its tests with SIGKILL

From `lsc/ship-test` (the lsc2 test design). It comes
with the release that ships lsc2, the self-hosted compiler, as `lsc`.

1. What changed. `lsc test` builds each test as `lsc run --dev` does
   (N35), so `LSC_UNIT_CACHE`, set to anything, makes it an error, as it
   makes `lsc run` one, and `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`
   are ignored, with one warning line, as `lsc run` ignores them. Its
   flags, its search for tests, its output and its exit status are as
   they were. A test's build sits in the run cache under the key of
   `lsc run --dev` with the same source, so the two share it. What else
   differs, until lsc2 catches up:
   1. Test files, `x.test.lsc` (N34), fail with "lsc2 does not build
      test files, `x.test.lsc`, yet" until lsc2 checks the `main` of a
      test build, which uses `debugText` and the `Equal` bound (it
      parses `describe` and `it` now), and
      `--list`, `--filter` and `--name` in a tree that holds one exit 1
      with that message.
   2. A build error prints lsc2's message, which leaves out some of
      lsc's `help:` lines, such as the one for an `import` that names
      no module.
   3. The default for `--jobs` is half of what `nproc` counts. lsc took
      half of what Rust's `available_parallelism` counts, which a
      cgroup's CPU quota lowers.
   4. A built test that cannot be run, such as one in a cache on a
      `noexec` mount, fails as `exit 126`, with `/bin/sh`'s message as
      its output, where lsc said `could not start: Permission denied (os
      error 13)`: lsc2 starts each test through `/bin/sh` (item 26).
   5. With the run cache off, or for `--target node`, a relative
      `TMPDIR` is not used: lsc2 builds in `/tmp`, as `lsc run` does
      (N35), where lsc failed to make its folder there.
   6. A `--timeout` past 2^63 - 1 milliseconds is refused as too long;
      lsc took up to 2^64 - 1.
   7. A folder whose name is not UTF-8 is not searched: lsc2 reads
      names as text, as `b.textLossy()` does, with one U+FFFD in place
      of each maximal subpart of a bad sequence (so `\xe2\x82` is one
      U+FFFD, and `\xff\xfe` two), and finds no entry by that text.
      lsc searched it, and each test in it then failed to build on its
      name as text. A `test_*.lsc` file whose name is not UTF-8 fails
      to build, as with lsc. So does a folder named `test_*.lsc` whose
      name is not UTF-8, which lsc2 cannot tell from such a file, where
      lsc searched it. Where the folder also holds an entry whose real
      name is that text, U+FFFD included, lsc2 searches that entry in
      the bad name's place, and each test found under it fails to build,
      since lsc2 builds no file whose path holds U+FFFD.
   8. A test named with a leading `./` and then another `/`, as in
      `lsc test .//x.lsc`, builds `x.lsc`, the file named. lsc built
      `/x.lsc`, a file at the root, so it failed to build, or built
      another file.

   Items 24 to 26 of "Behaviour changes that compile unchanged" are the
   run-time differences.
2. What they see:

   ```
   error: LSC_UNIT_CACHE is gone: it set the Rust lsc's lsc/units/ cache of the runtime units' IR, which lsc no longer keeps (lsc keeps their ops with the build cache, in lsc/build/); unset it
   ```

   On standard error, with exit status 1, before anything is built.
   With `LSC_CLANG_JOBS` or `LSC_CLANG_WAIT_SECS` set, `lsc test` prints
   N35's warning line first, on standard error, and runs the tests as
   without them:

   ```
   warning: LSC_CLANG_JOBS and LSC_CLANG_WAIT_SECS are ignored: lsc runs no clang; unset them
   ```
3. Who it hits. No consumer sets `LSC_UNIT_CACHE`. A downstream
   project's Buildkite pipeline sets `LSC_CLANG_JOBS: "8"` (N35, item 3), which
   reaches its `lsc test` steps too; they get the warning.
4. What to do. Stop setting `LSC_UNIT_CACHE`. Unset `LSC_CLANG_JOBS` and
   `LSC_CLANG_WAIT_SECS` once no Rust lsc reads the same environment.
