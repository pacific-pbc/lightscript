---
kind: new
fix: none
pr: 38901
---

# lsc/ui has `on_length:` and `on_landed:`, and `jumpToEnd` takes `smooth`

From a chat app's turn log.

1. What changed. Every HTML element builder takes `on_length: ui.lengthOf(property, msg)` (the element's computed CSS length in whole px, rounded; read again after an attribute change or a resize, not on a font or zoom change alone) and `on_landed: ui.landed(container_attr, voice_attr, msg)` (each element that newly lands as a child of a container, with its voice). `ui.jumpToEnd(request, smooth)` takes `smooth: false` for an instant jump.
2. What they see. Nothing, unless a view uses them.
3. Who it hits. Nobody: additive.
4. What to do. Read `ui.lengthPx` and `ui.landedVoices` in `update`. docs/reference.md has the rows.
