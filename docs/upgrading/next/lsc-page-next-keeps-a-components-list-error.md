---
kind: behaviour
fix: none
pr: 3459
---

# `page.next` keeps a component's failed list in `shown.error` until it returns

1. What changed. When an input's list fails in `page.next` (the membrane
   refuses it, or it stops and the page is drawn again) and the input
   queued nothing for the loop, `next` receives again. A later list in
   the same call that applies whole used to set `shown.error` back to
   null, so the loop never saw the failure. Now `shown.error` keeps every
   failure until `next` returns: its message names each in order,
   joined by "; then ", and its problems are every failed list's.
   A list that stops and is drawn again (`page.render` or `next`) also
   names, after the stop, what the diff's own checks refused and what
   the new drawing's check refused, and, when the new drawing stops too,
   that stop last; before, the first kept only the stop, and the second
   only the second stop.
2. What they see. A loop that logs `shown.error` after each `next`, as
   lsc/page's sketch does, now logs a component's refused or stopped
   list, such as `the membrane stopped at patch 3: ...`, when `next`
   next gives it an item.
3. Who it hits. Pages that place components and run them in
   `page.next`. A search of our checkouts found one page
   outside this repository that calls `page.next` (a downstream app's
   `you` page); a page whose view places no component draws no list in
   `next`, so this changes nothing there.
4. What to do. Nothing; a loop that logs `shown.error` reports what it
   used to miss.

## Behaviour change

`page.next` no longer clears a failure in `shown.error` when a later list
in the same call applies whole, so a loop that logs `shown.error` logs a
component's refused or stopped list it used to miss, and a page drawn
again after a stop names every failure of that render, joined by
"; then " (next release).

Not loud: ☑️ the change is in which failures reach `shown.error` at run
time, in the browser, which no compile error can reach; it only adds
reports that were lost.
