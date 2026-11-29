---
kind: behaviour
fix: none
pr: 2771
---

# lsc/ui: Mod+ is Meta, and Option the layout's chord, in Chrome and Edge on macOS

`lsc/ui` decides once, at load, whether a page is on an Apple platform:
there a `"Mod+"` binding takes Meta (Command), and the layout's chord is
Option. It read Chrome's `navigator.userAgentData.platform` first and
looked for `Mac` in it, but Chrome and Edge on a Mac say `macOS`, so they
were taken for another platform. Safari and Firefox, which have only
`navigator.platform` (`MacIntel`), were right.

1. A page in Chrome or Edge on macOS, or in a browser whose
   `userAgentData.platform` says `iOS`, is an Apple one now: `"Mod+"` is
   Meta there, and Option is the layout's chord. An empty
   `userAgentData.platform` falls back to `navigator.platform`.

## Behaviour change

In Chrome and Edge on macOS, a binding such as `ui.onKey("Mod+k", ...)`
now fires for Command+K and no longer for Ctrl+K, and a `"Mod+Alt+"`
binding now fires with focus in a text field, where as Ctrl+Alt it was
skipped as AltGr. A punctuation binding such as `ui.onKey("[", ...)`,
and typeahead, now take a character typed with Option rather than with
Ctrl+Option, which is a chord there, as Safari already had them.
Nothing changes in Safari or Firefox, or off macOS.

Not loud: ☑️ the browser's platform is a run-time fact of the page, which
no compile error can read; the change makes `Mod+` mean on Chrome what it
already meant on Safari and what `ui.onKey`'s docs say, and lsc/ui has no
app outside this repo's tests until U7 ships the first one.
