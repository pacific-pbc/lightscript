---
kind: behaviour
fix: none
pr: 38056
---

# The hand-json rule flags only text that reads as JSON: a key in prose, a usage line, a shell script or a grep needle is no error

1. What changed. A key literal (`"name":`) in a `+` chain or a template
   is hand-built JSON only where the expression reads as JSON: a literal
   of it opens with `{` or `[` and a key follows (`"{\"id\":" + x`,
   `"[{\"id\":" + x`, `f'{"id": ${x}}'`, with spaces or line breaks
   before the key, and literals joined with nothing between them read as
   one, `"{" + "\"id\":"`), or the expression calls lsc/json's `quote`
   (`",\"id\":" + json.quote(x)`, `f'"id": ${json.quote(x)}'`, by any
   name an `import lsc/json` gives it). A key in prose (`see the README,
   \"Reviewed packets\": ...`), in a usage line that shows a shape to
   type (`write {"version": 1} there`), in a shell script, or in a grep
   or `replace()` needle (`"\"op\":\"" + op`) is no longer an error, and
   neither is a member written after other text with no `json.quote`
   (`",\"min\":" + n`). The rest of the rule is as before: the baseline,
   `@prefer`, the allow comments and their errors, the test and fixture
   paths, and `LSC_HAND_JSON`.
2. For now, while the release that builds lsc (release-hashes/bootstrap.pin)
   still flags such a literal, an allow over one is no error, and a
   baseline line still counts one: `lsc fix --write-baseline hand-json`,
   its `--check` and `--site-counts` count it, and a line is stale only
   below that count. So a new such literal beyond a file's line still
   fails `--check` until the later change (`--sites` lists it, marked
   `no JSON`); mark it `// allow: hand-json: <reason>`, which is no error
   now. The later change ends this: then an allow over such a literal is
   "nothing to allow here", and the counts drop.
3. What to do. Nothing now. Keep an allow that sits over such a literal
   until the later change lands (dropping it would put the literal back in
   the file's count); then `lsc check` names each one to drop.

## Behaviour change

A key literal in a `+` chain or template is a hand-json error only where a literal of the expression opens with `{` or `[` and a key, or it calls `json.quote` (next release); a key in prose, a usage line, a shell script or a grep needle is none.

Not loud: ☑️ it only takes errors away: a program that passed the check still passes, and one that failed only on such text now passes, so there is nothing a compile error could point at.
