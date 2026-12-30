---
kind: behaviour
fix: none
pr: 40202
---

# `ui.onKey("Enter", …)` on a container leaves Enter on a nested link, button or summary alone

From a tree view whose focusable branch holds a link.

1. What changed. A key binding for Enter on an element used to take Enter
   from everything inside it: pressing Enter on a link inside it ran the
   binding, prevented the browser's default and did not follow the link.
   Now a bare Enter (no Shift, Ctrl, Alt or Meta) on an `a` with an href, a
   `button` or a `summary` inside the bound element is that control's: the
   browser follows the link, presses the button or toggles the details, and
   the container's binding sends nothing. Enter on the element itself, on
   other elements inside it, and an Enter chord (`Mod+Enter`, `Shift+Enter`)
   from anywhere inside, still send.
2. What they see. Enter on a nested link navigates, Enter on a nested
   button clicks it, and Enter on a nested summary toggles its details,
   where before the container's message came instead.
3. Who it hits. A view that binds Enter on a container and relied on it to
   take Enter from a button or link inside. A search of LightScript's own
   sources finds none.
4. What to do. To take Enter from a nested control, bind Enter on the
   control itself: a binding on the control still takes it.

## Behaviour change

A bare Enter on a link (with an href), a button or a summary inside an element
that binds Enter with `ui.onKey` is the control's, not the binding's: the
link is followed, the button pressed or the details toggled, and no message is sent (next
release); the binding used to take it.

Not loud: ☑️ the keys are pressed at run time in the page, so no compile
error can see them; the behaviour is held by tests/dom_membrane's "enter
nested" cases in a real browser.
