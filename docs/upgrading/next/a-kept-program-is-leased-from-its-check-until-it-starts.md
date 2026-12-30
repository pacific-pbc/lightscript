---
kind: behaviour
fix: none
pr: 6386
---

# A kept program is leased from its check until it exits, and one lost at its start builds again once

1. What changed. `lsc run` and `lsc test` take a lease on a run cache
   entry before they check it: a shared flock(2) of a new file beside
   it, `<key>.lock`, in `${XDG_CACHE_HOME:-$HOME/.cache}/lsc/run/`.
   `lsc run` holds it until its program has exited, and `lsc test` until
   the test ends, so a program that runs its own binary again by its
   cache path finds it there. The run cache's prune removes an entry
   only under that lock, so it leaves one that a run or a test holds;
   its bytes still count. So while many kept programs run at once, the
   run cache can sit over its limit (`LSC_RUN_CACHE_MAX_BYTES`, 8 GiB by
   default) until they end. A lease that can't be taken is a miss, never
   an error and never a wait. Where the lock file can't be opened, as in
   a run cache that can't be written, a run takes no lease and uses the
   cache as before.
2. What they see. The run cache holds a `<key>.lock` file, empty, beside
   each kept program's meta file (`<key>.<name>.meta`); a prune removes it with its entry,
   and a lock file left alone, as an older lsc's prune leaves one, in its
   turn. A run whose kept program is gone when it is to start, as when
   an older lsc's prune, which takes no lock, removed it after the check,
   no longer fails with "the kept program ... was removed before it
   started": it builds the program again, once, and runs it, and with
   `LSC_RUN_CACHE_LOG=1` says `lsc run: cache miss: the kept program
   <path> was removed before it started`. A test is built again and run
   the same way, and `lsc test` says so as `lsc test: cache miss: ...`.
   Only a second loss, of the program it built again, fails with the
   phrase, as before. `LSC_RUN_CACHE_LOG=1` says `lsc run: cache miss:
   the entry's lease could not be taken` where a prune holds the lock at
   the check, and `no lease: cannot open the entry's lock file (<why>),
   so the entry is checked and run without one` where the lock file
   can't be opened.
3. Who it hits. A tool that lists the run cache's folder and expects
   only `<key>` folders, `<key>.<name>.meta` and `.manifest` files there, and a
   runner that matched the phrase to report a test that did not start,
   such as project Q's, which now sees it only on a second
   loss.
4. What to do. Nothing. `LSC_RUN_CACHE=off` keeps no cache.

## Behaviour change

`lsc run` and `lsc test` keep a `<key>.lock` file beside each kept program
in the run cache, and a kept program gone before it started is built
again once, where it failed with "the kept program ... was removed before
it started" (next release; points 1 and 2 above).

Not loud: ☑️ the change is in what a run does with the cache at run
time, after any compile, so no compile error can see it; it was made to
close the race between a prune and a run's start.
