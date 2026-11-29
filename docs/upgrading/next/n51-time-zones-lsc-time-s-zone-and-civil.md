---
n: 51
kind: new
fix: none
pr: 778
---

# Time zones: `lsc/time`'s `Zone` and `Civil`, and `lsc/zoneinfo`

1. What changed. `lsc/time` gains `Zone`, `Civil`, `zone(name)`,
   `parseZone(name, data)`, `civil(ms, zone)` and `zoneDataVersion()`,
   and a new package, `lsc/zoneinfo`, gives `load(name)`, which reads the
   system's tzdata with `fs.read` (`lsc doc time`, "Time zones").
2. What they see. Nothing that compiled changes. `Timestamp.strftime`
   writes `%Z` as it is, as before; `Civil`'s writes the zone's
   abbreviation. `lsc/time` still declares no capability, so a manifest
   that depends on it grants nothing new.
3. Who it hits. A project that vendors `lib/time`: it gains `zone.lsc`
   and `zonedata.lsc`, and its other files changed, so its tree hash
   moves.
4. What to do. Re-copy a vendored `lib/time` and run `lsc pkg lock`
   (item 17). A manifest that depends on a copy of `lib/zoneinfo` grants
   it `fs.read` (`Dep(name: "zoneinfo", path: "...", grant: [fs.read])`)
   and keeps `lib/time` beside it, which its lock names.
