---
kind: behaviour
fix: none
pr: 4531
---

# On node, a pipe-case `| == v` on an `int` subject that holds a `number` matches as native does

1. What changed. A pipe-case `if` whose subject is an `int` that the
   node target holds as a JS `number`, as arithmetic the checker bounds
   (`xs.length() + 1`), compared it with a 64-bit value (a parameter, a
   field) by `===`, a `number` against a `bigint`, which never holds: the
   `| == v` case never ran, and `| != v` always did. Now the comparison
   takes the subject's own representation, as `==` outside a pipe case
   does, so node runs the case native runs. The same holds for a local
   `int` that now runs as a `number` (src/jsgen/int_locals.rs).
2. What they see. On node:

   ```
   fn cased(xs: List<int>, five: int) -> String:
     if xs.length() + 1:
       | == five: "five"
       | else: "other"
   ```

   `cased([3, 5, 7, 5], 5)` gave `other` on node and `five` natively; now
   it gives `five` on both.
3. Who it hits. Only node and page builds. A search of our downstream
   projects and this repository's lib/ and examples/ for a
   pipe-case `if` whose subject is arithmetic, a `.length()` or an
   `int(...)` conversion, followed by a `| ==` or `| !=` case, finds none.
4. What to do. Nothing: the node build now does what the native build
   always did.

## Behaviour change

On node, a pipe-case `if` on an `int` subject held as a JS `number` (as
`xs.length() + 1`) compared a `| == v` case with a 64-bit `v` by `===`,
which never matched, so the case native runs was skipped (next release).
Now it runs, as natively.

Not loud: ☑️ the node build now prints what the native build of the same
program always printed (tests/programs/int-locals-numbers.lsc's `cased`),
so no compile error has anything to point at (the maintainers' call, Nov 9).
