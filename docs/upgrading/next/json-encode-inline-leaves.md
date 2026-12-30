---
kind: new
fix: none
pr: 38061
---

# `json.encode<T>(value, indent: n, inline_leaves: true)` keeps lists and objects of scalars on one line

`json.encode<T>(value, indent: n, inline_leaves: true)` lays the text
out as `indent: n` does, except that each list or object whose items
are all scalars (strings, numbers, bools and nulls) is written on one
line, spaced: `"tags": ["ops", "disk"]`, `"limits": {"critical": 3}`.
One that holds a list or an object, an empty one included, is laid out
as before, and an empty one stays `{}` or `[]`. `inline_leaves:` goes
only after `indent:`; elsewhere it is a compile error. Nothing that
compiled before changes: a program that laid out such text by hand can
drop its pass when the shapes match (docs/l1-json.md, "Scalar lists
and objects on one line").
