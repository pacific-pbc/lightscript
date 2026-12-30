---
kind: break
fix: none
pr: 41077
---

# lsc/ui: `ui.AttrKind` is `int in 0..12`, so a kind kept as `int in 0..11` is an error

From the caret design's write half (Q2).

1. **What changed.** A text field's `selection:` is a new kind of
   attribute, kind 12, so `ui.AttrKind`, the type of `ui.Attr`'s `kind`,
   is `int in 0..12`; it was `int in 0..11`.
2. **What they see.** Code that copies an attribute's `kind` into a field,
   parameter or binding typed `int in 0..11` no longer compiles: "cannot
   prove that the value fits in `int in 0..11`: it is in 0..12".
3. **Who it hits.** A component that keeps the parts of a `ui.Attr` in a
   struct of its own with the range written out, and any vendored copy of
   such a component. One component library's menu trigger did.
4. **What to do.** Type it `ui.AttrKind`, which lsc/ui already exports,
   so the code compiles with lsc before and after this change and follows
   the range when another kind comes. To handle only the kinds
   your code knows, test the value first: `if k <= 11:`.

Loud: `tests/errors/ui-attr-kind-past-eleven.lsc`
