---
kind: new
fix: none
pr: 22738
---

# `json.fields<T>()` lists a struct's members as its codecs read them

1. What changed. `json.fields<T>()` gives struct `T`'s members as a
   `List<json.Field>`, one per field in the order declared: `name`, the
   JSON name (in a `shape: array` struct, the position, `"0"`); `field`,
   the LightScript name; `omit` (`"default"`, `"null"` or `""`); `group`;
   `required`, whether the struct's own strict read refuses the member
   absent; and `secret`, whether the field holds a `Secret`. lsc writes
   the list beside `T`'s codecs, from the same facts, and `lsc expand`
   shows it.
2. What they see. Nothing changes in a program that does not call it. A
   type that is no struct, a type parameter and an argument are compile
   errors that say so.
3. What to do. A test that learns a struct's fields from the text of an
   `unknown_field` refusal, as a downstream project's optional-keys guard does,
   can read `json.fields<Release>()` instead:
   `optional = [for f in json.fields<Release>(): if f.omit != "": f.name]`.
