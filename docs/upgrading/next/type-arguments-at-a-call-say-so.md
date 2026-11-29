---
kind: new
fix: lsc fix
pr: 20836
---

# Type arguments written at a call get their own error, and `lsc fix` writes a generic struct literal's binding type (`typed-construction`)

1. What changed. A call with its type arguments written, as
   `openRecords<State>("x")` or a generic struct's literal
   `Records<State>(dir: "x")`, was the parse error "comparison operators
   cannot be chained; use `and`". LightScript has no explicit type
   arguments at a call, so the error now
   says that, and its help writes the type where the value goes, as
   `r: Records<State> = openRecords(...)`. For a type's literal in a
   plain binding, `r = Records<State>(dir: "x")` (or with `let` or
   `mut`), where the literal is the binding's whole value, `lsc fix`
   writes `r: Records<State> = Records(dir: "x")`. Three shapes that were
   the same chain error get errors of their own too:
   1. `List<(str, str)>()` and `List<time.Timestamp>()` get the
      empty-list error that `List<int>()` gets ("is not a constructor"),
      and `lsc fix` writes `xs: List<(str, str)> = []` and
      `xs: List<time.Timestamp> = []`, a module's type nested in another
      too, as `List<Map<str, time.Timestamp>>`.
   2. `Iterator<int>(next: ...)` says `Iterator<int>` is an interface,
      not a constructor, with the `impl Iterator<int>` struct and
      generator forms.
   3. A type with a unit where a value goes, as `Money<usd>(n * 100)`,
      `Money<usd>.fromMinor(c)` or `num.to(int<g>, saturate)`, says it is
      a type, with the help `n * 0.01_usd` for money and `n * 1_g` for a
      unit.
   lsc/json's `json.decode<T>(text)` and `json.encode<T>(value)`,
   `Map<K, V>()`, `Set<T>()` and `Channel<T>(capacity: n)` are
   unchanged.
2. What they see. "`openRecords<State>(...)`: LightScript has no explicit
   type arguments at a call; a generic call takes them from its
   arguments and from the type it is expected to have", with a help
   line; `lsc fix` reports the rule `typed-construction`.
3. Who it hits. Nobody's working program: each file it touches failed to
   parse.
4. What to do. Run `lsc fix <file>` for a struct's literal; for a
   function's call, write the type on the binding, as the help shows.
