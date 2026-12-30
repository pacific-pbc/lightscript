---
kind: behaviour
fix: none
pr: 38884
---

# lsc/ui: a reader who scrolls away during a smooth `jumpToEnd` stays unpinned

1. What changed. An anchored scroller held itself pinned for up to 60 frames while a smooth `jumpToEnd` travelled, and stayed pinned when that hold ran out, even if the reader had scrolled away. The hold now ends when the reader scrolls back (by wheel, key, touch or drag), the scroll stalls, or it arrives, and the pin is then the real distance from the end.
2. What they see. After interrupting a smooth jump (for example with PageUp), the log stays where the reader put it and later arrivals are counted, not followed.
3. Who it hits. Apps that use `ui.anchorEnd` with `ui.jumpToEnd`.
4. What to do. Nothing.

## Behaviour change

A smooth jump to the end no longer drags a reader back after they scrolled away from it.

Not loud: ☑️ it fixes the behaviour the seam already documented (above the threshold, nothing moves).
