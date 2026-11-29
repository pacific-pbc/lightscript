---
kind: new
fix: none
pr: 24207
---

# `@wire(bad: null)` reads a member written as `null` as absent

1. What changed. On a field with an initializer that is not `T | null`,
   `@wire(bad: null)` reads a member written as `null` as absent: the
   field takes its initializer, and `decode`'s `warnings:` list gets a
   `member_ignored` warning at the member, as `@wire(bad: absent)` gives.
   A value of any other JSON kind (a number, a bool, a list, an object)
   still refuses, as without the label. Encode is unchanged; the
   fingerprint adds `, bad: null` to the member's line.
2. What they see. Nothing changes in a program that does not write it.
   The label on a `T | null` field, which reads `null` as `null` already,
   on a field with no initializer, on a field without `omit:` in a struct
   that says `@wire(absent: reject)`, and on a field in a `group:` are
   compile errors that say why. `@wire(bad:)` with a word other than
   `absent` or `null` says it takes those two.
3. What to do. A reader whose hand code read a `null` member as its
   default while refusing any other wrong type, as a session
   manifest reader in a downstream project reads `creator`, can label the field `@wire(bad: null)` and
   keep its type, where `T | null` would change every use.
