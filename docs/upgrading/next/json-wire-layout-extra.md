---
kind: new
fix: none
pr: 38090
---

# `@wire(layout: compact | spaced)` lays one member out on one line, and `@extra` keeps the members no field names

1. `@wire(layout: compact)` or `@wire(layout: spaced)` on a struct or a
   field writes that value on one line, with `,` and `:` or with `, `
   and `: `, whatever the encode call's mode: under `indent: n` the
   member stays on its key's line, and under a compact call `spaced`
   spaces it alone. What it holds is laid the same way unless it says
   its own layout. Decode ignores it, and `json.Codec<T>`'s methods apply
   it. A program that laid such text out by hand after the encoder can
   drop its pass (docs/l1-json.md, "One member's layout").
2. `@extra` on one field of a struct, a `Map<str, T>` or a `json.Raw`
   object, holds the members no other field names: encode writes its
   entries as the struct's own members at the field's place, and decode
   reads every unnamed member into it. A key a named member has is an
   encode error, so such a struct's `json.encode` gives
   `str | JsonError`. `@wire(unknown: keep)` stays an error, which now
   points at `@extra` (docs/l1-json.md, "Members no field names").
3. A pair or tuple on the wire is a `@wire(shape: array)` struct, and
   `json.encode<T>` writes U+0008 and U+000C as `\b` and `\f`: both are
   now written in the docs.

Nothing that compiled before changes: a type with neither attribute
encodes and decodes as it did.
