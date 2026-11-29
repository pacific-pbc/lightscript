---
kind: break
fix: none
pr: 1347
---

# A node library's structs have `$type`, `readonly` fields and constructors

From `lsc/frontend-m2-types-b` (the js export unions design;
docs/j1-js-backend.md, "Unions and `null` across a library
export", items 9 to 12).

1. What changed.
   1. Every struct's prototype has a `$type` getter, which gives the
      type's name, and the `.d.ts` gives each struct `readonly $type:
      "Point";` and `readonly` fields. See "Behaviour change" below.
   2. Each `pub struct` an export reaches is also exported as a
      constructor of its own name, `Point({ x: 1n, y: 2n })`, which checks
      each field as an export's parameter is checked. See "Behaviour
      change" below.
   3. A union of two or more structs crosses: the entry in
      docs/upgrading/next/unions-and-null-cross-a-node-librarys-exports.md
      refused it.
   4. Two build errors: a `pub struct then` that an export reaches, whose
      constructor would make the module a thenable, is refused; and a
      struct field whose union has a member that cannot cross names that
      member now, where the error named the union's type.
2. What they see. In TS, `tsc` refuses an assignment to a struct field
   (`Cannot assign to 'x' because it is a read-only property`), which
   threw at run time anyway, since a struct is frozen; and an object
   literal where a struct is due (`Property '$type' is missing`), which
   the export refused at run time. In lsc:

   ```
   `pub struct then` cannot be a node export: its constructor would be the module's `then`, which `await import()` calls; rename the struct
   exported struct field `Blob.data` of type `Bytes`: not yet on the node target
   ```
3. Who it hits. No consumer builds a node library at the scanned commits
   (docs/upgrading/next/unions-and-null-cross-a-node-librarys-exports.md,
   item 3).
4. What to do. In TS, make a struct with its constructor, or take it from
   an export, never as an object literal; copy one with
   `Point({ ...p, x: 3n })`, since a spread copy is no struct. Narrow a
   union of structs with `r.$type`. Rename a `pub struct then`.

## Behaviour change

A node library that builds unchanged gives its host two new things (next
release, M2-types; this entry's items 1.1 and 1.2). A struct it gives the
host has `$type`: `p.$type` reads `"Point"` where it read `undefined`,
and `"$type" in p` is true. Its own keys are its fields as before, so
`JSON.stringify`, `Object.keys` and spread are unchanged. And the module
exports a constructor for each `pub struct` its exports reach, so a host
that walks `import * as L`, for example to register every export as a
handler, sees one more function per such struct.

Not loud: ☑️ the change is in what the host's JS sees, which no
LightScript compile error can reach (Nov 6).
