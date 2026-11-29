---
kind: behaviour
fix: none
pr: 25044
---

# A local bound from a field that nothing in its scope writes reads the field in place

1. What changed.
   1. `x = p.f` (a plain binding, not `let` or `mut`, of a field read
      down to a parameter or a `let` or `mut` local) no longer copies the
      field and counts its buffers where nothing in `x`'s scope can write
      `p.f`: `x` reads the field where it lies. What a program prints and
      returns is unchanged; it does less work.
2. What to do.
   1. Nothing. If a program built with this release behaves differently
      from one built with `LSC_BORROW_FIELDS=off`, that is a bug: rebuild
      with `LSC_BORROW_FIELDS=off` to get the old code back, build once
      with `LSC_BORROW_FIELDS=check` to have the program name the binding
      whose field changed, and file the issue.

## Behaviour change

A local bound from a field that nothing in its scope writes reads the
field where it lies instead of a copy of it; what a program prints and returns is the
same.

Not loud: ☑️ no program's output changes, so there is nothing for a
compile error to catch; tests/compiler_lsc2_compare.rs part 6 builds
every test program with `LSC_BORROW_FIELDS` on, off and check and holds
their output the same, and `LSC_BORROW_FIELDS=off` is the kill switch.
