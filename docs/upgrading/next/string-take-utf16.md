---
kind: new
fix: none
pr: lsc/take-utf16-1
---

# `s.takeUtf16(n)` keeps the start of a String that fits n UTF-16 units

1. What changed. `s.takeUtf16(n)` is the longest start of `s` of at most
   `n` UTF-16 code units, as JavaScript's `length` counts them (a code
   point above U+FFFF counts 2), and it never cuts a surrogate pair: where
   a pair straddles the cut it stops one unit short, on a whole character.
   `"😀a".takeUtf16(1)` is `""`, `"😀a".takeUtf16(2)` is `"😀"`; `n` of 0 or
   less gives `""`, and `n` past the length gives `s`. It is the same on
   native and on node, and a String never holds a lone surrogate, so
   neither does the result (`lsc doc strings`).
2. What they see. A new method; nothing that compiled changes what it
   does. The `help:` line that lists a String's methods under "unknown
   method" lists `takeUtf16` too.
3. Who it hits. Beside a function of yours named `takeUtf16` that takes a
   String, `s.takeUtf16(n)` is now an error that names both, and `lsc
   migrate` writes it as `takeUtf16(s, n)`
   (docs/upgrading/next/builtin-methods-win.md).
4. What to do. Nothing. A helper that clips by UTF-16 units by hand can
   give way to it. It is not `takeChars(n)`, which counts code points: on
   a text with astral characters the two differ.
