---
kind: behaviour
fix: none
pr: 4311
---

# On the JS targets, `regex.compile` keeps the regexes it returns, by pattern

From a change to regex caching.

1. What changed. On the JS targets (`--target node`, `js` and `dom`),
   lsc/regex's `compile` and `compileBacktracking` keep each regex they
   return, by its pattern's text, and give the kept one when the same
   pattern comes again instead of compiling it again. Every value a
   program sees is the one it saw before, on every target. Native
   compiles every time, as before.
2. What they see. A program that compiles the same patterns again and
   again, as one that compiles where it matches, runs faster on JS:
   a downstream app's card click spent about half its time compiling. The process
   holds memory it used to free after each call: the regexes used last,
   at most 256 patterns for each of the two functions and 524,288
   slots of weight in all, which held at most about 12.7 MB of heap on
   node 26.4 for the shapes of pattern measured (a measure, not a worst
   case). The keep copies each pattern it keeps, so it never holds alive
   a longer string the pattern was cut from. A pattern longer than 4,096
   UTF-16 units, or one whose regex weighs more than 131,072 slots (about
   20,000 instructions), is never kept. The same app's trip screen keeps 49
   patterns, 841 KB. A kept regex is shared, so its lists are frozen, as
   the struct already is. Host JS does not see the freeze: a library's
   synchronous export gives its host fresh copies of the lists in its
   result, which the host may change without reaching the keep
   (docs/upgrading/next/a-plain-node-exports-result-is-a-fresh-copy.md),
   and an asynchronous export already sends frozen copies. The freeze
   guards the keep against any route that would hand out a kept regex
   uncopied.
3. Who it hits. Every JS build that imports lsc/regex: its heap holds up
   to the bound above while it runs, and a timer around `compile` sees a
   pattern compiled lately come back faster.
4. What to do. Nothing.

## Behaviour change

On the JS targets, `regex.compile` and `regex.compileBacktracking` keep
the regexes they return, by pattern, and give a kept one again (next
release). Values are unchanged. The
process holds the regexes used last, up to 256 patterns a function and
524,288 slots of weight, about 12.7 MB measured, and a compile of a kept
pattern takes a lookup where it took a compile. A kept regex's lists are
frozen; a library's exports hand its host copies, so host JS sees
no difference.

Not loud: ☑️ what a run holds in memory and how long a call takes are
run-time facts no compile error can reach, and every value a program or
its host sees is the same; the change bounds the memory and chooses
the freeze.
