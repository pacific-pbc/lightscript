---
kind: new
fix: lsc fix
pr: 40954
---

# `now b.pushCodePoint(c)` appends a code point's UTF-8 directly to `Bytes`

1. What's new. `Bytes` has `now b.pushCodePoint(c)`, which takes any plain
   integer type and returns `null | OutOfRange`: it appends the 1 to 4
   UTF-8 bytes of scalar code point `c` directly into `b` without
   allocating an intermediate `str`, or returns `OutOfRange` and leaves
   `b` unchanged for a negative value, a surrogate (U+D800 to U+DFFF) or
   one past U+10FFFF (`lsc doc bytes`). A prior bounds proof on `b[i]`
   still holds after it.
2. What they see. Passing a `str` or `Bytes` to `now b.pushCodePoint(x)`
   gets a help line pointing to `now b.pushUtf8(s)` or
   `now b.append(other)`.
3. What to write. Nothing, unless the program has its own function
   `pushCodePoint` that takes `Bytes`. Then `now b.pushCodePoint(c)`,
   which called that function, is an error that says to write
   `pushCodePoint(mut b, c)`, and `lsc fix` writes it so (rule
   `own-push-code-point`); or rename the function to call the built-in.
