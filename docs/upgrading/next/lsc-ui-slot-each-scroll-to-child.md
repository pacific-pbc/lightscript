---
kind: new
fix: none
pr: 38980
---

# lsc/ui: `slotEach`, `scrollToChild` and `onChildAt`, for a carousel of live children

From a carousel component whose children are the parent's live nodes.

1. What changed. `ui.slotEach(wrap)` draws a placement's kids as `ui.slot()` does, each in a node the component writes (`wrap(index, count)` around one `ui.slot()`), so the component can hold scalar state about each kid while the kid keeps its callbacks, key and nested state. `scroll_to: ui.scrollToChild(axis, index, request, align, smooth, keep)` aligns the index-th child at first paint and on each new `request`, and with `keep` again on a resize until the reader scrolls by hand. `attrs: [ui.onChildAt(ui.childAt(axis, align, msg))]` tells the app the index of the child the scroller rests on after a swipe (`ui.childIndex(e.value)`).
2. What they see. Nothing, unless a view uses them.
3. Who it hits. No page's behaviour: all three are new. A page that uses none of them carries none of the child runtime, but a page that carries the scroll runtime ships about 230 gzipped bytes more of it (the loader hook, the spec branch and the check names).
4. What to do. For a carousel, write a `SlotWrap` that makes each kid's cell from the active index, put `scroll_to: ui.scrollToChild(.x, active, requests, .start, true, true)` and `ui.onChildAt` on the scroller, and count `requests` up on Next. docs/reference.md has the rows.
