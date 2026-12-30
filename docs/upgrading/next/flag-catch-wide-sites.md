---
kind: break
fix: none
pr: 40564
---

# The flag-catch check also counts a getter's error swallowed out of sight of its own `catch`

1. **What changed.** The flag-catch check (docs/upgrading/next/flag-catch-check.md) now also counts four shapes that turn a misread of the program's own flags into a fallback without a `catch` right after the getter. They count in the same `flag-catch <path> <count>` lines of `lsc-baselines.txt`:
   - a `catch` on a name bound to a getter's result: `r = read.getBool("x")`, then `r catch false`;
   - an `is` test of a getter's result, or of such a name, whose branch for the FlagError never reads it:
     - the then branch of `is FlagError` or `is not T`;
     - the else branch of `is T` or `is not FlagError`;
     - a pipe case's first arm that takes the error: `| is FlagError`, `| is not T` or `| else`.

     A branch that reads the error passes it up or reports it, and is no site. For an `opt*` getter, only the FlagError's own branch counts.
   - each call of a helper that swallows a getter's error for a flag it is given (`fn text(read, name) -> str: read.getString(name) catch ""`), and of a function that passes its own parameter on to such a helper as the flag's name;
   - `flags.values(...) catch G()`, where `G` is the type the values decode to: every flag silently takes its default.

   They were behind `LSC_FLAG_CATCH_WIDE`, off by default, which is retired. `LSC_FLAG_CATCH=off` still turns the whole check off for one run. `lsc fix --write-baseline flag-catch` now checks every file, since a helper's call can sit in a file that names no getter.
2. **What they see.**
   ```
   main.lsc:7:8: error: flag-catch: main.lsc has 3 sites; lsc-baselines.txt allows 0; `getBool("verbose")`'s FlagError, handled here, hides a misread of this program's own flags; read the command's values with `flags.values` (docs/l8-flags.md), or pass the error up with `!`
   main.lsc:24:7: error: flag-catch: main.lsc has 3 sites; lsc-baselines.txt allows 0; `text` swallows a getter's FlagError for the flag it is given, so this read turns a misread of this program's own flags into its fallback; read the command's values with `flags.values` (docs/l8-flags.md), or let `text` return FlagError
   main.lsc:29:7: error: flag-catch: main.lsc has 3 sites; lsc-baselines.txt allows 0; `flags.values(...) catch` with the values' own defaults ignores the user's invalid input in silence; report the FlagError, which holds that input, and exit non-zero, or pass it up with `!`
   ```
3. **Who it hits.** A program that swallows a getter's error in one of these shapes. Before this change, the repos that use lsc were counted with it on: most had none, and the rest were fixed or counted in their baselines before it became the default.
4. **What to do.**
   - Pass the error up with `!` where the function can return FlagError.
   - In `main`, report it: log `<program>: internal: ` and its message, and return 1. For `flags.values`, a FlagError of kind `"invalidValue"` is the user's: give `flags.refusal(e)`.
   - `lsc fix --flag-catch` rewrites none of these shapes: it moves only an inline `read.getX("n") catch <literal>` onto `flags.values(...)!` (docs/l8-flags.md).
   - To keep a site, count it: `lsc fix --write-baseline flag-catch` writes the lines.
