---
kind: new
fix: none
pr: 39193
---

# lsc/ui: `ui.framed(n, "name")` and `ui.lift("name")` lift a node from a component below a frame

1. What changed. `ui.framed(n)` and `ui.lift()` take only the lifts written in the frame's own view. A component placed inside a frame could not lift into it. `ui.framed(n, "overlay")` makes a named frame, and `ui.lift("overlay")` in a component's view (or in the kids a shell places) lifts that element into the nearest frame of that name above it, whatever components sit between. The lifted node stays in the tree where its writer wrote it: its messages go to the component that wrote it, its instances mount in the order written (the first paint and the client count them alike), and it leaves the page when its writer's element does. Only the DOM parent differs: the frame's element, in the order it arrives there, so a frame child drawn later comes after it. The unnamed forms are unchanged.
2. What they see. Nothing in a program that does not use the named forms. A named lift with no frame of that name above it is a refusal: ``ui.lift("overlay") needs ui.framed(n, "overlay") around the component that draws it``. A named lift written in the app's own root view is refused the same way; one in the same view as its frame is refused with ``ui.lift("overlay") is in the same view as its ui.framed(n, "overlay"): lift from a component placed inside the frame``; a lift in a kid the app places in a shell's slot is accepted. An island is a scope reset, as for `ui.provide`: a lift inside it finds only frames in the island's own view or below.
3. Who it hits. No one: both forms are new. The unnamed `ui.lift()` with no `ui.framed` around it is still refused as before.
4. What to do. Wrap the element that should take the lifts in `ui.framed(n, "name")` and write `ui.lift("name")` on the element to lift. Limits are in the `lsc/ui` row of the package table in docs/reference.md (written from lib/ui/package.lsc).
