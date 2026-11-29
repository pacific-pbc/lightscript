---
kind: behaviour
fix: none
pr: 2748
---

# lsc/ui: a punctuation binding and typeahead take the character a layout types with AltGr or Option

A layout types some characters with a chord: on a German keyboard, `[`
is AltGr+8 on Windows, which the browser sends as Ctrl and Alt, and
Option+5 on macOS, which it sends as Alt. Those keys matched neither a
`ui.onKey("[", ...)` binding, which wanted no Ctrl or Alt, nor
`ui.onTypeahead`, which skipped any key with Ctrl or Alt. Linux
sends AltGr as a modifier of its own, without Ctrl or Alt, so there the
keys matched already.

1. A punctuation binding with no `Alt+`, `Ctrl+` or `Meta+` now also
   fires for its character typed with the layout's chord, Option on
   macOS and Ctrl and Alt on Windows, with no Meta. An element
   that binds the exact chord too, `"Alt+["` on macOS or `"Ctrl+Alt+["`
   on Windows, keeps it for that chord. Bindings still go to the
   innermost element that has one, so an inner `[` now takes Ctrl and
   Alt's `[` from an outer `"Ctrl+Alt+["` on Windows. In a text field, a
   textarea or a select the key types, as before.
2. Typeahead takes a character typed with that chord too, as `ą` with
   AltGr on a Polish keyboard.

## Behaviour change

A binding such as `ui.onKey("[", ...)` now fires for `[` typed with Ctrl
and Alt on Windows (its AltGr), or with Alt (Option) on macOS, and a
`ui.onTypeahead` listener now gets a character typed with that chord,
where neither did before (next release). So a deliberate
Ctrl+Alt+[ on a US keyboard on Windows fires the `[` binding,
and Ctrl+Alt+c (Option+c on macOS) is typeahead of `c` where no binding
takes it. An element's `"Ctrl+Alt+["` (`"Alt+["` on macOS) no longer
fires with focus inside an element of its own that binds `[`. To keep
the chord apart, bind it on the same element as the `[` binding.

Not loud: ☑️ which chord a layout types a character with is a run-time
fact of the user's keyboard, which no compile error can read; the change
mostly makes bindings fire that never could on those layouts, and lsc/ui
has no app outside this repo's tests until U7 ships the first one.
