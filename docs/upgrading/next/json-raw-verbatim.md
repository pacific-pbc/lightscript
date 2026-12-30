---
kind: new
fix: none
pr: 40492
---

# `json.Raw.verbatim(text)` keeps a JSON value's bytes exactly

`json.Raw.verbatim(text)` → `json.Raw | JsonError` holds `text` byte for
byte: the whitespace around and inside the value, and any repeated key.
It refuses only a text that is not one JSON value or nests past 512, with
a `JsonError` that gives a byte offset and quotes none of the text.
`json.Raw.of(text)` is unchanged: it still trims and refuses repeated
keys. Where a program spliced a member into a larger JSON text by hand
because `Raw.of` would trim it or refuse its repeated keys, it can hold it
as a typed `json.Raw` field instead; compact `json.encode<T>` output is
byte for byte the same. Encode checks a verbatim `Raw` only to be one
value within the depth left, and a `json.encodeRaw<T>` result that holds
one carries no proof and is itself verbatim: it encodes as a member of
another struct the same way, and `jsonRawWriter().rawValue` of it checks
it and refuses its repeated keys. An `@extra` field still refuses a repeated
key and is written member by member: only the bytes of each member's
value are kept, not the whitespace or key spelling around them. A
verbatim member outside `@extra` can so make encode write a repeated
key that `json.decode` refuses. `spaced:` and `indent:` still lay out
its whitespace (unless `indent:` comes with `keep_verbatim: true`:
docs/upgrading/next/json-encode-keep-verbatim.md), and a decode of the
output into a `json.Raw` field still refuses a repeated key.
