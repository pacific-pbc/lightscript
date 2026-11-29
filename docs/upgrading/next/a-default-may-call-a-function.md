---
kind: new
fix: none
pr: 6476
---

# A field's or a parameter's default may call a function

1. What's new. A default may be any expression that uses no capability,
   waits for nothing and can't fail, such as
   `message: str = usageText()` or `n: int = limit() * 2`. It runs once
   in each literal or call that leaves the field or the parameter out,
   after the given values and in field order, in the scope of the module
   that declares it, and never where the field or the parameter is
   given. `json.decode` runs it only for a missing member.
2. What stays. A default that is known when the program builds, a
   literal, a constant, a case, `null`, `[]`, an empty map or a struct's
   literal of these, is built as before, so a program that built before
   builds to the same output. A generic struct's or function's default
   must still be known when the program builds, a default still cannot
   read another field or parameter, and a `const` still cannot build a
   struct.
3. What's refused. A default that uses a capability, waits, or gives an
   error union is a compile error that says why: "a default runs in each
   literal or call that leaves it out, so it can use no capability",
   "... so it cannot wait", "a default cannot fail".
4. What to do. Nothing: only programs that were refused before change.
   A helper that only fills in a field, such as
   `fn usage(why: str) -> Usage: Usage(message: if why == "": usageText() else: why)`,
   can become the field's default, `message: str = usageText()`. To
   keep the helper's empty-string handling, replace each `usage(why)`
   with `if why == "": Usage() else: Usage(message: why)`.
