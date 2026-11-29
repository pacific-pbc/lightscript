---
kind: new
fix: none
pr: 1320
---

# `lsc catalog --serve` serves an enum with `@wire` as `json.encode` writes it

1. What changed. An enum, a union of structs with no fields, that gives
   its tag with `@wire(tag: "...")` or a member's tag value with
   `@wire("...")`, or an alias of one, is now served. Before,
   `lsc catalog --serve` refused it. It is sent and read as `json.encode`
   writes it, an object that holds the tag, as `{"state": "draft"}`, so
   the two agree. Its schema is an object whose tag is one of the
   values. An enum with no `@wire` is still served as its member's name.
   An enum whose member says `@wire(unknown: reject)` is still refused,
   as its decoder does not refuse the object's other members yet.
2. What they see. A call takes `{"status": {"state": "draft"}}` and its
   result holds the same form. A bad value gives the problem at the
   tag, as `/args/status/state`.
3. Who it hits. No one: the generator refused these types before.
4. What to do. Nothing.
