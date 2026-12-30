---
kind: break
fix: none
pr: 1234
---

# `lsc migrate` makes no migration once lsc2 is `lsc`: run the last Rust release's first

From `lsc/ship-commands` (stage A). It comes with the release that ships
lsc2, the self-hosted compiler, as `lsc`.

1. What changed. lsc2's `lsc migrate` takes lsc's flags, reads and
   writes `lightscript.migrated`, finds the project and its source sets,
   and prints lsc's report, but makes no rule yet: the migrations
   retire with lsc's last Rust release, and the fixes come with lsc2's
   `lsc fix`. Where a migration is due, by the record or by `--from`, it
   changes nothing and says which:

   ```
   error: lsc migrate: code from 2026-11-06 needs 4 migrations that this lsc no longer makes (negative-from, task-groups, loops-go-on, must-handle-drops): run `lsc migrate` with lsc's last Rust release, lsc-89a37e35, first, then this lsc again; changed nothing
   ```

   Where none is due, it checks each source set as lsc's engine does (a
   dev build unless `--prod`, `main` optional) and records the project.
2. What they see. That error, exit status 1, for code whose record or
   `--from` predates a migration. A set that needs a fix that compiles
   (a snake_case function in a program lsc reads alone, an old size on a
   `#!` line) fails with a line naming it, and records nothing. A
   folder's test files, `x.test.lsc`, are checked with it, a package's
   too, as `lsc test` builds it. A package's modules that no root reaches
   are each checked on their own, with their test files: an error there
   fails the set and records nothing. `--list` prints lsc's table and one
   more line on standard error.
3. Who it hits. A project that bumps to the lsc2 release from a pin
   older than lsc's last Rust release, or with no `lightscript.migrated`.
   The projects our downstream-bump tool moves reach the last Rust
   release first.
4. What to do. Bump to lsc's last Rust release, lsc-89a37e35, run its
   `lsc migrate`, then bump again. Code written for this release with no record: run
   `lsc migrate --record` once.
