---
kind: break
fix: lsc fix
pr: 1080
---

# A Map is written with pairs: `Map("ana": 31)`; `lsc fmt` and `lsc fix` rewrite `Map([("ana", 31)])`

1. What changed. `Map(...)` takes pairs, `key: value`, as in
   `Map("ana": 31, "bo": 40)` and `Map<String, int | null>("a": 1)`
   (the trailing-blocks design, section 9).
   A pair means what the tuple `("ana", 31)` in `Map([...])` meant: each
   key and value runs once, in order, and a repeated key keeps its first
   place and its last value. `Map(xs)` still takes a List that code
   builds, and `Map<K, V>()` is still empty. A List of tuples written out
   in full is the old spelling: `lsc fmt` and `lsc fix` write
   `Map([("ana", 31), ((1, 2), 0)])` as `Map("ana": 31, (1, 2): 0)`, and a
   key that is a bare name keeps its parentheses, `Map((ana): 31)`. The
   program is the same: the two spellings parse to the same tree. And
   inside brackets, a line that starts with a tuple at an item's own
   indentation starts the next item, so `(2, 1): "b"` under `(1, 2): "a"`,
   or `("b", 2)` under `("a", 1)` in a List, needs no comma; M19 refused
   such a line as ambiguous before.
2. What they see. Nothing that compiled stops compiling but the one at
   the end of this item. Three forms that never compiled get errors that
   say what to write:

   ```
   error: `ana:` is a label, but a Map key is a value: write `"ana": 31` for the String, or `(ana): 31` for the binding
   error: a Map takes pairs or one List of pairs, not both: write each entry as `key: value`, or pass the List alone, as `Map(xs)`
   error: `Map<K, V>(...)` takes pairs, `key: value`: build a Map from a List with `Map(xs)`
   ```

   `Map(a, b)` was the checker's error, `Map(pairs) needs a list of
   pairs`, and is now the parser's, with the same text and place. One
   program that compiled stops: a local or parameter named `Map` that
   holds a function and is called with two or more arguments, as in
   `Map = (l, r) => l + r` and then `Map("a", "b")`, now gets that error
   too, since the parser reads the call before names are resolved.
   Rename the binding.
3. Who it hits. No consumer: four downstream projects and project S
   write `Map([` nowhere. In this repository, the 46 uses in `.lsc`
   files and 11 in Rust tests' programs are rewritten: by `lsc fix`, and
   by hand where it does not reach, such as a help test that is meant
   not to compile.
4. What to do. Nothing; run `lsc fix` or `lsc fmt` to take the short
   form.
