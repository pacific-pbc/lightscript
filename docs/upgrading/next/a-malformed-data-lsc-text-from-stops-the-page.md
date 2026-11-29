---
kind: behaviour
fix: none
pr: 24703
---

# A malformed `data-lsc-text-from` stops the page; `dom.notify.ask()` gives the prompt's own answer

From review follow-ups of the page-attribute work.

1. What changed.
   - `data-lsc-text-from` and `data-lsc-text-from-posts` were checked only on a page that granted a title, notifications or a clipboard. Now they are checked on every page whose `main` holds `dom` or a part of it. A page with a malformed value, which used to start and ignore it, now does not start.
   - `dom.notify.ask()` returns the permission prompt's own answer when that answer is `granted` or `denied`. Before, it read `Notification.permission` after the prompt. In a browser that updates that value a moment later, it could return `default` to a user who had just allowed notifications. Now it returns `granted`.
2. What they see.
   - The page's root is marked `data-lsc-host="failed"`, and the console says, for example, `data-lsc-text-from holds "api/nope", which is not a canonical same-origin path or pattern`. For `data-lsc-text-from-posts`, the line names a path `data-lsc-posts` doesn't grant.
   - An ask can now give `granted` where it gave `default`. `dom.notify.permission()`, read in the same update, may still say `default` until the browser catches up.
3. What to do.
   - Fix the attribute so it names canonical same-origin paths, which for `-posts` must be paths `data-lsc-posts` names. If nothing on the page reads the attribute, remove it.
   - A module that branched on an ask's `default` right after a click that allowed notifications needs no change: it now sees `granted`.

## Behaviour change

A page whose `main` holds `dom` or a part of it, and whose script has a malformed `data-lsc-text-from` or `data-lsc-text-from-posts`, no longer starts, even when it grants no title, notifications or clipboard (next release). `dom.notify.ask()` returns the prompt's answer when it is `granted` or `denied`.

Not loud: ☑️ the attributes are part of the page's HTML, which the compiler never sees, so only the page can refuse them. It does so at load, with a console line that names the bad value. The ask's answer is a runtime value with no compile-time form.
