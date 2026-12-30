---
kind: behaviour
fix: none
pr: 40655
---

# The hand-json rule's join wraps include a list or object the function joined by hand, listed and not yet counted

1. What changed. A join wrap (see the entry
   docs/upgrading/next/hand-json-join-wraps.md) may now wrap a
   name instead of a join call: a function whose value is `"[" + out +
   "]"` or `"{" + out + "}"`, where the function, before that, sets
   `now out = ...` from a value that reads `out` again (`now out = out +
   "," + item` in a loop, or `now out = add(out, item)`). That is a JSON
   list or object joined by hand, and the rule missed it before. A
   parameter wrapped as it is, a name only set from something else
   (`now s = b`) or from a field (`r.out`), and a wrap before the loop,
   are none.
2. What they see. The same as for the other join wraps: no new error, no
   line goes over or stale, and `lsc fix --write-baseline hand-json
   --sites` lists each one marked `(join wrap or computed-key member; not
   counted against a line until lightscript.pin reads the shape)`.
3. What to do. Nothing now. To get ahead of step 2, build such JSON
   with a `@wire` struct and `json.encode<T>`, or `json.encode` of a
   list; a wrap that writes no JSON takes `// allow: hand-json:
   <reason>` when step 2 counts it. Step 2's `--raise`, once in that
   release's bump, raises each file's line by these wraps as by the
   others.

## Behaviour change

`lsc fix --write-baseline hand-json --sites` also lists a function whose value wraps, in `[`/`]` or `{`/`}`, a name the function joined by hand, marked as a join wrap; nothing fails on it yet.

Not loud: ☑️ nothing fails or changes meaning: a lint lists more places, each marked with what it is and when it will count, and its counts may include them without any check failing (as with the other join wraps' entry).
