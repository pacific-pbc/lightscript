---
kind: behaviour
fix: none
pr: 40985
---

# Each run-cache program keeps its own meta file and seal per run name

1. What changed. The run cache (`lsc/run/` under
   `${XDG_CACHE_HOME:-$HOME/.cache}`) now stores one meta file and seal
   per run name beside `<key>/<name>`: `<key>.<name>.meta` and
   `<key>.<name>.meta.id` (a symbolic link whose target is the unpadded
   base64url of the meta file's sha256), where it previously kept a
   single `<key>.meta` and `<key>.id` shared across every run name under
   `<key>/`. Flat caches (`build/`, `check/`, `encode/`, `lower/`) are
   unchanged (`<key>.meta` and `<key>.id`).
2. What they see. Every kept entry in a private run cache misses once
   after the upgrade, rebuilds, and writes `<key>.<name>.meta` and
   `<key>.<name>.meta.id`; `cachePrune` continues to count and sweep any
   older `<key>.meta` and `<key>.id` files when entries are evicted. Two
   distinct run names that share a cache key now both hit without
   invalidating each other's meta file. An `LSC_RUN_CACHE_READ` read-only
   layer published by an older `lsc` (which holds `<key>.meta` rather
   than `<key>.<name>.meta`) stops serving hits and falls back to private
   builds until published again with the new `lsc`.
3. Who it hits. Anyone with a private run cache (one rebuild per cached
   entry), owners of published `LSC_RUN_CACHE_READ` read-only layers, and
   any tool that lists `lsc/run/` expecting only `<key>.meta` and
   `<key>.id`.
4. What to do. Republish any `LSC_RUN_CACHE_READ` layers using the new
   `lsc` so read-only layers hold `<key>.<name>.meta`. Update tools that
   inspect `lsc/run/` directly to expect `<key>.<name>.meta` and
   `<key>.<name>.meta.id`. Private run caches need no action.

## Behaviour change

The run cache (`lsc/run/`) now keeps `<key>.<name>.meta` and
`<key>.<name>.meta.id` per run name instead of one shared `<key>.meta`
and `<key>.id` per key (next release; points 1 and 2 above). Each
private entry misses once after the upgrade, and read-only
`LSC_RUN_CACHE_READ` layers built by an older `lsc` stop serving hits
until republished with the new `lsc`.

Not loud: ☑️ the change is to the run cache's on-disk filenames at run
time, which no compile error can see; private caches rebuild cleanly on
the first miss and read-only layers fall back to private builds until
republished (Dec 17 2026).
