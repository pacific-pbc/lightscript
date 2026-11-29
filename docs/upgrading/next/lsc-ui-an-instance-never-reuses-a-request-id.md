---
kind: break
fix: none
pr: 2807
---

# lsc/ui's components: `ui.Live` gains `next_id`, and an instance never takes a request id at or below one it has used

From the last follow-up of the component engine's review, for the
component engine (the contract, 4.4; lib/ui/component.lsc).

1. What changed. `ui.Live` gains `next_id: int`, one past the highest
   request id the instance has used (0 before its first). Every step
   starts at it when the `ids` passed in is behind it, and moves it past
   the ids it gives. Before this change, a step started only after the ids
   the instance still waited on, so with a stale `ids` an id whose
   request had just ended could be given again: a fired timer whose
   reply step asked for another timer gave a `ui.Stop` and a
   `ui.Request` with the same pair in one `Ran`, and a loop that took the
   request first ended the new timer.
2. What they see. Code that makes a `ui.Live` itself no longer compiles;
   the error names the missing field `next_id`.
3. Who it hits. Only code that makes a `ui.Live` itself, which the
   engine's own `ui.liveMount` does; in this repository only
   lib/ui/tests/membrane's test page did. A search of the consumers'
   checkouts found no `ui.Live` or `ui.liveMount` outside
   this repository: the engine first shipped in lsc-26c7831a on Nov 7
   2026, and the app loop that will call it (`page.next`) is not built.
4. What to do. Make instances with `ui.liveMount`. Where you make a
   `ui.Live` yourself, give `next_id: 0` for an instance that has used
   no id yet, or one past the highest id it has used, which is past
   every id in its `pending`.

## Behaviour change

lsc/ui's component engine gives an instance a request id past every id
that instance has used, not only past the ones it still waits on, when
the `ids` passed in is behind; before, a stale `ids` could give it the
id of a request that had just ended. Find it by comparing the `ids` you
pass with the `Ran.ids` you get back.

Not loud: ☑️ only a caller that does not thread `ids` from one call to
the next sees it, and what changes is which ids the engine hands out,
which no compile error can reach; lsc/ui's component engine first
shipped on Nov 7 2026 and has no user outside this repository's tests.
