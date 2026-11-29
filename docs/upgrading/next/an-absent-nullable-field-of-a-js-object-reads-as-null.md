---
kind: behaviour
fix: none
pr: 2077
---

# A JS object's absent or `undefined` field reads as `null` when the interface field admits `null`

From R1 of the React interop work (the React/npm interop design).

1. What changed. An export of a library built with `lsc build --target
   node` or `--target js` whose parameter is an interface that takes a
   JS object reads each field of the object once. A field whose type
   admits `null`, as `sub: String | null`, now reads as `null` when the
   object leaves it out or holds `undefined` there. Before, the
   call threw `TypeError: describe: p.sub: expected a string or null`.
   The same holds for a JS object given as an interface field or as a JS
   method's interface result. React leaves out an optional prop, so a
   props object needs this.
2. What did not change. A field whose type has no `null` is still
   refused when absent. An export's own parameters and results, and the
   fields of a struct, keep the js export unions design's rule: an
   `undefined` there is still refused.
3. What they see. The library's `.d.mts` marks such a field optional, so
   a TypeScript caller may leave it out:
   ```ts
   export declare function describe(p: SwitchProps | { readonly id: string; readonly sub?: string | null; onCheckedChange(checked: boolean): void }): string;
   ```
4. Who it hits. No consumer: none of the interfaces in our downstream
   projects (searched Nov 6) has a field that admits `null`.
5. What to do. Nothing, unless an export relied on the refusal to catch
   a field the host forgot: it now gets `null` there, which its type
   already admits. To catch it again, make the field's type leave out
   `null`.

## Behaviour change

A JS object's absent or `undefined` field reads as `null` when the
interface field admits `null` (next release; the React/npm
interop design). An export of a library built with
`--target node` or `--target js` that took such an object threw a
`TypeError` for the missing field; it now runs with `null` there. A field with no `null`, an export's own parameter and a
struct field are still refused when `undefined`. Find the interfaces
with a `T | null` field that such a library's exports take; an export
that relied on the refusal to catch a forgotten field gets `null`.

Not loud: ☑️ calls that threw now run, and the change is in what the
host's JS may leave out, which no LightScript compile error can reach.
The program's types are unchanged, and each such field already admits
`null` (the React/npm interop design).
