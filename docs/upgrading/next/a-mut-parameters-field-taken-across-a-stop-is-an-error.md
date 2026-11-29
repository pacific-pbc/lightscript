---
kind: break
fix: none
pr: 3502
---

# A `mut` parameter's field taken out where the task can stop is an error

1. What changed. The Rust lsc takes a field out for a change: in
   `mut p = x.f`, then lines that change `p`, then `now x.f = p`, the
   read moves the field's buffers into `p` and leaves the field empty
   until the store-back, so `p`'s changes need no copy. Where `x` is a
   `mut` parameter and the task can stop in between, at a wait or at a
   call of code that can wait (a closure's too, which takes no wait
   mark), a stop returned before the store-back, and the caller's struct
   kept the empty field: a service's state lost it, with no error. Such a
   take is now a compile error: `lsc build` refuses each one, and
   `lsc check` those it is sure of, so a waiting closure called by its
   name between them is the build's to refuse. A take
   with no stop between, of a local struct's field, or one the lines
   between can leave early, which never moved, compiles as before.
   lsc2 copies such a field rather than move it, so it would lose
   nothing, but it refuses the same takes with the same error, in its
   check and in its native build, so a program builds with both
   compilers or with neither.
2. What they see.

   ```
   main.lsc:5:7: error: `items` takes `v.items` out of `v` until `now v.items = items`, and the task can stop in between, at a wait or a call of code that can wait, which would lose `v.items` (docs/upgrading)
     help: change it through the field instead, as in `now v.items.f()` or `x <= now v.items.f()`, which leaves it in place if the task stops
     help: or move each wait, and each call of code that can wait, before `mut items = v.items` or after `now v.items = items`
   ```

3. Who it hits. In this repository, lib/csv's `MapReader.next` and
   lib/http's `EventReader.next` and `EventReader.close`, which now change
   their field in place (`item <= now self.rows.next()`,
   `now self.body.close()`); copy them again if you vendor them.
   Project Z had 48, in its pager, btree, WAL and shared file, whose
   calls reach its file interface's methods, which wait; they change
   their fields in place too (project Z).
4. What to do. Change the field through itself, as in
   `now x.f.push(n)` or `item <= now x.f.next()`, which keeps it in place
   if the task stops; or move the wait before the take or after the
   store-back. ☑️ No `lsc fix`: which rewrite keeps a program's meaning
   depends on what the lines between do.
