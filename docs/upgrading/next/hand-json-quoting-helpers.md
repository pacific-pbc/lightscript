---
kind: behaviour
fix: none
pr: 40468
---

# The hand-json rule reads a chain around `json.jcsString` or the file's own quoting helper as JSON, and counts that helper's `"\"" + s + "\""`

1. What changed. A function that holds a `+` chain a lone-quote literal
   starts and ends, `"\"" + escaped + "\""`, is a quoting helper. A chain
   with a key literal that calls lsc/json's `jcsString`, as it did
   `quote`, or a bare call of the file's own quoting helper, reads as JSON
   (`"{" + base + ",\"cursor\":" + json.jcsString(cursor) + "}"`), where it
   read as prose before; and the helper's own quoting chain is then a
   site too. A quoter that no such chain calls (one that writes a source
   or CSV literal) is no site, nor is text that quotes a value inside
   other text (`"got \"" + name + "\""`).
2. What they see. A file whose JSON chains call its own quoting helper
   has one more site per helper chain, so a file at its
   `lsc-baselines.txt` count errors at each of its sites:
   ```
   quote.lsc:3:3: error: hand-json: quote.lsc has 1 sites; lsc-baselines.txt allows 0; hand-built JSON: use json.encode<T> (a @wire struct); a deliberate hand writer takes `// allow: hand-json: <reason>` on the line above
   ```
3. What to do. Call `json.quote` (or `json.jcsString` for canonical
   JSON) instead of quoting by hand, or move the JSON to a `@wire` struct;
   a deliberate quoter takes `// allow: hand-json: <reason>`.

## Behaviour change

A chain with a JSON key around `json.jcsString` or the file's own quoter reads as JSON, and that quoter's `"\"" + s + "\""` is a site.

Not loud: ☑️ it is a lint's count, with its own error naming the rule at each site of a file over its baseline; there is nothing more for a compile error to point at.
