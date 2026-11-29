---
kind: break
fix: lsc fix
pr: 21274
---

# `String` is an error: the string type is `str`

1. What changed. The string type has one name, `str`.
   `str` has been the built-in since its build
   PR, with `String` still accepted; from this release, `String` in a
   type position is an error: "`String` is spelled `str` now: write
   `str`", with the help "`lsc fix <file>` writes every `String` type in
   the file as `str`". lsc's compile messages name the type `str` in code, and docs/reference.md's own text says `str`; three hints still say "a String" in prose (the parser's `""` hints and `key.bytes()`'s). The reference's package table, which tools/docs-packages.lsc writes from each lib/*/package.lsc header comment, says `str`. The run-time messages of a node build (a union check, an adopt refusal) spell it `str` too.
   A field, local or label named `String`, a name that only starts with
   `String`, and `String` in a string or a comment are not types and
   stay as written.
2. What to do. Run `lsc fix <file>...`: its `string-is-str` rule
   rewrites each `String` type. `lsc fix --str <file or folder>...` makes
   that rewrite alone, with no check of the program. A program that names an
   integer unit `String` (`unit String`, `int<String>`) keeps that name.
3. Open branches. A branch cut before the flag day merges main with
   the repository's PR tool command `merge-main` (git 2.40 or later), which
   rewrites the branch's own `.lsc` files with `lsc fix --str` and
   `lsc fmt` before it merges; program text in a `.rs`
   or Markdown file, or inside a string literal, it leaves as written.
