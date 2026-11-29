---
kind: behaviour
fix: none
pr: 29530
---

# Ordinary fix repairs loaded local source dependencies

Ordinary `lsc fix` now repairs loaded source files from explicit `--dep`
folders and the initiating root's `deps.lsc`, in the invoking program's
context. It does not traverse dependencies' own dependency lists. This
includes declared vendored and sibling folders, but never replaces a
source symlink, escapes a declared folder or edits registry/cache/carried
libraries. Use `lsc fix --root-only` to retain the old write scope.

`--deps` was removed and now fails with an explanation. It is not an
alias for the new default. A manifest `package.lsc` path dependency is
still unwritten: fix that package as the root. Source-only edits do not
stale consuming locks; only actual dependency or capability manifest
changes require the corresponding `lsc pkg lock`. No relock is implicit.

Automatic build/check/run repair does not use that scope: it writes only
the program's own folder (see the note on the automatic fix's scope). Its
printed `--automatic` flag implies `--root-only` and refuses a source folder in
a Git checkout different from the named roots' checkout; copying the command
keeps that policy. Two folders with no checkout are compatible; named sources
retain their existing write behavior. Use `--no-fix` / `LSC_FIX=off` to
disable automatic repair. `lsc test` never fixes files.
Opt-in `--prod` and `--fmt` effects still apply only to named-root files.
Format a dependency with `lsc fmt --write <folder>`, or run `lsc fix --prod`
with that dependency as the named root. Dedicated `--fluent`, `--str`, `--docstrings` and `--saturate` modes keep
their previous scope.

Ordinary repairs (including `--root-only`, `--errors-only` and `--saturate`)
first compute actual proposed edits without writing metadata. When the
complete verified output set touches no declared local dependency folder,
reuse those outputs directly after revalidating dependency bindings; clean
loaded dependencies do not force extra repair pipelines or source-lock
metadata. The existing import-free lone-file shared-lock path remains.

If any proposed output touches a declared dependency folder, lock all
proposed canonical source directories, reload and verify before writing.
A changed lock set is released and acquired again, for at most three
attempts; exhaustion fails without source writes. This serializes writers
using that route, not unlocked input readers or an own-only folder writer
that another root names as its dependency. On the locked route a manual
fix in an unwritable source folder fails with exit 1 and
`cannot create source lock folder` before source writes, rather than the
previous exit-2 stand-aside about an unwritable source file. That route's
lock directory must be writable even if the source file itself is writable.
Specialized `--str`, `--docstrings` and
`--fluent` keep their existing locking behavior. Folder headings and per-file verdicts
identify changed sources. The initiating project's `.lightscript/fix.log`
is the one edit log; an edited source folder outside that project gets
`.lightscript/fix-origin` pointing to it. This is not a filesystem
transaction: later I/O failure reports earlier writes, rather than
claiming they were undone. `--check` prints the proposed edits but writes
nothing, including no log, pointer or notice, in every fix mode.

## Behaviour change

Ordinary and automatic repairs now include declared local source dependencies
unless their root-only opt-out is given. Dependency-touching writing
repairs serialize proposed source-directory writes; complete own-only
folder repairs reuse their verified output without source locks, even
with clean dependencies loaded. Folder scope and edit-log origin remain
visible. On the locked route an unwritable source-lock directory fails
before source writes. `lsc fix --check`
now leaves the edit log and all other filesystem metadata untouched, rather
than recording its proposed edits in `.lightscript/fix.log`; read its terminal
output instead.

Not loud: these are fixer command effects and output, not a change to the
meaning or acceptance of a compiled program, so no source compile error can
announce them. ☑️ The reviewed design
decision explicitly chooses the wider local scope, source-directory locking,
provenance reporting and read-only dry-run contract, including the dry-log
compatibility cost. The root-only and no-fix switches above provide the
stated opt-outs; `--deps` fails loudly with its replacement rather than
remaining an alias.
