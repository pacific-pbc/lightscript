---
kind: break
fix: none
pr: 1505
---

# A node library's struct may not take a name TypeScript reserves

1. What changed. `lsc build --target node` (and `--target js`) refuses a
   library whose exports reach a struct, `pub` or not, named with a word
   JS reserves outside strict mode (`delete`, `default`, `new`, `class`,
   `void` and the rest), one of TypeScript's own type names (`any`,
   `bigint`, `boolean`, `never`, `number`, `object`, `string`, `symbol`,
   `undefined`, `unknown`) or a type operator (`infer`, `keyof`,
   `readonly`, `unique`): `TS_UNNAMABLE` in src/jsgen.rs, measured with
   `tsc --strict` 5.9.3. Before, it built, but its declarations held
   `export declare interface delete`, which TypeScript cannot parse, or a
   type that TypeScript read as its own `string`; and `pub struct default`
   made its constructor the module's default export. A word reserved only
   in strict mode, such as `static`, still builds. lsc2 does the same.
2. What they see.

   ```
   error: struct `delete` cannot cross a node export: TypeScript reserves the name `delete`, so the library's `.d.mts` could not declare its type; rename the struct
   ```
3. Who it hits. Node and JS libraries whose exports reach a struct named
   so, which until now built declarations that `tsc` rejects. A program
   (`--main`), a native build and a struct that no export reaches are
   unchanged.
4. What to do. Rename the struct, for example `delete` to `Deletion`.
