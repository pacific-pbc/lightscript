---
kind: behaviour
fix: none
pr: 27304
---

# `json.decode<T>` refuses a repeated key by what reads the object: a tolerant struct refuses a repeated field of its own and ignores any other repeat

`json.decode<T>(text)` used to refuse every repeated key anywhere in the
text, in a member no field read too (a whole-document scan, 1.5 ms of a
6 ms decode of 1,677 small records). It now refuses by what reads the
object (the language and standard library leads, Nov 26 2026; docs/l1-json.md,
"Problems" item 4):

1. What changed.
   1. A struct that says `@wire(unknown: reject)` or `@wire(absent:
      reject)` (strict) refuses every repeated key of its object, named
      by a field or not: nothing loosens there, except a `nested: lenient`
      or `read: lenient` read of an `absent: reject` struct, which is
      tolerant unless it also says `unknown: reject`.
   2. Any other struct (tolerant) refuses a repeat of a key that names
      one of its fields, at the second member, and stops reading that
      object: it reports no other problem from it, a missing field
      included. A repeat of a key that names no field is ignored, as any
      unknown key is, as `serde_json` ignores it.
   3. A `Map` refuses every repeated key, and so does each object in a
      `json.Raw` value, as before.
   4. An object nothing reads, such as the value of a member no field
      names or the members of a union whose tag names no struct, is not
      looked at. `json.parseStrict` still refuses every repeat.
2. What they see. `{"a": 1, "z": 1, "z": 2}` read by a tolerant struct
   with a field `a` decodes where it was a `duplicate_key` problem; a
   tolerant struct that read `{"a": 1, "a": 2, "b": "x"}` and
   `{"a": 1, "b": 7, "b": 8}` reported each problem and now reports the
   first repeat only. A decode of text with objects it never reads is
   faster by the scan.
3. What to do. A format that must refuse every repeated key says
   `@wire(unknown: reject)`, or `@wire(absent: reject)` where it is never
   read leniently, or reads the text with `json.parseStrict` first.

## Behaviour change

A tolerant struct, and a value no field reads, no longer refuse a repeated
key that names no field of the struct; a tolerant struct that refused a
repeated field of its own stops reading its object at the repeat
(the language and standard library leads, Nov 26 2026).

Not loud: ☑️ the text decodes where it was an error, and no compile error
can catch a value; a stored format that needs every repeat refused says
`@wire(unknown: reject)` or `@wire(absent: reject)`, and
tests/json_typed.rs, `a_repeated_key_is_refused_by_the_struct_rule`, holds
each case.
