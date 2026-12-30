---
kind: break
fix: none
pr: 2721
---

# lsc/ui's components in the tree: `ui.Node` gains `part` and no longer fits `Equal`

In lib/ui/part.lsc, lib/ui/node.lsc and lib/ui/diff.lsc.

1. What changed. `ui.component(c, attrs, kids)` places a component, a
   struct of props that implements `ui.Component<S, E, M>`, in a view,
   and `ui.diff`, `ui.diffAt` and `ui.diffAtMany` mount, adopt, skip,
   draw and unmount its instances as they render. For that, `ui.Node<M>`
   gains a field `part: ui.Instance<M> | null = null`, which holds the
   instance, and a node, with every type that holds one (`ui.Mounted`,
   `ui.Diffed`), no longer fits `Equal`. `ui.Mounted` gains `mounts` and
   `ids` (the next mount number and request id, both with defaults) and
   `ui.Diffed` gains `queue` and `focus` (what the render's instances
   asked for, in tree order, and the ids to focus, both with defaults).
   `ui.check` refuses a placement with any attribute but `ui.key`, `ui.provide` and `ui.formRef`, and
   leaves its view to the diff, which checks its instance's view where
   the placement sits; `ui.html` mounts a tree that holds one as the
   browser's first render does, writes each instance's view, and checks
   the whole page again as plain nodes before it writes it.
2. What they see. `==` or `!=` on a `ui.Node`, a `ui.Mounted` or a
   `ui.Diffed` no longer compiles: ``cannot compare values of type
   `ui.Mounted<Msg>` ``. A builder whose message type comes from a
   literal, as `ui.switch("Wi-Fi", on, "flip", ...)` in a
   `ui.Node<String>`, no longer widens: ``expected `ui.Node<String>`,
   found `ui.Node<String in 4..4>` ``, since a node may now hold an
   instance whose methods take `M`.
3. Who it hits. Tests that compare views or mounted pages with `==`, and
   views whose messages are literal strings. A search of the consumer
   checkouts found neither outside this repository: lib/ui's
   own tests compared mounted pages once, and lib/ui/tests/layers wrote
   two literal messages.
4. What to do. Compare nodes with `ui.sameNodes(a, b)`, which compares
   each handler's message too, and a mounted page field by field, its
   nodes with `ui.sameNodes`. Give a literal message the type of the
   view's messages, through a function such as
   `fn message(s: String) -> String: s` or the app's own message
   constructors, as `ui.onClick(open(id))`.
