---
kind: behaviour
fix: none
pr: 25386
---

# A failed build with the fix off promises only edits `lsc fix` would make now

1. What changed. Where a build's own fix is off (CI, our runners,
   `--no-fix`, `LSC_FIX=off`), a failed `lsc build` or `lsc check`
   whose error says `lsc fix` makes an edit, or makes one once the
   other errors are fixed, first runs `lsc fix
   --errors-only --check`, which writes no source and no log. Where that
   would write nothing, as when another error stops the fix:
   - the line "`lsc fix main.lsc` repairs this error" goes;
   - each promise reads "once the errors `lsc fix` does not repair are
     fixed, ...";
   - a line after the errors names where the fix stops, and the error
     there follows on a line of its own: "lsc build: `lsc fix` would
     write nothing here now: it stops at main.lsc:51:21:", then
     "main.lsc:51:21: error: a `mut` parameter must be a struct, not
     `str`"; where it meets no error of its own, the line says it
     repairs none of the errors it meets;
   - where the fix stops at an error shown, no such line is printed: the
     help under that error says to make the edit by hand, since the fix
     stops there and writes nothing; where a rule that a build's fix leaves
     out but a plain `lsc fix` runs repairs that error (as the dead
     `json.JsonError` test's), the help names `lsc fix <file>` and why the
     build leaves it out,
     and the helps under the other errors
     say "once the errors `lsc fix` does not repair are fixed, ...".
   Wherever a promise is said for after the other errors, with the fix
   on or off, a "which `lsc fix` makes," clause now reads "which `lsc
   fix` makes once the errors it doesn't repair are fixed,".
2. What they see. A runner or script that reads the "repairs" line or a
   help's promise in a fix-off build sees neither where a run of `lsc
   fix` would make no edit. A failure the fix does repair prints as
   before, after one more check of the program by the dry run. A failure that neither promises an edit nor says one waits runs no
   dry fix.
3. What to do. Nothing in source. `LSC_FIX_VERIFY=off` turns the dry
   run off.

## Behaviour change

- A failed fix-off `lsc build` or `lsc check` promises an `lsc fix` edit only where `lsc fix --errors-only --check` would write one now; otherwise it drops the "repairs" line, words each promise for after the other errors, and names where the fix stops.

Not loud: no program's text changes and no build that passed fails; only the wording of a failed build's own output changes, which no compile error can show (☑️ the language team accepted the change and its cost).
