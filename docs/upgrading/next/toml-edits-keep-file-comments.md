---
kind: behaviour
fix: none
pr: 7331
---

# lsc/toml: edits keep a file's top comment, check the whole tree, and take leap seconds

1. What changed. lsc/toml, newly added, changed four things in a follow-up,
   after its reviews:
   1. Comment lines that start a file (after a byte-order mark, if any)
      are the file's own. `doc.remove(path)` of the first pair or section
      leaves them, where it used to take them with it; a new root key
      that `doc.set` adds before the first header goes below them, where
      it went above.
   2. `doc.set` and `doc.remove` check the whole tree after the edit,
      and give an `EditError` ("the edit changed another value") where
      another value would change; a path step into an array that is not
      a decimal index (`01`, `-1`, `x`) is an `EditError` before any
      edit.
   3. `doc.set(["x", "<n>"], table)`, with `n` the number of tables in
      a `[[x]]` array of tables, adds a `[[x]]` section, where it was an
      `EditError`.
   4. A second of 60 (a leap second) reads and writes, where it was a
      `ParseError` ("a time out of range") or an `EditError`.
2. What they see. For a text `"# licence\na = 1\nb = 2\n"`,
   `doc.remove(["a"])` gives `"# licence\nb = 2\n"`, not `"b = 2\n"`;
   `toml.parse("t = 23:59:60\n")` gives `t`, not a `ParseError`.
3. Who it hits. Nothing in this repository imports `lsc/toml` yet; it
   landed hours before this change.
4. What to do. Nothing, unless a program counted on a removed first
   pair taking the file's top comment: remove that comment by hand.

## Behaviour change

lsc/toml's `doc.remove` keeps the comment lines that start a file, and
`doc.set` puts a new root key below them; edits refuse one that would
change another value; `doc.set` appends to a `[[x]]` array of tables;
a second of 60 parses. Find calls with `rg 'lsc/toml'`.

Not loud: ☑️ which bytes an edit keeps and which seconds parse are
run-time results of the same calls, which no compile error can tell
apart; the package is hours old and has no callers.
