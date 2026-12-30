---
kind: break
fix: lsc fix
pr: 41384
---

# `@specialize` annotation is retired

1. What changed. Native generics are monomorphized by default, so the unused
   `@specialize` annotation stub is retired. Writing `@specialize` on any
   declaration is now a compile error, and `@specialize` is omitted from the
   known-annotations list.
2. What they see:

   ```
   error: `@specialize` is retired: generics are monomorphized by default; delete it
     help: delete `@specialize`, or run `lsc fix <file>` to remove it
   ```

   On a `const` declaration, it prints the same error with the `const`
   annotation help line.
3. Who it hits. Code with `@specialize` on any declaration. A scan of every
   `.lsc` file in this repository and ten consumer repositories found zero
   uses of `@specialize`.
4. What to do. Run `lsc fix <file>` (rule `retired-specialize`), or delete
   `@specialize` by hand. `lsc fix` removes `@specialize` while preserving
   `///` doc comments, trailing comments, and sibling annotations such as
   `@inline`.

Loud: "`@specialize` is retired: generics are monomorphized by default; delete it"
(`tests/errors/c0-specialize-retired.lsc`).
