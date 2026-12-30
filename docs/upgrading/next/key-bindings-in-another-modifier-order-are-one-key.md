---
kind: behaviour
fix: none
pr: 40114
---

# `ui.check` refuses two bindings of one key whose modifiers are written in another order

From a review follow-up of lib/ui's key bindings.

1. What changed. `ui.check` refuses two key bindings of one key on one
   element with "sets keydown twice". It compared their text, so two that
   named the same modifiers in another order, as `ui.onPageKey("Shift+j", …)`
   (written `Page+Shift+j`) beside `ui.press("Shift+Page+j", …)`, or
   `ui.onKey("Ctrl+Shift+k", …)` beside `ui.onKey("Shift+Ctrl+k", …)`,
   passed. The page reads a binding's modifiers as flags, so both matched
   one press and only the first ran. Now they are one key and refused.
   `Mod+` stays its own modifier: `Mod+k` beside `Ctrl+k` is two keys, as
   before.
2. What they see. The render's `RenderError`, natively and in `lsc test`:

   ```
   div: sets keydown twice
   ```

3. Who it hits. A view that binds one key twice on one element with its
   modifiers reordered: its second binding never fired. A search of
   LightScript's own sources and the consumers we checked finds none.
4. What to do. Keep one of the two bindings: the one that ran was the
   first the element got.

## Behaviour change

`ui.check` refuses two key bindings of one key on one element whose
modifiers are written in another order, as `Ctrl+Shift+k` and
`Shift+Ctrl+k`, with "sets keydown twice" (next release); it passed
them, and the page ran only the first.

Not loud: ☑️ the bindings' keys are strings a view builds when it runs,
so no compile error can compare them; the refusal is the render's
`RenderError`, held by lib/ui/tests/main.lsc's "are one key" cases.
