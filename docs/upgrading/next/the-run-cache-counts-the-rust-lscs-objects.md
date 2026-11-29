---
kind: behaviour
fix: none
pr: 11192
---

# The run cache's limit counts the Rust lsc's objects/, and its prune removes them

From the run-cache prune change.

1. What changed. `lsc run` and `lsc test` prune `lsc/run/` under
   `${XDG_CACHE_HOME:-$HOME/.cache}` as one cache: the Rust lsc's part
   cache in it, `lsc/run/objects/`, now counts toward the limit with
   lsc2's programs. While the cache is past its limit, its `<key>.o`
   objects go in their turn, oldest last use first, with the programs.
   A `.write-` file there a day old is removed (compiler/lsc2/cache.lsc,
   `runObjectsScan`). An `objects/` that is a link is passed over, and
   the prune removes only in the folder it opened; a name there that
   is not UTF-8 is passed over and not counted. Before,
   lsc2 neither counted nor removed `objects/`, and the Rust lsc never
   counted lsc2's program folders, so a cache with an 8 GiB limit could
   hold about twice that.
2. What they see. On a host where a Rust lsc filled `objects/`, the
   first prune after the update removes objects and programs until the
   whole folder is under its limit, except entries kept or leased by a
   running program and files it fails to remove: pruning targets the
   combined limit, and those can leave it above that limit. The Rust lsc's
   next split link then compiles again the parts whose objects went.
   With `LSC_RUN_CACHE_LOG=1`, the eviction line counts the objects
   removed (`evicted 0 programs and 1 object (...`), and it now prints
   when only objects went.
3. Who it hits. Hosts that run, or once ran, the Rust lsc with the same
   cache home, so that `lsc/run/objects/` exists, whether or not they
   still run it. Others have no `objects/` and see no change.
4. What to do. Nothing. To keep more, raise `LSC_RUN_CACHE_MAX_BYTES`. No
   hand deletion of `objects/` is needed any more.

## Behaviour change

The run cache (`lsc/run/`) counts the Rust lsc's `objects/` toward its
limit and evicts those objects in turn with its programs (next release;
point 1 above).

Not loud: ☑️ it is disk use at run time, which no compile error can see,
and the prune removes only cache files that are rebuilt on demand
(the design, and a review asking for this entry).
