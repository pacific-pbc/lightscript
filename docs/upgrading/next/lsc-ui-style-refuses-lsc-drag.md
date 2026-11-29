---
kind: behaviour
fix: none
pr: 33961
---

# `ui.style` refuses `--lsc-drag` and `--lsc-drag-progress`, which the membrane writes for a `ui.drag`

From `ui.drag`, a drag with snap points that the page runs itself.

1. What changed. A view's `ui.style("--lsc-drag", ...)` or
   `ui.style("--lsc-drag-progress", ...)` is refused, by `ui.check`,
   `ui.html`, the diff and the membrane: the membrane writes those two
   properties on a drag node as it moves (lib/ui/check.lsc,
   `nodeProblem`). Any other `--` name is allowed as before.
2. What they see. A `RenderError` that says "style --lsc-drag is the
   membrane's, which writes it for a `ui.drag`; name your own property
   something else".
3. Who it hits. A view that sets either property itself. No `.lsc` file
   in LightScript does.
4. What to do. Rename your property, here and in your stylesheet.

## Behaviour change

`ui.style` refuses `--lsc-drag` and `--lsc-drag-progress` with a
`RenderError` that says what to write (next release).

Not loud: ☑️ a style's property name is a string the view builds at run
time, which no compile error can see; the refusal is loud at render,
naming the property (the `ui.drag` design's call, Nov 29 2026).
