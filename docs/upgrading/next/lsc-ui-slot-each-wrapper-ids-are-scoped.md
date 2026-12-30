---
kind: behaviour
fix: none
pr: 39832
---

# lsc/ui: a `ui.slotEach` wrapper's ids are scoped to its instance

1. The nodes a component's `ui.SlotWrap` writes around each kid are
   nodes of the component's view. Their ids, and the ids their
   attributes name (`aria_controls`, `aria_labelledby`, a label's `for`
   and the rest), are now scoped to the instance as the rest of the view
   is: `<mount>-<id>`, which `ui.html` writes `lsc-<root>-<mount>-<id>`.
2. Before, they kept the view's bare id, which the page wrote as a root
   id, `lsc-<root>-<id>`. A component placed twice wrote two elements
   with one id, and each trigger's `aria-controls` named both regions.
3. The kids in the wrappers keep their writer's ids, as before.
4. No source change is needed. A test or a stylesheet that looked for a
   wrapper's element by its old root id, `lsc-<root>-<id>`, looks for
   `lsc-<root>-<mount>-<id>` instead (`ui.scopedId(mount, id)`).

## Behaviour change

The ids a `ui.slotEach` wrapper writes, and the references to them, are
now scoped to the component instance, `lsc-<root>-<mount>-<id>`, where
before they were written as the root's own ids and clashed when the
component was placed twice.

Not loud: ☑️ The old ids were a bug: two placements of one component
wrote duplicate ids and ARIA references that named both instances'
elements. The view's source is the same either way, so no compile error
can tell the two apart. Held by `slotEachScoped` in lib/ui/tests/slots.lsc.
