---
kind: behaviour
fix: none
pr: 40750
---

# The hand-json rule finds an object member built with `+` from a computed key, and lists it without counting it yet

1. What changed. An object member whose key a quoter builds —
   `json.quote(key) + ":" + value`, or the same around the file's own
   quoting helper (`quoted(key) + ":" + v`) — is a hand-json site now. No
   key literal is in the chain, so the rule missed it before. Prose that
   merely joins a colon (`host + ":" + port`), a chain with no quoter, and
   a chain that also holds a key literal or a computed-key close (the key
   rules' site, counted as before, whichever token comes first) are none.
   This release finds and lists these member sites but does not count them
   against a file's line (step 1 of two; step 2 counts them once
   lightscript.pin carries this release).
2. What they see. No new error: a file is over its `lsc-baselines.txt`
   line only on its other sites, and stale only below its sites and kept
   places together. `lsc fix --write-baseline hand-json --sites` lists
   each member site marked:
   ```
   codec.lsc:42:9 (join wrap or computed-key member; not counted against a line until lightscript.pin reads the shape)
   ```
   `--initial` and a plain write count member sites, so a new line may
   hold them and a write never lowers a line below them. An allow over a
   member site is no error.
3. What to do. Nothing now. To get ahead of step 2, build such JSON
   with a `@wire` struct and `json.encode<T>`; a member whose key is no
   JSON key (a TOML or INI section, a log field) takes
   `// allow: hand-json: <reason>` on the line above. Step 2 counts these
   sites in the same bump that counts the join wraps: that bump's
   `lsc fix --write-baseline hand-json --raise` at the repo's root raises
   each file's line by its join wraps and computed-key members alone, and
   that release's bump change turns it on.

## Behaviour change

`lsc fix --write-baseline hand-json --sites` lists an object member built with `+` from a computed key, marked as a computed-key member; lines may count it; nothing fails on it yet.

Not loud: ☑️ nothing fails or changes meaning: a lint lists more places, each marked with what it is and when it will count, and its counts may include them without any check failing.
