---
kind: new
fix: none
pr: 8120
---

# `doc.at(i)`: where a JSON node starts

`json.Doc` has `doc.at(i) -> int`, the byte offset where node `i` starts
in the parsed text, as a `JsonError`'s `at` counts it, and `0` for no
node, so a reader can name the place of a value it refuses
(docs/reference.md, "JSON").
