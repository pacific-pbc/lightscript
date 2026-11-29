---
kind: break
fix: lsc fix
pr: 22822
---

# A value that is never negative, compared with a negative number, is an error

1. What changed. `==` or `!=` between a negative integer literal and a
   value whose type is one integer and `null`, where the integer's range
   holds no negative number, is a compile error: the comparison is
   always false (`==`) or always true (`!=`). The common case is
   JavaScript's and Java's "not found": `i == -1` where `i` is what
   `s.indexOf(t)` gives, `int in 0..2147483647 | null`. `indexOf` gives
   `null` where `s` holds no `t`, never -1, so the test never held and
   the program ran the wrong branch with no message. The range is the
   one the value's type carries, as a function's declared return type
   gives it or as an `if` expression built it; a plain `int | null` may
   be negative and is not checked, nor is a literal that is not
   negative.
2. What they see:

   ```
   error: this `==` is always false: the value is `int in 0..2147483647 | null`, never -1
     help: `indexOf` gives `null` where `s` holds no ":", not -1: write `i is null` in place of `i == -1`
   ```

   For a call compared in place, the help names `not s.contains(t)` or
   `s.contains(t)`; for another value compared with -1, "test it with
   `is null`"; for a negative number other than -1, "delete it".
3. Who it hits. Code ported from JavaScript, Java or Python's `find`
   that tests a position against -1. In this repository, none found:
   of the 341 `.lsc` files that compare with a negative literal, the 101
   that check alone and the 13 directories that check whole have no hit;
   the other 69 directories, library modules, rest on CI, and the
   compiler's own source builds. No consumer checkout was swept.
4. What to do. Write the test the help names: `i is null` for `i ==
   -1`, `i is int` for `i != -1`, or `not s.contains(t)` and
   `s.contains(t)` for the call itself.
   `lsc fix` writes it where the help names the comparison as the source
   spells it and that text stands once on its line; the error then says
   "`lsc fix <file>` makes this edit", so a failed build outside CI writes
   it too. Elsewhere (a value other than a position, a list's position,
   the literal on the left, a raw string's text, the comparison twice on
   one line) write it by hand.

Loud: "this `==` is always false: the value is `int in 0..2147483647 |
null`, never -1" (`tests/help/position-never-bound.lsc`).
