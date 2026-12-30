---
kind: behaviour
fix: none
pr: 40220
---

# A controlled field's value set by a script comes back to the model's at the next render

From a colour field and a month field whose page script set `.value` with no event.

1. What changed. A field with a controlled value (`ui.value`, a colour, a
   month, a select, a textarea) kept whatever a script wrote to its `value`
   property with no `input` or `change` event, for as long as the model's
   value stayed the same: the render sent the model's value, but the page
   took it for what it already showed. Now a render writes the model's
   value back over a value set that way. Typing, a composition and a
   record the app has yet to answer are untouched.
2. What they see. A script's `input.value = "x"` (or a form reset) on a
   controlled field lasts until the next render, which shows the model's
   value again. Before, it stayed while the model did not change.
3. Who it hits. A page that sets a controlled field's value from a script
   with no event and relies on it staying. A search of LightScript's own
   sources finds none.
4. What to do. Send the change through the app: dispatch an `input` or
   `change` event after setting the value, so the app's model takes it.

## Behaviour change

A render writes a controlled field's model value back over a value a script
set with no `input` or `change` event, where the field kept the script's
value while the model stayed the same (next release).

Not loud: ☑️ the property is written in the page at run time, so no compile
error can see it; the behaviour is held by tests/dom_membrane's "silent
value" cases in a real browser.
