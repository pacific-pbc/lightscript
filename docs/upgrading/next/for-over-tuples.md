---
kind: new
fix: none
pr: 1040
---

# `for (a, b, c) in rows` takes each tuple of a list apart

`for (a, b, c) in rows` and `for a, b, c in rows` take each tuple of a
list apart, with 2 to 8 names. `for (k, v)
in m` is `for k, v in m`; it was an error with a help line. A list
comprehension's `for` still takes one name or two.
