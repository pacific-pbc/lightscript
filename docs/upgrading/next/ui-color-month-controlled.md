---
kind: behaviour
fix: none
pr: 40178
---

# lsc/ui: a color or month input's value is the model's on every redraw

A `ui.colorInput` or `ui.monthInput` now gets its `value` as a live value,
as a text, date or number field does: the app's value is written to the
control at each redraw.

## Behaviour change

Before, the app's value was written to the control only when it changed,
so a pick the user made and the app did not keep stayed on screen. Now the
app's value goes back at the next redraw. An app that draws a color or
month input with a fixed or stale `value:` and reads the pick only from
`on_change` or `on_input` sees the pick snap back: keep the picked value
in the model and pass it as `value:`.

Not loud: ☑️ this is a runtime change in what a redraw writes to a control;
no compile error can see whether an app keeps the user's pick in its model.
