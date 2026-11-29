---
kind: behaviour
fix: none
pr: 2316
---

# A page whose `main` names `dom.title` needs `data-lsc-title`

From unit F27 of the UI contract.

1. What changed. `dom.title` was a part of `dom` with no operations, so
   a `main[dom.title]` page started on any page. It now has
   `dom.title.get()` and `dom.title.set(text)`, and a page whose `main`
   names `dom.title` does not start unless the module's script grants
   `data-lsc-title`, as the design said it would when the operations came. A
   `main` that holds `dom` whole starts as before.
2. What they see. The page's root is marked `data-lsc-host="failed"`,
   and the console says "`main` lists `dom.title`, and the page grants
   it none: give this module's script data-lsc-title".
3. What to do. Add `data-lsc-title` to the module's `<script>`, or drop
   `dom.title` from `main`'s list if the page does not set its title.

## Behaviour change

A page whose `main` names `dom.title` and whose script lacks
`data-lsc-title` no longer starts (next release). Nothing on main
or in a consumer named `dom.title` before this change.

Not loud: ☑️ the grant is an attribute of the page's HTML, which the
compiler never sees, so only the page can refuse it, and it does so at
load with a console line that says what to add.
