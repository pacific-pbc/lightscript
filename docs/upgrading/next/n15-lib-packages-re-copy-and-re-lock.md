---
n: 15
kind: break
fix: none
pr: 
---

# lib packages: re-copy and re-lock

1. What changed. `lib/base64` (N13) and `lib/time` (N12) changed, so
   their tree hashes did, and `lib/http`, `lib/jsonpath` and
   `lib/catalog_server` were re-locked here. `lib/ot`, `lib/crdt`,
   `lib/jsonpath` and `lib/catalog_server` call `sortedBy` and
   `sortedWith` (N21), so their hashes moved too. `lib/csv` (N7) and
   `lib/log` (N11) are new. `lsc pkg lock --check` passes on every
   package of lib/.
2. What they see. A vendored copy of `lib/base64` or `lib/time` from this
   release, with a lock written against the 2026-11 release's copy:
   `lsc pkg lock --check` names the package whose hash moved. The new
   `lib/base64` needs a compiler that has the built-in base64 (N13).
3. Who it hits. Project C and project E, which vendor `lib/base64`, and
   project N, project E and project C, whose vendored copies of `lib/ot`,
   `lib/jsonpath` and `lib/catalog_server` call `sortBy` (N21).
4. What to do. Re-copy the package with the pin that carries it and run
   `lsc pkg lock` in each package that records it, as in item 17. Since
   N26 there is no `lib/base64` to copy: delete the vendored one, and
   re-copy the packages that depended on it (N29).
