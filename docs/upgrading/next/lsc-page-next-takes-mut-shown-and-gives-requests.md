---
kind: break
fix: none
pr: 3371
---

# `page.next` takes `mut shown` and gives components' requests and stops

The change is in lib/page/page.lsc.

1. What changed. `lsc/page`'s loop now runs lsc/ui's components:
   `e <= page.next(s, mut shown)` routes a record whose handler is in a
   component's view, and a reply to a component's request, to that
   instance's `update`, applies the list that redraws it to `shown`, and
   gives what the steps queued, one item a call. So `next` takes `shown`
   as `mut`, and gives `ui.Event<Msg> | ui.Request | ui.Stop | ui.Broken
   | null`: a `ui.Request` is an effect for the loop to run with
   `task page.run[net.page(), clock](s, e, stop)`, and a `ui.Stop` ends a
   timer or subscription the loop runs. `next` also clears
   `shown.error` as it starts. `ui.Item` gains `reply`, and lsc/page's
   package declares `clock`.
2. What they see. The old call no longer compiles:
   ```
   error: `lsc/page.next` takes `shown` as `mut`; write `mut shown`
   ```
   Then `let shown` needs `let mut shown`, and a `msg = e.msg` after the
   `ui.Broken` arm fails until the two new arms are there, since
   `ui.Request` and `ui.Stop` have no `msg`.
3. Who it hits. Every page's `main` that runs the loop. A search of the
   consumers' checkouts found one outside this repository, a page in a
   downstream app's worktree.
4. What to do. Write `let mut shown` and `e <= page.next(s, mut shown)`.
   A page that places no component adds `if e is ui.Request: continue`
   and `if e is ui.Stop: continue` after `if e is null: break`. A page
   that places one runs each request and ends each stop, as
   lib/page/page.lsc's head shows: keep a `Map<(int, int), Running>`
   with `struct Running: stop: Channel<bool>`, start
   `task page.run[net.page(), clock](s, e, Channel<bool>(capacity: 1))`
   for a `ui.Request` (keeping the channel when `e.lasts`), send `true`
   to the channel at its `ui.Stop`, and to every one left as the loop
   ends.
