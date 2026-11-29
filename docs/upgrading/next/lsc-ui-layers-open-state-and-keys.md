---
kind: behaviour
fix: none
pr: 1726
note: ui-open-each-render
callsites: call ui.open, call ui.onKey
---

# lsc/ui's layers: `ui.open` is the model's on every render, and key bindings leave Escape and Tab alone

1. What changed. `ui.open(on)` is its own kind of attribute, for a
   details element, a dialog, a popover and a sheet, and the view sends
   it on every render. The page acts only where the element's state
   differs, so a layer the browser closed (Escape, a press outside a
   popover, focus leaving it) or a details element the user toggled
   opens again on the next render that still says open. Before, `ui.open`
   was a plain attribute of a details element, written only when the
   view changed it. A view that stops sending `ui.open` closes the
   layer once. `ui.onClose` now reports a popover and a sheet that the
   page closed, as well as a dialog. A first paint (`ui.html`) holds no
   dialog, popover or sheet: the client makes each when it mounts.
2. Refusals. `ui.check`, `ui.html` and the diff refuse, as a
   `RenderError`: `ui.open` on any other element; two open layers that
   cannot be open at once (two popovers or two modals side by side, a
   layer open inside a closed one, a layer in an open sheet's frame but
   outside the sheet); a dialog or a sheet with no accessible name;
   `ui.hidden` on a layer; `popover` with any value but `auto` (it took
   `manual` too); a sheet on any element but a div, a section or an
   aside.
3. Key bindings. `ui.onKey` no longer prevents the default of Escape or
   Tab, so Escape still closes the top layer and Tab still moves focus.
   It takes key repeat for the arrows, PageUp and PageDown, and "Space"
   names the space bar.
4. New. `ui.sheet()`, `ui.anchor(id)`, `ui.popupOf(id)`,
   `ui.autofocus()`, `ui.onTypeahead(msg)`, and lib/ui/roving.lsc: the
   roving focus and the ARIA attributes of a menu, a listbox, a combobox
   and tabs (`ui.roving`, `ui.menuKey`, `ui.listboxKey`,
   `ui.comboboxKey`, `ui.tabsKey`, `ui.menuAttrs` and the rest).
5. What to do. Keep `ui.open` in the model, and follow the user with
   `ui.onClose` or `ui.onToggle`: a model that ignores them reopens the
   layer. Move a binding that relied on Escape's or Tab's default being
   prevented to another key.

## Behaviour change

lsc/ui's `ui.open` is the model's on every render (next release). A details element the user closed, or a
layer the browser closed, opens again on the next render that still says
open, where before a details element stayed as the user left it until the
view changed `ui.open`. Take `ui.onToggle` or `ui.onClose` and keep the
model in step. `ui.onKey` no longer prevents Escape's or Tab's default,
and it fires on key repeat for the arrows, PageUp and PageDown.

Not loud: ☑️ lsc/ui has no app outside this repo's tests until U7 ships
the first one, and what changes is when the page opens a layer and which
key defaults run, which no compile error can reach.
