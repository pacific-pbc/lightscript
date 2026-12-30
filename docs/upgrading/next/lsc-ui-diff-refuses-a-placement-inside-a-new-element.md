---
kind: behaviour
fix: none
pr: 38853
---

# lsc/ui's live diff refuses a placement's problem inside a new element

In lib/ui/part.lsc and lib/ui/diff.lsc.

1. What changed. A component placed inside an element that a render creates, such as a `ui.div` with the placement among its children, can give a problem as it is first drawn: a `ui.placeId` that names no element of the placing view is one. `ui.html` refused it. A live page's `ui.diff` did not: it dropped the problem and patched the page. It now sets `error` to that problem, as it does for a component placed as a list's own child, and keeps that list's last good children.
2. What they see. A live page whose view places such a component with a bad `ui.placeId` now gets an `error` from `ui.diff` where it got none. A page whose placements are sound is unchanged.
3. What to do. Name an element the placing view has, in `ui.placeId`.

## Behaviour change

`ui.diff`, `ui.diffAt` and `ui.diffAtMany` refuse, with the problem as `error`, a list whose new element holds a component whose view has a `ui.placeId` that names no element or is malformed, whether the component is placed there or in the kids of one placed there.

Not loud: ☑️ a view's tree is built at run time, which no compile error can reach; the refusal is in `Diffed.error`, which `lsc test` over sample models shows.
