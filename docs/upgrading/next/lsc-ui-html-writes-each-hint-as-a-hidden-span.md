---
kind: behaviour
fix: none
pr: 38898
---

# lsc/ui: `ui.html` writes each hint as a `hidden` span with its id

1. What changed. A hint (`ui.hintFor`) is written in `ui.html`'s first paint as `<span id="lsc-<root>-<id>" hidden>` holding its text, where it left no trace before. Its trigger's `aria_describedby` (or `aria_labelledby`), which `ui.check` requires to name the hint's id, now has a target in the static HTML. Other popovers, dialogs and sheets are still not written. The page's mount replaces the paint, so the id is never in the page twice.
2. What they see. A page with a hint has one more element in its first paint, which no style shows (`hidden`). A server-rendered snapshot of such a page changes by that span.
3. What to do. Nothing in source. Regenerate a stored first-paint snapshot, or a golden file, of a page that has a hint.

## Behaviour change

A first paint holds each hint's text in a `hidden` span.

Not loud: ☑️ the paint is a string; a test that compares it to a stored copy fails and shows the span.
