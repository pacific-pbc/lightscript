---
kind: break
fix: none
pr: 27304
---

# `json.decodeDoc<T>(doc, i)`: the typed decode of a `Doc` you parsed

`json.decodeDoc<T>(doc, i)` gives `T | DecodeError` for node `i` of a
`json.Doc`, with the decoder `json.decode<T>(text)` runs after it parses:
`json.decode<T>(text)` is `json.parse` and then `json.decodeDoc<T>(doc, 0)`
(with the text's own limits and syntax error in front), so the two give
the same value and the same problems. Use it where a text is parsed once
and read in parts, or where another format already holds a `Doc`. A
problem's path and offset are the `Doc`'s, from its root, so a nested
node's problem reads `$.at.x` at the offset in the whole text.

1. What changed.
   1. `json.decodeDoc<T>(doc, i)` is new, with the same types and rules as
      `json.decode<T>`. `@wire(max_bytes:, max_depth:)` limit a text, so
      they apply to `decode`, and not to `decodeDoc`, which never sees one.
      `json.decodeDoc<T>(doc, i, warnings: mut dropped)` collects the
      items `@wire(items: lenient)` dropped, as `decode`'s `warnings:` does.
   2. `json.Codec<T>` has one more method, `decodeDoc(self, doc, i)`,
      which `json.codec<T>()`'s codec implements. A struct of your own
      that says `impl json.Codec<T>` must add it (a compile error that
      names the missing method says so); none in this tree did. The
      one-line fix, inside the impl: `fn decodeDoc(self, doc: json.Doc,
      i: int) -> T | json.DecodeError: json.decodeDoc<T>(doc, i)` (with
      your type for `T`), or, where the impl only wraps another codec,
      forward to that codec's `decodeDoc`.
