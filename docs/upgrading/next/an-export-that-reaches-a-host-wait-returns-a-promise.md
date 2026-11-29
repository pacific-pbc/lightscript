---
kind: behaviour
fix: none
pr: 1334
---

# A library export that reaches a call of a requirement that lists `task` returns a `Promise`

1. What changed. A call of a requirement that lists `task`, through an
   interface or a generic bound, now waits: a JS object's method may
   return a promise (docs/j1-js-backend.md, "A JS method that returns a
   promise"). Its `<=` makes the calling function a waiting one, and so
   every function up to the export. An export of a library built with
   `lsc build --target node` that reaches such a call is a waiting export:
   it returns a `Promise` of its result where it returned the result.
   Before, it waited only when an implementation in the program waited.
   So does an export that calls a struct's own method that meets such a
   requirement (`slow.fetch(path)`, with or without `<=`), when the
   interface takes a JS object: the JS method's entry makes every
   implementation of the requirement wait.
2. What to do. A TypeScript host sees the new type in the `.d.ts` and
   fails its type check where it used the value; `await` the call. An
   untyped JS host gets a `Promise` with no error: compare the `.d.ts`
   files of two builds to find the exports that changed, and `await`
   their calls.

## Behaviour change

A library export that reaches a call of a requirement that lists `task`
returns a `Promise` (next release).
Such a call waits now, since a JS object's method may return a promise,
so its `<=` makes each function up to the export a waiting one, and a
node library's export of it returns a `Promise` of its result where it
returned the result. So does an export that calls a struct's own method
that meets such a requirement, when the interface takes a JS object. A
TypeScript host's type check fails where it used the value; an untyped
JS host gets a `Promise` with no error. Compare the `.d.ts` files of two
builds to find the exports that changed, and `await` their calls.

Not loud: ☑️ the change is in what the host's JS sees, which no
LightScript compile error can reach. A call of the requirement itself
is a compile error until it takes `<=` (`tests/node_host_promises.rs`,
`a_waiting_requirement_takes_a_wait_and_an_io_error`), but a struct's
own method that turns waiting gets none.
