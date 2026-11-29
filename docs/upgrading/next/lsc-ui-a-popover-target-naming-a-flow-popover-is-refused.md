---
kind: behaviour
fix: none
pr: lsc/frontend-ui-fu-5
---

# lsc/ui refuses a `ui.popoverTarget` button that names a popover in the flow

From a follow-up of a UI change.

1. What changed. A popover in the flow (`ui.popover(flow: true)`) is
   the membrane's alone: the page sees no `popover` attribute on it, so
   a button whose `ui.popoverTarget` (`popover_target:`) names it did
   nothing when pressed. `ui.check` and `ui.html` now refuse such a
   button as a `RenderError` at its place, which says to drop
   `ui.popoverTarget` and open the popover with `ui.open` from an
   `on_click` on the button. Where two elements have the id, the first
   in the tree, the one the page finds, decides.
2. What they see. A view with such a button, which rendered with a dead
   button before, now gets that error from `ui.check` (so from `lsc test`
   over its sample models) and from `ui.html` (a first paint). The diff
   checks only what a render changes, so a live page does not refuse it
   (☑️): its button still does nothing there. A `ui.popoverTarget` that
   names a popover in the top layer (`ui.popover()`) is unchanged.
   `ui.check` does not look into component placements, so it makes this
   check only on a tree that places none; `ui.html` makes it on the
   mounted page whole, where an instance's own ids carry its mount, so
   a button in an instance's view names nothing outside it, and kids
   that the view around it wrote into its slot keep that view's ids.
3. What to do. Drop the button's `ui.popoverTarget` and open the
   popover from the model: `ui.open(m.open)` on the popover, and an
   `on_click` on the button whose message flips `open`.

## Behaviour change

`ui.check` and `ui.html` refuse a button whose `ui.popoverTarget` names
a popover in the flow (`ui.popover(flow: true)`), which no button opens
by itself, with a `RenderError` that says to open it with `ui.open`.

Not loud: ☑️ a view's tree, and so which button names which popover,
is built at run time, which no compile error can reach; the refusal is
a `RenderError` from the checks, where the button did nothing before.
