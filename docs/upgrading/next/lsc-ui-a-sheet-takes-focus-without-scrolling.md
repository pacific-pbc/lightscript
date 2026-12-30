---
kind: behaviour
fix: none
pr: 38689
---

# lsc/ui: a sheet takes focus without scrolling its frame or the page

1. What changed. When a `ui.sheet` opens, the membrane moves focus into
   it, to its `autofocus` element or its first tabbable control. That
   focus scrolled whatever held the sheet to show the control, and a
   sheet sliding in from an edge can still be out of view as it opens,
   so its frame or the page was left scrolled sideways (an app shell's
   drawer, 212 px at 390 px wide). Now focus goes in with
   `focus({preventScroll: true})`, as it already did for a popover the
   membrane places by its anchor.
2. What they see. Opening a sheet leaves its frame's and the page's
   scroll offsets where they were, with focus in the sheet. A page that
   put the scroll back after opening a sheet no longer needs to. A
   modal, a popover and a popup are unchanged, as are focus going back
   to the opener on close and Tab inside an open sheet.
3. What to do. Nothing.

## Behaviour change

Opening a `ui.sheet` moves focus into it without scrolling its frame or
the page, even when its first control is still out of view as it
slides in.

Not loud: ☑️ whether the host scrolls is a run-time event in the
browser that no compile error can reach; the change is a fix that makes
a sheet open the way a placed popover already does.
