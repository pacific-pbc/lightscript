---
kind: behaviour
fix: none
pr: 41077
---

# lsc/ui: an IME composition ends with one input record, and records sent while it composes say so

From the caret design's write half (Q4).

1. What changed.
   1. When an IME composition in a text field with `on_input:` ends, the
      membrane makes the commit's own edit to the text the app last gave,
      as it replays a waiting record, then sends one more input record:
      the field's text, its selection, `input_type`
      "insertCompositionText" and `composing` false. An input event the
      browser fires after the composition's end with that same text sends
      no second record.
   2. A record sent while the field composes has `composing` true. Before,
      `Event.composing` was always false.
   3. A `selection:` the app gives while the field composes waits for the
      composition's end, and is put then unless the commit changed the
      text after the last record.
   4. An email field (`emailInput`), which has no selection API, does
      the same: its records carry `composing` and `input_type` as a text
      field's do, with `selection` null.
2. What they see. One more `on_input` message for each composition, the
   last of it, with `e.composing` false; the messages before it have
   `e.composing` true.
3. Who it hits. An app that counts input messages, or that formats a
   field's text on every message: formatting while the field composes
   would rewrite text the user has not finished.
4. What to do. Skip a message whose `e.composing` is true, and format on
   the closing one.

## Behaviour change

When an IME composition in a field with `on_input:` ends, lsc/ui sends one
closing input record (`composing` false, `input_type`
"insertCompositionText"), and none for a browser's later input event with
the same text. Records sent while the field composes have `composing`
true; before, it was always false. An email field's records do too, with
`selection` null.

Not loud: ☑️ the caret design's Q4 call (its tentative gavel row,
Option 1): when a composition ends is a run-time answer to the user's
keyboard, which no compile error can see.
