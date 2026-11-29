---
kind: new
fix: none
pr: 3771
---

# `xs.each(): x =>` visits every element of a List, Set, Map, Seq or Iterator

1. What changed (the block calls in expressions design).
   `each` is a built-in method of `List<T>`, `Set<T>`,
   `Seq<T>` and `Iterator<T>` that takes a block of one parameter, and of
   `Map<K, V>`, whose block takes the key and the value:
   `ages.each(): (name, age) =>`. A struct that implements an
   `Iterator<T>` and has no method `each` of its own gets it too, as does
   a type parameter bounded by one. A List of pairs, as
   `xs.enumerate()` gives, passes its block one pair. The call is the
   loop `for x in xs:` (`for k, v in m:`) over the same value, in both
   compilers and on every target, so it visits the same elements in the
   same order at the same cost. Its block's `return` and `!` leave the
   function that wrote it, as in every block. A `break` or `continue` in
   it, outside a loop of the block's own, is an error that says to loop
   with `for`, since the call runs the block once for every element:

   ```
   main.lsc:6:19: error: an `.each` block runs once for every element and cannot stop early or skip one
     help: loop with `for row in rows:` to use `break` or `continue`
   ```

   It gives no value, so it is a statement of its own; in a value's
   place it is an error (`xs.each` gives no value, so it is a statement
   of its own). Bytes, String and Channel have no `each`: `for` is the
   loop there.
2. What they see. A new method; nothing that compiled changes meaning.
   `each` was an unknown method on all five types, so the one call that
   compiled before, `xs.each(...)` beside your own function `each` that
   takes `xs`, is now an error that names both (docs/upgrading/next/each-beside-your-own-each.md).
3. Who it hits. No one: no `.each(` call on these types in the
   lightscript or downstream checkouts.
4. What to do. Nothing. Write `xs.each(): x =>` for a pass over every
   element, and `for x in xs:` for a loop that can stop early or skip one.
