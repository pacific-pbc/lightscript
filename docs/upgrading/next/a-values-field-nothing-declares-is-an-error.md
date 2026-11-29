---
kind: break
fix: none
pr: 31012
---

# A `flags.values` struct field that nothing in the program declares, or declares with another kind, is an error

1. **What changed.** `flags.values(read, json.codec<S>())` is now checked
   at `lsc check`, field by field: each field of `S` without a default
   needs a declaration somewhere in the program, a `boolFlag`,
   `modeFlag`, `intFlag`, `stringFlag`, `listFlag`, `arg`, `optionalArg`
   or `restArgs` call whose literal name, with `_` for `-`, is the
   field's, of the kind the field's type reads (`bool`, `int`, `str` or
   `Bytes`, `List<str>`; `T | null` as `T`). Before, such a field
   failed only when the command ran, with a "spec" error. lsc/flags marks `values` with
   the struct form of `@reads` (the flags-declared-names
   design;
   docs/l8-flags.md, "Reading values").
2. **What they see.** ``error: `values` reads field `RunGiven.dry_run` as
   a bool, but nothing in this program declares `dry-run` or `dry_run`;
   declare it with `boolFlag("dry-run", ...)` or `modeFlag("dry-run",
   ...)`, or give the field a default (a misread fails at run time)``; for a
   field declared with another kind, ``error: `values` reads field
   `RunGiven.limit` as a str, but `limit` is declared as an int: give
   the field the type `int` `` with a `note:` at the declaration; for a
   field of another type, ``error: `values` can't read a field of type
   `float64`: ...``.
3. **Who it hits.** A program whose `values` struct names a flag it
   renamed or never declared. On LightScript's main at the change, it
   hit none of its 6,963 programs and 223 test folders (receipt in the
   PR).
4. **What to do.** Rename the field to the flag, declare the flag, or
   give the field a default if it may be absent. A program that
   declares its flags through a helper, with a name that isn't a
   literal, is not checked for that kind.
