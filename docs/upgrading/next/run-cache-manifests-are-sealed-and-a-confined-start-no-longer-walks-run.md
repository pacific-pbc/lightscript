---
kind: behaviour
fix: none
pr: 40427
---

# Run cache manifests are sealed, and a confined start no longer walks `run/`

1. What changed. Each manifest `lsc run` keeps in its run cache,
   `<name>.manifest`, is read only where its seal is that of its bytes:
   `<name>.manifest.id` beside it, a symbolic link whose target is the
   base64url of the manifest's sha256, as each entry's meta file has
   (`<key>.<name>.meta.id` in the run cache, `<key>.id` in the build cache). A kept program is checked again against its entry's
   sealed identity, with one name, just before `lsc run` or `lsc test`
   starts it, and one that changed since its check is built again once
   rather than started. A confined start with `fs.write`
   (`proc.start(confine:)`, `lsc run --os-sandbox`) no longer walks
   `run/` in lsc's folder for files with a second name, on Linux and on
   macOS; it still walks `pin/`, `hand-json/`, `test-facts/` and any
   folder it doesn't know.
2. What they see. The first `lsc run` of each script after the upgrade
   takes no manifest hit (its manifest has no seal): it loads its sources,
   hits the kept program as before, and keeps a sealed manifest, so the
   runs after it take the fast path again. Each manifest has a second name
   in the run cache's folder, `<name>.manifest.id`, a symbolic link that
   names no file, which the cache's own prune removes with it. A confined
   start with `fs.write` no longer costs more as the run cache grows.
3. Who it hits. Anyone with a run cache: one slower start of each script.
   A hard link of a kept program made outside lsc's folder now stays at a
   confined start, and the next run of that program builds it
   again, as the link set the program's status change time.
4. What to do. Nothing. A tool that writes a run manifest itself must
   seal it as lsc does: make a symbolic link whose target is the unpadded
   base64url of the sha256 of the manifest's bytes under a new name, and
   rename it over `<name>.manifest.id`. A tool that copies or backs up the
   cache should copy the seals as links (`cp -P`, `rsync -l`).

## Behaviour change

What an unconfined `lsc run` takes from its run cache without loading a
source, the key a manifest names, is now held by the manifest's seal, a
symbolic link a confined child can't write or replace, so a manifest
forged through a hard link or a descriptor the child holds is none; and a
kept program is checked by its sealed identity again just before it
starts, so one changed since its check never starts. That is what lets a
confined start leave `run/` out of its walk for second names,
about 19 ms of each start on a shared host whose run cache held 15,584
entries.

Not loud: a stale manifest is a load of the sources, and a changed kept
program a rebuild, which no compile error can show; ☑️ the lane, Dec 10
2026 (`run/` out of the walk, on Linux and, once mac-ci showed Seatbelt
refusing a confined child any link or rename across lsc's folder, on
macOS, with the seals and the check before each start standing in for
it).
