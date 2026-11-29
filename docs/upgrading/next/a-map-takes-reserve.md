---
kind: new
fix: none
pr: 20691
---

# A Map takes `now m.reserve(n)`

From the language team's goal 5, lever 1.

1. What changed. `now m.reserve(n)` gives a `mut` Map room for `n`
   additional entries, so that many inserts of new keys grow neither its
   entries nor its index, as Rust's `HashMap::reserve` does
   (runtime/maps.lsc, `mapReserve`); a large map with removed entries may
   still compact as it fills, as it would have. The entries and their
   insertion order stay as they were, `n` of 0 or less does nothing, and
   room past what a map can hold (2^31 - 1 entries) stops the program. On the
   node target a Map has no capacity, so the call only runs its operand.
2. What they see. Nothing changes in a program that does not call it.
3. Who it hits. A program with its own function named `reserve` whose
   first parameter is a Map, called as `m.reserve(n)`: a built-in method
   always wins, so that call is now a compile error that names both
   (docs/upgrading/next/n04-a-method-added-since-rc3-gives-way-to.md).
   The help says to call yours as a plain call, `reserve(mut m, n)`, or
   `reserve(m, n)` where yours takes the Map without `mut`, and that
   `lsc migrate` does not rewrite it: lsc's last Rust release, whose
   migration that is, has no `reserve`.
4. What to do. Write the plain call the help gives, `reserve(mut m, n)` or
   `reserve(m, n)`, to call yours, or rename yours to call the built-in.
