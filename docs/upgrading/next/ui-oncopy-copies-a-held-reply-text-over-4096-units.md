---
kind: behaviour
fix: none
pr: 40367
---

# `ui.onCopy` and `ui.onKeyCopy` copy a text a reply held whole, up to 65,536 units

From a table whose CSV export is copied from a server reply.

1. What changed. A copy's text may be up to 65,536 UTF-16 units, but the
   membrane kept a reply's strings only up to 4,096, so a text between 4,097
   and 65,536 units that a `data-lsc-text-from` reply held whole was refused as
   `sandbox`. Now a page that grants a clipboard keeps the newest 32 such strings apart,
   for a copy alone, and a copy of one is written. The title and notification text
   still take only 4,096 units.
2. What they see. Copying a long text a reply held now reports `copied`
   where it reported `sandbox` before.
3. Who it hits. A page that copies a long text from its own server's reply.
   Typed or computed text of that size is still refused, as any text no reply
   held.
4. What to do. Nothing.

## Behaviour change

A `ui.onCopy` or `ui.onKeyCopy` text of 4,097 to 65,536 UTF-16 units that a
reply from one of the page's `data-lsc-text-from` paths held whole is written to
the clipboard, where it was refused as `sandbox` (next release). A page
that grants a clipboard keeps the newest 32 such strings, at most 4 MiB.

Not loud: ☑️ the text is checked at run time in the page, so no compile error
can see it; the behaviour is held by tests/dom_app's copy page in a real browser.
