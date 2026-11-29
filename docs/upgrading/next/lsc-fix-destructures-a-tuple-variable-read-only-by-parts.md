---
kind: new
fix: lsc fix
pr: 29093
---

# `lsc fix` destructures a loop variable or binding that is read only by parts (`tuple-var-parts`)

1. What changed. `t.0` is a parse error ("tuple parts are read by
   destructuring"), and `lsc fix` wrote it only for a closure's parameter,
   a bind of one part, or a function's tuple parameter. It now also
   destructures a variable where it is declared, when every use of the
   name in its scope is a part read: `for t in ts:` with `t.0` and `t.1`
   (in a call argument, a condition, an f-string) is
   `for (first_t, second_t) in ts:`, and `d = parse(s)!` read as `d.0`,
   `d.1`, `d.2` is `(first_d, second_d, third_d) = parse(s)!`, with each
   read written as its name; `now x = result.0` reads the name the
   binding gives it. The scope is the loop's body, or the rest of the block
   a binding is written in. It writes only where the file shows how many
   parts the tuple has, as the highest part read does not: a binding of a
   tuple literal; a binding of a call of a function of the file declared
   `-> (A, B, C)`; or a loop over a name every declaration of which in
   the file is `List<(A, B)>`, a list literal of tuple literals or a copy of
   such a list by a method that keeps its elements (`reversed()`,
   `sortedWith(...)`, `filter(...)`, `take(n)`, `slice(a, b) ?: []`), of one
   size, or a `map` whose closure returns a tuple literal; or a binding of
   a call of a method of a type the file declares, `p.parseLine()`, or of
   a string literal's `.cut(sep)` with its `null` taken out. The
   pattern has a name for each part, `_` for a part not read.
2. What they see. `lsc fix` reports the rule it used, and a failed build's
   own fix runs for these (the error's help says "`lsc fix <file>` makes
   this edit" exactly where it writes). A variable that is passed,
   returned, compared or printed whole, captured by a closure, written
   with `now`, declared `mut` or with a type, read with `?.` or as a part
   of a part, or named again by a closure's parameter or a label in its
   scope, or whose tuple's size the file does not show, keeps its error
   and no promise.
3. Who it hits. Nobody's working program: each file it changes failed to
   parse.
4. What to do. Run `lsc fix <file>`.
