---
kind: new
fix: none
pr: 39167
---

# lsc/ui: a layer may play an exit before it hides (`ui.exitMotion`, `ui.onExited`)

1. What changed. New in `lsc/ui`: `ui.exitMotion()` and `ui.onExited(msg)`,
   for a dialog, a popover or a sheet the view opens and closes with
   `ui.open` (docs/reference.md, the `ui.exitMotion()` row). Such a layer
   takes `data-state="open"` or `"closed"` from the membrane. When it
   closes, the close happens at once as before (the layer stack, focus,
   the scroll lock, a dialog's `close()`, one `ui.onToggle` false), and
   the layer turns `inert` with `data-state="closed"` and stays drawn while
   the CSS animations and transitions on it and in it run, at most 1 s;
   then it hides. A reopen during the exit ends it with no second close.
   `prefers-reduced-motion: reduce`, or no running animation, hides it at
   once. `ui.onExited(msg)` also sends `msg` once it is hidden.
2. What they see. Nothing that compiled changes: a page that calls
   neither carries none of the new runtime
   (compiler/lsc/carried/jsgen-runtime-exit.js), and its layers hide as
   they close, as before.
3. Who it hits. No one: the names are new. `ui.check` refuses them off a
   layer, on a layer without `ui.open`, and beside a `ui.data` of
   `state`.
4. What to do. Nothing. A component that wants an exit adds
   `ui.exitMotion()` to its layer and styles `[data-state="closed"]` with
   an animation or a transition; a modal dialog's also needs
   `transition-behavior: allow-discrete` on `display` and `overlay`.
