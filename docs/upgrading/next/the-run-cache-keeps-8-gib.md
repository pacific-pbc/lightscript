---
kind: behaviour
fix: none
pr: 7412
---

# The run cache keeps up to 8 GiB by default, not 1 GiB

From an interim change, until lsc reads the free disk.

1. What changed. `lsc run` and `lsc test` keep their programs in
   `lsc/run/` under `${XDG_CACHE_HOME:-$HOME/.cache}` up to 8 GiB by
   default, where lsc2 kept 1 GiB (compiler/lsc2/run.lsc,
   `runCacheDefaultBytes`). `LSC_RUN_CACHE_MAX_BYTES`, a whole number of
   bytes, still sets it. The build cache, `lsc/build/`, keeps 1 GiB, and
   `LSC_BUILD_CACHE_MAX_BYTES`, else `LSC_RUN_CACHE_MAX_BYTES`, still
   sets that.
2. What they see. Fewer rebuilds: on a shared host the 1 GiB held about
   25 programs of 35 to 50 MB and evicted each within minutes. And more
   disk: up to 7 GiB more per cache home, only where the cache fills.
   The limit is per cache home, not per user or per host, so a host with
   many homes (one per CI job or per pass) can use 8 GiB in each.
3. Who it hits. Hosts short on disk with many cache homes and no
   `LSC_RUN_CACHE_MAX_BYTES` set.
4. What to do. To keep the old limit, set
   `LSC_RUN_CACHE_MAX_BYTES=1073741824`; any whole number of bytes sets
   another. Delete `lsc/run/` to get its space back.

## Behaviour change

The run cache (`lsc/run/`) keeps up to 8 GiB per cache home by default,
where it kept 1 GiB (next release; point 1 above).
`LSC_RUN_CACHE_MAX_BYTES=1073741824` keeps the old limit.

Not loud: ☑️ the limit is disk use at run time, which no compile error
can see; that design (☑️ interim 8 GiB until lsc reads free disk,
a review and its later rounds) took this trade for fewer
rebuilds on shared hosts.
