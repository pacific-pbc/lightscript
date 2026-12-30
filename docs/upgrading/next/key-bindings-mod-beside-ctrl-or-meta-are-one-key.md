---
kind: behaviour
fix: none
pr: 40184
---

# `ui.check` refuses `Mod+` beside `Ctrl+` or `Meta+` of the same key

From a review follow-up of lib/ui's key bindings.

1. What changed. The page reads `Mod+` as Meta on Apple and Ctrl
   elsewhere, so `ui.onKey("Mod+k", …)` beside `ui.onKey("Ctrl+k", …)`,
   or beside `ui.onKey("Meta+k", …)`, on one element matches one press on
   one platform and only the first ran. `ui.check` passed them as two keys.
   Now it refuses a binding that is the same key as another's, with the
   same other modifiers, on either platform, with "sets keydown twice".
2. What they see. The render's `RenderError`, natively and in `lsc test`:

   ```
   div: sets keydown twice
   ```

3. Who it hits. A view that binds `Mod+X` and `Ctrl+X` (or `Meta+X`) on one
   element: on one platform its second binding never fired. A search of
   LightScript's own sources finds none.
4. What to do. Keep one of the two: the one that ran was the first the
   element got. A `ui.onKeyCopy` beside a `ui.onKey` of the same chord is
   still allowed.

## Behaviour change

`ui.check` refuses `Mod+X` beside `Ctrl+X` or `Meta+X` on one element
(same key, same other modifiers) with "sets keydown twice" (next release);
it passed them, and one platform ran only the first.

Not loud: ☑️ the bindings' keys are strings a view builds when it runs,
so no compile error can compare them; the refusal is the render's
`RenderError`, held by lib/ui/tests/main.lsc's "meet on one platform" cases.
