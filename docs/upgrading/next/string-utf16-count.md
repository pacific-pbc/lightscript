---
kind: new
fix: none
pr: lsc/frontend-ui-css-1
---

# `s.utf16Count()` counts a String's UTF-16 code units

1. What changed. `s.utf16Count()` is `int in 0..2147483647`: the
   UTF-16 code units of `s`, as JavaScript's `length` counts them, so a
   code point above U+FFFF counts 2. `"héllo".utf16Count()` is 5 and
   `"a😀".utf16Count()` is 3 (`lsc doc strings`). It is the same on
   native, where it counts without allocating, and on node, where it is
   the String's own `length`.
2. What they see. A new method; nothing that compiled changes what it
   does. The `help:` line that lists a String's methods under "unknown
   method" lists `utf16Count` too, and `s.utf16Length()`, `s.jsLength()`
   and names like them suggest it.
3. Who it hits. Beside a function of yours named `utf16Count` that takes
   a String, `s.utf16Count()` is now an error that names both, and
   lsc-89a37e35's `lsc migrate` writes it as `utf16Count(s)`
   (docs/upgrading/next/builtin-methods-win.md). No such function is in
   the lightscript checkout or three downstream ones.
4. What to do. Nothing. A helper that counts UTF-16 units by hand can
   give way to it, as one bundled example's `utf16Length`, `jsLength` and
   `facesJsLength` have.
