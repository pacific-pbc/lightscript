---
kind: break
fix: lsc fix
pr: lsc/frontend-u6-q3fix
---

# `lsc fix` writes each old lsc/ui builder call with labels and a block

From M6 U6.

1. What changed. lsc/ui's element builders take labels and a receiver
   block where they took an attribute List and a child List (the same
   design): `ui.div([ui.class("row")], [ui.text("hi")])` is
   `ui.div(class: "row"):` with `.text("hi")` on the line below. A call
   in the old form no longer compiles, and `lsc fix` writes each one in
   the new form, with the same `Node`, its parts running in the same
   order:
   1. An attribute List written out, whose items are each an attribute
      builder that the tag takes as a label, none twice and in the tag's
      order, is those labels: `ui.onClick(m)` is `on_click: m`,
      `ui.aria("current", "page")` is `aria_current: .page` and
      `ui.submit()` is `submit: true`.
   2. Any other attribute List stays whole, as `attrs: <the List>`: one
      out of that order, with an item twice, an `if`, a spread, or an
      attribute with no label, as `ui.style(...)` or `ui.onKey(...)`.
   3. A child List written out is the block's items: a builder's call
      `.li(...)`, `ui.text(s)` `.text(s)` and anything else `.add(e)`; an
      item `if c: e` is an `if`, `for x in xs: e` a `for`, and `...xs`
      `for child in xs: .add(child)`. A lone `ui.text(s)` is the text a
      tag takes first, `ui.p(s, class: "x")`. Any other child List is
      `for child in <the List>: .add(child)`.
   4. A required argument, as an input's label, that would now run after
      a computed label is bound to a local on the line above.

   A call with children inside another expression, as
   `expect(ui.div([], [a, b]), "...")`, is bound to a local on the line
   above, where that keeps the order its statement runs in, with the
   `Node` type the parameter it fills, or its function, names. In a file
   that `lsc fmt --check` passes, the new calls are in `lsc fmt`'s form
   too.
2. What they see. A type error at the old call, as:
   ```
   error: expected `String | null`, found `List<lsc/ui.Node<Msg>>`
   ```
   and, from `lsc fix`, at each call it cannot place:
   ```
   warning: lsc fix left `ui.div(...)` in its old form: it has children and is not a statement's whole value or a call it can bind on the line above; write it in the block form by hand, as `ui.div(...):` with its children below (docs/upgrading)
   ```
3. Who it hits. Every caller of lsc/ui's element builders. In this repo,
   lib/ui's tests, lib/icons, tests/dom_app and tools/token-eval, which
   move with `lsc fix`. A search of four downstream projects
   finds no module that imports lsc/ui.
4. What to do. Run `lsc fix`. Where it leaves a call, it says so at the
   call, and the call's error stays: a call with children inside an
   expression where something that may act runs before it, or in a part
   that runs only sometimes, as `?=`'s value or `?.`'s arguments, or a
   module
   whose new text would not parse or keep its every comment. Write those
   in the block form by hand. lsc2's `lsc fix` stands aside at a program
   with an old call for now (docs/upgrading/next/lsc2-fix-stands-aside.md).
