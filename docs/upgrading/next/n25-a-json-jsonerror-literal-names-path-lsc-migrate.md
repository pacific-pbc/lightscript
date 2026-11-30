---
n: 25
kind: break
fix: lsc migrate
pr: lsc/shims-libs
---

# A `json.JsonError` literal names `path`; `lsc migrate` writes it

From `lsc/shims-libs` (the compatibility survey's row 3).

1. What changed. RC3 added `path: ""` to a literal of lsc/json's
   `JsonError` that left it out, but only where lsc knew the package as
   lsc/json (item 10). That special case is gone, in lsc and in lsc2: a
   `JsonError` literal names `path` as any struct literal names each
   field. The error's help says what to write, for the `JsonError` of
   any module named `json`, a `--dep json=<dir>` copy too, and
   lsc-89a37e35's `lsc migrate` writes it in code written before
   it was required: `path: ""` after the literal's last field.
   (Until 2026-11-05, `lsc fix` wrote it.)
2. What they see. A compile error, where RC3 built the literal:

   ```
   apps/replay/reports.lsc:38:14: error: `json.JsonError` needs field `path`
     help: add `path: ""`, the path of an error about no part of a document, or the JSONPath of the value it is about, as `"$.items[3]"`; lsc-89a37e35's `lsc migrate` added `path: ""` to code written before it was required
   ```

   `json.JsonError(at: 0, message: m)` becomes
   `json.JsonError(at: 0, message: m, path: "")`, the value RC3 built,
   so nothing that runs changes. `lsc migrate` keeps each line where it
   is, so in a literal written one field to a line, `path: ""` joins the
   last field's line; `lsc fmt` lays it out again.
3. Who it hits. Project E's `apps/replay/reports.lsc`, its five literals
   at lines 38, 41, 61, 169 and 180, once its vendored `lib/json` is
   copied from a release with S1-21. At the commit surveyed it vendors a
   `lib/json` older than S1-21, whose `JsonError` has no `path`, and
   those literals build unchanged. The survey found no other consumer's
   own code that builds `lsc/json`'s `JsonError` without `path`. Proved
   on a copy of project E at that commit (the RC2 impact run's): with
   this branch's `lib/json` copied in and `lsc pkg lock apps/replay`,
   `lsc check apps/replay` gives the error above; `lsc fix apps/replay`
   (now `lsc migrate --from 2026-11 apps/replay`) adds `path: ""` to all
   five literals, and `lsc check apps/replay` passes.
4. What to do. Run `lsc migrate`, which reads the project's
   `lightscript.migrated`, or `lsc migrate --from 2026-11` on the
   program.
