---
kind: break
fix: none
pr: 2844
---

# A change through a binding that `is` narrowed to an error family's member is a compile error

1. What changed. A binding whose type holds an error family, as `int |
   Fail` or `Fail` where `Fail` is an `error interface`, and that a test
   such as `e is Bad` narrowed to one of the family's member structs, is
   read, not changed, as a binding narrowed inside an interface value
   already was. `now e.xs.push(3)`, `now e.n = 5`, a `mut self` method
   call such as `now e.grow()` and a `mut e` argument on it are refused,
   by lsc and lsc2 alike, after `if e is Bad:` or in a `| is Bad:` arm,
   and for the built-in `IoError` family too. In a generic body, as
   `fn grow<T>(x: T)` with `mut y = x` and `if y is Bad:`, the change is
   refused where a call makes `T` such a type, as `grow(make(1))` does
   when `make` returns `int | Fail`. Before, the Rust lsc built
   them. On native the change was lost, since the family value holds its
   member as it was made, and the program could then die (exit 1) at its
   next read of the field. With `--target node` the binding kept the
   change. In code that isn't generic, lsc2 stood aside, so the front
   door ran the Rust lsc; in a generic body, lsc2 built it too and lost
   the change the same way.
2. What they see.

   ```
   error: `e` is a `Fail | int` that holds a `Bad`, which cannot change in place
     help: bind a copy and change that: `mut copy = e`
   ```

   In a generic body, the error names the call that gives the body
   those types:

   ```
   error: `y` is a `Fail | int` that holds a `Bad`, which cannot change in place; a call of `grow` from `main` gives it those arguments
     help: bind a copy and change that: `mut copy = y`
   ```
3. Who it hits. Code that changed a family's member in place through a
   narrowed binding. On native that never worked: the change was lost
   every time. Code built with `--target node` kept the change in the
   binding, and now fails to build.
4. What to do. Bind a copy, as the help says, and change the copy:
   `mut copy = e`, then `now copy.xs.push(3)`. The copy is a struct of
   its own (tests/programs/family-narrowed-copy.lsc). To keep the change
   in the binding, put the copy back. A `Bad` fits `int | Fail`, and a
   `let` or `let mut` binding may take a new value:

   ```lsc
   let e = make(1)
   if e is Bad:
     mut copy = e
     now copy.xs.push(3)
     now e = copy
   ```

   Later reads of `e` see the change; another binding that held the same
   value still reads it as it was made
   (tests/programs/family-narrowed-copy-back.lsc). In a generic body,
   change a copy the same way (`grownCopy` in
   tests/programs/generic-family-narrowed-change.lsc): a `Bad` doesn't
   fit the binding's `T`, so it can't go back there.
