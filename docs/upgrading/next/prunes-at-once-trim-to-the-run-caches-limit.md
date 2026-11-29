---
kind: behaviour
fix: none
pr: 16929
---

# Prunes at once trim the run cache to its limit, not far below it

1. What changed. A prune of the run cache that skips an entry another
   prune is removing stops counting that entry's bytes. An entry a running
   program holds still counts.
2. What they see. Several `lsc run` or `lsc test` processes pruning one
   cache at once leave about `LSC_RUN_CACHE_MAX_BYTES` in it. They could
   empty it: 201 GiB fell to 3 GiB at a 32 GiB limit.
3. Who it hits. Anyone who shares a run cache between lsc processes that
   run at once, as a CI job does.
4. What to do. Nothing.

## Behaviour change

Prunes of the run cache that run at once trim it to its limit, where each
used to remove its own whole excess and could empty it (next release).

Not loud: ☑️ nothing in a program changes, and no check can see a cache's
size.
