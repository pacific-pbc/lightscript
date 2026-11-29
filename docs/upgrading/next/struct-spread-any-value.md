---
kind: new
fix: none
pr: 1040
---

# `S(...value, x: 1)` takes any value after `...`

`S(...value, x: 1)` takes any value after `...`, as `S(...load(), x: 1)`,
which is read once: the struct itself,
another struct with the fields, an interface value, or the struct with
other type arguments. Each field it copies must fit the literal's,
range included: an `int` does not fill an `int in 0..100` field, and
the error names the field. It took only a name or a field path. A value
that waits for I/O is bound first: `v <= load(path)`, then
`S(...v, x: 1)`; the error says so. With a spread, every field the
literal does not name comes from the value, even one with a default.
A `gpu` function takes only a name or a field path after `...`, and
`task S(...load(), x: 1)` is the error any struct literal is,
``task` needs a function call`.
