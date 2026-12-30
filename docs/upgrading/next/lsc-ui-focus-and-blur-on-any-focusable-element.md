---
kind: behaviour
fix: none
pr: 39276
---

# lsc/ui: `ui.onFocus` and `ui.onBlur` are allowed on any element that takes focus, not only a control

1. What changed.
   1. `ui.check`, `ui.diff` and the membrane accept `focus` and `blur` listeners on a button, a summary, an `a` with an `href`, and any element with `tabindex` "0" or "-1", as well as an input, textarea or select. The event's `value` is "" and `checked` is false for these. `input` and `change` stay for controls.
   2. An element that takes no focus (a bare `div` or `li`, an `a` with neither `href` nor `tabindex`) is refused with a problem that names what takes focus.
2. What they see. A tree list item with `tabindex` 0 or -1 can tell the app when it gains and loses focus. A link's click and Enter are the browser's, as before.
3. Who it hits. Pages that put `onFocus` or `onBlur` on a button, a summary, a link with an href or an element with `tabindex` were refused before and now mount; the message of a refused `div` changes.
4. What to do. Nothing; to listen for focus on a non-control, give it `tabindex`.

## Behaviour change

`ui.onFocus` and `ui.onBlur` are accepted on a focusable non-control element.

Not loud: ☑️ it only widens what is accepted.
