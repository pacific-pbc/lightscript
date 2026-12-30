---
kind: new
fix: none
pr: 40038
---

# lsc/ui: `ui.anchor`, `ui.popupOf` and `ui.hintFor` take `boundary:`, a bounded popover writes `data-side`, and `ui.onPlaced` sends the side it took

1. What changed. The three placing builders take `boundary: "<id>"`, the
   `ui.id` of an element of the view. The membrane then flips and slides
   the popover inside that element's box (cut to the window) instead of
   the window, as Radix's `collisionBoundary` does, so a callout over a
   map canvas stays on the map. A popover with a boundary is always
   measured, never placed by CSS anchor positioning. A boundary the view
   does not hold leaves the window as the boundary. A popover with a
   boundary writes the side it took, after any flip, as `data-side`, as a
   hint does, and `ui.onPlaced(msg)` sends `msg` as it opens and each time
   its side changes; `ui.placedSide(e)` reads the side (`ui.Side`, or null
   where the event's value names no side). The native popover's focus and Escape handling
   are unchanged.
2. What to do. For a callout whose tail follows its side:
   `ui.anchor(pin, side: .top, gap: 8, boundary: "map")` with
   `ui.onPlaced(Placed())`, and in `update`, `ui.placedSide(e)`.
3. Written as a last word `@<id>` of the `anchor`, `popupof` or `hintfor`
   value, after the words that were there. A page that writes none of it
   gets the values it always got.

Nothing existing changes; no entry in the guide's "Behaviour changes" is
needed.
