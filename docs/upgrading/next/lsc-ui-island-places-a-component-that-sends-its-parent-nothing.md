---
kind: new
fix: none
pr: 38957
---

# lsc/ui: `ui.island(c, attrs)` places a component that sends its parent nothing, in any messages

1. What's new. `ui.island(c, attrs)` places a component whose messages
   to its parent are `ui.Quiet`, a type no other package can build, so it
   sends its parent nothing. In return its parent's messages `M` need not
   fit `Equal`, as `ui.component`'s must: a generic view such as
   `fn message<M>(...) -> ui.Node<M>` can place one. Its own events go to
   its own `update`, so it may keep state. Each island is a mount of its
   own, so the ids its view writes are scoped to it: two islands of the
   same props write different ids, and a `ui.hintFor` or an ARIA
   reference in one pairs with its own element, in a server's first
   paint and in the browser. `attrs` takes `ui.key`, `ui.provide` and
   `ui.formRef`, as `ui.component` does.
2. What it refuses. An island has no kids, so its view holds no
   `ui.slot()`, and it takes nothing from the views that place it, so its
   view reads no `ui.placedIn`, `ui.placedIdIn` or `ui.placedForm`: the
   diff and `ui.html` refuse each, naming `ui.island`. The scopes the
   views above name (`ui.provide`, `ui.formRef`) stop at an island, so a
   component placed in its view reads only the island's own and those
   below it. An attribute other than `ui.key`, `ui.provide` and
   `ui.formRef` on the island is refused, naming `ui.island`.
3. What stays. `ui.component` is unchanged.
