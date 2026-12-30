---
kind: behaviour
fix: none
pr: 40661
---

# An OpenAPI document writes U+0008 and U+000C in a schema's keys and `$ref`s as `\b` and `\f`

1. What changed. When lsc/web moves a schema's `$defs` into the
   document's `components.schemas`, it writes each key, and each string
   `$ref`, moved into the components or not, with lsc/json's writer.
   That writer escapes U+0008 (backspace) and U+000C (form feed) as
   JSON's short escapes `\b` and `\f`; before, they were written
   `\u0008` and `\u000c`. Short escapes where JSON defines them are
   lsc/json's rule for every string it writes (docs/l1-json.md).
2. What they see. Only those two characters change bytes, and only in a
   key or a string `$ref` of a schema that has `$defs`. The JSON value
   is the same: any JSON reader reads both forms as the same string.
   Every other byte of the document is as before.
3. Who it hits. A test or tool that compares an OpenAPI document's bytes
   and has a schema key or `$ref` holding a backspace or a form feed.
4. What to do. Nothing for a JSON reader. A test or tool that compares
   the document's bytes and holds `\u0008` or `\u000c` in a key or
   `$ref` updates its expected text to `\b` or `\f`.

## Behaviour change

An OpenAPI document writes U+0008 and U+000C in the keys and string
`$ref`s of a schema with `$defs` as `\b` and `\f`, not `\u0008` and
`\u000c`; the JSON value is unchanged.

Not loud: ☑️ the text is the same JSON value in another valid escape,
which no compile error can see; lib/web/openapi.test.lsc pins the new
form (the author's call, Dec 11, 2026).
