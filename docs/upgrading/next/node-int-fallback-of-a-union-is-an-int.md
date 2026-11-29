---
kind: behaviour
fix: none
pr: 1295
---

# On node, an integer fallback of `?:` or `catch` into a union with another type is an `int`

1. What changed. In `x ?: 5` or `x catch 5` whose result is a union of an
   integer and another type, as `int | String | null`, the node target
   gave the fallback as a JS `number`. The union holds an `int` as a
   `bigint`, so `is int` missed it, and an `| is int` arm or an `if v is
   int:` branch did not run, where natively it does. lsc and lsc2 now
   give the fallback in its type's representation, so node runs the same
   arm as native. A fallback that is a variable, and results typed `int`
   or `int | null`, were already right.
2. Who it hits. Programs built for node where such a fallback reached an
   `is int` test, a pipe-case `if`, or a function that tested its
   argument's type.
3. What to do. Nothing: the program now does what it does natively.

## Behaviour change

On node, an integer fallback of `?:` or `catch` whose result is a union
of an integer and another type (`kind(maybe ?: -1)` with `maybe` an
`int | String | null`) is an `int`. Before, it was a JS
`number`, which `is int` missed, so an `| is int` arm did not run where
it does natively.

Not loud: ☑️ the checker already typed the fallback as `int` and
native code ran the `is int` arm; only node's code differed, so the fix
makes node do what the program says, which no compile error can ask for
(Nov 6).
