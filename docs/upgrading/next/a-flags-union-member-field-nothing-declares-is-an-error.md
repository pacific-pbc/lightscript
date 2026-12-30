---
kind: break
fix: none
pr: 38265
---

# A field of a union member read by `flags.values` or `flags.chosen` that nothing declares is an error

1. **What changed.** When the type behind `json.codec<T>()` in
   `flags.values` or `flags.chosen` is a union of structs, as
   `type Cmd = Open | Close`, `lsc check` now checks each struct
   member's fields the way it checks a single struct's. Each field
   without a default needs a declaration in the program, a `boolFlag`,
   `intFlag`, `stringFlag`, `arg` or other declaration whose literal
   name, with `_` for `-`, is the field's, of the kind the field's type
   reads. Before, the check skipped a union, so such a field failed only
   when the command that chose that member ran, with a "spec" error.
2. **What they see.** ``error: `chosen` reads field `Close.force` as a
   bool (a field of the union's member `Close`), but nothing in this
   program declares `force`; declare it with `boolFlag("force", ...)` or
   `modeFlag("force", ...)`, or give the field a default (a misread fails
   at run time)``. A field declared with another kind, or of a type the
   check can't read, gets the same errors a struct's field gets, with
   the member named the same way.
3. **Who it hits.** A program that reads a union of structs through
   `flags.values` or `flags.chosen` where a member names a flag the
   program renamed or never declared. On LightScript's main at the
   change, a text search of the calls found no union read this way
   outside lib/flags' own tests and this change's test.
4. **What to do.** Rename the field to the flag, declare the flag, or
   give the field a default if it may be absent. A test that means to
   reach the run-time error can read the union through a generic helper,
   since the check reads only a call that names the type.
