---
kind: break
fix: none
pr: 2890
---

# A generic binding narrowed to the struct inside an interface value cannot change in place

1. What changed. A binding narrowed to the struct inside its interface
   value, as `x is State` on a `Session` narrows it, was already refused
   a change in place: `` `x` is a `Session` that holds a `State`, which
   cannot change in place ``. Where the binding's declared type is a type
   parameter, as in `fn grow<T>(x: T)` with `mut y = x` and `if y is
   Sq: now y.side = 5`, the checker saw no interface, so it built the
   program. A call that makes `T` an interface that may hold the struct,
   as `grow(sq as Shape)`, then changed the `Sq` inside the interface
   value: the native build crashed (SIGSEGV), and on node a later call
   of an interface method threw a `TypeError`. Now each such call is a
   compile error at the change, naming the call or the route (a method
   table, a bound, a `for` loop or an f-string) that gives the
   instance its types: `` `y` is a `Shape` that holds a `Sq`, which
   cannot change in place; a call of `grow` from `main` gives it those
   arguments ``. A changing method on one of its fields, as `now
   y.marks.push(1)`, is refused the same way. Calls that make `T`
   something else, as `grow(Sq(side: 1))`, `grow(3)` or a union of
   structs, build and run as before.
2. Who it hits. A program with such a call built, then crashed
   natively whenever the change ran, and on node changed a copy, so a
   value it returned broke later calls. A call whose interface value
   never held the struct, so that the change never ran, also built and
   ran, and is now refused too, as the same change is where the
   interface is written. No consumer project was searched for one.
3. What to do. Change a copy, as the error's help says: `mut copy = y`
   inside the test's block, then `now copy.side = 5`, and return or use
   the copy. `lsc fix` does not rewrite it: whether the change was meant
   to reach the caller's value is the program's choice.
