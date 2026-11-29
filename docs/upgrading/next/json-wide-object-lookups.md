---
kind: new
fix: none
pr: 8418
---

# `doc.members(i)` and `doc.memberIndex(i)`: read a wide JSON object in linear time

1. `doc.members(i) -> List<(String, int)>` gives each member's decoded key
   and value node in order, in one pass. `doc.memberIndex(i) -> Map<String,
   int>` maps each decoded key to its last member's node, as `doc.get`
   finds it, in one pass; each lookup after it is one map lookup.
2. `doc.get(i, key)` and the readers built on it (`getString`, `optInt` and
   the rest) scan the object's members, so a loop of them over every key of
   a wide object is quadratic: 20,000 members took 6.8 s that way, and
   28 ms through `members` and `memberIndex` (docs/reference.md, "JSON").
   Parse is unchanged: it builds no index, so a program that does not ask
   pays nothing.
