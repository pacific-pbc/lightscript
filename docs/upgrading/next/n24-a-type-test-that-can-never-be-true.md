---
n: 24
kind: break
fix: none
pr: lsc/shims-checker
---

# A type test that can never be true is an error

1. What changed. `x is T`, where `T` is not a member of the type `x` was
   declared with, can never be true, and what it guards never runs. It
   is now a compile error; `x is not T` there is "always true". The
   type is the declared one, not what a test above narrowed it to, so a
   repeated test, or one in a loop that a later pass makes true, is not
   refused. A test of a generic value, an interface value or a `Seq` is
   not checked, since what it holds is known only at run time. A
   pipe-case `| is T` was already an error ("unreachable case").
2. What they see:

   ```
   error: this test is never true: `Utf8Error` is not a member of `IoError | String`; delete the test
     help: `text` is never a `Utf8Error`, so what the test guards never runs: delete it too, or test for a member of `IoError | String`
   ```

   Where the test names a built-in and the value may be your item that
   `lsc fix` renamed from it, as `r is TimedOutError` with `r: int |
   MyTimedOutError`, the error says so, and its help names `MyTimedOutError`
   (docs/upgrading/next/bare-builtin-name-beside-renamed-item.md):

   ```
   error: this `is TimedOutError` is always false: `r` is `MyTimedOutError | int`, never `TimedOutError`
   ```

3. Who it hits. `lsc check` of each program of the nine consumers
   (every file with `fn main`, or its package, and every program a
   header comment names), with this release's compiler and with the
   compiler before it, on copies that `lsc fix` brought up to date:

   | Project | Programs | New errors |
   | --- | --- | --- |
   | project F | 463 | 0 |
   | project Q | 184 | 1 |
   | project E | 139 | 0 |
   | project P | 99 | 0 |
   | project C | 25 | 0 |
   | project S | 13 | 0 |
   | project N | 11 | 0 |
   | project Z | 9 | 0 |
   | project T | 9 | 0 |

   The one: project Q's `test_github_watch.lsc:160`,
   `if cleaned is IoError or cleaned is TreeError:`, where `cleaned` is
   what `fs.removeTree` gives, `TreeError | null`. Delete
   `cleaned is IoError or`. `lsc check` stops at a program's first
   error, so the counts are of `lsc fix --check`, which reports one
   error in each function that has one. A program that does not resolve
   with the sources the sweep gives it (a test file checked alone, an
   import of a folder it is not built beside) is checked by neither
   compiler; 167 of project F's are, most of them test files whose library
   another program of the sweep checks. Project P's 20 programs with an
   old interpolating `"..."` were checked after `lsc fmt --write`;
   `lsc fix` now rewrites those strings (N21, point 4.2).

   Where another error stops the check inside a loop, the loop's dead
   tests are not reported with it: a later pass of the loop could have
   found one true, as for `y = x` and `if y is String:`, the binding
   and test that `lsc migrate --wait-on-error` writes. They are
   reported once that error is fixed.
4. What to do. Delete the test, and with `is` what it guards; with
   `is not`, keep what it guards and drop the test. `lsc fix` does not:
   a dead test usually means the code around it is out of date, which
   a person should read. The one it does rewrite is docs/upgrading/next/bare-builtin-name-beside-renamed-item.md's: `lsc fix` of
   that file writes `r is MyTimedOutError`. Code written for RC2 that tests a text read
   for `Utf8Error` (item 1, point 4.4) is the common case.
