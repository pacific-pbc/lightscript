---
kind: new
fix: none
pr: 20663
---

# Generic code reads and writes JSON through a `json.Codec<T>`

1. What changed. lsc/json has `pub interface Codec<T>`, with
   `decode(text)` and `encode(value)`. `json.codec<Config>()`, written
   where `Config` is concrete, gives one that decodes and encodes exactly
   as `json.decode<Config>` and `json.encode<Config>` do. A generic
   function takes it as a parameter:

   ```lsc
   fn load<T>(codec: json.Codec<T>, text: str) -> T | json.DecodeError:
     codec.decode(text)
   ```

2. What they see. `json.decode<T>(text)` with `T` a type parameter is
   still a compile error; its help line now names the codec:

   ```
   error: `json.decode<...>` needs a type it can see the fields of, and `T` is a type parameter here
     help: call `json.decode` where the type is known, as in `json.decode<Config>(text)`, and pass the result in, or take a `json.Codec<T>` parameter and call its `.decode(text)`
   ```

   `json.codec<T>()` with `T` a type parameter is refused the same way.
   The error for a type argument on another method now lists
   `codec<T>` beside `encode<T>` and `decode<T>`.
3. Who it hits. No program changes meaning. Code that copies one
   `json.decode<T>` body per type, as one downstream project's schema module does, can become one generic function each way.
4. What to do. Nothing. Where the type is concrete, keep calling
   `json.decode<T>` and `json.encode<T>`; write `json.codec<T>()` only to
   hand a codec to generic code (`lsc doc json`, item 11).
