---
kind: new
fix: lsc fix
pr: 16023
---

# `lsc fix` writes a JavaScript or Python method name as LightScript's (`foreign-method-names`)

1. What changed. `n.toString()`, `s.toUpperCase()`, `set.contains(x)`
   and the like on a built-in receiver were each an "unknown method"
   error whose help named the method to write, one call per build. `lsc
   fix` now writes every such call at once, with the same arguments:
   `toString` of a number or `bool` is `text`; a string's `toUpperCase`
   and `toUpper` are `upper`, `toLowerCase` and `toLower` are `lower`,
   `replaceAll` is `replace`, `startswith` and `endswith` are
   `startsWith` and `endsWith`, `strip`, `lstrip` and `rstrip` are
   `trim`, `trimStart` and `trimEnd`, and `includes` is `contains`; a
   list's `includes` is `contains`; a set's `contains` and a map's
   `containsKey` are `has`; and `len` and `size` of a list, set or map
   are `length`. Where the call is a statement of its own on one line,
   outside every bracket, and its receiver is a plain name, a map's
   `m.set(k, v)` is `now m[k] = v` and a list's `xs.append(x)` is `now
   xs.push(x)`. A string's `isLetter`, `isAlpha`, `isDigit`, `isDecimalDigit` and
   `isWhitespace` are `s.length() > 0 and s.codePoints().all(cp =>
   cp.isLetter())` and so on, where the receiver is a name and the result
   is used (the empty string is false, as in Python; `isWhitespace` is
   Unicode White_Space, as Rust's `is_whitespace` is; Python's `isspace`
   also counts U+001C to U+001F, Kotlin's counts those four and leaves out
   U+0085, and Java's leaves out U+0085 and the no-break spaces and counts
   those four). On a union, as `String | null`, nothing is written. The error's help now says that `lsc fix` makes the edit.
2. What they see. The same error from `lsc check` and `lsc build`, with
   one more help line; `lsc fix` reports the rule `foreign-method-names`.
3. Who it hits. Nobody's working program: each call it writes was an
   error.
4. What to do. Run `lsc fix <file>` where the check names one of these
   methods. `substring` and a string's `len` and `size` are not written:
   JavaScript and Python count other units than `length()`'s UTF-8 bytes,
   and the help names the calls for each count.
