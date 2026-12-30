---
kind: new
fix: none
pr: 40041
---

# lsc/ui: `ui.onPointer(consume_context_menu: true)` keeps the browser's context menu off one element

1. What changed. `ui.onPointer` takes `consume_context_menu: bool = false`.
   With `true`, the membrane calls `preventDefault` on the `contextmenu`
   event that follows a mouse or pen right press (or a Mac's Ctrl and main
   button) on that element, wherever that event lands (Windows sends it at
   release, to what is under the pointer then), so the browser's own menu
   does not open over the app's.
   The element's pointer `down` still comes to the app, with `button` 2,
   for the app's own menu. Nothing changes for a press on an element that does
   not ask. The Menu key, Shift+F10 and a touch long press have no such press
   before them: they still open the browser's menu, and the app gets
   no message for that menu (a touch long press still comes as its pointer
   `down`).
2. What to do. A MapCanvas or any surface with its own right-click menu
   writes `attrs: ui.onPointer(down: Pressed(), consume_context_menu:
   true)`; the opt-in covers only a press on that element and what is inside it. Give
   its menu a key binding too, for keyboard users.
