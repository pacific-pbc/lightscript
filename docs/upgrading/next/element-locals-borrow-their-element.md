---
kind: behaviour
fix: none
pr: 29259
---

# A local bound from a list's element that nothing in its scope writes reads the element in place

From the borrow-field-locals design.

1. What changed.
   1. `x = r.get(i) ?: fallback` (a plain binding of an element of a
      list `r` that is a parameter, a `let` or `mut` local, a plain local
      of the function (`LSC_BORROW_CHAINED`), or a field path down
      to one, whose fallback is `return`, `break`, `continue` or
      a String literal) no longer copies the element and counts its
      buffers where nothing in `x`'s scope can write the list: `x` reads
      the element where it lies. What a program prints and returns is
      unchanged; it does less work.
2. What to do.
   1. Nothing. If a program built with this release behaves differently
      from one built with `LSC_BORROW_ELEMENTS=off`, that is a bug:
      rebuild with `LSC_BORROW_ELEMENTS=off` to get the old code back
      (field locals, `LSC_BORROW_FIELDS`, stay as they are), build once
      with `LSC_BORROW_ELEMENTS=check` to have the program name the
      binding whose element changed, and file the issue.
      `LSC_BORROW_CHAINED=off` turns off only the plain-local case (an
      element read through `xs = s.items`, then `xs.get(i)`), and
      `LSC_BORROW_CHAINED=check` checks only it. Unset, it is `check` where
      the build runs in CI (`CI` and the like, as `fixInCiOf` reads them)
      and `on` elsewhere, until a later release turns CI to `on` (planned
      for Dec 12, 2026).

## Behaviour change

A local bound from a list's element that nothing in its scope writes reads
the element where it lies instead of a copy of it; what a program prints and returns is the
same.

Not loud: ☑️ no program's output changes, so there is nothing for a
compile error to catch; tests/compiler_lsc2_compare.rs part 6 builds
every test program with the borrow switches (`LSC_BORROW_FIELDS`,
`LSC_BORROW_ELEMENTS` and `LSC_BORROW_CHAINED`) on, off and check and holds
their output the same, and `LSC_BORROW_ELEMENTS=off` is the kill switch.
