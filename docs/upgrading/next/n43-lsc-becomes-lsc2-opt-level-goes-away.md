---
n: 43
kind: break
fix: none
pr: lsc/ship-driver-cli
---

# `lsc` becomes lsc2: `--opt-level` goes away

1. What changed. From R-day, the release that ships lsc2, the
   self-hosted compiler, as `lsc` (about Nov 14-17),
   `lsc build` compiles with lsc2's own code generator and linker and
   runs no clang. `--opt-level` set clang's level, so it is an error:
   "`--opt-level` is gone: lsc builds with its own code generator and
   runs no clang, so there is no level to set; remove the flag and its
   value (docs/upgrading)" (`lsc run` words it "`--opt-level` is gone:
   lsc builds with its own code generator, which has no optimization
   levels; drop the flag"). `LSC_UNIT_CACHE` set the runtime units'
   cache: `lsc run` and `lsc test` refuse it ("LSC_UNIT_CACHE is gone:
   it set the Rust lsc's lsc/units/ cache of the runtime units' IR, which
   lsc no longer keeps (lsc keeps their ops with the build cache, in
   lsc/build/); unset it"). `LSC_CLANG_JOBS`
   and `LSC_CLANG_WAIT_SECS` capped clang's links and timed the wait for
   one: `lsc run` and `lsc test` ignore them, with one warning line
   ("warning: LSC_CLANG_JOBS is ignored: lsc runs no clang; unset it";
   N35, item 2). `lsc build` ignores all three, with no line. `lsc build`
   with no `--target` builds for
   the machine it runs on; `--target x86_64-linux`, `arm64-linux` or
   `arm64-macos` builds for another. lsc2 has no code generator for an
   Intel Mac, so there `lsc build` with no `--target`, and `lsc run`,
   refuse and say to pass a `--target` (no Rust lsc was ever published
   for an Intel Mac either; N42). `lsc build --timings` prints one line,
   `lsc timing: build <ms> ms`, rather than clang's phases. Registry
   packages work as before: a manifest's registry fields and
   `Dep(pkg: ..., version: ...)`, `lsc pkg lock`, `fetch` and `vendor`,
   and a build from package.lock and the cache or vendor/. So do
   `witness-status`, `report-fork`, `audit`, `diff`, `review`,
   `witness`, the log's writers (`registry init` and `rotate-key`,
   `owner add` and `update`, `yank`, `unyank` and `block`), `lsc pkg
   publish`, with the same check of a version against its public
   surface, and `add` and `update`, with the same edits of package.lsc:
   the same log, lock file, cosignature, report, diff and review record
   formats (units 1 to 6).
2. What they see. `lsc build --opt-level 0 main.lsc` and `lsc run
   --opt-level 0 main.lsc` fail with the messages above, and so do
   `lsc run` and `lsc test` with `LSC_UNIT_CACHE` set. With
   `LSC_CLANG_JOBS` or `LSC_CLANG_WAIT_SECS` set, they print the warning
   line first and go on.
3. Who it hits. Test loops that passed `--opt-level 0` for faster
   builds. A downstream project's `LSC_CLANG_JOBS=8` gets the warning.
4. What to do. Remove `--opt-level` and its value from each command
   line and shebang, and unset `LSC_UNIT_CACHE`. Unset `LSC_CLANG_JOBS`
   and `LSC_CLANG_WAIT_SECS` once no Rust lsc reads the same
   environment. Nothing else changes: the program's checks, budgets and
   capabilities are the same.
