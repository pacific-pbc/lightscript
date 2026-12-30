---
kind: new
fix: none
pr: 40613
---

# `json.encode<T>(value, indent: n, keep_verbatim: true)` keeps `Raw.verbatim` bytes in indented text

`json.encode<T>(value, indent: n, keep_verbatim: true)` lays the text
out as `indent: n` does, except that each `json.Raw.verbatim` member is
written byte for byte, its whitespace and any repeated key included, so
a program can pretty-print a document that holds verbatim values and
get those bytes back exactly. A list of verbatim lists or objects comes
out one member a line, each as it was written. It goes last, after
`indent:`, or after `indent:` and `inline_leaves:` or `compact_items:`;
elsewhere it is a compile error.
Nothing that compiled before changes: without it, `indent:` still lays a
verbatim member's whitespace out, and `keep_verbatim: false` gives that
same text. A program that spliced verbatim members into an indented
document by hand can hold them as typed `json.Raw` fields and drop its
pass (docs/l1-json.md, "Verbatim members kept under `indent:`").
