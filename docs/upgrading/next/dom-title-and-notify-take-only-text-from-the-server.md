---
kind: behaviour
fix: none
pr: 2461
---

# `dom.title.set` and `dom.notify.show` take only text from the page's own server

From unit F27b of the UI contract, after the decision of Nov 7 that
what the user typed must not reach a page's title or its desktop
notifications.

1. What changed. `dom.title.set(text)` and `dom.notify.show(title, body,
   tag)` set or show text only if it is `""`, a JSON string that a
   `net.get` reply (up to 1 MiB) from one of the script's
   `data-lsc-text-from` paths held whole, or a template that
   `data-lsc-title` (for the title) or `data-lsc-notify` (for a
   notification) holds, between `|`, where `#` stands for 1 to 9
   digits (`#` alone for a bare count). Any other text is a
   `SandboxError`, and nothing is set or shown.
2. What they see. The call gives a `SandboxError` whose message says
   "the text is not from the page's own server", and the title or the
   notification does not change.
3. What to do. Read the text from your server and name that read path
   in `data-lsc-text-from="/api/inbox"`, or declare the fixed text as a
   template, as `data-lsc-title="(#) Inbox|Inbox"` for an unread count.

## Behaviour change

A page that passes `dom.title.set` or `dom.notify.show` text that no
declared reply held and no template makes now gets a `SandboxError`
where it used to set the title or show the notification (next release).

Not loud: ☑️ where the text came from is known only to the page's
membrane at run time (a reply's contents, the page's HTML), which the
compiler never sees, so only the call can refuse it, with a message that
says what to grant.
