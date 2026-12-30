---
kind: behaviour
fix: none
pr: 38638
---

# lsc/ui: hints take `delay` (default 300 ms), `ui.Side` has `.left` and `.right`, and a hint can be controlled with `open` and `ui.onOpenChange`

1. What changed. `ui.hintFor` takes `delay: int in 0..5000` (default 300; it
   was a fixed 500 ms, and focus still shows a hint at once), `open: bool`
   and `default_open: bool`. `ui.Side` has two more cases, `.left` and
   `.right`; a hint prefers the side it is given, flips to the other when
   its own has no room, and stays inside the window. A hint writes
   `data-side` with the side it used. A hint with `open` is controlled:
   the user's hover, focus, Escape and leave come to the app as
   `ui.onOpenChange(msg)` events carrying the asked state, and the hint
   shows only when the app sends `open: true`. `open` with `default_open`,
   and `open` with `ui.onClose` or `ui.onToggle`, are check errors.
2. What they see. Hints show 200 ms sooner. A `match` or `if` over
   `ui.Side` that names `.bottom` and `.top` must now name `.left` and
   `.right` too, which the compiler says.
3. What to do. Keep the old timing with `delay: 500`. For a hint the app
   controls, write `ui.hintFor(id, open: m.tip_open)` and
   `ui.onOpenChange("tipChange")` in the trigger's attributes.

## Behaviour change

A hint's default delay is 300 ms, not 500 ms.

Not loud: ☑️ a delay is a run-time event in the browser that no compile
error can reach; the exhaustive match over `ui.Side` is loud on its own.
