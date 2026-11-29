---
kind: break
fix: lsc fix
pr: 3156
---

# A generator cannot take any parameter `mut`

From a generator follow-up.

1. What changed. A generator runs on its own copy of each argument,
   `self` too (docs/m25-generators.md, item 7), so its writes to a
   parameter it took `mut` never reached the caller, whatever its type:
   a `List` it pushed to, `Bytes`, a struct whose field it set, a type
   parameter's value, or `mut self`. lsc built such a program, and the
   caller's value came back unchanged. An earlier change refused a `Map` or `Set`
   (docs/upgrading/next/a-generator-cannot-take-a-map-mut.md); both
   compilers now refuse every parameter `mut` when they check the
   program, with the same error.
2. What they see.
   ```
   error: a generator cannot take a `mut` parameter: its writes to `xs` would not reach the caller
     help: a generator works on its own copy of each argument: take `xs` without `mut`, and bind `mut xs_copy = xs` in its body to change the copy; `lsc fix` does this
   ```
3. Who it hits. No one found outside this repo: a search of our
   downstream projects finds no generator that takes a
   parameter `mut`. In this repo, lib/, tools/ and compiler/ have none;
   four test programs had one, five generators in all, and now take the
   copy.
4. What to do. Run `lsc fix`. It takes each such parameter without
   `mut`, and where the body changes it, binds `mut xs_copy = xs` first in
   the body and changes the copy, which is what the generator did before
   (tests/programs/generator-mut-copy.lsc). A body that only reads the
   parameter keeps its text. Each call's `mut ys` for it becomes `ys`,
   and a `mut self` method's `now c.items()` becomes `c.items()`. If the
   caller meant to see the writes, have the generator yield the result,
   or make the change in a plain function, whose `mut` parameter does
   reach the caller. `lsc fix` leaves a generator whose return type is
   an alias of a `Seq`, and its error stays.
