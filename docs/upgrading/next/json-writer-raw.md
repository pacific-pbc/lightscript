---
kind: new
fix: none
pr: 38149
---

# `json.jsonRawWriter()` builds a value and gives it as a proven `json.Raw`

`json.jsonRawWriter()` is a `json.JsonWriter` that also proves what it
writes: it refuses a key already written in the same object, in a
`raw(text)` value too, and keeps the deepest its containers nest.
`w.finishRaw()` → `json.Raw | JsonError` gives its text, byte for byte
what a plain writer writes for the same calls, as a `Raw` that carries a
proof, so a `Raw` field that holds it is written with no scan, as a
`json.encodeRaw<T>` or `json.jcsRaw` result is. Where a program spliced a
writer's `w.text()` into a larger JSON text by hand, or wrapped it in
`json.Raw.of(text)`, it can hold it as a typed `json.Raw` member instead;
the output is byte for byte the same. `w.rawValue(r)`, on both writers,
writes a `json.Raw` as the next value with no scan when its proof still
covers its bytes. `json.jsonWriter()` itself is unchanged.
