---
kind: behaviour
fix: none
pr: 3459
---

# A list the membrane refuses drops the focus its render asked for

The change is in lib/page/page.lsc.

1. What changed. `page.focus(s, id)` and a component's `ui.focus` ask
   for a focus after the next list. When the membrane refused that list,
   or it stopped and the page drawn again stopped too, the membrane kept
   the focus for the next list that applied, which could be much later
   and move the user's focus then. Now such a list drops it. A list that
   stops once and is drawn again still takes its focus after the redraw.
2. What they see. After a refused list, a later click or reply no longer
   moves the focus to the element that render named.
3. Who it hits. Pages whose lists the membrane refuses, which lsc/ui's
   own checks keep rare: for instance a page script that sets the root's
   display to inline. `shown.error` reports each such list.
4. What to do. Nothing. To focus the element after the next list that
   applies, call `page.focus` again then.

## Behaviour change

A list the membrane refuses, or that stops and stops again when drawn
anew, no longer leaves its `page.focus` or `ui.focus` for a later list,
which moved the user's focus long after the render that asked (next
release).

Not loud: ☑️ the change is in when the browser moves the focus at run
time, which no compile error can reach; it only drops a focus whose list
never showed.
