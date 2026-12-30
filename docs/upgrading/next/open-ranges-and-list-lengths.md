---
kind: new
fix: none
pr: 38215
---

# `str in 1..` and `List<T> in 1..3`: open ranges and list length ranges

A range type may leave its upper bound off: `str in 1..` is a `str` of
at least 1 byte, with no upper bound but a plain `str`'s, and
`int in 0..` ends at `int`'s largest value. A `List` takes a length
range after its `>`: `List<str> in 1..3` and `List<T> in 1..`, beside
an element's range as in `List<int in 0..9> in 1..`. `json.decode<T>`
refuses a list whose count is outside its range, with the problem at
the list, and `lsc schema` writes `minItems` and `maxItems`; for
`str in 1..` it writes `minLength` with no `maxLength`. `in` binds
tighter than `|`, so `str in 1.. | null = null` is a nullable ranged
string. A list's range is its JSON form's: the checker reads the type
as `List<T>`, and `encode` writes what the value holds. A field's
default on a ranged list is a list literal with a count in the range,
or `null` for `List<T> in 1.. | null`. Nothing that
compiled before changes (docs/l1-json.md, "Shapes").
