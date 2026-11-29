---
kind: new
fix: none
pr: 22254
---

# A List takes `now xs.reserve(n)`

From the language team's goal 6, memory management.

1. What changed. `now xs.reserve(n)` gives a `mut` List room for `n`
   additional elements, so that many pushes don't move it to a larger
   buffer, as Rust's `Vec::reserve` does, and a Map's `reserve` does for
   entries. The elements and their order stay as they were, `n` of 0 or
   less does nothing, and room past what a list can hold (2^31 - 1
   elements), or more than the heap holds, stops the program. Where the
   list shares its buffer with another place, it takes now the copy its
   next push would have made, with the room. On the node target a list
   has no capacity, so the call only runs its operand and goes on.
2. What they see. Nothing changes in a program that does not call it.
3. Who it hits. A program with its own function named `reserve` whose
   first parameter is a List, called as `xs.reserve(n)`: a built-in method
   always wins, so that call is now a compile error that names both
   (docs/upgrading/next/n04-a-method-added-since-rc3-gives-way-to.md).
   The help says to call yours as a plain call, `reserve(mut xs, n)`, or
   `reserve(xs, n)` where yours takes the List without `mut`, and that
   `lsc migrate` does not rewrite it: lsc's last Rust release, whose
   migration that is, has no `reserve`.
4. What to do. Write the plain call the help gives, `reserve(mut xs, n)` or
   `reserve(xs, n)`, to call yours, or rename yours to call the built-in.
