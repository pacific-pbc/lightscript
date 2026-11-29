---
kind: new
fix: none
pr: 1040
---

# Two messages call a plain binding an immutable binding, not a constant

Two messages now call a plain binding, `x = 1`, an immutable binding,
not a constant, which now means a `const`: ``cannot reassign `x`: it is
an immutable binding; declare it with `let` `` and ``x` is already
declared as an immutable binding``. A `mut` binding, which changes in
place, gets its own: ``xs` is already declared as a `mut` binding,
which changes in place but is not reassigned; to reassign it, declare
it with `let mut xs = ...` and write `now xs = ...``. Nothing else
about them changed. `lsc check` now shows another module's types in
its warnings as `lsc build` does, `shapes.Sq`.
