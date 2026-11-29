---
kind: behaviour
fix: lsc fix
pr: 30870
---

# `lsc fix`'s `list-unpack-guarded` and the typer's help read a guard through a multi-line string by its tokens

From the one length-check analysis of `lsc fix` and the typer's help.

1. What changed. A multi-line string's inner lines start no token. The
   rule and the typer's help for a tuple bind of a `List` now follow the
   tokens, as `list-destructure` does, so they accept what main's line
   walk refused: an `if xs.length() != n:` guard whose body returns a multi-line string whose closing line sits at the
   body's indent, a string line at the guard's indent or further left (one
   starting `else` too), and a string line further left than the bind
   between the test and the bind. Where the guard's body ends in the string
   with nothing that exits, they still refuse.
2. What they see. The help under "tuple destructuring needs a tuple"
   adds "`lsc fix <file>` makes this edit", and `lsc fix` writes
   `a = xs[0]`, `b = xs[1]`, for a bind it left before.
3. Who it hits. A program that binds a `List` as a tuple after such a
   guard: a search of our own projects is not run; the guard forms are
   covered by `lsc_fix_reads_a_guard_through_a_multi_line_string` in
   tests/list_unpack_fix.rs.
4. What to do. Nothing; run `lsc fix` as before.

## Behaviour change

`list-unpack-guarded` and the typer's help for a list bound as a tuple
accept a guard whose body returns a multi-line string, or has a string line
at the guard's indent or further left, which main refused (next release).

Not loud: ☑️ the old code kept its error and the new code writes the read
the program meant, so no compile error can see it (the language team).
