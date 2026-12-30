---
kind: break
fix: none
pr: 40131
---

# A struct whose type parameter reaches a `Channel` takes only its exact type arguments

1. What changed. A struct instance no longer passes as the same struct
   with wider ranges in a type argument when that type parameter reaches
   a shared type through the struct's fields: a `Channel`'s element, a
   `GpuBuffer`'s, a closure's parameters or result, or a generic
   interface's arguments, directly (`ch: Channel<T>`), inside a list,
   map, set, tuple or union (`chs: Map<str, Channel<T>>`,
   `held: (Channel<T>, int) | null`), or through another struct whose
   parameter does (`pipes: List<Pipe<T>>`). So with `struct Pipe<T>`
   holding `ch: Channel<T>`, a `Pipe<int in 0..5>` is no `Pipe<int>`, a
   `List<Pipe<int in 0..5>>` is no `List<Pipe<int>>`, and an `if` whose
   branches give a `Pipe<int in 0..5>` and a `Pipe<int>` doesn't join
   them. A generic call is held to the same rule: with
   `fn put<T>(p: Pipe<T>, v: T)`, `put(narrow, 100)` infers `T` as
   `int in 0..100`, and the `Pipe<int in 0..5>` is no
   `Pipe<int in 0..100>`. Before, lsc took the wider instance, and a function given the
   `Pipe<int>` could send 100 on what was a `Channel<int in 0..5>`: the
   receiver then held an `int in 0..5` that was 100, so an index the
   range "proved" in bounds could be out of bounds. A
   parameter that reached a generic interface's arguments was already
   invariant this way in a program that declares a generic interface;
   now that holds in every program, and for every shared type. A struct
   whose parameter reaches no shared type, such as `Box<T>` with
   `v: T` or `xs: List<T>`, still widens as before: it is a copy.
2. What they see.

   ```
   error: expected `Pipe<int>`, found `Pipe<int in 0..5>`
     help: `Pipe`'s `T` reaches `Channel<T>` through its field `ch`, so a `Pipe` passes only with its exact type arguments, ranges included: as a `Pipe<int>`, it could take a value outside the ranges that other holders of the `Pipe<int in 0..5>` rely on; declare `Pipe<int in 0..5>` where it goes, or make it a `Pipe<int>` where it is created
   ```

   For two `if` branches:

   ```
   error: `if` branches have different types: `Pipe<int in 0..5>` and `Pipe<int>`
   ```
3. Who it hits. Code that passes, returns or joins a struct holding a
   channel (or a generic interface, closure or GPU buffer) of a type
   parameter where the same struct with a wider range is declared. That
   needs a channel (or one of the others) inside a generic struct, which
   is rare.
4. What to do. Use one type for the struct from where it is made to
   where it is used. Either declare the narrow type where it goes
   (`fn put(p: Pipe<int in 0..5>)`), or make the struct with the wide type
   where it is created (`wide: Pipe<int> = Pipe(ch: Channel<int>(capacity:
   1))`, tests/help/struct-channel-widen.fixed.lsc). A generic function,
   `fn relay<T>(from: Pipe<T>, to: Pipe<T>)`, takes either
   (tests/programs/struct-channel-exact.lsc). There is no conversion
   between the two: they would share one channel, which is the hole.
