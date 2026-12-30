---
kind: new
fix: none
pr: 38915
---

# `ui.ol(start: 3)` starts an ordered list at a number

`ui.ol` takes an optional `start:`, a whole number from -1000000 to
1000000, and writes the native `<ol start="3">`. It is the ordered list's
alone: `ui.check`, `ui.html` and the browser membrane refuse `start` on
any other element, and a value that is not a whole number (`1.5`, `+3`,
`02`, `-0`, empty, out of range), with a message that says so. A changed
`start:` is one attribute patch. Nothing that compiled before changes.
