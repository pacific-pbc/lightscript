---
n: 31
kind: break
fix: none
pr: lsc/registry-add-update
---

# A registry log stamps each release's time; an older `lsc` refuses it (P6)

1. What changed. The registry's log writer ends each release entry with
   a line `published <unix seconds>`, after the owner's signatures, and
   `lsc pkg add` and `lsc pkg update` use it: they pick the newest
   release at least 3 days old unless the command names a version
   (docs/p6-add-update.md). The owner-signed statement is unchanged.
2. What they see. An `lsc` from before this change refuses the whole log
   of a registry with one stamped release, in `lsc pkg lock`, `fetch`,
   `diff` and `review`, and an older `lsc pkg witness` stops cosigning:

   ```
   a log entry ends with `sig` lines
   ```

   Nothing builds against a release it could not check; an offline
   build from an existing lock and cache is not affected.
3. Who it hits. Anyone who reads pkg.lightscript.org, whose first
   releases are the first stamped ones, or a registry written by this
   `lsc`. No consumer reads a registry today; the log was empty on
   Nov 5.
4. What to do. Move the pin, and every witness's `lsc`, to this release
   or later before reading such a registry. A registry written by an
   older `lsc` still reads; its releases have no time, so `add` and
   `update` take them only by name.
