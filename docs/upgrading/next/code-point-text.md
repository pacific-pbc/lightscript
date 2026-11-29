---
kind: new
fix: lsc fix
pr: 20178
---

# `c.codePointText()` turns a code point back into its character

1. What's new. Every integer type has `c.codePointText()`, which gives
   `str | OutOfRange`: the one-character `str` whose code point is `c`,
   or `OutOfRange` for a negative value, a surrogate (U+D800 to U+DFFF)
   or one past U+10FFFF. It is the way back from `s.codePoints()`, so
   `for c in s.codePoints(): now out = out + c.codePointText()!` gives
   `s` again; `char'A'.codePointText()` is `"A"`, and a `uint8` of 233
   gives `"é"` (`lsc doc strings`, item 8). Before, there was no way to
   make a `str` of a code point.
2. What they see. Python's `chr(c)` and JavaScript's
   `String.fromCodePoint(c)` get a help line that says to write
   `c.codePointText()`, and `str(c)`'s help names it beside `x.text()`.
3. What to write. Nothing, unless the program has its own function
   `codePointText` that takes an integer. Then `c.codePointText()`, which
   called that function, is an error that says to write
   `codePointText(c)`, and `lsc fix` writes it so (rule
   `own-code-point-text`); or rename the function to call the built-in.
