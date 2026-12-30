---
kind: new
fix: none
pr: 40328
---

# lsc/ui: a page sheet, a whole-window modal on an element the view keeps (`ui.sheet(page: true)`)

1. What changed. New in `lsc/ui`: `ui.sheet(page: true)` makes a page
   sheet, a sheet whose frame is the whole page. For one element that is a
   whole-window modal at one width and something else at another (a
   reading layout's aside: a sheet on a phone, a named column on a
   desktop), the view keeps one `div` or `section` at every width and
   switches only its attributes: at the phone width `ui.sheet(page: true)`,
   `ui.open`, `ui.role("dialog")` (or `"alertdialog"`), its name and
   `ui.returnFocusTo`; at the desktop width `ui.role("complementary")` and
   the same name. The element, its typed values and its mounted children
   stay across the switch. While it is open the membrane writes
   `aria-modal="true"`, shows it in the top layer as a manual popover where
   the browser has the Popover API (its `::backdrop` is the scrim's look),
   lends `inert` to every element beside its path up to `body`'s children
   (never to an ancestor), locks the page's scroll, keeps Tab and focus in
   it, closes it on Escape, a phone's back gesture (`CloseWatcher`) and a
   press that begins and ends outside it (at that press's click, which goes
   no further), all per `ui.dismissible`, and gives focus back to its
   opener or its `ui.returnFocusTo` target. When the view stops drawing it
   as a page sheet while it is open (the width changed), the membrane drops
   all of that itself, leaves focus where it is and reports `ui.onClose`
   once, so a model that follows `ui.onClose` holds it closed.
2. What they see. Nothing that compiled changes: a view that never writes
   `page: true` draws as before, and contained sheets, dialogs and popovers
   keep their paths.
3. Who it hits. No one: the argument is new. `ui.check` refuses a page
   sheet on anything but a `div` or `section`; one without role `dialog`
   or `alertdialog`, a name or `ui.returnFocusTo`; a view-written
   `aria-modal` (on any sheet, as before); a page sheet open inside
   another open layer, or beside an open `auto` popover, modal, contained
   sheet or page sheet in either tree order; and bare text (other than
   white space) in any element between a page sheet and the root. Bare
   text the host page holds beside the way to the sheet, which `inert`
   cannot cover, gets one console line naming the element that holds it.
4. What to do. Nothing. A layout that wants one element to be a modal at
   one width and a column at another moves to the page sheet and keeps
   `ui.onClose` on the element at both widths. A modal that never becomes
   anything else stays a `ui.dialog`.
