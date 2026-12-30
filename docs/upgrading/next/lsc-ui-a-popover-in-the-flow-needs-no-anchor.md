---
kind: behaviour
fix: none
pr: 39376
---

# lsc/ui: a popover in the flow needs no `ui.anchor`: the page's CSS places it, and its trigger is not outside

1. What changed. `ui.popover(flow: true)` needed `ui.anchor`, which made
   the membrane place it `position: absolute`. Now `ui.anchor` is
   optional: with none, the membrane places nothing (no `position`,
   `inset` or `margin`) and the view's own CSS does, so a panel can sit in
   the page's flow. The membrane still opens and closes it with `ui.open`
   and closes it on Escape, on a press outside it and on focus leaving
   it, reporting `ui.onClose` or `ui.onToggle`. A button's
   `ui.popoverTarget` may name such a popover: it is its trigger, which
   opens nothing (the view's `on_click` does), but a press on it is not
   outside, so the press does not close the panel for the click to open it
   again. A popover in the flow with a `ui.anchor` still refuses a
   `ui.popoverTarget` button. `aria-expanded` stays the view's: the
   membrane writes none on the trigger.
2. Also: a press outside a popover in the flow with no `ui.anchor` that lands on nothing that
   takes focus gives focus back to the control that opened it at the press's release. A press on a control, or
   Tab out, leaves focus where it went.
3. What they see. A view that wrote a popover in the flow with no anchor
   got a `RenderError` from `ui.check`; it renders now. `ui.popupOf` on
   one is still refused, with a new message.
4. What to do. Nothing, unless you want the unanchored form.

## Behaviour change

`ui.check` accepts a popover in the flow with no `ui.anchor`, and a
`ui.popoverTarget` button naming it, where it refused both.

Not loud: ☑️ the change only accepts what `ui.check` refused, and the focus
give-back at release applies only to a popover in the flow with no
`ui.anchor`, which no program could write before: no program that compiled
and ran changes.
