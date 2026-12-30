---
kind: behaviour
fix: none
pr: 39084
---

# lsc/page: an edit in a component whose value the app controls keeps its caret and the browser's undo

1. What changed. When a component's text field takes an edit (typing, a
   paste) and the component sends the app events about it, `page.next`
   now counts the app's model as having the edit only once the app takes
   the last of them. Before, it counted it as soon as the component's `update`
   ran. The component's own redraw then still showed the app's old value
   (its props), the membrane wrote that over the user's edit, and the
   app's render wrote the new one back: the text came out right, but the
   caret moved to where the two values first differed and the browser's
   undo lost the edit.
2. What they see. A paste into such a field leaves the caret after the
   pasted text, and Ctrl+Z undoes it, as in a field in the app's own view.
   A component that keeps the value itself, or sends the app nothing,
   behaves as before. An app that refuses the edit (renders its old value
   again) still puts its value back.
3. What to do. Nothing.

## Behaviour change

An edit in a component's text field whose value the app controls, and
which the component reports to the app, keeps its caret and the
browser's undo: `page.next` no longer lets the component's redraw write
the app's old value over it before the app has taken the event.

Not loud: ☑️ where the caret lands and what Ctrl+Z undoes are run-time
events in the browser that no compile error can reach; the change is a
fix that makes a component's field behave as one in the app's own view.
