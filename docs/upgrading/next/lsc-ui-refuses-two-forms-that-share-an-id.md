---
kind: behaviour
fix: none
pr: 38628
---

# lsc/ui refuses two forms that share an id

In lib/ui/check.lsc and lib/ui/diff.lsc.

1. What changed. `ui.html` now refuses a mounted page in which two
   forms have the same id (and `ui.check` a tree that places no
   component), as a `RenderError` that says
   "two forms have the id" and names it. A form's id is what a
   button's `form:` names, so two of them leave the button with two
   forms to submit; the page takes the first and the second is
   unreachable. The refusal comes with `ui.formRef` and `ui.placedForm`,
   which let a component's form take its id from a name the placement
   gave it.
2. What they see. A page that has two forms with one id, which
   rendered before, now gets that error from `ui.html` (a first paint), and from
   `ui.check` (so from `lsc test` over its sample models) only when the
   tree places no component: `ui.check` leaves a tree that places one to
   `ui.html`, which checks its mounted page whole. A live page's `ui.diff` gives the same error in the render that creates such a form or sets such an id, and applies that render's patches. A page whose forms have distinct ids is unchanged.
3. What to do. Give each form its own id (`ui.form(id: ...)`), or, for
   a form drawn by a component placed more than once, give each
   placement its own name with `ui.formRef`.

## Behaviour change

`ui.html` refuses a page in which two forms have the same id, with a `RenderError` that names the id, and `ui.check` does too for a tree that places no component; a live page's diff refuses it too, in the render that creates a form or sets an id on one (the page keeps that render's patches, as it does for a refused effect).

Not loud: ☑️ a view's tree is built at run time, which no compile error
can reach; the refusal is a `RenderError` from `ui.check` and `ui.html`,
which `lsc test` over sample models shows, and from a live page's `ui.diff`,
which a test that diffs the page shows.
