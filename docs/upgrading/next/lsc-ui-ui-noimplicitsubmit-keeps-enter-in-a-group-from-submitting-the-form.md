---
kind: new
fix: none
pr: 40134
---

# lsc/ui: `ui.noImplicitSubmit()` keeps Enter in a group of fields from submitting the form around it

1. What changed. New in `lsc/ui`: `ui.noImplicitSubmit()`, an attribute
   (the membrane's alone: the page, and the first paint, carry no attribute for it) for a group of
   fields inside the `<form>` of a whole page, such as a table row's
   editor. In a one-line field under it (an input of type text, search,
   url, tel, email, number, date, month, time or
   datetime-local, however deep, inside a component's view too), the
   membrane takes the browser's implicit submission away on `Enter`,
   including a held key, with any modifier, and sends no message. A
   button, a textarea, a select, a checkbox, a radio, a key typed while
   composing text, and a field outside the group keep what the browser
   does, so Enter there still submits the form, and a field's own
   `ui.onKey("Enter", msg)` still sends `msg`.
2. What they see. Nothing that compiled changes: a page that does not
   call it behaves as before. A page that does stops Enter in the group's
   fields from submitting the form.
3. Who it hits. No one: the name is new.
4. What to do. Put `ui.noImplicitSubmit()` in `attrs:` of the element
   that holds the group's fields. Give the group its own Save button.

Not loud: ☑️ the name is new, and a program that never calls it compiles
and runs as before.
