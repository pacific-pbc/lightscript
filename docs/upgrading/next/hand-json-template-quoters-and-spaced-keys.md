---
kind: behaviour
fix: none
pr: 40517
---

# The hand-json rule reads a template quoter `f'"${s}"'` as a quoting helper, reads a key with spaces before its colon in every file, and counts no helper that only allowed chains call

1. What changed. A function whose body holds a template that is only a
   quoted value, `f'"${escaped}"'`, is a quoting helper, as one holding
   `"\"" + escaped + "\""` is. A file whose only key has spaces before
   its colon (`"{\"a\" : " + v`) is now read, where the rule passed it
   over before. A quoting helper whose every caller with a key literal is
   under a reasoned `// allow: hand-json: <reason>` is no longer a site.
2. What they see. A file whose JSON chains call a template quoter, or
   whose only keys are spaced, may have more sites, so a file at its
   `lsc-baselines.txt` count errors at each of its sites:
   ```
   quote.lsc:3:3: error: hand-json: quote.lsc has 1 sites; lsc-baselines.txt allows 0; hand-built JSON: use json.encode<T> (a @wire struct); a deliberate hand writer takes `// allow: hand-json: <reason>` on the line above
   ```
   A file whose quoting helper only allowed chains call has one fewer
   site, so `lsc check`, `run`, `build` and `test` error once on its
   line (`stale baseline: ... run lsc fix --write-baseline hand-json to
   lower it`), and `lsc fix --write-baseline hand-json --check` fails
   until the line is lowered.
3. What to do. Call `json.quote` (or `json.jcsString` for canonical
   JSON) instead of quoting by hand, or move the JSON to a `@wire`
   struct; a deliberate writer takes `// allow: hand-json: <reason>`.
   Lower a baseline line with `lsc fix --write-baseline hand-json`.

## Behaviour change

A template quoter `f'"${s}"'` is a quoting helper, a key with spaces before its colon is read in every file, and a helper only allowed chains call is no site.

Not loud: ☑️ it is a lint's count, with its own error naming the rule at each site of a file over its baseline; there is nothing more for a compile error to point at.
