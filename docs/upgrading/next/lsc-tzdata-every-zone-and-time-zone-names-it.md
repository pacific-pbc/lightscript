---
kind: behaviour
fix: none
pr: 21206
---

# lsc/tzdata embeds every tzdata zone and link, and `time.zone`'s refusal names it

1. What changed. The new package lsc/tzdata embeds tzdata 2026f's 598
   zones and links: `tzdata.zone(name)` gives any of them as a
   `time.Zone`, on every target and with no capability, and any other
   name is a `ParseError`; `tzdata.names()` and `tzdata.version()` list
   them. lsc/time keeps its 10 zones, now from tzdata 2026f (their data is
   2026e's), and its refusal names lsc/tzdata. lsc/zoneinfo is unchanged:
   where the system has no file, it still falls back to lsc/time's 10.
2. What they see. `time.zone("America/Sao_Paulo")` is still a
   `ParseError`; its message now ends "lsc/tzdata's `tzdata.zone(name)`
   gives every tzdata zone and link, and lsc/zoneinfo's
   `zoneinfo.load(name)` reads the system's zones". `time.zoneDataVersion()`
   is `2026f`.
3. Who it hits. A program that compares `time.zone`'s refusal text or
   `time.zoneDataVersion()` with fixed text. In LightScript only
   tests/time_zones does, and it is updated here.
4. What to do. Nothing in code. To show any zone, import lsc/tzdata and
   call `tzdata.zone(name)`; a program that never imports it carries none
   of its table.

## Behaviour change

`time.zone`'s refusal of a name it does not embed names lsc/tzdata, whose
`tzdata.zone(name)` gives every tzdata 2026f zone and link, and
`time.zoneDataVersion()` is `2026f` (next release; its 10 zones' data is
unchanged).

Not loud: ☑️ both are text a program reads at run time, which no compile
error can see (Nov 24).
