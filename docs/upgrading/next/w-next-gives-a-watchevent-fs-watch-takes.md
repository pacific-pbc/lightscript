---
kind: break
fix: none
pr: 718
---

# `w.next()` gives a `WatchEvent`; `fs.watch` takes `recursive:` and runs on node (S2-02)

Branch `lsc/stdlib-watch`, landed on main as `lsc/land-watch`
(docs/m11-files.md, "Watching a path").

1. What changed.
   1. `e <= w.next()` gives `WatchEvent | null`, and with `timeout_ms:`
      `WatchEvent | null | IoError`, in place of the kind's text. A
      `WatchEvent` has `kind`, `path` and `from: String | null`. The kinds
      are `"created"`, `"modified"`, `"removed"`, `"renamed"` and
      `"overflow"`, in place of `"change"`, `"entries"` and `"delete"`.
   2. `fs.watch(dir, recursive: true)` watches every directory under
      `dir`, the ones made later too.
   3. A directory watch says which name changed and how: it lists the
      directory again on each hint and compares, so a write to a file in
      it is that file's `"modified"` on macOS too, where it gave nothing.
   4. Events that wait are each kept, up to 4,096, then one
      `"overflow"`, where the kinds were merged one per kind. Names made
      come 1,024 a pass, so a burst of them never overflows.
   5. `fs.watch` runs on `--target node`, where it was a compile error.
   6. `WatchEvent` is a new built-in name, which a program's own
      top-level item may not take: `lsc fix` renames one `MyWatchEvent`
      (docs/upgrading/next/builtin-names-reserved.md).
   7. A stop (`h.cancel()`, `within`) takes no event from `w.next()`
      itself (the S2-02 third and fourth reviews): an event handed over
      just as the stop came goes back to the watch for the next
      `next()`, and a `w.next()` that gave an event lets the task run on
      to its next wait, where it stops, rather than stopping right after
      the `next()` as after any other wait (docs/m7-tasks.md,
      "Cancellation (S1-13)", item 3.3), so the code that handles the
      event runs. Once the task has the event it is the program's, and
      the task's next stop point drops it with whatever else the task
      holds: its next wait, or, natively, the return from any function
      that can wait, such as a helper that called `next()` or the task's
      own call, whose result `h.cancel()` then discards (node gives that
      result).
      A reader that must lose nothing passes each event on without
      waiting, as with `out.trySend(e)`, in the function that called
      `next()` before it returns or waits again, or is stopped by
      `w.close()` or a message of its own rather than a cancel.
2. What they see. The old uses do not compile, and each error's help
   says what to write:

   ```
   error: cannot compare values of type `WatchEvent | null` and `String`
     help: `w.next()` gives a `WatchEvent` since stdlib S2-02, not the kind's text: compare its `kind`, as in `if e is WatchEvent and e.kind == "modified"`; the kinds are "created", "modified", "removed", "renamed" and "overflow"
   error: `WatchEvent.kind` is never "entries"
     help: a directory's names changing was "entries" before stdlib S2-02; now each name has its own event, "created", "removed" or "renamed", whose `path` names it; a watch's kinds are …
   error: `WatchEvent.kind` is never "change"
     help: write "modified"; a watch's kinds are …
   ```

   `fs.watch(dir, true)` is "takes 1 argument, found 2", with help to
   write `recursive: true`.

   A `log.out(e)` or `e ?: "null"` of the result, which wanted a
   `String`, is a type error naming `WatchEvent`.

   Not caught: an old kind compared with a `String` that only holds a
   kind, such as the result of `fn kindOf(e: WatchEvent) -> String:
   e.kind`, or a variable a kind was stored in. The check sees `w.next()`'s
   result and the field `e.kind`, and nothing the kind went into after;
   such a comparison is now never true. `git grep -n '"change"\|"entries"\|"delete"'`
   on the files that call `fs.watch` finds them (the S2-02 second review).
3. Who it hits. No consumer: a `git grep` on Nov 4 of the `.lsc` files
   of project N, project F, project P, project Q, project S, project T and
   project C's mirror at their HEADs found no `fs.watch`. Project N's Messages
   pickup, which the first watch was made for, is not on a main branch.
4. What to do. There is no `lsc fix` rewrite: `"entries"` became three
   kinds, and which one the program wants is its own choice. By hand:

   ```lsc
   // before
   e <= w.next()
   if e == "change": reload()
   elif e == "entries": rescan()
   elif e == "delete": return

   // after
   e <= w.next()
   if e is WatchEvent:
     if e.kind == "modified": reload()
     elif e.kind == "removed" and e.path == watched: return
     else: rescan()
   ```

   A program that kept state from the events should list again on
   `"overflow"`. A program on node that worked around the missing watch
   with a poll can watch now.

## Behaviour change

A task stopped just after `w.next()` gave it an event runs on to its
next wait (next release, S2-02;
docs/upgrading/next/w-next-gives-a-watchevent-fs-watch-takes.md, point
1.7). Before, it stopped right after the `next()`, as after any other
wait, and the event went with it; now the code that handles the event
runs first, and an event handed over just as the stop came goes back to
the watch. No consumer calls `fs.watch`.

Not loud: ☑️ whether a stop lands just after a `w.next()` is the
timing of the run, which no program's source names, and no consumer
calls `fs.watch`.
