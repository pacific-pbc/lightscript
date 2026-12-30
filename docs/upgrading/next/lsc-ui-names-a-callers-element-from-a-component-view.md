---
kind: behaviour
fix: none
pr: 38710
---

# lsc/ui can name a caller's element from inside a component view

In lib/ui/node.lsc.

1. What changed. `ui.placeId(key, id)` on a placement names an element of the
   view that places the component (`ui.id(id)`); the component's view reads it
   with `ui.placedIdIn(key, reader)` as an `ElementId`, whose `labelledBy()`
   is an `aria-labelledby` that names the caller's element, not one of the
   component's own. `ui.check` refuses a `placeId` on a placement in the root's view
   whose id no element of that view has, naming the key;
   `ui.html` does the same for the views of the components it mounts, and a
   `ui.placedIn` that reads an `ElementId` is refused (use `placedIdIn`).
2. What they see. Nothing changes for a page that does not use them: every
   id a component writes is still scoped to its instance. A page that does
   gets a refusal from `ui.check` or `ui.html` for a missing id.
3. What to do. A component that must be labelled by its caller's heading
   takes `ui.placeId(key, "title")` on its placement, with the heading's
   `ui.id("title")` in the same view, and writes `id.labelledBy()` from a
   `ui.placedIdIn(key, ...)` reader.

## Behaviour change

`ui.placeId`, `ui.placedIdIn` and `ui.ElementId` are new (next release); a page that does not use them draws and checks as before, and a `ui.placedIn` that reads a `ui.placeId` key is refused, naming `ui.placedIdIn`.

Not loud: ☑️ nothing that compiled before reads a `ui.placeId` key, so no existing program changes; the refusals apply only to a page that uses the new functions.
