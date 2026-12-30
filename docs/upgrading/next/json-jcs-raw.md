---
kind: new
fix: none
pr: 38118
---

# `json.jcsRaw(doc, i)` gives a node's canonical (JCS) text as a proven `json.Raw`

`json.jcsRaw(doc, i)` → `json.Raw | JsonError` gives the same bytes as
`json.jcs(doc, i)`, as a `Raw` that carries a proof: one JSON value whose
objects repeat no key, with the node's exact container depth. A `Raw`
field that holds it is written with no scan, as a `json.encodeRaw<T>`
result is. Where a program spliced `jcs`'s text into a larger JSON text
by hand, or wrapped it in `json.Raw.of(text)`, it can hold it as a typed
`json.Raw` member instead; the output is byte for byte the same. Its
refusals are `jcs`'s (a fraction, an integer outside the safe range, a
key named twice), and `jcs` itself is unchanged.
