---
kind: behaviour
fix: none
pr: 39250
---

# lsc/ui: a kept child alignment is not turned off by a tap's frames, and a scroll with no gesture after a resize is told; a hand-built `#lifted` node is refused

From the review follow-ups of the change that added `ui.scrollToChild` (items 1 and 2 of its follow-up issue).

1. What changed.
   1. The child runtime remembers where its last instant alignment put the scroller. A scroll that ends there is its own, whether the 30 frames of a tap or key in a card or the 3 frames after a resize are running: a resize right after a tap no longer turns `keep` off. A scroll that ends elsewhere with no gesture (Tab focus, find-in-page) within 3 frames of a resize is the reader's and is told through `ui.onChildAt`; it was taken as the layout's.
   2. `ui.check`, `ui.diff` and the first paint refuse a node a view builds by hand with the reserved tag `#lifted` (the diff's own placeholder for a named lift).
2. What they see. A carousel held with `keep` stays held through a resize that follows a tap; a Tab to a card a frame after a resize is told. A hand-built `#lifted` node gives the problem "#lifted is the diff's own tag for a named lift: write ui.lift(\"name\") on the element instead".
3. Who it hits. A page with `ui.scrollToChild(..., keep: true)` that scrolls within those frames; no page builds a `#lifted` node by hand, as `ui.lift("name")` is the way to one.
4. What to do. Nothing; to lift a node to a named frame write `ui.lift("name")` on it.

## Behaviour change

A kept alignment survives the frames of a tap, and a scroll with no gesture within 3 frames of a resize is told. A hand-built `#lifted` node is refused.

Not loud: ☑️ the first two are run-time answers to a reader's input; no compile error can see them.
