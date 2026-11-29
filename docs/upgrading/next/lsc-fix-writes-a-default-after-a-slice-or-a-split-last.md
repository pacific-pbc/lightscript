---
kind: new
fix: lsc fix
pr: 29988
---

# `lsc fix` writes `?: ""` after a `slice` or a `split`'s `last` that a `str` binding takes (`null-string-default`)

1. What changed. A program written as Python or JavaScript takes a
   string from `s.slice(n)` or from the last piece of `s.split(sep)` and
   calls a method on it. Here the first is `str | null` (`null` for a start
   past the end of the text) and the second is `str | null` too (`last`
   and `first` give `null` for an empty list), so the first method call is
   the error "unknown method `length` for `str | null`". `lsc fix` now
   writes `?: ""` after the call in the binding, so the name is a `str`:
   `let tld = parts.last()` is `let tld = parts.last() ?: ""`. It writes
   it only where the source language's meaning is that. For `slice`: one
   argument, a literal of 0 or more, or a name bound once to such a
   literal or to an `if` of them, so a start past the end reads `""` as it
   does there. For `last` and `first`: a list bound once to
   `s.split("sep")`, the separator a non-empty string literal, and never
   changed, or `s.split("sep").last()`; such a `split` gives at least one
   piece, so the call is never `null`. (An empty separator on an empty
   text gives no piece, so it is not written.) A negative or unknown start
   (Python reads a negative one from the end), a two-argument `slice`, a
   name written again with `now`, tested against `null`, bound with a type
   or `mut`, or a binding that is not one statement on its line keeps its
   error. The error's help names the edit and says that `lsc fix` makes it.
2. What they see. The same error from `lsc check` and `lsc build`, with
   one more help line where the rule writes the binding; `lsc fix` reports
   the rule `null-string-default`, and `lsc build` with `LSC_FIX=on` writes
   it too.
3. Who it hits. Nobody's working program: each binding it writes was an
   error at its first call. `slice` counts UTF-8 bytes, so a start inside
   a multi-byte character is `null` here and reads `""` after the fix,
   where Python counts characters.
4. What to do. Run `lsc fix <file>` where the check names it.
