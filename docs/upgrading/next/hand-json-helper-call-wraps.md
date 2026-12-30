---
kind: behaviour
fix: none
pr: 40735
---

# The hand-json rule's brace wraps include a call's result, listed and not yet counted

1. What changed. A brace wrap (see the entry
   docs/upgrading/next/hand-json-join-wraps.md) may now wrap a
   call's result: a function whose value is `"{" + placeJson(entry) +
   "}"` or `"[" + render(out) + "]"` — a literal joined with `+` to a
   call's result and closed with the matching brace or bracket. The
   call may be bare, module-qualified or a method (`placeJson(entry)`,
   `jsonx.placeJson(entry)`, `r.render(fmt(x))`, counted once at the
   outermost method), and the rule missed every one of these before. A
   call inside index brackets (`parts[pick(n)]`) counts too, since only
   parentheses hide a call. A call with a generic type parameter written
   in it (`placeJson<E>(e)`) does not match yet: the rule reads a name
   followed directly by `(`. A parameter wrapped as it is, a binding, an
   argument or a list item so wrapped, and a call inside a parenthesised
   group (`"{" + (x ?: placeJson(e)) + "}"`), are none.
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

`lsc fix --write-baseline hand-json --sites` also lists a function whose value wraps, in `{`/`}` or `[`/`]`, a call's result, marked as a join wrap; nothing fails on it yet.

Not loud: ☑️ nothing fails or changes meaning: a lint lists more places, each marked with what it is and when it will count, and its counts may include them without any check failing (as with the other join wraps' entries).
