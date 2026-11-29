---
kind: new
fix: none
pr: 8519
---

# `s.compact()`: a String alone in its block

This comes ahead of substrings that share their source's buffer, so that
a release carries it before lib/json calls it.

1. What is new (`lsc doc strings`, String item 13): `s.compact()` gives
   `s` as a text alone in its block. A text that already is, all of its
   block's used bytes from its first byte in a block at most about twice
   its size, costs nothing and is `s` itself; an empty `s` gives the empty text, which keeps no block; any
   other is copied into a block of its own. On node it is the text itself. The
   text a program sees is the same either way; what changes is only
   whether `s`'s block is kept. Once the pieces of `split` and
   `lines` share their text, `line.compact()` keeps a
   line and lets the text go.
2. Who it hits. A program with its own function `compact` of a
   `String`, called as `s.compact()`: `compact` is now a built-in method,
   which wins, so that call is a compile error naming both
   (docs/reference.md, String item 10): write the plain call
   `compact(s)`, which calls yours. `lsc migrate` does not rewrite it,
   and the error says so: lsc2 makes no migration, and lsc's last Rust
   release, whose `builtin-methods-win` writes such plain calls, has no
   `compact` method, so it sees no call to rewrite.
