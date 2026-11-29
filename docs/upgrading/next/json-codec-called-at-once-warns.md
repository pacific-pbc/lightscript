---
kind: new
fix: lsc fix
pr: 21085
---

# A `json.codec<T>()` called at once warns, and `lsc fix` makes it the direct call

From the guidance on when to use which.

1. What changed. A codec is for handing to generic code. Where the type
   is known, `json.codec<Config>().decode(text)` and
   `json.codec<Config>().encode(value)`, written as one chain, are a
   warning, and `lsc fix` (rule `codec-direct`) rewrites them to
   `json.decode<Config>(text)` and `json.encode<Config>(value)`. A codec
   bound to a name, or passed to a function, is not flagged.
2. What they see.

   ```
   main.lsc:7:7: warning: `json.codec<Config>().decode(...)` is `json.decode<Config>(...)` where the type is known: a codec is for handing to generic code, and `lsc fix` rewrites it
   ```

3. Who it hits. Code written since `json.Codec<T>` landed that
   calls a codec at once. It still compiles and behaves the same.
4. What to do. Run `lsc fix`.
