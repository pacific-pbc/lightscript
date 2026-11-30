---
kind: break
fix: lsc migrate
pr: 3771
---

# `xs.each(...)` beside your own function `each` that takes `xs` is an error

1. What changed.
   A List, Set, Map, Seq and Iterator, and a struct that
   implements an `Iterator<T>` with no `each` of its own, now have a
   built-in method `each` (docs/upgrading/next/builtin-each.md). A
   built-in method wins over your own function of its name
   (docs/upgrading/next/builtin-methods-win.md), so `xs.each(...)` no
   longer calls your `fn each(xs: List<String>, ...)`. Before, `each` was
   an unknown method there, and the call was your function's. lsc never
   switches it to the built-in method without a word: it is an error.
2. What they see.

   ```
   main.lsc:13:8: error: `words.each()` is `List<String>`'s built-in method `each`, not your function `each`, which takes this receiver too
     help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `each(words): ...`; lsc-89a37e35's `lsc migrate` wrote it so in code written for an earlier lsc
     help: or, to call `List<String>`'s method `each` here, rename your function (`lsc doc names`, "Methods and your own functions")
   ```

3. Who it hits. No one found: a search of the lightscript checkout and a large
   downstream project's finds no `.each(` call of a program's own `each` on these
   types. The programs that define one call it as `each(xs):`, which no
   built-in method reaches, and a struct's own method `each`, as
   `Bag.each`, keeps its calls and its block's `break` and `continue`.
4. What to do. Run `lsc migrate`: its rule `builtin-methods-win` writes
   each such call as a plain call of your function, `words.each(): w =>`
   as `each(words): w =>`, so it keeps calling what it called. To call
   the built-in `each` instead, rename your function.
   Loud: the error above (`tests/help/each-own-function.lsc`).
