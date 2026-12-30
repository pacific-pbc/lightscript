---
kind: new
fix: none
pr: 41618
---

# `s.byteAt(i)` reads one UTF-8 byte; `s.charAt(i)` reads one Unicode scalar

1. `s.byteAt(i)` returns `uint8 | null`: the byte at UTF-8 byte offset
   `i`, or null for a negative index or one at or past `s.length()`.
   Native reads the buffer in constant time without allocating.
2. `s.charAt(i)` returns `str | null`: the Unicode scalar at character
   index `i`, or null for a negative index or one at or past
   `s.charCount()`. It gives the same text as `s.chars().get(i)` without
   making a list. An astral emoji is one scalar on native and JavaScript.
3. A program with its own function `byteAt` or `charAt` that takes a
   `str`, called as `s.byteAt(i)` or `s.charAt(i)`, now gets the built-in
   collision error. Call yours as `byteAt(s, i)` or `charAt(s, i)`.
   No earlier compiler had these built-ins, so `lsc migrate` does not
   rewrite the calls. The compiler error names the plain call.
4. `s[i]` remains invalid. This addition does not change `lsc fix`'s
   existing string-index rewrites or the results of other string methods.
