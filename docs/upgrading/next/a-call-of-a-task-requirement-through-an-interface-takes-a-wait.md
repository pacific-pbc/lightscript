---
kind: break
fix: lsc fix
pr: 1334
---

# A call of a requirement that lists `task`, through an interface or a generic bound, takes `<=`

From the JS async-interop design.

1. What changed. A requirement that lists `task`, as `fn fetch[task](self,
   path: String) -> String | IoError`, may now be met by a JS method that
   returns a promise (docs/j1-js-backend.md, "A JS method that returns a
   promise"). So a call of it through an interface value or a generic
   bound waits, on every target, and takes `<=` as any waiting call does.
   Without it the call is a compile error: "`Host.fetch` waits for the
   host; write `x <= host.fetch(...)`". A function whose body now waits
   is one its callers wait for in turn, as before.
2. What to do. Write `x <= host.fetch(path)` where the code wrote `x =
   host.fetch(path)`, and `<= s.save(k)` for a call with no value. A call
   of a concrete type's own method (`slow.fetch(path)`, where `slow` is a
   struct) is unchanged. `lsc fix` writes the `<=` (the `missing-wait`
   fix), and the wait of each call of a function that then waits.
