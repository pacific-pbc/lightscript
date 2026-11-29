---
kind: new
fix: none
pr: 6496
---

# A struct may guard what it is built from with `fn new`, and build itself with `Self(...)`

1. What's new. A `fn new(...)` with no `self`, inside a struct, is what
   `Usage(...)` calls everywhere outside the struct, with labels or
   positional arguments and its own parameter defaults. It may return
   `Usage` or a union with an error, `Usage | TooLong`, and then every
   `Usage(...)` gives that union. Inside the struct, `Self(field: ...)`
   is the field-by-field literal, with the field defaults, and
   `Self(...self, field: x)` copies with changes. Any other function of
   a struct with no `self` is called as `Usage.parse(text)`.
2. No route around `new`. Outside a struct with `new`, a literal whose
   labels are not `new`'s parameters, a spread `Usage(...u, f: x)`, and
   `Self(...)` are compile errors that say what to write. `json.decode`
   builds the struct with `new`, whose parameters must then be the
   fields by name; a `new` that fails is a `refused` problem in the
   `DecodeError`. A field's default that builds such a struct calls
   `new` in each literal that leaves it out.
3. What's refused. A `new` that takes `self` ("the value does not exist until `new` returns"),
   and `Usage(...)` inside `new` itself, which would call `new` again.
4. What to do. Nothing: no struct had a `fn new` or a function with no
   `self` that a program could call before, so every program that built
   before builds the same. Adding a `new` to a struct whose parameters
   are its fields changes no caller; one that takes other parameters or
   can fail makes each old call a compile error, never a silent change.
