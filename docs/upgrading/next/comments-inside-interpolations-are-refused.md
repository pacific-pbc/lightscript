---
kind: break
fix: none
pr: 41113
---

# Comments inside `${...}` interpolations are a compile error

1. What changed. A comment (`#`, `//`, `###`, `'''`, or `#!`) inside an
   `f'...'` interpolation `${...}` is now a compile error. Previously,
   `Parser.interpolated` lexed the text inside `${...}` with comments
   discarded, so `f'${a#b}'` and `f'${x // 2}'` compiled by silently
   dropping `#b` and `// 2`, while `lsc fmt --write` lexed the same text
   with comments kept and rewrote `${a#b}` to `${a  #b}` past its
   syntax-tree check. String, raw, and char literals inside `${...}` (such
   as `f'${s.contains("#b")}'`, `f'${raw#'a'b'#}'`, and `f'${char'#'}'`)
   continue to compile unchanged because the `#` or `//` is part of the
   literal.
2. What they see.

   ```
   error: comments are not allowed inside `${...}`: move the comment outside the string, or write `\${` to keep literal text
   ```

3. Who it hits. Code with `#`, `//`, `###`, `'''`, or `#!` directly inside
   an `f'...'` `${...}` expression (outside nested string, raw, or char
   literals) — including shell parameter expansions
   (`f'${ORIGIN#https://}'`) or Python floor divisions (`f'${x // 2}'`)
   that previously compiled by accident with their trailing text dropped.
4. What to do. Move any real comment outside the string (for example, bind
   the expression to a local with a comment above it), write `\${` if you
   meant literal shell or template text, or write `x / 2` for integer
   division.
5. Why no `lsc fix` rule (☑️). Deleting `#...` or `//...` inside `${...}`
   is ambiguous: the text may be an accidental shell parameter expansion
   (`${ORIGIN#https://}`), Python floor division (`${x // 2}`), or a real
   comment. Silently dropping the suffix would destroy shell text or turn
   `x // 2` into `x`, so the compiler refuses it loudly and leaves the
   choice to the writer.
