---
kind: new
fix: none
pr: 38729
---

# `lsc fix --hand-json` rewrites hand-built JSON objects into typed encode

From the design of the bulk codemod from hand-built JSON to typed encode,
its first slice.

1. What changed. `lsc fix --hand-json [--check] [--prove] <source>...` is a
   new opt-in mode of `lsc fix`. At each site of the hand-json check that
   is one `+` chain writing one compact JSON object (literal keys; values
   that are `json.quote(x)` of a `str`, `x.text()` of an `int` or a `bool`,
   a nested object, or a literal written in the text, and a member written
   only under a test of a `str` against `""` or of a `T | null` against null,
   which becomes a field with `@wire(omit: default)` or `@wire(omit: null)`,
   and a member `[` + `xs.map(x => json.quote(x)).join(",")` + `]` of a
   `List<str>` `xs`, or the same with `x.text()` of a `List<int>` or a
   `List<bool>`, which becomes a `List<T>` field), it writes a struct
   after the top-level item that holds the site (the function, or the struct a
   method is in), one field per key in order, and turns the site into
   `json.encode<T>(T(...))`, which gives the same bytes. Every other site
   gets a note naming its pattern (A-cond or J with the condition that failed,
   A-frag, A-spaced, A-float, C, U, D, template, or A with why). `--check` counts what it would rewrite,
   by file, and writes nothing. `--prove` runs each site's old and new
   expression on generated inputs before writing, prints a receipt of
   sites, cases and differences (a conditional member runs written and left
   out; a list runs empty, with one item, two and many), and writes nothing where any case differs (docs/reference.md, `lsc fix`, item 19).
2. What they see. Nothing, unless they run it: plain `lsc fix` never runs
   it, and neither does a pin bump.
3. Who it hits. Nobody: it adds a flag. `LSC_HAND_JSON_PROVE` is a new
   switch for lsc's own tests of `--prove`.
4. What to do. To move a program area's hand-built JSON, run `lsc fix
   --hand-json --check <program>` for the count, then `lsc fix --hand-json
   --prove <program>`, then `lsc fix --write-baseline hand-json`, run the
   area's tests (and its bench, where it has one), and put the `--prove`
   receipt in the PR. A file that does not import lsc/json yet is left
   with a note: add the import and run it again.
