---
kind: behaviour
fix: none
pr: 2349
---

# lsc/ui binds punctuation keys, and the page's shortcuts work with focus on nothing

From F29 of the frontend options:
A downstream app's `[` folds its side rail.

1. New. `ui.onKey` takes one punctuation character as its key, as
   `ui.onKey("[", foldRail())`, `"?"`, `"/"` or `"Mod+."`, after the
   same modifiers as a letter. The key `+` is written last: `"+"` or
   `"Ctrl++"`. A punctuation key takes no `Shift+`: it is the character
   typed, whatever Shift it took, so `"?"` is Shift and `/` on a US
   keyboard. `"Shift+["` is refused.
2. Typing. A text field types punctuation, so a binding of a punctuation
   key without `Ctrl+`, `Meta+` or `Mod+` never fires while a text field,
   a textarea or a select has focus: `[` typed in a feedback field types
   `[`. `ui.check`, `ui.html` and the diff refuse such a binding on the
   field itself, as a `RenderError`; bind it on an element around the
   field, or add `Ctrl+` or `Mod+`.
3. Focus on nothing. The key bindings of the view's top element are the
   page's shortcuts: they now also fire when focus is on nothing (the
   body), as after a press on plain text, while no layer of the view's
   and no modal of the page's own is open. Escape there still closes the
   view's top layer, and Tab still moves focus in. This is the behaviour
   change below.

## Behaviour change

A key binding on lsc/ui's top element now fires with focus on nothing
(the body), not only with focus inside the view (next release; F29). A
view whose top element binds `Mod+k` or `Enter` gets that message, and
the key's default is prevented, when the user presses it after a press
on plain text, where before nothing happened. Bind the key on an element
under the top one to keep it to focus inside the view.

Not loud: ☑️ which element has focus when a key comes is a run-time fact
of the page, which no compile error can read, and lsc/ui has no app
outside this repo's tests until U7 ships the first one.
