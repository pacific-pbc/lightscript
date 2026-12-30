---
kind: behaviour
fix: none
pr: 40004
---

# lsc/page's `loadQueue` writes an empty queue over another account's, and `outbox.merge` keeps sends a page forgot dropped

1. What changed.
   1. `page.loadQueue`, finding a queue saved under another owner, writes
      the new owner's empty queue over it with `storage.setIf`, only while
      the key still holds the value it read; it removed the value with a
      plain `remove`. When another page of the site saved this owner's
      queue in between, that queue is kept and given back in the
      `outbox.Dropped`'s `queue`. Losing `page.save_tries` (8) rounds to
      other pages' saves is an `outbox.QueueError`.
   2. `outbox.merge` drops a send that the other copy neither holds nor
      remembers when it was queued no later than the newest send that
      copy forgot past `page_remember_max` (`Outbox.forgot_through`, new,
      and `Remembered.queued_at`, new; both saved with the queue). Such a
      send came back as new. A page's queue (`Outbox.forget_by_queued`,
      new) forgets the key queued earliest past `page_remember_max`; a
      plain `Outbox`, and lsc/outbox_durable's, still forgets the key
      remembered first.
2. What they see. After a sign-in change, storage holds an empty queue
   for the new owner where it held nothing. A stale tab no longer brings
   back a send dismissed or tidied long ago. A saved queue that carries
   the new fields is read by an older lsc (2026-11 on), which ignores
   them, as `json.codec` ignores unknown members; its save writes the
   queue back without them, so a send forgotten before then can come
   back, as before this release, until that tab reloads.
3. Who it hits. Pages that use lsc/page's queue; code that checks
   storage is empty after a `Dropped`.
4. What to do. Nothing for most pages. Code that tested for no saved
   value after a `Dropped` reads the empty queue instead.

## Behaviour change

`page.loadQueue` writes an empty queue for the new owner over another
owner's saved queue, only while storage still holds it, where it removed
it; `outbox.merge` no longer brings back a send the other copy forgot
past `page_remember_max` (next release).

Not loud: ☑️ both are run-time answers to what storage holds, which no
compile error can see.
