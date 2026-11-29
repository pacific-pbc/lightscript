---
kind: break
fix: none
pr: 1717
---

# `storage` is a capability, and a page gets `log`, `clock`, `random`, `net` and `storage` (M6 U4)

From docs/j1-js-backend.md, "The app loop" (☑️).

1. What changed. `storage` is a new root capability, a page's prefix of
   `localStorage` (`storage.get`, `storage.set`, `storage.remove`,
   `storage.under(name)`), which only `lsc build --target dom` and a
   `x.dom.lsc` file have. As a capability's name, an import may not bind
   it. A page's `main` may now also list `log` (the console), `clock`,
   `random` and `net`, where U1 refused them as "not yet"; a page's
   `net` is `net.get(path)` and `net.post(path, body)` on the paths its
   script declares, and `net.connect`, `net.unix` and `listen` stay
   refused. `net.get`, `net.post` and `net.page()` are compile errors on
   every other target. A page whose `main` lists `net` or `storage`
   must grant it in its script (`data-lsc-reads`, `data-lsc-posts`,
   `data-lsc-patches` or `data-lsc-deletes`; `data-lsc-storage`), or
   `main` does not start. Since U4's security
   review, a link to a host that a page's `data-lsc-outbound` does not
   name, under its `*`, keeps its URL only if a reply from one of the
   page's `data-lsc-outbound-from` read paths held it whole
   (else the link has no `href`, and the app gets a `ui.Broken`; `*` and
   `data-lsc-outbound-from` each need the other), and
   `lsc/ui` refuses an
   `autocomplete` token that asks for a card (`cc-*`), a password or a
   one-time code (`current-password`, `new-password`, `one-time-code`,
   `webauthn`), whose filled value would reach the app's loop.
2. What they see.

   ```text
   main.lsc:1:1: error: `storage` is a capability's name: import it with `as` and another name
   error: target `native` has no `storage`, which `main` lists: `storage` is a page's, in a `.dom.lsc` file or a build with `--target dom`
   error: `net.get` is a page's: target `native` has no `net.get`
   ```

   In the browser, a page that lacks the grant marks its root
   `data-lsc-host="failed"` and writes one console line, as
   "`main` lists `net`, and the page grants it no path: give this
   module's script data-lsc-reads=\"<paths>\", data-lsc-posts,
   data-lsc-patches or data-lsc-deletes, the same-origin paths it may
   send each method to".
3. Who it hits. No one we know of: a search of three downstream projects
   and this repository found no `import .../storage` and
   no top-level item named `storage`. A local, a parameter or a field
   named `storage` still works; it hides the capability, as `fs = 3`
   hides `fs`.
4. What to do. Bind the import to another name, as
   `import app/storage as store`. Give a page's script the attributes
   its `main` needs.
