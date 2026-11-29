---
kind: behaviour
fix: none
pr: 2729
---

# lsc/ui's components: a step's request ids start after the highest one its instance still waits on

From a follow-up (a code review and the UI contract's review,
follow-up 1), for the component engine (the UI contract, 4.4;
lib/ui/component.lsc).

1. What changed. `ui.liveMount`, `ui.liveUpdate`, `ui.liveProps` and
   `ui.liveAnswer` take the page's next request id as `ids`. When a
   caller passes an `ids` that is not past every id the instance still
   waits on, as when it did not thread `ids` from one call to the next,
   the step now starts after the highest of them. Before, it used `ids`
   as given, so one instance could have two requests with the same id:
   one reply then answered both, and a loop that keeps stop channels by
   the pair (instance, id) overwrote the first channel, so that timer or
   subscription could never be stopped. `Ran.ids` is the next id after
   the ones the step gave, as before.
2. What they see. No error: the step's requests have higher ids than
   the stale `ids`, and `Ran.ids` is past them. A caller that threads
   `ids` sees no change.
3. Who it hits. Only a caller that passes one instance a stale `ids`. A
   search of the consumers' checkouts found no caller of
   `ui.liveMount`, `ui.liveUpdate`, `ui.liveProps` or `ui.liveAnswer`
   outside this repository: the engine first shipped in lsc-26c7831a on
   Nov 7 2026, and the app loop that will call it (`page.next`) is not
   built.
4. What to do. Nothing; thread `ids` from each `Ran` to the next call,
   as the engine's header says.

## Behaviour change

lsc/ui's component engine gives a step's requests ids after the highest
id the instance still waits on, when the `ids` passed in is not past it;
before, it used the stale `ids`, and gave the instance two requests with
one id. Find it by comparing the `ids` you pass with the `Ran.ids` you
get back.

Not loud: ☑️ only a caller that does not thread `ids` sees it, and what
changes is which ids the engine hands out, which no compile error can
reach; lsc/ui's component engine first shipped on Nov 7 2026 and has no
user outside this repository's tests.
