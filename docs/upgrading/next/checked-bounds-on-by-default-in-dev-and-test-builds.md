---
kind: behaviour
fix: none
pr: 40188
---

# Checked bounds is on by default in dev and test builds; `--no-checked-bounds` turns it off

From the memory-safety hardening decision: checks of each proof in every
build that does not ship.

1. What changed. On x86_64 Linux, arm64 Linux and arm64 macOS, `lsc
   test`, `lsc build --tests`, `lsc build --dev`, `lsc run --dev`, and
   the build of a test program's file named as the source (`test_*.lsc`,
   `test-*.lsc`, `*.test.lsc`),
   now build native code as `--checked-bounds` builds it
   (docs/upgrading/next/checked-bounds-checks-proved-sites-at-run-time.md).
   Each index, `+`, `-`, `*`, `/` and `%` the checker proved is checked
   again at run time. Release builds stay proof-only: `lsc build` and
   `lsc run` without `--dev` of any other program are unchanged, down to
   their cache keys. `--target node`, `js`, `dom`, `script` and `wasm32`
   have no checks, so the default leaves them out without a word.
   A bare-metal image (`--target aarch64-none`) keeps the checks off by
   default; there `--checked-bounds` still turns them on.
2. What they see.
   - A program that is right runs as before, a little slower in those
     builds. On x86_64 a check adds no frame slot, so a deep recursion
     takes no more stack than in a release build; on arm64 a checked
     frame still grows (a 32-byte frame becomes 48), so a very deep
     recursion takes more stack and time there. The first dev or test build
     after the upgrade misses the cache once, since the key holds the
     checks.
   - Where the checker proved something false, the build used to read
     or write out of bounds, or overflow, and say nothing. Now it stops
     with SIGKILL and one line, `lsc: checked bounds:
     <file>:<line>:<col>: <check>: ...`. That stop is a compiler (prover)
     bug, never the program's.
   - A test that times work measures checked code.
3. What to do.
   - On a stop, file the line as an lsc bug. To get past it while the
     compiler is fixed, build that test or run with
     `--no-checked-bounds`.
   - For a benchmark or a timing, pass `--no-checked-bounds` to `lsc
     test`, `lsc build` or `lsc run`, or time a release build. Giving it
     together with `--checked-bounds` is refused.
   - A stop in a dev or test build does not mean a release build would
     stop there: release builds stay proof-only. `--checked-bounds` on a
     plain `lsc build` makes the release-shaped build check.

## Behaviour change

`lsc test`, `--dev` and `--tests` builds, and a test file's build, check
each proved index, sum and divisor at run time on x86_64 Linux, arm64
Linux and arm64 macOS, and
stop by SIGKILL with an `lsc: checked bounds:` line where the checker was
wrong (next release); `--no-checked-bounds` leaves the checks out.

Not loud: ☑️ the memory-safety hardening decision, its first question,
tentatively gaveled on Dec 8 2026: a program that compiled before still compiles. A
run can differ where the checker proved something false, and such a run
read or wrote out of bounds before; it can also take a little more time
and, on arm64, more stack.
No compile error can catch either.
The stop line names the site.
