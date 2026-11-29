# M20: tuples, maps from pairs, and `for k, v`

The design is the gavel of Sep 28 2026, "tuples ok", from the
collections and task lists design,
with its follow-up (`for k, v in m:`, `_` to ignore a part).

## Tuples

1. `(a, b)` is a tuple value of type `(A, B)`; `(a, b, c)` has three
   parts. A tuple has 2 to 8 parts. `(a)` stays a parenthesized expression,
   and there is no one-part tuple.
2. A tuple is a value, as a struct is: assignment copies it, and it may
   hold any type, including lists and maps.
3. Destructuring: `(k, v) = pair` binds each part; `_` ignores one:
   `(_, v) = pair`. The number of names must equal the number of parts.
4. Parts are read by destructuring only; there is no `pair.0`.
   Destructuring also binds in three more places:
   - a closure's parameter, `ps.sortedBy(((name, _)) => name)`, and
     `(total, (_, n)) => total + n` for a second parameter that is a pair;
   - a `for` head's part after its first name,
     `for i, (k, v) in xs.enumerate():`;
   - a waited tuple, `(a, b) <= f()`.

   `lsc fix` writes a closure that reads a parameter only by parts,
   `p => p.0` or `(a, b) => b.1.compare(a.1)`, on one line or across its
   body's lines, with the pattern, `((first, _)) => first`
   (`closure-tuple-parts`); a bind of one part, `n = result.0`, as
   `(n, _) = result`, joining the same tuple's binds on the lines right
   after it (`tuple-part-binds`); and a function's tuple parameter read
   only by parts as a destructuring on its body's first line
   (`tuple-param-parts`); and a loop variable or a binding read only by
   parts, `for t in ts:` with `t.0` and `t.1`, as
   `for (first_t, second_t) in ts:`, where no use of the name in its scope
   is anything else and the file shows how many parts the tuple has
   (`tuple-var-parts`).
5. Tuple types work wherever a type is written: `List<(String, int)>`,
   `fn split(s: String) -> (String, String)`.
6. Two tuples compare with `==` when every part does.
7. A tuple may not hold a `Task<T>` (M18, "Where a task may live").
8. A tuple has `Order` when every part has `Order`, and is a `Key` when
   every part is a `Key` ([M22](m22-interfaces.md), "Implemented behavior and choices", item 7). It
   compares lexicographically, part by part, left to right, so
   `pairs.sortedBy(p => p)` and `Map<(String, int), V>` work.

## Maps from pairs

1. `Map(pairs)` builds a `Map<K, V>` from a `List<(K, V)>`. A later key
   replaces an earlier one, as `now m[k] = v` does. The map's order is the
   order in which each key first appears.
2. `m.entries()` yields `List<(K, V)>` in insertion order.

## `for k, v`

1. `for k, v in xs:` destructures each item of a list of pairs;
   `for k, v in m:` loops over `m.entries()`.
2. `_` ignores a part: `for _, v in m:`.
3. The same form works in a collection `for` (M19):
   `[for k, v in m: k + "=" + v]`.

## Tests

1. Programs in tests/programs print their `// expect:` lines, covering
   each rule, including nested tuples, tuples in lists and as return
   values, `Map(pairs)` with a repeated key, and `for k, v` over a list and
   a map.
2. Programs in tests/errors fail with their `// error:` text: a count
   mismatch in destructuring; `pair.0`; a one-part `(a,)`; nine parts; a
   task in a tuple; `for k, v` over a list whose items are not pairs.
3. `lsc fmt` keeps each form, and the AST comparison of M17 holds.

## Implementation choices

1. Tuples, tuple types, and tuple binding patterns keep commas, including
   across lines. A trailing comma is valid for two to eight parts. M19's
   newline separators continue to apply to its listed forms.
2. Destructuring uses a flat list of names and binds constants. `_` creates
   no binding. Pair loops require exactly two parts; a one-name map loop
   continues to visit keys. Nested tuples use successive destructuring.
3. Tuple equality applies the existing comparison rules to corresponding
   parts, recursively. `!=` is also supported. This adds no comparison
   operation for lists, maps, structs, or other noncomparable parts.
4. M19's ambiguous-line diagnostic still applies to a tuple after a
   complete expression, including a declaration's right-hand side. Use
   `return (a, b)` for such a return. A following `(a, b) = value` is
   unambiguous and starts a new declaration. Changed on Oct 13 2026:
  at statement level, a tuple line
   such as `(a, b)` starts a new statement, so a block may end with one.
5. Inferred integer parts use their full integer type, as inferred list
   elements do. Explicit annotations retain their ranges. Tuple values
   permit per-part union injection and range widening; existing list and map values
   still require compatible element layouts.
