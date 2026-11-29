---
kind: behaviour
fix: none
pr: 3308
---

# lsc/ui: Ctrl+Alt is the layout's chord only on Windows, and a text field no longer skips a Mac's Ctrl+Option binding

An earlier change took Ctrl and Alt as the chord a layout types a character with
everywhere but macOS, as Windows sends AltGr. Linux sends AltGr as a
modifier of its own, so there a deliberate Ctrl+Alt+[ fired a `[`
binding and Ctrl+Alt+c was typeahead of `c`. On a Mac, a text
field skipped an ancestor's `"Ctrl+Alt+["` as if it typed, though
Ctrl+Option types nothing there.

1. The platform decides, read once at load: Chrome's
   `navigator.userAgentData.platform`, matched exactly (`macOS` and
   `iOS` are Apple's, `Windows` is Windows'), else `navigator.platform`
   by its start (`Mac` and `iP`, `Win`), as Safari and Firefox report
   it. Anything else is Linux's.
2. On Windows, Ctrl and Alt is AltGr, as before: a `[` binding takes
   it, and in a text field it types.
3. On Linux and the rest, Ctrl+Alt is a chord: a `[` binding no longer
   takes Ctrl+Alt+[, typeahead no longer takes Ctrl+Alt+c, and an
   element's `"Ctrl+Alt+["` fires for Ctrl+Alt+[ even inside an element
   of its own that binds `[`. Any `Ctrl+Alt+` or `Mod+Alt+` binding of a
   character now fires with focus in a text field, a textarea or a
   select, where it types nothing.
4. On macOS, Option stays the layout's chord. Ctrl+Option types nothing
   there either, so any `Ctrl+Alt+` binding of a character now fires in
   a text field too.

## Behaviour change

On Linux, a `ui.onKey("[", ...)` binding no longer fires for Ctrl+Alt+[,
and a `ui.onTypeahead` listener no longer gets Ctrl+Alt+c; a binding of
the chord itself, as `"Ctrl+Alt+["`, gets it instead. With focus in a
text field, a textarea or a select, an ancestor's `Ctrl+Alt+` binding of
a character (`Mod+Alt+` too on Linux) now fires on Linux and macOS,
where nothing happened before. Windows is unchanged. An app that bound
`[` to catch Ctrl+Alt+[ on Linux binds `"Ctrl+Alt+["`.

Not loud: ☑️ the platform is a run-time fact of the user's browser,
which no compile error can read, and lsc/ui has no app outside this
repo's tests until U7 ships the first one.
