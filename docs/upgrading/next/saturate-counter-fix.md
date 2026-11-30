---
kind: new
fix: lsc fix
pr: 1250
---

# `lsc fix` writes `saturate` at a plain `int` counter's step, with a note

From `lsc/fr-saturate` (decision 4 of Nov 5).

1. New, and no program that compiles changes: where the checker cannot
   prove that a counter's `now n = n + 1` fits, `lsc fix` writes
   `now n = n.add(1, saturate)` and prints a note, `<file>:<line>:
   note: ...`, on the terminal and under the edit in its log: the call
   stops at `int.max` instead of overflowing, and if reaching it is a
   bug, write `n.add(1, checked)` and handle `null`. The last line counts
   the edits with a note. lsc-89a37e35's `lsc migrate` makes the same
   edit and prints the same note (rule `saturate-counter`).
2. Only a counter that cannot reach `int.max` within 9.2 × 10^18 steps
   qualifies: a `let` local of the function, `int` or `int64` with no
   range, started at a literal from -2^53 to 2^53, declared once, and
   written only by `now n = n + 1` or `now n = n.add(1, saturate)`.
   Every other overflow error stays an error, with its help line naming
   `wrap`, `saturate` and `checked`: a decrement, a reset, another step,
   a step or start from input, a field, another integer type, or a
   program with its own function named `add` (docs/reference.md,
   "Commands", item 9.9).
3. `x.abs()`'s overflow error now has a help line too: "name what
   happens on overflow: `x.abs(wrap)`, `x.abs(saturate)`, or
   `x.abs(checked)`", in lsc and lsc2.
4. Code an older lsc accepted and this one refuses at such a counter
   gives the same value on every step where `n + 1` fits; it differs
   only where `n + 1` would overflow, and the note says so at each edit.
