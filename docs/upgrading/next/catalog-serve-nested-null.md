---
kind: behaviour
fix: none
pr: 1320
---

# `lsc catalog --serve` gives a nested `T | null` a schema that takes `null`

1. What changed. The JSON Schemas that `lsc catalog --serve` writes now
   take `null` for a nested `T | null` wherever the generated code reads
   or writes one: a field of a struct inside an argument, as in
   `{"type":["string","null"]}`, and an item of a `List<T | null>`
   result. Before, they gave `T`'s schema alone, so a client that
   checked its call against the schema could not send the `null` that
   the decoder takes. A struct's `T | null` field in a result keeps
   `T`'s schema, since the encoder leaves the field out when it is
   `null`. An argument's own `T | null` already took `null`. Catalog's
   type text also shows the built-in `Secret<T>` as `Secret<T>`, not by
   its hidden module's path.
2. What they see. A regenerated `dispatch.lsc` whose `schema:` strings
   hold `["<type>","null"]` for such fields.
3. Who it hits. A package that checks a generated `dispatch.lsc` into
   its repository, or a client that pins an operation's schema.
4. What to do. Run `lsc catalog --serve` again and commit the new
   `dispatch.lsc`.

## Behaviour change

`lsc catalog --serve` writes schemas that take `null` for a `T | null`
field of a struct inside an argument, and for an item of a
`List<T | null>` result. The decoder already took
`null` there, and the encoder already wrote it in a list. Regenerate a
checked-in `dispatch.lsc` to pick it up.

Not loud: ☑️ the schema is generated text that a program serves, not
code that a compile error could flag. A checked-in `dispatch.lsc` shows
the change as a diff when it is regenerated.
