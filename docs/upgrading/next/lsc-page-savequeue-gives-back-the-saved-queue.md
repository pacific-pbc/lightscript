---
kind: break
fix: none
pr: 39993
---

# lsc/page's `saveQueue` gives back the saved queue and keeps another tab's sends; each page `storage` call gives up after 5 s

From a review of lsc/page's send queue: two tabs that save at once, and a
storage call that never ends.

1. What changed.
   1. `page.saveQueue(store, key, q)` returns
      `outbox.Queue | outbox.QueueError | IoError`; it returned
      `null | outbox.QueueError | IoError`. It writes with the new
      `storage.setIf` only while storage still holds the text the queue
      was read from or last saved as. When another tab of the site saved
      in between, it reads that text, merges it with the queue by send
      key (`outbox.merge`) and tries again, up to `page.save_tries` (8)
      times; the queue it returns is the merged one storage now holds.
      Before, the later of two tabs' saves wrote over the earlier one, and
      the earlier tab's queued send was lost.
   2. `page.QueueStore` has a new method, `setIf(key, expected, value)`.
   3. New: `storage.setIf(key, expected, value)` (`bool | IoError`, page
      storage only), `outbox.merge`, `outbox.Stored` and
      `outbox.Queue.stored`.
   4. Each `storage.get`, `set`, `remove` and `setIf` on a page that
      IndexedDB holds back for 5 s while it still answers the page (an
      open queued behind another tab's delete or upgrade, a transaction
      behind another tab's that never ends) gives a `TimedOutError`, and
      the console says so once. Such a call waited for ever; it now ends.
      A browser whose IndexedDB answers nothing at all still holds it.
2. What they see. A caller that compared the result with null,
   `if saved != null: ...`, gets lsc's "this `!=` is always true" error.
   A type of its own that implements `page.QueueStore` gets an error that
   it lacks `setIf`. A page whose storage hangs gets an `IoError` (a
   `TimedOutError`) from `loadQueue`, "storage.get <key>: IndexedDB did
   not open lsc-storage in 5 s: …", where it waited before.
3. Who it hits. Pages that use lsc/page's queue and compare
   `saveQueue`'s result with null. A page that tests only `is IoError`
   and `is outbox.QueueError` compiles unchanged. A `QueueStore` of a
   page's own, other than `page.PageStorage`, lacks `setIf`.
4. What to do. Test the result with `is outbox.QueueError` and
   `is IoError`; to show the other tab's sends at once, go on with the
   returned queue: `if saved is outbox.Queue: now q = saved`. A
   `QueueStore` of your own adds `setIf`: write only when the key holds
   `expected` (null: no value), in one atomic step, and say whether it
   wrote.

## Behaviour change

Each page `storage` call (`get`, `set`, `remove`, `setIf`) that
IndexedDB holds back for 5 s of the page's clock behind another tab (a
delete, an upgrade or a transaction that never ends) gives a
`TimedOutError` (next release); it waited with no end. A `set`, `setIf`
or `remove` that timed out may still be done later, and its message
says so. `saveQueue` merges another tab's saved queue into its own
instead of writing over it.

Not loud: ☑️ both are run-time answers to the browser's storage, which no
compile error can see; the timeout says so on the console once.
