---
kind: behaviour
fix: none
pr: 21642
---

# A struct check's refusal path is told only as far as it names a declared field or a place in the text read

1. What changed. A struct `@check`'s `json.Refusal.path` is built when
   the check runs, so it could carry a value the check computed. Decode
   and encode now tell it only as far as it names a declared field or a
   place in the text read:
   1. its first step is kept where it names one of the struct's declared
      fields (its JSON name, or in a `shape: array` struct its position),
      whether or not the text holds it, so a refusal at an absent `end`
      is still told at `/end`; a first step that names no field is told
      at the struct;
   2. on decode, each later step is kept while the text holds it, and
      the problem is placed at the deepest place reached (`/items/9/qty`
      in a three-item list is told at `/items`);
   3. on encode, with no text yet, only the first step is kept
      (`/items/3/qty` is told at `$.items`);
   4. a path that is no JSON Pointer is told at the struct, and the note
      says it is no JSON Pointer without quoting it.
2. What they see. A refusal at `"/" + name`, where `name` is no
   declared field, is `check_failed` at the struct (`$`), where it was at `$.<name>`; a refusal at `"end_ms"` says
   `(its check gave a path that is no JSON Pointer, which starts with
   `/`)`, where it quoted `"end_ms"`.
3. Who it hits. A struct check whose path names something other than a
   declared field, points past what the text holds, or points below a
   field on encode. The checks written so far (a downstream project's
   schema.lsc, the tests) refuse at a declared field, where nothing
   changes.
4. What to do. Point a refusal at the field the rule is about.

## Behaviour change

A struct `@check`'s refusal path is told only as far as it names a
declared field or a place in the text read: a first step that names no
field is told at the struct, a decode path past what the text holds at the
deepest place it holds, an encode path at its first step, and a malformed
path at the struct without being quoted.

Not loud: ☑️ the path is built when the check runs, which no compile
error can see.
