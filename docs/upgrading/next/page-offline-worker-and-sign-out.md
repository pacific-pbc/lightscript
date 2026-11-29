---
kind: behaviour
fix: none
pr: 33998
---

# A page can open offline (`data-lsc-offline`), and a `net` reply marked `LSC-Signed-Out: 1` clears the page's `storage`

From docs/j1-js-backend.md, "Offline: a page module is its scope's
service worker" (☑️).

1. What changed. A page whose module script grants
   `data-lsc-offline="<scope>"` registers a page module as that scope's
   service worker, which keeps the declared shell files and pages and
   answers them when the network is gone. `data-lsc-offline="off"`
   removes it. A page module evaluated as a service worker runs no
   `main`. Separately, on every page: a reply to a `net` call from the
   page's own origin that carries the header `LSC-Signed-Out: 1` now
   deletes the page's `storage` (the `lsc-storage` database, and every
   `lsc:` key of `localStorage`) and the worker's saved pages before the program sees it; every later
   `storage` call on that page gives an `IoError` until it loads again;
   and every other page of the origin fails its root.
2. What they see. On the page that got the marker:

   ```
   storage.get: this page saw a sign-out, so its storage is closed until it loads again
   ```

   and on another page of the origin, in the console:

   ```
   lsc: another page of this site signed out, so this page stopped: load it again to go on
   ```
3. Who it hits. Only a server that already sends a header named
   `LSC-Signed-Out` with the value `1` on a reply to a page's `net`
   call. A server that already sends it for its own service worker,
   where it means "wipe this person's copies", gets the same on its
   LightScript pages.
4. What to do. Nothing, unless your server sends the marker on a reply
   that is not an explicit sign-out: stop sending it there.

## Behaviour change

A `net` reply from the page's own origin carrying `LSC-Signed-Out: 1`
clears the page's `storage`, closes it for the rest of the page's life,
and stops the origin's other pages. Find it by searching your server for
`LSC-Signed-Out`.

Not loud: ☑️ the marker is a header a server sends at run time, which no
compile error can see.
