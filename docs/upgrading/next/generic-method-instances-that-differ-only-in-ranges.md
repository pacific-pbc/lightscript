---
kind: behaviour
fix: none
pr: 40133
---

# A generic struct's native method instances that differ only in a union's ranges are two functions

1. What changed. A generic function's native copies whose type
   arguments differ only in ranges were already two functions where a
   type parameter sits inside a member of a union in its signature
   (docs/upgrading/next/generic-instances-that-differ-only-in-ranges.md).
   A generic struct's method was not: `Cell<int>` and
   `Cell<int in 3..3>` shared one copy of `fn others(self) -> List<T> |
   List<int>`, whose union has one member with `T = int` and two with
   `T = int in 3..3`, so one of the two calls read its result with the
   other's layout. Now a method is keyed as a function is, and an
   interface's table finds the copy by the same name.
2. What they see. A program that hit it printed a wrong value or took
   the wrong arm of an `is` test, and now prints the right one:

   ```lsc
   struct Cell<T>:
     v: T

     fn others(self) -> List<T> | List<int>:
       [self.v]

   fn show(v: List<int> | List<int in 3..3>) -> str:
     if v:
       | is List<int in 3..3>: f'small ${v.get(0) ?: -1}'
       | is List<int>: f'big ${v.get(0) ?: -1}'

   fn main[log]():
     big: Cell<int> = Cell(v: 100)
     three: Cell<int in 3..3> = Cell(v: 3)
     log(show(three.others()))
     log(show(big.others()))
   ```

   It prints `small 3` and `big 100`; before, it printed `big 3` for the
   first line. Node refuses this program (it gives `List<int>` and
   `List<int in 3..3>` one representation), so the change is native only.
3. Who it hits. Native programs that call one generic struct's method
   whose signature puts a type parameter inside a union's member, on
   struct types that differ only in ranges. Such a program was wrong
   before, so this only fixes it; no consumer was searched for one.
4. What to do. Nothing. A native binary may hold one more copy of such a
   method for each range list.

## Behaviour change

A native build's generic struct method gets a copy for each range list
its struct's type arguments take where a type parameter sits inside a
member of a union in the method's signature, as a generic function
already did (next release). Before, two such calls shared the first copy
made, so the second read its value with the other's layout: a wrong
value or the wrong arm of an `is` test. Where to look: a generic
struct's method returning or taking `List<T> | ...` or another union
with `T` inside a member, called on struct types that differ only in
ranges (tests/programs/generic-instance-ranges-methods.lsc).

Not loud: ☑️ the old build was wrong at run time, not at compile time,
and the program that compiled before compiles unchanged now, so there is
no old spelling for a compile error to name; the change only makes
native agree with the checker.
