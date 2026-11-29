---
kind: break
fix: none
pr: 4977
---

# An `Iterator<T>` bound and an interface bound that require different `next` methods are a compile error

From the question whether a type parameter's bounds
are checked in any position.

1. What changed. An `Iterator<T>` bound requires `fn next(mut self) ->
   T | End`. A type parameter whose other bound is an interface that
   requires a `next` no struct's `next` can meet beside it, one that
   returns other values than `T | End` (its errors aside), takes `self`
   rather than `mut self`, takes other parameters or has type parameters
   of its own, as `I: Talker + Iterator<int>` where `Talker` declares
   `fn next(mut self) -> String | End`, is now refused where the bounds
   are written, as two interface bounds that require different versions
   of one method already were. It is lsc2's check, the `lsc`
   every release ships since R-day; lsc's last Rust release, frozen at
   R-day, still compiles such a function.
   No type meets both bounds, so no call of such a function could
   compile. Before, its body compiled, and `walk.next()` took the first
   bound's `next`, so the two orders typed it differently. A `next` that
   lists errors or capabilities the iterator's doesn't, as `fn next[log](mut
   self) -> int | End`, still combines: a struct's `next` with neither
   meets both. So does one that names a type parameter, as `fn next(mut
   self) -> Self | End`, which only a call fixes. On such a pair,
   `walk.next()` takes the first bound's `next`, as before.
2. What they see.

   ```
   error: `I`'s bounds `Talker` and `Iterator<int>` both require the method `next`, as `fn next(mut self) -> End | String` and as `fn next(mut self) -> End | int`
   ```

3. Who it hits. A function no call reaches. A text scan on Nov 10 of the
   `.lsc` files in four downstream projects, and of this
   repo's lib, tools, compiler and tests, found no `Iterator<T>` bound
   beside another, apart from this check's tests and those of the check on two interface bounds.
4. What to do. Drop the bound you don't use, or make the interface's
   `next` the iterator's: `fn next(mut self) -> int | End` for
   `Iterator<int>`.
