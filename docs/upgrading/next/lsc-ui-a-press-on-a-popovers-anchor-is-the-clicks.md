---
kind: behaviour
fix: none
pr: lsc/frontend-layers-3
---

# lsc/ui: a press on an open popover's anchor no longer closes it before its click, where the membrane closes it

1. What changed. The membrane closes a popover itself where the page
   has no Popover API, and closes a popover in the flow
   (`ui.popover(flow: true)`) itself everywhere. It closed one at
   `pointerdown` on any press outside it, its `ui.anchor` included. So a
   menu button whose click toggles the menu closed it at the press, the
   model read the close, and the click opened it again. Now a press on
   the anchor is left to its click, as the top layer leaves it:
   the button's second
   click closes the menu once.
2. What they see. In a browser with no Popover API (Safari before 17,
   Firefox before 125), a menu button's second click now closes its
   menu where it reopened it before. A press on an anchor whose click
   does not toggle the popover (no `on_click`, or one that only opens
   it) now leaves the popover open, where before the press closed it.
   In the top layer, the browser's light dismiss closes such a popover
   at the press, as before.
3. What to do. Give an anchor that should close its popover an
   `on_click` that toggles it, as a menu button's does.

## Behaviour change

Where the membrane closes a popover itself (no Popover API, or
`ui.popover(flow: true)`), a press on its `ui.anchor` no longer closes it
at `pointerdown`; the anchor's click decides, so a menu button's second
click closes its menu instead of reopening it, and an anchor whose click
does not toggle it leaves it open.

Not loud: ☑️ which press closes a popover is a run-time event in the
page that no compile error can reach; the change is a fix that makes the
no-Popover-API page do what the top layer does.
