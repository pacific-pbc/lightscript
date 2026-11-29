---
kind: behaviour
fix: none
pr: 4999
---

# A cached `lsc run` checks its files by their state, not their text

From the fast start design, F1.

1. What changed. A hit of `lsc run` no longer loads, parses and hashes
   every source to find its entry. A run of one source, file or folder,
   keeps a manifest beside its entry: every name in each folder its load
   can read, and each source's kind, mode, owner, size, modification time
   in ns, device, inode and real path, and whether this user could open
   it, for each source in a folder the load read one from; a hit opens
   each such source again, as the load would read it, and compares (a
   source in a folder the load read none from cannot change the load
   while every name and state is the same, so it is not opened). The next run lists those folders and, where
   each name and state is the same, runs the kept program
   (compiler/lsc2/run_manifest.lsc). Any change loads the sources and
   keys them as before. A program of packages (package.lsc), and a run
   under `--unstable-os-sandbox` or `--target node`, keeps no manifest.
2. What they see. The same output, sooner: a cached Claude hook of
   1.6 MB on a build host took 1.96 s and now takes 10 to 13 ms
   (docs/script-mode.md, "The build cache"). `LSC_RUN_CACHE_LOG=2` also
   prints `lsc run: manifest hit`, `manifest kept`, or why not. One edit
   is not seen: one that keeps the file's inode, mode and size to the
   byte and puts its modification time back to the ns, as a tool that
   writes a file in place and then sets its old time can. That run runs
   the program kept before the edit. A file or folder that changed within
   2 s before the load, or during it, is never trusted (git's "racy"
   rule), so two edits in one tick of a coarse clock are not such a case,
   nor is a file or folder moved into another's place and back while one
   load runs: a run that keeps a manifest reads its files' states again
   after the load, and loads and keys the sources again.
3. Who it hits. Only a tool that rewrites a source in place and restores
   its old modification time. None is known in this repo or its
   consumers.
4. What to do. Nothing. `LSC_RUN_CACHE=verify` loads and keys the sources
   on every run too, and fails a run whose manifest named another entry,
   with the manifest to remove; `LSC_RUN_CACHE=off` keeps no cache.

## Behaviour change

A cached `lsc run` runs the program it kept before an edit to a source
that kept the file's inode, mode and size and put back its modification
time to the ns (next release; point 2 above). Before, each hit hashed
every source's text, so such an edit was a miss. `LSC_RUN_CACHE=verify`
fails such a run and names the manifest.

Not loud: ☑️ the edit comes after the compile, so no compile error can
see it; the fast start design, in a tradeoff it
weighed (two-model review, Nov 10), took this trade for hits that skip the
parse, held by the racy rule, the private cache folder and
`LSC_RUN_CACHE=verify`.
