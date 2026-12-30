---
kind: new
fix: none
pr: 38794
---

# lsc/ui has a scroll seam: `on_scroll:`, `anchor_end:` and `scroll_to:`

From a carousel and a chat app's turn log.

1. What changed. Every HTML element builder takes `on_scroll: ui.scrolled(msg)` (the element's own scroll, at most once a frame, with its six metrics), `anchor_end: ui.anchorEnd(threshold, msg)` (follows streamed content, whether a child lands or text grows, while within `threshold` px of the end; counts the children that land in it while unpinned) and `scroll_to: ui.jumpToEnd(request)` or `ui.scrollTo(axis, px, request, smooth)` (an intent that runs when first put on the element and again when `request` changes; instant under reduced motion).
2. What they see. Nothing, unless a view uses a label.
3. Who it hits. Nobody: the labels are new and a page that uses none carries none of the runtime.
4. What to do. To follow a log's end, give it `anchor_end:`, call `jumpToEnd` with a counted `request` when the user sends, and read `ui.anchorState` in `update`. docs/reference.md has the rows.
