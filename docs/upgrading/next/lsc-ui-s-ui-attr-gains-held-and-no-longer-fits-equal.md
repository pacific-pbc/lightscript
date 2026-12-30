---
kind: break
fix: none
pr: 38628
---

# lsc/ui's `ui.Attr` gains `held` and no longer fits `Equal`

In lib/ui/node.lsc.

1. What changed. `ui.provide(key, value)` hands a value to the views of
   the components below a placement, and `ui.placedIn(key, reader)` reads it.
   For that, `ui.Attr<M>` gains a field `held: PlacedValue | null = null`,
   which holds the provided value, and an attribute, with every type that holds one, no longer fits
   `Equal`.
2. What they see. `==` or `!=` on a `ui.Attr` no longer compiles:
   ``cannot compare values of type `ui.Attr<Msg>` ``.
3. Who it hits. Code that compares attributes with `==`, and components whose props hold a `ui.Attr`, which `ui.component` then refuses, since its props must fit `Equal`; pass such a component the values it builds its attributes from instead. lib/ui and its
   tests compare none; no consumer checkout was searched.
4. What to do. Compare the attributes' `name`, `value` and `kind`
   fields, or compare the rendered nodes with `ui.sameNodes(a, b)`.
