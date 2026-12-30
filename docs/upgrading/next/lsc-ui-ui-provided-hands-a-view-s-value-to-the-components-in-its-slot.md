---
kind: new
fix: none
pr: 40141
---

# lsc/ui: `ui.provided(n, key, value)` hands a view's value to the components in its slot

1. What changed. New in `lsc/ui`: `ui.provided(n, key, value)`, which marks
   an element of a component's view. The components in the kids that the
   view's `ui.slot()` takes in, at any depth, read `value` with
   `ui.placedIn(key, reader)` in their own views, as they read a placement's
   `ui.provide`: the nearest provider first, and it is drawn again when the
   value changes. The mark never reaches the page.
2. What they see. A `ui.placedIn` in the root or in a placement's kids that was
   refused now renders, and `ui.sameNodes` answers false for a list that holds a
   reader (Behaviour change, below); nothing else that compiled changes. Before, only the view
   that places a component could provide, so a component could not hand its
   own state (a form's pending submit) to the caller's components in its slot.
3. Who it hits. A test that expects a bare `ui.placedIn` to be refused, and a
   caller of `ui.sameNodes` on nodes that hold a `ui.placedIn` or
   `ui.placedIdIn`; `ui.provided` itself is new.
4. What to do. In the view that has the slot, write
   `ui.provided(ui.div(): .add(ui.slot()), key, value)` (or on any element above
   the slot), and read it in the slotted component's view with
   `ui.placedIn(key, reader)`. A `ui.placedIn` written bare, in a placement's kids, in the
   root or in any element, now reads the nearest provider's value (or null
   when none) instead of being refused, so a plain function that returns it
   works anywhere but in a `ui.island`'s view, and `ui.html` of it renders. `ui.placedIdIn` and
   `ui.placedForm` outside a component's view are still refused.

## Behaviour change

A `ui.placedIn` in the root or in a placement's kids that `check`, `ui.html`
or the diff refused before now renders, reading null when no `ui.provide` or
`ui.provided` is above it. A program that compiled and ran draws the same;
`ui.sameNodes` now answers false for any list that holds a `ui.placedIn` or
`ui.placedIdIn`, itself included, and a test that expects the refusal fails.

Not loud: ☑️ the name is new, and a refusal gives way to a render; a
program that ran draws the same, except for `ui.sameNodes` as above.
