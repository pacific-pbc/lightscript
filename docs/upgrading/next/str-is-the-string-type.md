---
kind: break
fix: lsc fix
pr: 6471
---

# `str` is the string type, so your own top-level `str` is renamed

From the language ergonomics work.

1. What changed. `str` is the built-in string type. `String` names the
   same type until the flag day, when it becomes an error, so code that
   writes `String` compiles as it did. Messages show the type as `str`
   whichever spelling the code used: "expected `int`, found `str`".
   `str` is a built-in name, so a program's own top-level item named
   `str`, such as a `fn str` helper, is an error, and so is a type
   parameter or an import bound to the name `str`; a field, a parameter
   or a local may still be named `str`.
2. What they see.

   ```
   main.lsc:4:1: error: `str` is a built-in name, so your `fn str` cannot take it: rename yours
   ```

3. Who it hits. Seven `fn str` helpers in LightScript (renamed in this change)
   and six in downstream projects (in six different folders), from a search of the checkouts.
4. What to do. `lsc fix` renames a top-level item, or an import bound
   as `str`, with every use (a `fn str` becomes `myStr`); rename a type
   parameter named `str` by hand (none in LightScript or downstream projects). To
   write the new spelling ahead of the flag day, `lsc fix --str`
   rewrites `String` to `str` in every type position.
