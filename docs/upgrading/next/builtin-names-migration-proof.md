---
kind: break
fix: lsc fix, lsc migrate
pr: 964
---

# Migration proof of the built-in names and methods

Each of the nine consumers was copied at its commit of Nov 3 (`git
archive`). Over every target that the consumer's own checks name (the
CI's `lsc check` lines and every file with a `main`), once each and in
their order, `lsc fix --deps` ran and then `lsc migrate --from` the
consumer's pin; then the same again over each dependency they could
not write, until nothing changed. The checks then ran with the same
lsc. "This release" is `lsc/fr-builtins-win` merged with main at
e44e4d47 (e86a1f14). The baseline, "main", is main at e44e4d47 on its
own copies. Main has no `--deps`, so there `lsc fix --deps` stopped at
its usage line, and `lsc migrate`, which makes every fix too, wrote
the copies. A check that main fails only on `print` in a build without
`--dev` ran again with `--dev` on both, so that the rest of the program
is checked too.

| consumer | checks | pass, main | pass, this release | regressions | `--dev` re-checks: count: main, this release | items renamed (uses) | stale names written (uses) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| project C | 25 | 11 | 11 | 0 | 3: 3, 3 | 2 (18 uses) | 4 (9 uses) |
| project F | 674 | 392 | 392 | 0 | 4: 4, 4 | 10 (76 uses) | 5 (9 uses) |
| project Z | 7 | 1 | 1 | 0 | 6: 6, 6 | 4 (187 uses) | none |
| project N | 24 | 21 | 21 | 0 | none | 3 (6 uses) | 2 (16 uses) |
| project P | 190 | 174 | 174 | 0 | none | 5 (25 uses) | none |
| project Q | 238 | 194 | 194 | 0 | none | 2 (36 uses) | 1 (6 uses) |
| project S | 26 | 13 | 13 | 0 | none | none | none |
| project E | 128 | 75 | 75 | 0 | 1: 1, 1 | 6 (4 uses) | 14 (85 uses) |
| project T | 9 | 4 | 4 | 0 | none | none | none |
| all nine | 1,321 | 885 | 885 | 0 | 14: 14, 14 | 32 (352 uses) | 26 (125 uses) |

No check that passes on main fails on this release. Of the checks
that fail on both, 16 stop at another first error, 8 of project C and 8
of project E, all for one reason: a copy of one of lsc's own
packages (lib/http, lib/catalog_server, lib/jsonpath) that still
depends on the removed lsc/base64 (N26). `lsc fix --deps` writes the
copy's files but not its package.lsc, and says so ("copy it again
from the release, then run `lsc pkg lock`"), so the check stops at
that dependency. On main, `lsc migrate` run in the copy itself dropped
the dependency, and the check stops at the lock it left stale. Either
way the check names the step that is left, and no program error. The
uses counted are the ones `lsc fix` wrote; a method's `self` writes
none. Every rename is listed in
docs/upgrading/next/builtin-names-reserved.md, point 4. No check fails
with the error of that entry, of
docs/upgrading/next/builtin-methods-win.md or of
docs/upgrading/next/bare-builtin-name-beside-renamed-item.md after
`lsc fix` and `lsc migrate`.
The runs were on a CI host (Linux x86_64), Nov 5 2026. The commits after
e86a1f14 change lsc2, the tests, the docs and M27's gate on a number
with a unit, which none of the nine has.

Main's later built-in names, the memory-budget change's `Budget` and `OutOfMemory`, L8's
`crypto`, S2-02's `WatchEvent`, L3.5's `Cleanup`, the secret type's `Secret`,
M28's `Money`, S2-18's `Ticker` and `Semaphore` and L7.4's `Port`, came
after these runs. Of the nine copies only project Q takes any:
`service Budget` in app/gateway/runtime.lsc and `pub struct Secret`
in app/extensions/runner.lsc, which this release refuses and
`lsc fix` renames `MyBudget` and `MySecret`, as it renames any item
(tests/builtin_names.rs, `c18_a_service_named_watch`).

A check does not show a program that checks and does something
else, so the programs ran too. Each program that the consumers' own
checks run (their `lsc run` lines, the test programs of project S,
project T, project E, project P and project F) and each check that
joins a folder with a file that has `fn main`, run as `lsc run --dev`
with the same paths, as project F's mirror tool's library and its
`tests/prefill.lsc`, ran on
main's copy with main's lsc and on this release's copy with this
release, and their exit statuses and outputs were compared, with
times, dates, temporary names, process ids and the hash of a commit
that a test makes taken out. 346 programs: 13 of project S, 4 of
project T, 8 of project E, 70 of project P and 251 of project F (the
other four run none). 263 pass on main. Each of the 346 gives the same
exit status on both, and 331 the same output. The other 15, all
project F's, differ only in what the comparison does not take out:
temporary names with short random suffixes, the clock time a tool
prints, a process id, and a test's hash of the tree that `lsc fix`
wrote.

A mirror tool's tests/run.lsc shows what a review found and what
this release does. With `FM_TEST_DIR` set, its run on the baseline
prints `ok   timeout: a hung child is reported as timed out` and `ok
timeout: SIGTERM ignored, SIGKILL follows`. The review's branch's `lsc
fix` left both tests as the built-in without a word, and its run
printed `FAIL` for both. This release refuses that text
(docs/upgrading/next/bare-builtin-name-beside-renamed-item.md), and its
`lsc fix` writes `hung is MyTimedOutError`, which prints the baseline's
lines.
