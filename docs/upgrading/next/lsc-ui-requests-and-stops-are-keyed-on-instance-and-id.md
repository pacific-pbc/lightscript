---
kind: break
fix: none
pr: 2680
---

# lsc/ui's components: a request is known by the pair (instance, id), and `ui.Stop` gains `instance`

From a security review of the component engine (the contract, 4.4;
lib/ui/component.lsc).

1. What changed. Request ids still come from the page's counter, which
   the caller threads as `ids`, but a request is now known by the pair
   of its instance's mount number and its id. `ui.Stop` gains
   `instance: int`, so every stop says whose request it ends, and the
   engine matches requests, replies and stops on the pair, never on the
   id alone. An id that two instances share, as when a caller threads a
   stale `ids`, no longer lets one instance's stop end the other's timer
   or subscription in a loop keyed on the pair. `ui.Ran` gains
   `refused: int = 0`: once `ids` reaches `int.max`, an effect that needs
   an id is refused and changes nothing, rather than given an id in use.
2. What they see. Code that makes a `ui.Stop` with only an id no longer
   compiles; the error names the missing field `instance`.
3. Who it hits. Only code that makes a `ui.Stop` itself, or keeps the
   loop's stop channels by `Stop.id` alone. A search of the consumers'
   checkouts found no `ui.Stop` outside this repository:
   the engine first shipped in lsc-26c7831a on Nov 7 2026, and the app
   loop that runs its requests (`page.next`, `page.run`) is not built.
4. What to do. Give `instance` wherever you make a `ui.Stop`. Key a
   loop's stop channels on the pair, as one downstream app's loop does:
   `Map<(int, int), Channel<bool>>()`, with `stops[(e.instance, e.id)]`
   for a `ui.Request` and `stops.get((e.instance, e.id))` for a
   `ui.Stop`. Never give a mount number to a second instance while the
   page lives. Keep request ids inside the page: they are no token, and
   no boundary between components.

## Behaviour change

lsc/ui's component engine refuses an effect that needs a request id once
`ids` has reached `int.max`, and counts it in `Ran.refused`; before, the
counter saturated and gave the new request the id of one already in use.
Find it by checking `Ran.refused` after each `live...` call.

Not loud: ☑️ only a page that has handed out `int.max` request ids, or a
caller that passes such an `ids`, sees it, and what changes is which
requests the engine asks for, which no compile error can reach; lsc/ui's
component engine first shipped on Nov 7 2026 and has no user outside this
repository's tests (the security review's condition 8).
