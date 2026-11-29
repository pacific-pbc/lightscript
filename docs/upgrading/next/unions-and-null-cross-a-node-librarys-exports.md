---
kind: behaviour
fix: none
pr: 971
---

# Unions and `null` cross a node library's exports

From `lsc/frontend-m2-types` (the JS export-unions design;
docs/j1-js-backend.md, "Unions and `null` across a library export").

1. What changed. A `pub fn` of a library built with `lsc build --target
   node` may take and return a union: `String | null`, a union of members
   that JS can tell apart, a nullable struct field or list element, and an
   interface beside other members. `null` is JS `null` both ways. Each
   other member crosses as it does alone, and the `.d.ts` spells the
   union as TS does (`string | null`). Three changes come with it:
   1. A union whose members JS cannot tell apart is still a build error,
      now one that names both members and says what to write: two numbers
      (`int32 | float64`), two lists, two interfaces, two structs (until
      structs get a `$type`), an interface member in a struct field or
      list element, and a built-in error such as `TimedOutError`.
   2. An exported built-in struct, such as `TimedOut` or `IoError`, was
      refused as "exported type `TimedOut`, which is not a struct". The
      message now says what to write instead.
   3. An exported interface whose methods take or return such a union, or
      whose fields hold one, now takes a JS object, and its `.d.ts` gives
      the object's type. Before, it took only a handle, and its JSDoc said
      why. See "Behaviour change" below.
2. What they see:

   ```
   exporting a `float64 | int32` value, whose members `float64` and `int32` are both a JS number (wrap one in a struct): not yet on the node target
   exporting the built-in `TimedOutError` (declare the library's own struct or `error struct` with the fields the host needs): not yet on the node target
   ```
3. Who it hits. Only libraries built for node, and no consumer builds one
   at the scanned commits: one app builds its engine with
   `--main`, a program, which has no exports, and its `lib/ot` interfaces
   take and return no union. That app's frontend, which will import
   libraries, can now export a lookup that can miss as `String | null`.
4. What to do. Nothing for code that builds today. Where an export was
   split to dodge the old refusal, such as a `has` beside a `get`, it can
   return `T | null` now.

## Behaviour change

An exported interface whose methods take or return a union of members
that cross, or whose fields hold one, now takes a JS object at a node
library's export (next release, M2-types; this entry's item 1.3). It
took only a handle from the library, and threw `TypeError` on any other
object. A host that counted on that `TypeError` now gets its object
adopted.

Not loud: ☑️ what the JS host passes is the host's own JS, which no
LightScript compile error can reach; only a host that counted on the
`TypeError` sees the change.
