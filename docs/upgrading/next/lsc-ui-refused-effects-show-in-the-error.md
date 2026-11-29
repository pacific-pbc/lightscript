---
kind: behaviour
fix: none
pr: 3530
---

# A component's effects refused for want of a request id show in `shown.error` and `ui.Seen`

From the UI contract (4.4; item 1;
lib/ui/part.lsc, diff.lsc, route.lsc and seen.lsc).

1. What changed. The component engine refuses an effect that would take
   the request id `int.max` (`ui.Ran.refused` counts it), and the rest of
   the step goes ahead. Before, the diff dropped that count, so nothing
   showed it. Now `ui.diff`, `ui.diffAt`, `ui.diffAtMany`, `ui.route` and
   `ui.answer` name it in `Diffed.error`, one problem for each instance
   that a render or an input refused effects, as
   `Search #3: the page refused 1 effect, since its request ids ran out`:
   a render's after the lists its checks refused; an input's first, then
   what its redraw refused. So `page.render` and
   `page.next` give it in `shown.error`, though the list applied whole.
   `ui.Seen` gains `refused: int = 0`, how many effects the page has
   refused that instance, beside `dropped`.
2. What they see. A loop that logs `shown.error` after each call, as
   lsc/page's sketch does, logs the refusal. `Diffed.error` and
   `shown.error` can be set when every list applied whole. Code that
   builds a `ui.Seen` itself still compiles, with `refused` 0.
3. Who it hits. No page reaches it: the page's request ids start at 1,
   and it takes `int.max` of them. Only code that hands lsc/ui a
   `ui.Mounted` whose `ids` is at `int.max` sees it. A search of the
   checkouts found no `ui.Seen` built outside lib/ui.
4. What to do. Nothing. Code that reads `error == null` as "every list
   applied" should read the problems: a refused effect refuses no list.

## Behaviour change

`ui.diff`, `ui.route`, `ui.answer`, `page.render` and `page.next` name
each component instance whose effects the page refused, its request ids
having run out, with how many, in `error` (`shown.error`), which is set
then even when every list applied whole, and `ui.Seen.refused` counts
them (next release; the contract, 4.4).

Not loud: ☑️ (the contract, 4.4, item 1) the change is in
what a render reports at run time, after `int.max` request ids, which no
compile error can reach; it only adds a report where there was none, and
`Seen`'s new field has a default.
