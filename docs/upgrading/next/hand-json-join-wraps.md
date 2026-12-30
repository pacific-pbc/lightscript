---
kind: behaviour
fix: none
pr: 40590
---

# The hand-json rule finds a function whose value wraps a join in `{`/`}` or `[`/`]`, and lists it without counting it yet

1. What changed. A function whose value (after `return`, or as a
   block's statement, on one line or in fmt's `(` layout) is a `+` chain
   of exactly a lone `"{"` or `"["` literal, an operand that calls a join,
   and the matching lone `"}"` or `"]"`, is a join wrap, one at the
   helper, whatever its callers: `"{" + members.join(",") + "}"`. No key
   literal is in it, so the rule missed it before. A join so wrapped in a
   sentence (`"tried [" + xs.join(", ") + "]"`), a binding, an argument
   or a list item is none. This release finds and lists join wraps but
   does not count them against a file's line (step 1 of two;
   step 2 counts them once lightscript.pin carries this
   release).
2. What they see. No new error: a file is over its `lsc-baselines.txt`
   line only on its other sites, and stale only below its sites and join
   wraps together. `lsc fix --write-baseline hand-json --sites` lists each
   join wrap marked:
   ```
   list.lsc:2:3 (join wrap or computed-key member; not counted against a line until lightscript.pin reads the shape)
   ```
   `--initial` and a plain write count join wraps, so a new line may hold
   them and a write never lowers a line below them. An allow over a join
   wrap is no error.
3. What to do. Nothing now. To get ahead of step 2, move such JSON to a
   `@wire` struct and `json.encode<T>`; a wrap that writes no JSON (a TOML
   or Starlark list, a shell brace expansion, Python's repr) takes
   `// allow: hand-json: <reason>` on the line above. When the release
   that counts join wraps arrives, its bump runs
   `lsc fix --write-baseline hand-json --raise` at the repo's root once:
   it raises each file's line by its join wraps and computed-key members
   alone (never past the
   file's count, and on its first run, no other site), lowers stale lines
   as a plain write does, and prints each raise. Run it only in that bump
   change: run again later, it lets a file gain any new sites, key sites
   included, up to its join wraps.

## Behaviour change

`lsc fix --write-baseline hand-json --sites` lists a function whose value is `"{"` or `"["` + a join + the matching `"}"` or `"]"`, marked as a join wrap; lines may count it; nothing fails on it yet.

Not loud: ☑️ nothing fails or changes meaning: a lint lists more places, each marked with what it is and when it will count, and its counts may include them without any check failing.
