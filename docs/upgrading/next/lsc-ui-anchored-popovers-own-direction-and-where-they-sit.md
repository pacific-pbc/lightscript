---
kind: behaviour
fix: none
pr: lsc/frontend-ui-fu-3
---

# lsc/ui: an anchored popover's start and end are its own direction's, it flips on its margin box, and a flow popover is measured where it sits

From the follow-ups of the anchored-popovers design.

1. What changed.
   1. Start and end. On the CSS anchor positioning path, `ui.anchor`'s
      `.start` and `.end` followed the containing block's direction (the
      window's, for a popover in the top layer); on the measured path,
      the anchor's. Both now follow the popover's own direction: the
      CSS path swaps `span-inline-start` and `span-inline-end` where the
      popover's direction is not the page's (its root element's, which
      the window takes), and the measured path reads the popover's. A
      resize or a scroll now places an open popover on the CSS path
      again too, as it did a measured one, so that a direction a media
      query turns while it is open counts.
      `block-end` and `flip-block` stay, so on a page whose writing mode
      is vertical the CSS path still hangs a popover beside its anchor,
      as before.
   2. The flip. The measured path put a popover above its anchor when
      the popover and one gap did not fit below; the CSS path, when its
      margin box, the gap on both sides, did not. Both now flip on the
      margin box.
   3. Where it is measured. A popover in the flow
      (`ui.popover(flow: true)`) was moved to `top: 0; left: 0` to
      measure each time, and its scale was read from its offset parent.
      It is now measured where it sits, and its scale is the drawn
      width over the used width (unrounded, with any scrollbar's
      gutter) of the first box around it
      that is drawn with a width and is neither inline nor
      `display: contents`, so a box that a transform, a filter or
      `contain` makes its containing block, without being positioned,
      counts. It hangs by the edges it is aligned on
      (`right` for an end-aligned one, `bottom` for one above its
      anchor), so one with no width of its own keeps that edge and its
      gap at the size it takes where it lands. A top-layer popover on
      the measured path is measured unplaced and placed by its top and
      left, at a scale of 1, as before.
   4. A flow popover inside a modal dialog, or inside a popover in the
      top layer, flips against the window alone: the top layer escapes
      the root's box, which it flipped against before.
   5. The membrane refuses a `popover` attribute on a `<dialog>`, as
      `ui.check` did already, so only a patch list made by hand sees it.
2. What they see. A popover whose direction differs from its anchor's
   or the page's hangs from its own start or end edge on both paths. A
   popover whose gap only just fitted below now opens above. A flow
   popover in a scaled box that is not positioned lands at that box's
   scale; one in a modal below the root's foot opens
   below its anchor where the window has room; and an auto-width one
   keeps its aligned edge. A scroller at its end no longer jumps as a
   flow popover in it is measured.
3. What to do. Nothing.

## Behaviour change

An anchored popover's `.start` and `.end` follow its own direction on
both paths, it flips above its anchor when its margin box (its gap on
both sides) has no room below, and a flow popover is measured where it
sits, at its containing block's scale, and flips against the window
alone inside a modal or a top-layer popover.

Not loud: ☑️ where a popover lands is a run-time event in the browser
that no compile error can reach; each change is a fix that makes the two
paths agree with each other and with the design.
