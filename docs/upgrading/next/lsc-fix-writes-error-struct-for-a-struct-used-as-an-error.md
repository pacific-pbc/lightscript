---
kind: new
fix: lsc fix
pr: 29881
---

# `lsc fix` writes `error struct` for a plain struct that the program returns, bangs and tests as an error

1. **What changed.** A program that declares `struct ParseError:` and then
   uses it as an error, `fn parseLine(s: str) -> (str, int) | ParseError:`
   returning `ParseError(message: ...)`, its callers writing `parsed!`,
   `parsed catch ...` or `if parsed is ParseError:`, gets the declaration
   written `error struct ParseError:`, nothing else changed in that step. A plain
   struct is no error, so each `!` on its union was "nothing to bubble",
   `needless-bang` dropped it, and the destructuring after it failed with
   "tuple destructuring needs a tuple". The rule is `struct-used-as-error`
   and runs before `needless-bang` and `builtin-names`, so the bangs stay, and
   a name that is built in (`ParseError`) is then renamed as an error struct's
   is (`error struct MyParseError:`).
2. **When it writes.** Only in a program of one file of its own (a dependency's files are not read), where every use of the
   struct's name is a member of a top-level function's return type whose other
   members are all successes (numbers, `str`, `bool`, `null`, a tuple, a
   `List`, `Map` or `Set`; another struct of the file is no success, so the rule
   keeps the struct then), a `return S(...)` statement of
   such a function, or an `is S` test; every call of such a function is the
   target of `!` or `catch`, or is bound to a name whose every later use in its
   block is `name!`, `name catch`, `name is S`, `name is not S` or a field read
   `name.field`; and at least one `!` or
   `catch` shows it is an error. A struct that is stored, passed, put in a list or
   a field, returned as a success, written in an interpolation, `pub`, beside
   another error in a union, or only tested with `is`, stays as written.
3. **What it does not do.** A caller whose return type lacks the error, as
   `readStock(...) -> Map<str, int> | IoError` with `parsed!` in it, is then the
   check's error "the function's return type must include" the error, which
   the existing declaration repair of `lsc fix` writes, as it does for any `!`
   of an error; this rule writes no other function's signature.
4. **What to do.** Run `lsc fix`.
