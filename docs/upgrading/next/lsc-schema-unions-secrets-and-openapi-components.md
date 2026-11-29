---
kind: behaviour
fix: none
pr: 1304
note: openapi-components
callsites: call web.app, call web.openApi
---

# `lsc schema` writes tagged unions, secrets, doc comments and `--type`; lib/web's OpenAPI document moves `$defs` to `components/schemas`

From the JSON codec work list
(docs/l1-json.md, "JSON Schema"; docs/l10-web.md, "Schemas").

1. What changed in `lsc schema`. A type that holds a tagged union or a
   `Secret<T>` was refused; it now has a schema. A tagged union is
   `oneOf` its members, each with its tag as a `const`, in `$defs` by
   the union's name as written (`Payment`). A secret is its `T`'s
   schema, and a field that holds one says `"writeOnly": true` unless
   its struct says `@wire(secrets: send)`. A `///` doc comment on a
   struct, a field or a type alias is a `description`, so a module
   written again for a program with doc comments on its decoded types
   gains them. `--type <T>` names the types to write, for a library
   that decodes none itself.
2. What changed in lib/web. `web.openApi(app)` moves each operation
   schema's own `$defs` to the document's `components/schemas` and
   points each `$ref` of `#/$defs/<name>` at
   `#/components/schemas/<name>`, which is where such a `$ref` resolves
   inside the document. One name with one text is one entry; a name
   another schema gave other text takes a number, as `Item2`. A schema
   with no `$defs` is written as given, so an app whose schemas have
   none serves the same document. `tools/list` is unchanged.
3. What to do. Nothing in code. Write each schema module again with
   `lsc schema ... -o <file>`. A client that read an OpenAPI document's
   schemas by a `#/$defs/...` path reads `components/schemas`.

## Behaviour change

lib/web's OpenAPI document moves `$defs` to `components/schemas` (item 7): `web.openApi(app)`, and so `GET <api_path>/openapi.json`, takes
each operation schema's own `$defs` out of the schema, adds its entries
to `"components":{"schemas":{...}}`, and points each `$ref` of
`#/$defs/<name>` at `#/components/schemas/<name>`; a name that another
schema gave other text takes a number, as `Item2`. Before, the document
held each schema whole, and a `$ref` of `#/$defs/...` inside it resolved
against the document, where there was nothing. A schema with no `$defs`
is written as given. `lsc schema` also writes a `description` for each
`///` doc comment on a struct, a field or a type alias of the types it
writes, so a module written again gains them.

Not loud: ☑️ the change is in the JSON text that `web.openApi` serves
at run time, which a client reads; the program's code is unchanged and
no compile error can see what a client does with the document. Before
it, the `$ref`s inside the document resolved to nothing (the design's
item 6).
