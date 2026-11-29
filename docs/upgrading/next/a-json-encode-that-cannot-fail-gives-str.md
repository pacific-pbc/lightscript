---
kind: new
fix: lsc fix
pr: 25896
---

# `json.encode<T>` gives `str` when `T` can't fail to encode, and the checks it no longer needs are errors that `lsc fix` takes out

1. **What changed.** `json.encode<T>(value)`, with `spaced:` and
   `indent:`, gives `str` when `T` holds no `float64` or `float32`, no
   `json.Raw` and no `@check`, nests at most 512 containers, and does not
   hold itself. Such a type's encode can't fail, so a caller uses the text
   with no fallback. Any other `T` gives `str | JsonError`, as before, and
   so does a `json.Codec<T>`'s `encode` (docs/l1-json.md,
   "Which encodes can fail").
2. **What they see.** A `!`, a `catch`, an `is json.JsonError`, an `is not
   json.JsonError` or a `| is json.JsonError:` case on such an encode,
   written on the call or on a name a plain `x = json.encode<T>(...)` or
   `let` binds, is the error each check is on any other value that can't
   fail: "nothing to bubble", "`catch` replaces an error, and this value is
   never one", "this test is never true" (or "always true" for `is not`),
   each with `lsc fix`'s help. An `is String` / `is str` test of such an
   encode, always true (`is not`: always false), stays legal, and `lsc
   check` warns of it. From phases 1 to 3 the dead checks built with a
   warning, a bridge for hosts on an older lsc; phase 4 ended it once every host built with a release that
   had the change and every repo's sweep had landed.
3. **Who it hits.** Code that encodes such a type and kept a fallback
   for it: between about 180 and 1,075 call sites in LightScript's tools/
   and lib/, and the same
   kind in three downstream projects, which get the `lsc
   fix` output in the PR that moves their pin to the release.
4. **What to do.** Run `lsc fix`, which takes out each one it can place:
   the `!`; the `catch` and its fallback; an `if` whose whole condition is
   the `is` test and that has no `elif` or `else`, with its block (or, for
   `is not`, its block kept in place), unless taking it out would empty
   the block it stands in or change a multiline string's, a `###` block's
   or an unevenly indented block's lines. It leaves any other such test, and
   a `| is json.JsonError:` case, with its error under `lsc fix`, for a
   hand edit. A
   function declared `-> str | json.JsonError` keeps that type, so its
   callers' checks still build.
   An `lsc fix --errors-only` repairs the `!` and the `catch` with a
   build's other errors; the `if` and `String`-test edits are a plain
   `lsc fix`'s.
