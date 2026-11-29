---
kind: behaviour
fix: none
pr: 1561
---

# Page builds put several JS libraries on one runtime, and a brand refusal names them

From the frontend-m5-page change (JS source maps and page builds).

1. What changed. `lsc build --target js --page <dir> <lib>...` (also
   `--target node`) builds the libraries into `<dir>` as one program:
   `lsc-page.mjs` with one runtime, its map and `lsc-page.d.mts`, and a
   facade, `<lib>.mjs` and `<lib>.d.mts`, for each library. A host
   imports `./<dir>/<lib>.mjs` as it imports a lone build, and a struct,
   interface handle or capability object one library's export gives is a
   value another library's export takes, where both reach one
   declaration (docs/j1-js-backend.md, "Page builds").
2. What they see. A library built alone, or one of another page build,
   still refuses another runtime's struct, handle or capability object,
   and the refusal's message now ends with a hint:

   ```
   TypeError: sum: p: expected a Point value; if this value came from another LightScript build, build the libraries that share values together with `lsc build --page`
   ```

   A union's refusal (`expected a Point value or null`) is unchanged.
3. What to do. Nothing, unless a host or test matches the whole text of
   such a `TypeError`: match its start instead. To pass values between
   libraries, build them together with `--page`.

## Behaviour change

A JS or node library's export that refuses a struct, an interface handle
of another copy or a capability object throws a `TypeError` whose
message ends with "; if this value came from another LightScript build,
build the libraries that share values together with `lsc build --page`".
What it refuses is unchanged.

Not loud: ☑️ the change is in the text of a run-time `TypeError` a host
sees, which no LightScript compile error can reach.
