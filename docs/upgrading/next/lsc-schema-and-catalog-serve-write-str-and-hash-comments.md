---
kind: behaviour
fix: none
pr: 7435
---

# `lsc schema` and `lsc catalog --serve` write `str` and `#` comments

Ahead of the comment flag day.

1. What changed. The modules `lsc schema` and `lsc catalog --serve` write
   spell the string type `str` where they wrote `String`, as in
   `pub fn noteSchema() -> str:`, and write their comments as `#` lines
   where they wrote `//`, the header line included. `lsc schema`'s
   comment above each function names the type as the program spells
   it, so it says `` # `String in 4..8` `` until the source says `str`.
   `lsc schema -o`
   still writes over a module whose first line is its header after `//`.
2. What they see. A checked-in `schemas.lsc` or `dispatch.lsc` that the
   tool writes again differs from the old one in those spellings only,
   and a test that compares the two reports it stale.
3. Who it hits. A repository that checks in a module either tool wrote
   and compares it with the tool's output, as tests/json_schema.rs and
   tests/catalog/serve/test_serve.lsc do here.
4. What to do. Run the tool again and commit what it writes. Both
   spellings compile the same.

## Behaviour change

`lsc schema` and `lsc catalog --serve` write `str` for the string type
and `#` comments, where they wrote `String` and `//` (next release). The
module compiles and behaves the same; a check that compares a checked-in
copy with the tool's output reports it stale until it is written again.

Not loud: ☑️ the generated module compiles unchanged in either spelling,
so no compile error can mark it; the stale-module checks that compare it
with the tool's output catch it (tests/json_schema.rs,
tests/catalog/serve/test_serve.lsc).
