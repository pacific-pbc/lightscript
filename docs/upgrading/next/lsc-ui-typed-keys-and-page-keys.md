---
kind: behaviour
fix: none
pr: 2684
---

# lsc/ui: a field types letters, Space and AltGr's characters, and the page's shortcuts leave scrolling to the browser

The follow-ups of docs/upgrading/next/lsc-ui-punctuation-keys.md:

1. Typing. A key binding of a character that a text field, a textarea or a
   select types never fires while one of them has focus: one punctuation
   character, as before, and now one letter or digit (`"k"`, `"Shift+K"`,
   `"7"`) and `"Space"` too, with no `Meta+`, and no `Ctrl+` or `Mod+`
   unless with `Alt+` on Windows. Windows sends AltGr, which types `[` on
   a German keyboard, as Ctrl and Alt, so there `"Ctrl+Alt+["` (and
   `"Mod+Alt+["`) is typing too; on macOS and Linux it fires in a field.
   A checkbox and a radio type nothing: a binding around them
   now fires there, punctuation too, which F29 skipped on every input.
   `ui.check`, `ui.html` and the diff refuse such a binding on the field
   itself, as a `RenderError`, as they refused a punctuation key there;
   bind it on an element around the field, or chord it with `Ctrl+`,
   `Mod+` (without `Alt+`) or `Meta+`.
2. The page's shortcuts. With focus on nothing (the body), the bindings
   of the view's top element no longer fire for Space, the arrows,
   PageUp, PageDown, Home and End with no Ctrl, Alt or Meta, which scroll
   the page there, nor while the page hides the view or makes it inert.
   Escape and Tab stayed the browser's already.

## Behaviour change

An unchorded binding of a letter, a digit or Space (as `ui.onKey("k",
...)`), or one with only Shift or Alt (as `"Alt+k"`), on an element
around a text field, a textarea or a select no longer fires while that
field has focus, and the field types the character instead; on Windows
one with Ctrl and Alt (AltGr) does the same, punctuation included (next release;
see the punctuation-keys entry). A punctuation binding around a checkbox or a radio now fires
while it has focus, where F29 skipped it. A binding of Space, an arrow,
PageUp, PageDown, Home or End on the view's top element no longer fires
with focus on the body, where the browser scrolls the page, and no
binding there fires while the page hides the view or makes it inert.
Chord the key, as `Mod+k`, to keep it firing in a field; bind a scroll
key inside the view to keep it for focus there.

Not loud: ☑️ which element has focus when a key comes is a run-time fact
of the page, which no compile error can read; the binding on the field
itself is refused at render, as a `RenderError`, and lsc/ui has no app
outside this repo's tests until U7 ships the first one.
