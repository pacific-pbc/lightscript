---
kind: behaviour
fix: none
pr: 3459
---

# `ui.html` writes a print of a page's instances, and text typed into another instance's field is dropped at the mount

From a change to lib/ui
(lib/ui/seen.lsc, lib/ui/html.lsc, lib/page/page.lsc and the membrane).

1. What changed. `ui.html` of a tree that places components starts its
   HTML with `<!--lsc-parts <print>-->`, where `<print>` is
   `ui.paintPrint` of the instances it mounted: 16 hex digits over each
   one's mount number, component, key and place. `lsc/page`'s first
   `page.render` sends the membrane the print of what it mounts, and the
   membrane moves text typed into an instance's field before the mount
   only when the two prints match; otherwise that text is dropped, and
   the app's own fields keep theirs as before. `ui.Seen` gains `key`,
   and `ui.printPatches` gives the first list's `parts` patch.
2. What they see. A test that compares `ui.html`'s output for a tree with
   components whole now sees the comment first. A page whose server
   painted other instances than the browser's first render mounts (other
   data, or a server on an older lsc whose paint has no print) keeps no
   text typed into an instance's field before the mount.
3. Who it hits. Servers that paint components with `ui.html`. A search of
   the consumers' checkouts found none outside this repository.
4. What to do. Paint the first view from the same model the browser's
   first render uses, and build the server and the page with the same
   lsc. Compare a paint without its first comment if a test needs the
   rest whole.

## Behaviour change

`ui.html` of a tree with components starts with
`<!--lsc-parts <print>-->`, and the membrane drops text typed into an
instance's field before the mount when the browser's first list mounts
other instances than the paint holds (next release).

Not loud: ☑️ the paint is HTML a server sends and the drop happens in
the browser at mount, which no compile error can reach; the drop keeps
typed text from reaching another instance's field (the security
review's item 3).
