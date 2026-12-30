---
kind: new
fix: none
pr: 40336
---

# lsc/ui: `mapTree` edits a description, a placement's kids included

For an app shell whose native fixture shuts or takes out the top bar's menu openers in a description the app wrote, including the ones it hands a shell component as kids.

1. What changed. `ui.mapTree(n): x => f(x)` gives the description `n` with the block applied once to each node, post-order: a node's children, then the kids a `ui.component` placement was given, are mapped before the node. A placement is rebuilt with the same component, props, attributes and key and its mapped kids, so a render keeps its instance and state and draws its view again with the new kids. The attributes the block leaves on a placement are checked as `ui.component` and `ui.island` check theirs, so a handler or a class it adds there is refused as theirs would be. A `ui.key` it adds, changes or takes out of a node's attributes moves the node's key with it, as writing the node that way would, unless the block gives the node a key other than the one it was handed. Before it, no public route read or rebuilt a placement's kids, which `ui.component` keeps in the instance, not in `children`.
2. What they see. Nothing, unless a view uses it.
3. Who it hits. No page's behaviour: it is new. A component's own view, a `ui.island` (which has no kids), a `ui.placedIn` or `ui.placedIdIn` reader and a `ui.slotEach` are kept as they are, since what they draw is known only at render; it walks descriptions, not a mounted tree.
4. What to do. To edit nodes in a description, a shell's kids included, write `ui.mapTree(view): n => edit(n)`, where `edit` gives the node it is handed, changed or not; `ui.text("")` takes a node out. docs/reference.md has the row.
