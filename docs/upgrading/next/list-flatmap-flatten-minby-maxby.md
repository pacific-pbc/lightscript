---
kind: new
fix: lsc migrate
pr: lsc/stdlib-fluent-s1
---

# Lists gain `flatMap`, `flatten`, `minBy` and `maxBy`

1. What changed (the fluent-collections design,
   stage 1). `xs.flatMap(x => ys)` joins the lists a closure gives, in
   order; `xss.flatten()` joins a `List<List<T>>` one level deep;
   `xs.minBy(x => key)` and `xs.maxBy(x => key)` give the first element
   with the least key and the first with the greatest, as `T | null`
   (`lsc doc lists`). Each closure runs once for each element, in order,
   and may wait, as `map`'s may. `min()` and `max()` on elements that do
   not fit `Order` now name `minBy` and `maxBy` in their help.
2. What they see. The list of a List's methods under "unknown method"
   names them. Beside a function of yours of one of those names that
   takes the List, a method call of the name is the error every built-in
   method gives there, and lsc-89a37e35's `lsc migrate` writes the plain
   call:

   ```
   error: `ns.maxBy(...)` is `List<int>`'s built-in method `maxBy`, not your function `maxBy`, which takes this receiver too
     help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `maxBy(ns, ...)`; lsc-89a37e35's `lsc migrate` wrote it so in code written for an earlier lsc
   ```

3. Who it hits. No one found. A scan of lightscript, two downstream projects and
   project Z at their main branches on Nov 8 2026 found one function of
   these names that takes a List, a downstream
   `flatten(blocks: List<Parsed>, parent: String)` in
   docs/blocks.lsc, and it is called plainly,
   `flatten(parsed, "")`, which is unchanged.
4. What to do. Nothing for a plain call. For a method call that reached
   your function, run `lsc migrate`, or write the plain call the help
   names, or rename your function to call the built-in method.

