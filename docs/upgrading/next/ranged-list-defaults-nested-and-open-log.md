---
kind: new
fix: none
pr: 38372
---

# A ranged list's default is counted inside other lists and in a parameter; `@log` takes an open integer range

1. A default on a ranged list is counted where the list sits inside
   another type, as `List<List<int> in 1..> = [[]]` (each inner list
   against its range, through a `| null` and an alias), and for a
   parameter's default, `fn f(xs: List<int> in 1.. = [])`, an `@op`
   function's included. A list outside its range, or a list that is no
   literal, is a compile error, as for a field's own list
   (docs/upgrading/next/open-ranges-and-list-lengths.md).
2. `@log` takes `uint8 in 250..` wherever it takes `uint8 in 250..255`:
   an open range ends at the type's own most, so the field's values are
   counted as for the closed form.
