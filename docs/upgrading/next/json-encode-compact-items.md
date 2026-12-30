---
kind: new
fix: none
pr: 40616
---

# `json.encode<T>(value, indent: n, compact_items: true)` writes each list item on its own line

`json.encode<T>(value, indent: n, compact_items: true)` lays the text
out as `indent: n` does, except that each list has its items one a
line, each item written compact (`{"name":"a","host":"h"}`, a list or
object inside the item on the same line), so a file of records shows
one record a line and a diff shows each change. An empty list stays
`[]`; objects are laid out as before. It goes after `indent:`, in place
of `inline_leaves:`, and before `keep_verbatim:`; elsewhere it is a
compile error. Nothing that compiled before changes: `compact_items:
false` gives `indent:`'s text. A program that wrote one compact record a
line into an indented document by hand can encode the document with it
and drop its pass (docs/l1-json.md, "One list item a line:
`compact_items: true`").
