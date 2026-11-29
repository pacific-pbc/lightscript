---
kind: new
fix: none
pr: 1468
---

# `lsc schema` writes a field's default as its `default`

1. What changed. A struct field with a default, `wait_ms: int = 100`,
   has `"default":100` in its schema from `lsc schema`,
   as the JSON that `json.encode` writes of it: a number, a String, a
   bool, `null`, `[]` or `{}`, a constant's value too. The field was
   already left out of `required`. A default that is a struct's
   literal, as `Tls()`, has no `default` yet ☑️, and a field that holds
   a `Secret` never has one.
2. What they see. A property such as
   `"wait_ms":{"type":"integer","minimum":-9223372036854775808,"maximum":9223372036854775807,"default":100}`.
3. Who it hits. A checked-in module that `lsc schema -o` wrote, whose
   test compares it with a fresh one: it is stale until written again.
4. What to do. Run `lsc schema <sources> -o <file>` again and commit
   the file.
