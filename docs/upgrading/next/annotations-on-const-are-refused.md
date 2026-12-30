---
kind: break
fix: lsc fix
pr: 41191
---

# Annotations before `const` declarations are refused

1. What changed. Every annotation before a `const` declaration is now a compile
   error, derived from `annotationTargets`. Previously only `@inline` and
   `@specialize` were refused on `const`; every other annotation (such as
   `@deprecated`, `@wire`, `@check`, `@op`, or an unknown annotation) on the
   line above a `const`, or before `pub const` on its line, was silently
   dropped; one before a plain `const` on its line was a parse error. Doc
   comments (`///`) on `const` remain accepted as before.
2. What they see:

   ```
   error: `@deprecated` goes on an operation or a field; `X` is a const
     help: annotations are not allowed on `const` declarations; delete `@deprecated`, or run `lsc fix <file>` to remove it
   ```

   An unknown or designed annotation on a `const` prints its usual annotation
   error with the same help line.
3. Who it hits. Code with any `@...` annotation before a `const` declaration.
   A scan of every `.lsc` file in this repository and nine consumer
   repositories (22,518 `.lsc` files total) found zero annotations before
   `const`.
4. What to do. Run `lsc fix <file>` (rule `const-annotations`), or delete the
   annotation by hand. `lsc fix` removes the annotation from the `const`
   declaration while preserving `///` doc comments, trailing comments, and
   annotations on non-`const` items.

Loud: "`@deprecated` goes on an operation or a field; `X` is a const"
(`tests/errors/c0-annotation-on-const.lsc`).
