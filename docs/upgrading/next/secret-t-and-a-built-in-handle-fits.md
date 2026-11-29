---
kind: break
fix: none
pr: 1042
---

# `Secret<T>`, and a built-in handle fits no interface with fields

From `lsc/lane4-secret` (the secret-type design, ☑️).

1. What changed. `Secret<T>` is new (`lsc doc secrets`): `Secret(x)`
   wraps a value that every text form writes as `(secret)`, and only
   `s.reveal()` reads it. `Secret` is a built-in name, which a program's
   own top-level item may not take: `lsc fix` renames one `MySecret`, as
   it does a downstream `extensions.Secret`
   (docs/upgrading/next/builtin-names-reserved.md). With it, the checker
   closes a door that read a built-in handle's hidden fields: a
   `Secret`, an `Rng`, a hasher, or the Stream's `Reader`, `Writer`,
   `Labels` or `Lines` (any struct of lsc's hidden modules) passed where
   `<T fits I>` asks for an interface with fields.
2. What they see:

   ```
   main.lsc:10:11: error: `Rng` has no fields, so it does not fit `Seeded`
   ```

3. Who it hits. No program in this repository or in a downstream project fits a
   handle to an interface with fields (Nov 5).
4. What to do. Read the handle through its methods, and pass what they
   give. A test `x fits I` in generic code compiles unchanged and is now
   false for such a handle: the behaviour change below.

## Behaviour change

`x fits I` is false for a value of a struct from one of lsc's hidden
modules (an `Rng`, a hasher, a `Secret`, the Stream's `Reader`,
`Writer`, `Labels` and `Lines`, and `proc.output`'s call) where `I` is
an interface with fields (next release;
docs/upgrading/next/secret-t-and-a-built-in-handle-fits.md). In a
generic function, `if x fits I:` took its first branch for a handle
whose hidden fields matched `I`'s, and now takes the other. No code in
this repository or in a downstream project tests a handle against an interface
with fields (Nov 5). Read the handle through its methods.
Loud, in part: a `<T fits I>` bound that such a handle meets is an
error, "`Secret<str>` has no fields, so it does not fit `Holder`"
(`tests/errors/secret-fits.lsc`;
docs/upgrading/next/secret-t-and-a-built-in-handle-fits.md, item 2); a
test `x fits I` is not.

Not loud: ☑️ for the test `x fits I` in a generic function, which
stays valid and now gives false for a handle; no compile error can tell
code that counted on a handle's hidden fields, and none in this
repository or a downstream project does.
