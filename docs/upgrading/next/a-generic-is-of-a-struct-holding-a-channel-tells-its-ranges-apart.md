---
kind: behaviour
fix: none
pr: 40206
---

# A generic `s is Pipe<T>` tells its channel's ranges apart

1. What changed. A test for a type parameter,
   `fn isPipe<T>(s: Shape, w: T) -> bool: s is Pipe<T>`, where `Pipe<T>`
   holds `T` exactly (its field `ch: Channel<T>`; a closure, a
   `GpuBuffer` or a generic interface of `T` does the same), compiled
   and was `true` when `s` held a `Pipe<int in 0..5>` and a call gave
   `T` an `int`, and when `s` held a `Pipe<int>` and a call gave `T` an
   `int in 0..5`. It is now `false` there, on both targets, and
   `s as Pipe<T>` gives `null`: the value inside is not that `Pipe<T>`,
   since its channel takes values of exactly its own type
   (docs/upgrading/next/interface-downcasts.md, item 7). A call
   whose `T` is the held instance's argument, ranges included, is
   `true` as before. A struct that holds its parameter only as a copy,
   `Box<T>` with `v: T`, is unchanged: `s is Box<T>` still leaves the
   range out.
2. Who it hits. Code built with an lsc that already looked inside
   interface values (the interface downcasts change, also in these
   notes) that tests an interface value for a generic struct holding a
   channel, closure, GPU buffer or generic interface of its type
   parameter, with that parameter given by a call. That needs such a
   struct behind an interface and a generic test of it, which is rare.
3. What to do. Give the call the held instance's exact type argument,
   as `isPipe(s, narrow)` with `narrow: int in 0..5` to test for a
   `Pipe<int in 0..5>`; or test each instance you accept,
   `s is Pipe<int> or s is Pipe<int in 0..5>`; or give the interface a
   method that does the work.

## Behaviour change

A generic test `s is Pipe<T>`, where `Pipe` holds `T` in a `Channel`, a
closure, a `GpuBuffer` or a generic interface, is `false`, and
`s as Pipe<T>` gives `null`, when the `Pipe` inside has other ranges in
that argument than the `T` a call gives, as a `Pipe<int in 0..5>` where
`T` is `int` (next release). It was `true` there with an lsc whose
markers left ranges out. Where both instances should pass, test for
each one, or give the call the held instance's exact type argument.
Not loud: ☑️ the maintainers' call, Dec 8 2026. The test is spelled
as before, and its answer turns on the range a call gives `T`, so no
compile error at the test can tell code that meant the old answer from
code written for the new.
