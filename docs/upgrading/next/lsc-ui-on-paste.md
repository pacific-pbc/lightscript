---
kind: new
fix: none
pr: 38655
---

# lsc/ui: `ui.onPaste(msg, consume: true)` gives the app a field's pasted text

1. What's new. `ui.onPaste(msg)` in `attrs:` of a `ui.input` or a
   `ui.textarea` sends `msg` when the user pastes into the field, with
   the clipboard's plain text as the event's `value` ("" when the
   clipboard has none) and the event's `key` "files" when the clipboard
   holds files, as an image does. The app gets no file bytes. With
   `consume: true` the paste inserts nothing, so the app decides what to
   do; without it the browser inserts the text as before.
2. What stays. A field with no `ui.onPaste` pastes as before, and the app
   hears of that edit only through `on_input`.
