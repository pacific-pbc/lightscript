---
kind: behaviour
fix: none
pr: 3530
---

# lsc/ui refuses a component placement that would take the mount number `int.max`

From the UI contract, section 4.4 (lib/ui/part.lsc, `Part.start`).

1. What changed. A new instance takes the page's next mount number
   (`ui.Mounted.mounts`). Before, the counter saturated at `int.max`, so
   once it got there every later instance took `int.max` too, and two
   instances could share their scoped ids and the records and replies
   that find them by that number. Now a placement that would take
   `int.max` is refused as its list's problem, as a placement attribute
   other than `ui.key`, `ui.provide` or `ui.formRef` is: the list keeps its last good children, and
   `Diffed.error` (`shown.error` in lsc/page) says
   `the page has no mount number left: a new instance would take int.max`
   at its place.
2. What they see. Nothing, on a page: its mount numbers start at 1, and
   it takes `int.max` mounts, about 290,000 years at a million a second.
   Code that hands lsc/ui a `ui.Mounted` whose `mounts` is `int.max` gets
   that problem where it used to get instances that shared the number.
3. Who it hits. Only code that builds a `ui.Mounted` with `mounts` at
   `int.max`; a search of our checkouts found none outside
   lib/ui's tests. `ui.liveMount` takes its number from its caller, as
   before.
4. What to do. Nothing.

## Behaviour change

A component placement that would take the mount number `int.max` is
refused as its list's problem, rather than given the number every later
instance would share (next release; UI contract 4.4).

Not loud: ☑️ (UI contract 4.4) the change is in
which mount number a render gives at run time, after `int.max` mounts,
which no compile error can reach; it replaces a silent clash with a
reported refusal.
