---
kind: behaviour
fix: none
pr: 29597
---

# A first paint writes a combobox with no list as a plain field

`ui.html` writes a combobox field (`ui.comboboxAttrs`) whose list is not
in the first paint, because its listbox is in a popover (which a first
paint never writes) or nowhere, without its combobox attributes:
`role="combobox"`, `aria-expanded`, `aria-controls`,
`aria-activedescendant` and `aria-autocomplete`. A page with no script
then shows a text field that still posts, not a combobox whose list never
opens. The client writes them all when it mounts and draws the tree, as
before. A combobox whose listbox is in the paint is written whole.

## Behaviour change

The first paint of a combobox whose listbox sits in a popover no longer
holds those five attributes. A test that matched the old first-paint
HTML must match the new one (a UI library regenerates its combobox
fixtures).

Not loud: ☑️ this is what `ui.html` writes for a tree that compiles and
renders as before; no compile error can see which ids a first paint
leaves out. The mounted page, which the diff draws, is unchanged.
