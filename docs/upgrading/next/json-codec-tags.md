---
kind: break
fix: none
pr: 38496
---

# `json.Codec<T>` reports a tagged union's tag key and tag values

A `json.Codec<T>` now says how a tagged union of structs, or a type of
cases, is spelled on the wire, so generic code (lsc/flags' command
dispatch is the first) reads it instead of assuming `type` or probing by
decode errors. `codec.tagKey()` gives the union's tag member, its
`@wire(tag: "...")`, else `type`, and null for any other type.
`codec.tagValues()` gives each member's source name and its tag value,
in the order declared: each struct's name and its `@wire("...")`, else
its name in snake_case; for a type of cases, or a union of them, each
case's name and its JSON name; for any other type, none. Both come from
the shape the codec's encoder is written from, so they are what `encode`
writes.

1. What changed.
   1. `json.Codec<T>` has two more methods, `tagKey(self) -> str | null`
      and `tagValues(self) -> List<(str, str)>`, which `json.codec<T>()`'s
      codec implements.
   2. A struct of your own that says `impl json.Codec<T>` must add both
      (a compile error that names the missing method says so); none in
      this tree did. The fix, inside the impl: `fn tagKey(self) -> str |
      null: null` and `fn tagValues(self) -> List<(str, str)>: []`, or,
      where the impl only wraps another codec, forward to that codec's
      methods.
2. What they see. A program with no struct of its own that says
   `impl json.Codec<T>` compiles unchanged, and a codec decodes and
   encodes as before.
