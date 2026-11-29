---
kind: behaviour
fix: none
pr: lsc/frontend-layers-2
---

# lsc/ui: an anchored popover near the window's foot opens above its anchor, and focus going in no longer scrolls the page

1. What changed. On the CSS anchor positioning path (Chrome 129 and
   later, Safari 26), the membrane wrote the popover's `position-area`
   as `!important`, which outranks the `position-area` that
   `position-try-fallbacks: flip-block` tries, so a popover never
   flipped above its `ui.anchor`. Near the window's foot it opened
   below, cut off, and the focus that goes to its first control
   scrolled the page to show it. Now `position-area` is inline but not
   `!important`, so the popover flips above. Focus going into a popover
   the membrane places by its anchor, on the CSS path or the measured
   one, no longer scrolls the page (`focus({preventScroll: true})`);
   the measured path flipped already, before focus went in.
2. What they see. A menu opened from a button near the window's foot
   opens above the button, with the page where it was, where before the
   page scrolled a little and the menu opened below. A page rule that
   sets `position-area` with `!important` on a popover now outranks the
   membrane's. A popover the view opens while its anchor is off the
   screen opens there too, with focus in it, and the page does not
   scroll to it. Where the page has no Popover API the membrane does not
   place a popover, and focus going in scrolls to it as before. A popover
   with no `ui.anchor`, a popup, a modal and a sheet are unchanged.
3. What to do. Nothing.

## Behaviour change

On the CSS anchor positioning path a popover with `ui.anchor` flips
above its anchor where the window has no room below, and opening a
popover the membrane places by its anchor moves focus into it without
scrolling the page.

Not loud: ☑️ where a popover opens and whether the page scrolls are
run-time events in the browser that no compile error can reach; the
change is a fix that makes the CSS path do what the measured path does.
