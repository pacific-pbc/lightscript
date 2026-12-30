---
kind: behaviour
fix: none
pr: 2430
---

# A generic function's native instances that differ only in a union's ranges are two functions

1. What changed. The Rust lsc's native build compiles a generic
   function once for each list of type arguments, and named each copy
   by its arguments with their ranges dropped. Where a parameter sits
   inside a member of a union, the ranges decide how many members the
   union has (`T | Box<int in 0..5>` has two members with
   `T = Box<int>`, one with `T = Box<int in 0..5>`), so two calls that
   needed two layouts got one function, and one of the calls read its
   value with the other's layout. Now the ranges that change a union
   are part of the copy's name, and each such call gets its own. A
   parameter that sits in no union keeps one copy for every range, as
   before, so `ident(3)` and `ident(n)` still share one. One that is a
   union's member itself, as `T` in `T | Box<int in 0..5>`, is named by
   the ranges inside its argument (`Box<int in 0..5>` against
   `Box<int>`), not by the argument's own range; one inside a union's
   member, as `T` in `List<T> | List<int>`, by its own range too. A
   generic function that passes its parameter on to one of these takes
   the same key.
2. What they see. A program that hit it printed a wrong value or took
   the wrong arm of an `is` test, and now prints the right one:

   ```lsc
   struct Box<T>:
     v: T

   fn widen<T>(x: T) -> T | Box<int in 0..5>:
     x

   fn show(x: Box<int> | Box<int in 0..5>) -> String:
     if x:
       | is Box<int in 0..5>: f'small ${x.v}'
       | is Box<int>: f'big ${x.v}'

   fn main[log]():
     big: Box<int> = Box(v: 100)
     small: Box<int in 0..5> = Box(v: 3)
     a = widen(big)
     b = widen(small)
     _ <= log.out(show(a))
     _ <= log.out(b.v)
   ```

   It prints `big 100` and `3`; before, `widen(small)`'s copy served
   both calls, so `a` was read with its one-member layout. Node refuses
   this program (it gives `Box<int>` and `Box<int in 0..5>` one
   representation), so the change is native only.
3. Who it hits. Native programs that call one generic function whose
   result or argument puts a type parameter inside a union's member,
   with arguments that differ only in ranges. Such a program was wrong
   before, so this only fixes it; no consumer was searched for one.
4. What to do. Nothing. A native binary may hold more functions than
   before, one for each such range list.

## Behaviour change

A native build's generic function gets a copy for each range list its
type arguments take where a type parameter sits inside a member of a
union (next release). Before, two such calls shared the first
copy emitted, so the second read its value with the other's layout: a
wrong value, the wrong arm of an `is` test, or garbage. Now each call
reads the value it was given. A native binary may hold a few more
functions; lsc2's own native build is unchanged (26,449 functions either
way). Where to look: a generic function whose signature or body has
`T | ...` or `List<T> | ...` with a ranged member, called with arguments
that differ only in ranges (tests/programs/generic-instance-ranges.lsc
for `T | ...`; the unit test
`generic_instance_symbols_keep_the_ranges_a_union_needs` in
src/codegen.rs for `List<T> | ...`). lsc2 tells apart the instances
whose arguments differ in nested ranges, as in `T | ...` with
`T = Box<int in 0..5>`, and by an argument's own range, as in
`wrap(3)` against `wrap(n)` for `List<T> | List<int>`
(tests/programs/generic-instance-ranges.lsc, `count`).

Not loud: ☑️ the old build was wrong at run time, not at compile time,
and the program that compiled before compiles unchanged now, so there
is no old spelling for a compile error to name; the change only makes
native agree with node and the checker.
