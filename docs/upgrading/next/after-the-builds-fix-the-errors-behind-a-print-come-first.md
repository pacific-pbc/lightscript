---
kind: behaviour
fix: none
pr: 35178
---

# After a prod build's fix, the errors behind a `print` come first

1. What changed. A failed prod `lsc build` or `lsc check` runs its fix
   with `--prod-prints`, which rewrites each `print` of a number, a bool
   or a string as `_ <= log.out(x)`, and takes that rewrite back where
   another error the fix does not repair remains. The build used to print
   "`print` is for dev builds" first and the errors that stopped it after.
   Now those errors (a `--dev` check's, up to 3) come first, then the
   refusal, then "once the errors above are fixed, the build's fix
   rewrites each `print` of a number, a bool or a string in the program's own folder as `_ <=
   log.out(x)`". Where the `--dev` check passes, as for a `print` of a
   List, the refusal still comes first. `LSC_PRINT_NEXT=off` prints the
   refusal alone, as before.
2. The "ran `lsc fix ...`" line (and "`lsc fix ...` made these edits")
   now names `--prod-prints` wherever the fix ran with it, which is every
   native prod build's, check's and run's fix: `lsc fix --errors-only
   --automatic --root-only --prod-prints main.lsc`. It used to name it only
   where the fix rewrote a `print`.
3. What to do. Nothing, unless a script matches the fix line's exact
   text: add `--prod-prints` to the text it matches.

## Behaviour change

After a failed prod `lsc build` or `lsc check` whose own fix took back its
`print` rewrite, the errors that stop the build print before "`print` is
for dev builds", with a line after the refusal that the fix rewrites the
`print`s once those errors are fixed. The fix's command line names
`--prod-prints` wherever the fix ran with it. The exit status and the
errors themselves are unchanged.

Not loud: ☑️ it changes only the order and wording of a failed build's
standard error, which no compile error can see; a script that matches the
fix line's exact text is the one reader it can affect.
