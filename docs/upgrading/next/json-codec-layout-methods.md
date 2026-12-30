---
kind: break
fix: none
pr: 41241
---

# `json.Codec<T>` gains `inline_leaves`, `compact_items` and `keep_verbatim` layout methods

`json.Codec<T>` now exposes every indented layout that `json.encode<T>`
supports, so generic code holding a codec can produce the exact same
bytes as the concrete call forms:

- `encodeInlineLeaves(self, value: T, indent: int) -> str | JsonError`:
  same bytes as `json.encode<T>(value, indent: n, inline_leaves: true)`.
- `encodeCompactItems(self, value: T, indent: int) -> str | JsonError`:
  same bytes as `json.encode<T>(value, indent: n, compact_items: true)`.
- `encodeKeepVerbatim(self, value: T, indent: int) -> str | JsonError`:
  same bytes as `json.encode<T>(value, indent: n, keep_verbatim: true)`.
- `encodeInlineLeavesKeepVerbatim(self, value: T, indent: int) -> str | JsonError`:
  same bytes as `json.encode<T>(value, indent: n, inline_leaves: true, keep_verbatim: true)`.
- `encodeCompactItemsKeepVerbatim(self, value: T, indent: int) -> str | JsonError`:
  same bytes as `json.encode<T>(value, indent: n, compact_items: true, keep_verbatim: true)`.

1. What changed.
   1. `json.Codec<T>` has the five layout methods above, which
      `json.codec<T>()`'s and `lsc/web`'s generated codecs implement.
   2. A struct of your own that says `impl json.Codec<T>` must add all
      five (a compile error that names the missing method says so); none
      in this tree did. Where the impl wraps another codec, forward each
      method to that codec's method.
2. What they see. A program with no struct of its own that says
   `impl json.Codec<T>` compiles unchanged, and existing `Codec<T>`
   methods give the same bytes as before.
