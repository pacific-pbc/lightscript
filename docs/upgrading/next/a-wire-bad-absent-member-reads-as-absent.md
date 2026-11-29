---
kind: new
fix: none
pr: 22738
---

# `@wire(bad: absent)` reads a member of another JSON type as absent

1. What changed. On a field with an initializer or `T | null`,
   `@wire(bad: absent)` reads a member whose own value raises
   `wrong_type` (another JSON kind, or a fraction where the field is an
   integer) as absent: the field takes its initializer or `null`, and
   `decode`'s `warnings:` list gets a `member_ignored` warning at the
   member. Any other problem still refuses, a failed `@check` and one
   inside a value of the right type included. Encode is unchanged; the
   fingerprint adds `, bad: absent` to the member's line.
2. What they see. Nothing changes in a program that does not write it.
   The label on a field with neither an initializer nor `T | null`, on a
   field without `omit:` in a struct that says `@wire(absent: reject)`,
   and on a field in a `group:` are compile errors that say why. The
   designed `@lenient`, an error before, now says to write this label.
3. What to do. A reader that decodes twice to set aside members a newer
   build writes in another form, as a downstream model router's
   `recordDecode` does, can label those members and decode once, passing
   `warnings:` to see each one set aside.
