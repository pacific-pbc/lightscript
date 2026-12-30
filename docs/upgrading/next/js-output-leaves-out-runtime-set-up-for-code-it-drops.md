---
kind: new
fix: none
pr: 38714
---

# JS output leaves out the runtime set-up that only serves code it dropped

1. What changed. `lsc build --target node`, `--target dom` and
   `--target script` keep a runtime statement that declares no name (a
   `$X.prototype = ...;` line, a freeze, a `try` block, a table fill, a
   slot write) only when the name it sets up is kept. Before, such a
   statement always stayed and pulled its subject in: a program that never
   makes a task still carried the task scheduler, and one that never uses
   base64 or a seeded random still carried their tables. A drafts-like
   script is about 1.6 KB gzipped smaller. No source changes, so `lsc fix`
   has nothing to do.
2. What stays the same. A program's output and exit status; a program that
   uses the subject gets the same statements in the same order. A
   statement whose subject the pass cannot name stays, as before.
3. docs/j1-js-backend.md ("Small modules", item 3) has the rule.
