---
kind: behaviour
fix: none
pr: 34935
---

# A failed `lsc run` fixes a copy, not its sources

1. What changed. A failed `lsc run` whose errors `lsc fix` repairs no
   longer rewrites the program's sources. It asks `lsc fix --errors-only
   --check` which files the fix would write, fixes a scratch copy (those
   files copied, every other entry a link to the real one), runs the program from the copy and removes the copy when the
   program ends. It lists the edits as before and says it "fixed in a
   copy", naming the command that makes the same edits in place, as
   `lsc fix --errors-only --root-only main.lsc`. The checkout's `.lightscript`
   gets no fix log, lock or one-time note from a run. A run often starts a
   tool from a checkout nobody is editing: when `String` became an error,
   one run of an older tool rewrote 359 files of its checkout.
2. A tool named from another folder, as `lsc run /abs/tools/x.lsc` or
   `lsc run ../tool/main.lsc`, is fixed in the copy as well: the copy
   mirrors the file system from `/`. The fix in the copy refuses to write a
   file that is a link or whose folder leads out of the copy, checking every
   file before it writes any, so no write reaches the real tree: the run
   then fixes nothing, fails with its errors and says "the fix would write
   <file>, outside the copy; nothing written; `lsc fix ...` writes it". A
   folder on the way that this user can't list can't be copied: the run
   fixes nothing and names the `lsc fix` to run.
3. `lsc build` and `lsc check` still fix in place. `LSC_FIX_RUN_WRITES=on`
   makes `lsc run` fix in place too, as before; `LSC_FIX=off` and
   `--no-fix` still turn the fix off.
4. A run killed before it removes its copy leaves
   `lsc-run-copy-<32 hex digits>` in `$TMPDIR` (else `/tmp`). The run holds
   a lock on the copy's `.lsc-run-copy.lock` while it runs from it, and
   the next run that makes a copy first removes each such folder of the
   user's own whose mtime is over a day old and whose lock file is there
   and held by no process. A copy whose run still holds its lock stays,
   however old; so do a link with that name, what a link in the copy leads
   to, and a folder it can't remove.
5. A copy left by an lsc from before the lock has no lock file, so no run
   removes it: lsc can't tell it from a long run of that older lsc still
   reading it. Once no `lsc run` started by an older lsc is still going
   under your user, its owner can remove the old ones by hand:
   `find "${TMPDIR:-/tmp}" -maxdepth 1 -type d -name 'lsc-run-copy-*' -user "$(id -un)" -mmin +1440 -exec sh -c 'test ! -e "$1/.lsc-run-copy.lock"' sh '{}' ';' -exec rm -rf '{}' +`.
   `-type d` leaves a link with that name, and `rm -rf` removes the links
   inside a copy without following them. lsc never runs this itself.

## Behaviour change

A failed `lsc run` that the fix repairs still runs the program, but the
source stays as it was: run the `lsc fix` it names to keep the edits.

Not loud: ☑️ these are fixer command effects and output, not a change to
the meaning or acceptance of a compiled program, so no compile error can
announce them; the run says what it did in its `fixed in a copy` line.
