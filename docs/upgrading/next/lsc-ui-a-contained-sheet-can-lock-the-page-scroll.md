---
kind: new
fix: none
pr: 40829
---

# lsc/ui: a contained sheet can lock the page's scroll (`ui.sheet(lock_scroll: true)`)

1. What changed. New in `lsc/ui`: `ui.sheet(lock_scroll: true)` on a
   contained sheet locks the page's scroll while the sheet is open, with
   the lock a modal and a page sheet take (`overflow: hidden` on the
   document element, and `scrollbar-gutter: stable` only where the page
   shows a classic scrollbar and the caller left the gutter `auto`). It
   is counted with every other open modal and page sheet, on the sheet's
   island and the page's others, and the last to let go puts back exactly
   what the first found: the value, its `!important` or its absence. It
   gives the lock back however the sheet closes: the model, Escape, a
   scrim press, the node's removal, the attribute's removal, an unmount or
   a failed island. A view that changes the flag while the sheet is open
   takes or gives back the lock there and then, without closing the sheet
   or moving focus. Nothing else about the sheet changes: its frame alone
   is inert, it stays out of the top layer, it is not `aria-modal`, and
   focus moves as before. With `page: true` the flag changes nothing: a
   page sheet always locks.
2. What they see. Nothing that compiled changes: a sheet that never writes
   `lock_scroll: true` draws and behaves as before.
3. Who it hits. No one: the argument is new. A hand-written `sheet`
   attribute may now also be `"lock"`; any other value but `""` and
   `"page"` is still refused, by `ui.check` and the membrane.
4. What to do. Nothing. A contained sheet that must hold the page still
   behind it (a drawer over a long page) may add `lock_scroll: true`. A
   page that holds its scroll with its own stylesheet rule while the
   sheet is open (say `overflow: hidden` on `html` keyed to the sheet's
   `hidden`) can drop that rule for it: the flag's lock reserves the
   scrollbar's gutter only where a classic scrollbar shows, and is
   counted with every modal's and page sheet's. Drop a forced
   `scrollbar-gutter: stable` with it: the lock keeps a gutter the page
   set itself and then adds none, so a page that keeps `stable` still
   reserves a gutter where no classic scrollbar shows, and its width
   still shrinks while the sheet is open. A rule left in place stays in
   force beside the lock, with its own gutter.
