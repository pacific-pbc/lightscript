---
kind: behaviour
fix: none
pr: 34001
---

# A page's `storage` lives in IndexedDB, with room past 1 Mi

From a design decision (☑️;
docs/j1-js-backend.md, "The app loop", item 8).

1. What changed. `storage.get`, `set` and `remove` keep their names,
   types and waits, and now keep values in the origin's IndexedDB
   database `lsc-storage` instead of `localStorage`. The caps per prefix
   rise from 256 keys, 1,048,576 UTF-16 units in all and 65,536 a value
   to 4,096 keys, 67,108,864 units and 4,194,304 a value. On a page's
   first call in each load, the keys it kept in `localStorage` before
   are copied over (each key whose value changed since it was last
   copied), and a key copied before that `localStorage` no longer holds
   is removed from `storage`; nothing is removed from `localStorage` in
   this release except by a sign-out's clear, so the runtime before this
   one still finds every value it wrote.
2. What they see. Nothing, for a program: the same calls give the same
   values. A page with no IndexedDB (some private modes) now gives each
   call an `IoError` where it had `localStorage`:

   ```
   storage.get: this browser has no IndexedDB
   ```

   And a page stops, failing its root, when another tab deletes
   `lsc-storage` or opens a later version of it (a later release's
   runtime), or when the browser closes the page's connection (a
   cleared site, a lost disk); the console says why, with one of:

   ```
   lsc: another page of this site deleted or upgraded this page's storage, so this page stopped: load it again to go on
   lsc: the browser closed this site's storage (a sign-out's Clear-Site-Data, a cleared site or a lost disk), so this page stopped: load it again to go on
   ```
3. Who it hits. Every page whose `main` lists `storage`. Other script on the page that removes an
   `lsc:<prefix>:` key of `localStorage` removes it from `storage` at the
   next load. Other script on the page that read the
   page's own `lsc:<prefix>:` keys of `localStorage` stops seeing new
   values; `storage.local` is the route for keys shared with other
   script.
4. What to do. Nothing. A page that shares keys with other script uses
   `storage.local` (`data-lsc-storage-keys`), which stays on
   `localStorage`.

## Behaviour change

`storage`'s values move from `localStorage` to IndexedDB, with larger
caps; a browser without IndexedDB now refuses each call; and a page
stops when another tab deletes or upgrades its database, or the browser
closes it. Find it by
searching for `data-lsc-storage=` in your pages.

Not loud: ☑️ where a value lives is the runtime's, and a program that
compiles unchanged gets the same values; no compile error can see
it.
