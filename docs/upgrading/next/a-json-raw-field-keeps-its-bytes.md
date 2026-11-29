---
kind: new
fix: none
pr: 22738
---

# A `json.Raw` field keeps one JSON value's exact bytes

1. What changed. `json.Raw` holds one JSON value as its bytes. As a
   field, `json.decode` keeps the member's value's bytes as the text has
   them, any JSON kind, whitespace inside it included, and `json.encode`
   writes them unchanged, after checking they are one value that repeats no key and fits in the nesting depth
   left. `json.Raw.of(text)` makes one, without the whitespace around
   the text, and refuses a text that is not one JSON value or repeats a
   key, with a `JsonError` that gives a byte offset and quotes none of
   it; `.text()` gives the bytes back. `omit: null` works on
   `json.Raw | null`, and the root's `max_bytes` and `max_depth` count a
   raw value. `lsc schema` gives it `{}`.
2. What they see. Nothing changes in a program that does not name it.
   `omit: default` on a `json.Raw` field is a compile error: two byte
   forms of one value differ.
3. What to do. A struct that keeps JSON text in a `String` and splices it
   into hand-written output, as a trigger journal does with a
   trigger's `payload`, can declare `payload: json.Raw` and use
   `json.encode<T>` and `json.decode<T>`, with the same bytes.
