---
kind: break
fix: lsc fix
pr: 30527
---

# Hand-built JSON is an error of `lsc check`, `run`, `build` and `test`, counted per repo in `lsc-baselines.txt`; `lsc fix --write-baseline hand-json` writes it

1. What changed. `lsc check`, `lsc run`, `lsc build` and `lsc test` stop on
   JSON built by hand, in any file that is no test or fixture: a `+` chain
   with a JSON key literal in it, `"{\"id\":" + json.quote(id) + "}"` or a
   key built as `",\"id\":" + json.quote(id)`, and a template with a key and an
   interpolation, `f'{"id": ${id}}'`, where a literal of the expression
   opens with `{` or `[` and a key, or it calls `json.quote`
   (docs/upgrading/next/hand-json-flags-only-json-shaped-text.md). A library may mark its hand-written helpers with
   `@prefer("<what to use instead>", rule: "hand-json")` (a new
   annotation, on a function); the error names the replacement of the
   `@prefer` function the expression calls, else `json.encode<T> (a @wire
   struct)`. lib/json's `quote` is not marked yet: that waits on the next release. Not errors: a
   file under a directory named `tests`, `test`, `testdata`, `testkit`,
   `fixtures`, `e2e`, `bench` or `benches`, or named `test_*.lsc`,
   `test-*.lsc`, `*_test.lsc` or `*.test.lsc`; a literal given to
   `startsWith`, `endsWith`, `contains`, `indexOf`, `stripPrefix`,
   `stripSuffix` or `json.decode<T>`; a constant key literal; a
   `json.quote` with no key literal in its chain; a file in no checkout (no
   `lsc-baselines.txt` or `.git` in a folder above it), or under a
   `target` or `node_modules` folder below the checkout's root (build
   output and copies, such as a test's program under target/tmp).
   A deliberate hand writer takes `// allow: hand-json: <reason>` on the
   line above the first line of its statement or expression, at that line's
   indentation; the allow covers that statement or expression across its
   wrapped lines. A bare allow, an empty reason, `hand-json` in a column-1
   `// allow:` list, and an allow with no hand-built JSON in the statement
   below it are errors.
   Existing sites are not allowed one by one: each repo keeps
   `lsc-baselines.txt` at its root, a `hand-json <path> <count>` line per
   file, sorted (any check may use the same file, through baselines.lsc),
   found from each file by walking up to the first folder that holds it
   (`.git`, a folder or a `gitdir:` file, ends the walk). A file with more
   sites than its line, or no line, errors at each site; one with fewer
   errors once, "stale baseline", so a sweep lowers the count in its own
   change. Both are errors only in the program's own files, those in its
   root module's folders (for a page build, each named library's): in a file the program imports they are warnings,
   `<path>:<line>:<col>: warning: hand-json: ...`, so one file off its line
   fails the check and tests of its own folder (and
   `lsc fix --write-baseline hand-json --check`), not every program that
   imports it. An allow line's errors stay errors in every file. `lsc fix --write-baseline hand-json` writes the lines from the tree's
   `.lsc` files outside hidden folders, `target` and `node_modules`, and
   only lowers or removes them (`--initial` writes the first lines).
   `--baselines <path>` gives the file for every
   module under its folder, with no walk, where a build has no `.git`.
   The error stops every command that checks a program: `lsc check`, `run`,
   `build` and `test` all run it, with the same lines and the same
   `LSC_HAND_JSON` switch. `--baselines <path>` and `--site-counts <out>`
   are flags of `check`, `run` and `build`; `lsc test` takes `--baselines`
   and refuses `--site-counts` (each test program would overwrite the
   file; count with `lsc check --site-counts`). Each module's sites are kept
   with its text's digest in `lsc/hand-json/` of the cache home, so a warm
   check lexes no file; the baseline file is read on every check.
   `LSC_HAND_JSON_FACTS=off`, or a build, run or check cache set to `off`,
   keeps no facts.
2. What they see.
   ```
   main.lsc:11:10: error: hand-json: main.lsc has 1 sites; lsc-baselines.txt allows 0; hand-built JSON: use json.encode<T> (a @wire struct); a deliberate hand writer takes `// allow: hand-json: <reason>` on the line above
   main.lsc:1:1: error: hand-json: stale baseline: main.lsc now has 2 sites; run lsc fix --write-baseline hand-json to lower it
   ```
3. Who it hits. A repo that writes JSON by hand: LightScript's baseline
   is in this change; every downstream project and any other
   repo with .lsc files write theirs with `lsc fix --write-baseline hand-json`
   before the switch turns on.
4. What to do. Move the JSON to a `@wire` struct and `json.encode<T>`, or
   run `lsc fix --write-baseline hand-json` at the repo's root and commit
   `lsc-baselines.txt`, then run `lsc fix --write-baseline hand-json --check`
   in CI. `LSC_HAND_JSON=off` turns the check off.
