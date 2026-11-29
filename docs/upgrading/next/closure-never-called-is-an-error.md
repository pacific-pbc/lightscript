---
kind: break
fix: none
pr: 3841
---

# A closure that is never called is a compile error

From the zero-param-arrows and dot-codes design.

1. What changed. A closure literal (`=> e`, `() => e`, `x => e`,
   `(a, b) => e`, or one of them in `( )`) whose value is thrown away
   where it is written no longer compiles, in lsc and lsc2. That is a
   closure as a statement, or as the last line of a block or branch
   whose value is dropped: `tasks.all: () => task work()` started no
   task, and `if n > 0: () => print(n)` printed nothing. Its body never
   ran. A closure that is used is unchanged: one bound to a name, passed,
   or given as the value of a generic block or of an `if` bound to a
   name. `_ = => e` still drops one on purpose.
2. What they see.

   ```
   main.lsc:8:14: error: this closure is never called: its body does not run
     help: to run its body here, write the body without `=>`, as in `tasks.all: task work()`; to keep the closure, bind it, as in `later = => work()`
   ```

3. Who it hits. Code with a closure statement that did nothing. A search
   of the lightscript checkout and six downstream lsc checkouts found none outside the compiler's error tests.
4. What to do. To run the body there, write it without the arrow:
   `tasks.all: task work()`. To keep the closure, bind it:
   `later = => work()`. `lsc fix` does not rewrite it, since only the
   author knows which was meant.
   Loud: the error above (`tests/help/closure-never-called-tasks.lsc`).
