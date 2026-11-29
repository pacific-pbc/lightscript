---
kind: behaviour
fix: none
pr: 2317
---

# lsc/ui's `ui.switch`, and the checks that hold every switch to it

From F8 of the frontend options:
Radix's Switch, ported rather than imported.

1. New. `ui.switch(label, on, msg, attrs, thumb)` is an on/off
   setting: a button with `role="switch"`, `aria-checked` from `on`,
   the accessible name `label`, `data-state` ("checked" or "unchecked")
   on it and on its one thumb, a `span` with the attributes `thumb`. A
   press, Space or Enter sends `msg`, and the app's update flips the
   setting. `ui.disabled(true)` stops presses, and a `ui.labelFor` its
   id makes a press on the label a press on the switch.
2. Refusals. `ui.check`, `ui.html` and the diff refuse, as a
   `RenderError`, an element with `role="switch"` that is not a button,
   that has no `aria-checked` or one other than "true" or "false", that
   has no accessible name (`aria-label` that is not blank, or
   `aria-labelledby`), or that is a submit button. The page's membrane
   refuses `role="switch"` on anything but a button.
3. What to do. Write a switch with `ui.switch`. A view that built one by
   hand gets a `RenderError` naming what it lacks.

## Behaviour change

lsc/ui refuses a hand-built switch that `ui.switch` would not make (next
release). `ui.check`, `ui.html` and
the diff give a `RenderError` for an element with `role="switch"` that is
not a button, has no `aria-checked` of "true" or "false", has no
accessible name, or submits a form, where before it rendered. Write the
switch with `ui.switch`.

Not loud: ☑️ the role is a string a view passes at run time, which no
compile error can read, and lsc/ui has no app outside this repo's tests
until U7 ships the first one.
