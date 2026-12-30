---
kind: behaviour
fix: none
pr: 33444
---

# The automatic fix after a failed build writes only the program's own folder

1. What changed. The `lsc fix --errors-only` that a failed `lsc build`,
   `check` or `run` runs now never writes outside the folder of the
   program it builds: `--root-only` is always on for it, and the command
   it prints says so (`lsc fix --errors-only --automatic --root-only
   --prod-prints main.lsc` for a native prod build). Files of a `--dep` folder, of a `deps.lsc` folder or of
   a sibling folder stay as they are. Where the error is in one of them,
   the build fails with that error and a line after it names the folder
   to repair: "to repair the error in `shared`, run `lsc fix shared`". A
   manual `lsc fix` still repairs declared local dependencies. Like the
   automatic fix, it now leaves a file whose bytes changed since it read
   it as it is, prints `<path>: changed since read, not fixed`, and fails.
   `--fix-root-only` stays accepted and now says what the default does.
2. A tree with a `.lsc-no-autofix` file at its root is never written by
   the automatic fix. The tree is the first ancestor of the program's
   folder, itself included, that holds the file; the search stops at the
   first ancestor that holds `.git` (that folder is read too), so a
   marker above a checkout is another tree's and does not reach into it.
   With the file found, the build behaves as with `--no-fix` and says
   so: "the automatic fix is off here: <folder>/.lsc-no-autofix keeps it
   out of this tree; to repair by hand run `lsc fix <sources>`" (with
   `--prod` first for a native prod build, check or run). A
   checkout that only syncs from elsewhere puts the file at its root, so
   a failed build there leaves no local edit for a pull to refuse.
   The diagnostics log's `fix_gate` reads `off_flag` for it.
3. `LSC_FIX=off` stays the kill switch; `LSC_FIX=on` does not override a
   marker. The changed-since-read check has no switch.

This supersedes the part of "Ordinary fix repairs loaded local source
dependencies" that made the automatic repair write declared local
dependencies.

## Behaviour change

A failed build, check or run no longer edits dependency folders and
does not edit a tree that holds `.lsc-no-autofix`; the error stands with
the hint to run `lsc fix <folder>`. Any `lsc fix`, manual or automatic,
leaves a file that changed since it read it as it is, names it, and fails.

Not loud: ☑️ these are fixer command effects and output, not a change to the meaning or acceptance of a compiled program, so no compile error can announce them; the build still fails with the error it had, now with a line that names the folder to run `lsc fix` on.
