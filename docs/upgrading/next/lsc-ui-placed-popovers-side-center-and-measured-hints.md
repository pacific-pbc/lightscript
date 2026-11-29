---
kind: behaviour
fix: none
pr: 20788
---

# lsc/ui: placed popovers take `side` and `align: .center`; hints, and popovers above or centred on their anchor, are measured, flip and slide

1. What changed. `ui.hintFor`, `ui.popupOf` and `ui.anchor` take
   `side: .top` (the default is `.bottom`, as before), and `ui.Align`
   has a third case, `.center`. The membrane now measures where a hint
   goes, and where a popover with `side: .top` or `align: .center` goes,
   on every engine, rather than placing it with CSS anchor positioning.
   A measured popover in the top layer gets `position-area: none` with
   `!important`, so a page rule no longer moves it. On engines without
   CSS anchor positioning (Safari before 26, Firefox), and for every
   hint, a top-layer popover now slides along its anchor to stay inside
   the window, never past the anchor's far edge, and with room on
   neither side it takes the side with more.
2. What they see. A hint near the window's end edge stays inside the
   window at its own width, where it used to wrap narrower; on Safari
   before 26 and Firefox, a menu that would have run past the window's
   edge now sits inside it. A page rule that set `position-area` on a
   hint, with or without `!important`, no longer moves it: use `side`
   and `align` instead. A `match` or `if` over `ui.Align` that names
   `.start` and `.end` must now name `.center` too, which the compiler
   says.
3. What to do. For a hint above its trigger, centred, as Radix's
   tooltips are, write `ui.hintFor(id, align: .center, gap: 6,
   side: .top)` and drop any `position-area` rule for it.

## Behaviour change

A hint, and a `ui.anchor` or `ui.popupOf` popover with `side: .top` or
`align: .center`, is placed by the membrane's measurement on every
engine, and slides inside the window; a page's `position-area` rule no
longer moves a hint; and on engines without CSS anchor positioning a
top-layer popover slides inside the window and, with room on neither
side, takes the side with more.

Not loud: ☑️ where a popover lands is a run-time event in the browser
that no compile error can reach; the change makes the placement do
what item 1 describes (an exhaustive match over
`ui.Align` is loud on its own: the compiler names the missing
`.center`).
