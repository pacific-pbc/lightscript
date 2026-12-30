---
kind: behaviour
fix: none
pr: 39047
---

# lsc/ui: a layer whose opener the page no longer draws gives focus to a drawn target, and `ui.returnFocusTo` names it

A sheet that closed at a responsive breakpoint, its menu button already
hidden by the page's CSS, left focus on the body.

1. What changed.
   1. When a dialog, a popover or a sheet closes with focus in it (or
      nowhere), the membrane gives focus back to its opener only if the
      page still draws it and it is usable: in the page, not
      `display: none` or `visibility: hidden` on it or around it, not
      inside `hidden` or `inert`, and not disabled. Before, it called
      `focus()` on any opener still in the page, which a hidden or
      disabled one ignores, so focus fell to the body.
   2. When the opener can't take focus, focus goes, without scrolling,
      to the layer's `ui.returnFocusTo(id)` element if the page draws it
      and it takes focus; else to the nearest ancestor of the opener
      that is drawn and takes focus (a control, or a region with
      `ui.tabIndex(-1)`); else it stays where the browser put it. The
      membrane never moves it to the body. An opener removed from the
      page gives way to the `ui.returnFocusTo` element too.
   3. `ui.returnFocusTo(id)` is new: an attribute of a dialog, a popover
      or a sheet, which `ui.check` refuses on anything else, scoped to a
      component instance as `ui.id` is. The page sees no attribute.
2. What they see. A layer that closes while its opener is hidden (a
   breakpoint), removed, disabled or inert leaves focus on its named
   target or the opener's nearest focusable ancestor rather than the
   body. A layer whose opener is drawn and usable gives focus back to it
   as before.
3. What to do. Name a return target on each layer whose opener can
   disappear while it is open, as an app shell's sheet does: its main
   region, with `ui.tabIndex(-1)`, or a control that stays drawn.

## Behaviour change

A dialog, popover or sheet that closes while its opener is not drawn or
not usable gives focus, without scrolling, to its new `ui.returnFocusTo`
element, else to the opener's nearest drawn ancestor that takes focus,
else leaves it where the browser put it, rather than calling `focus()`
on the opener and losing focus to the body.

Not loud: ☑️ where focus lands as a layer closes is a run-time event in
the browser that no compile error can reach; the change is a fix that
keeps focus on a drawn element where it was lost to the body.
