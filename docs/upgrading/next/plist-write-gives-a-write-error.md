---
kind: break
fix: none
pr: 8094
---

# `plist.write` gives `String | plist.WriteError`

From a break-glass follow-up of `lsc/plist`, review
follow-ups 3 and 10.

1. What changed. `plist.write(v)` refuses a value it cannot write as
   well-formed XML: a string or key holding U+0000 to U+001F but tab,
   line feed and carriage return, or U+FFFE or U+FFFF; a value nesting
   arrays and dicts more than `plist.max_depth` (512) deep; and a `Date`
   whose text is not a real date. It used to write the first raw, which
   no XML reader takes, and to run out of stack on the second.
2. What they see. Code that used the result as a `String` no longer
   compiles:

   ```
   main.lsc:4:23: error: expected `str`, found `str | plist.WriteError`
   ```

3. Who it hits. `lsc/plist` landed on Nov 13. On main, `lsc/svc`
   called `write` in its launchd install and its tests; they
   handle the error now (install gives a `SpecError` before anything is
   written or run). The values `write` refuses that a `Spec` can hold,
   U+FFFE and U+FFFF in any of its text, are now refused by
   `svc.check` (see "Behaviour change").
4. What to do. Pass the error up, `plist.write(v)!`, in a function that
   returns `plist.WriteError`, or handle it with
   `if text is plist.WriteError:`. Keep binary bytes as `Bytes`
   (`<data>`), not as a String.

## Behaviour change

`svc.check`, and so `svc.install` on both managers, refuses a `Spec`
whose program, arguments, `stdout`, `stderr`, `working_dir` or
environment values hold U+FFFE or U+FFFF (next release), as a
`SpecError` naming the field: `an argument holds U+FFFF, which a launchd
plist (XML 1.0) cannot hold`. Before, `check` passed such a Spec; on
macOS `install` wrote a plist no XML reader takes, and on Linux it
wrote the unit.

Not loud: ☑️ the change is in a runtime string, which no compile error
can see; `check` and `install` already returned `SpecError`, so callers
already handle it, and the refusal names the field.
