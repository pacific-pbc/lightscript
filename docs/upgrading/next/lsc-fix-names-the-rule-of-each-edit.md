---
kind: behaviour
fix: none
pr: 26414
---

# `lsc fix` names the rules that wrote each edit

1. What changed. Each edit in `.lightscript/fix.log` (and on the terminal with `LSC_FIX_LOG=off`) ends its first line with the rules that wrote it, in the order they first fired: ``main.lsc:10: `value = sign("-7")` -> `value = sign("-7")!`  [str-index]``. Before, an edit named no rule, so a line one rule wrote for another's sake (str-index's `!` up its signature chain) could not be told apart.
2. What they see: the same edits and summary as before, with `  [rule, rule]` after an edit's first line: each rule that wrote one of its lines, a rule's further lines from its one place included (the other quotes `single-quote-strings` rewrites, the uses `keyword-names` renames, the lines `operator-parens` puts in parentheses, from the expression's first line to its last, the line above that `item-comma` ends with `,`, a value `tuple-parens` closes on a later line); a capability never used that the fix drops, and each wait the drop makes needless, carry `[unused-capability]`. The import `missing-import` writes at the top for a package used further down, and the import `no-module-imports` drops with the blank line after it, carry their rule too. An edit no rule wrote has no tag (formatting, a line break, an old Map literal's pairs), and neither has one `lsc fix` cannot follow exactly to its rules: it names none rather than guess.
3. What to do: nothing. A tool that reads the summary lines (`lsc fix: <rule> at <N> places`) reads them as before; one that compares edit lines word for word should allow the tag.

## Behaviour change

An edit in `lsc fix`'s log, or on the terminal with `LSC_FIX_LOG=off`, ends its first line with `  [rule, ...]`, the rules that wrote it. The edits, the summary lines and the counts are unchanged.

Not loud: ☑️ the language team asked for it; a log's text, which no compile error can see.
