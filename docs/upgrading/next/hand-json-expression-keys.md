---
kind: behaviour
fix: none
pr: 40538
---

# The hand-json rule counts a key whose name is an expression, `"\"" + name + "\":" + value`

1. What changed. A member whose key name is computed, as in
   `"\"" + self.key() + "\":" + self.value` or `f'"${name}":${value}'`,
   is now a key literal for the rule, as `"\"name\":" + value` is. A
   chain or template that opens an object with one
   (`"{\"" + k + "\":" + v + "}"`, `f'{"${k}":${v}}'`) reads as JSON and
   errors at its line. A quoted name with no colon after it, a quote in
   a sentence (`"see \"" + k + "\": here"`), and a quoted name whose
   colon is followed by prose rather than a JSON value
   (`f'"${subject}": no read queued'`) are still no key, and so is a
   template that ends with such a colon and is no `+` operand
   (`f' line ${n}, "${line}":'`). A spaced pair whose value is an
   interpolation or the next operand (`f'"${key}": ${v.message}'`) is
   counted on purpose: a writer builds a member that way, so a prose one
   takes a reasoned allow.
2. What they see. `lsc fix --write-baseline hand-json --check` fails on
   each file whose count rose, until its line is raised or the site is
   gone:
   ```
   lsc-baselines.txt: hand-json src/member.lsc: has 1 sites; lsc-baselines.txt allows 0: remove the new ones, or mark a deliberate one `// allow: hand-json: <reason>`; list them with lsc fix --write-baseline hand-json --sites src/member.lsc
   ```
   A chain or template that opens an object with such a key reads as
   JSON, so in a file over its line it also errors at that line in
   `lsc check`, `run`, `build` and `test`. A member chain that opens no
   object (`"\"" + self.key() + "\":" + self.value`) is counted, and
   errors nowhere else.
3. What to do. Move the JSON to a `@wire` struct and `json.encode<T>`;
   a deliberate writer takes `// allow: hand-json: <reason>`. To keep the
   count honest while you do, raise or add the file's
   `hand-json <path> <count>` line in lsc-baselines.txt by hand
   (`lsc fix --write-baseline hand-json` only lowers lines).

## Behaviour change

A key whose name is an expression counts as a hand-json key, so files that build members that way have more sites.

Not loud: ☑️ it is a lint's count: `lsc fix --write-baseline hand-json --check` names the rule and each file whose count rose, and a site that reads as JSON in a file over its baseline errors at its line; there is nothing more for a compile error to point at.
