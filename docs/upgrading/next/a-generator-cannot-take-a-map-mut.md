---
kind: break
fix: lsc fix
pr: 2826
---

# A generator cannot take a `Map` or a `Set` `mut`

From a bug report.

1. What changed. A generator runs on its own copy of each argument
   (docs/m25-generators.md, item 7), so its writes to a `Map` or `Set` it
   took `mut` never reached the caller. lsc built such a program and the
   caller's map came back unchanged: a generator that filled a map left
   the caller's map empty. lsc2 refused it only when it built the
   program, with "lsc2 has no generator that takes a map `mut` yet". Both
   compilers now refuse it when they check the program.
2. What they see. The checkers refuse every parameter a
   generator takes `mut` (docs/upgrading/next/a-generator-cannot-take-any-mut-parameter.md):
   ```
   error: a generator cannot take a `mut` parameter: its writes to `m` would not reach the caller
     help: a generator works on its own copy of each argument: take `m` without `mut`, and bind `mut m_copy = m` in its body to change the copy; `lsc fix` does this
   ```
3. Who it hits. No one found: a search of this repo's lib/, tools/ and
   compiler/, and of four downstream projects, finds no
   generator that takes a `Map` or `Set` `mut`. In tests/, only
   tests/compiler_lsc2_front.rs had one, as its example of a form lsc2
   had no code for; it now uses another. A program that had one got a
   wrong result, since the caller never saw its writes.
4. What to do. Take the map without `mut`. If the generator changes it,
   bind `mut m_copy = m` in its body and change the copy, which is what
   the generator did before (tests/programs/generator-map-copy.lsc). If
   the caller needs the result, have the generator yield it, or fill the
   map in a plain function, whose `mut` parameter does reach the caller.
   `lsc fix` writes the copy, which keeps what the program
   did; whether the caller meant to see the writes is still yours to
   check.
