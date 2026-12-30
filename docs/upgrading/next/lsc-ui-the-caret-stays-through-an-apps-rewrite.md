---
kind: behaviour
fix: none
pr: 41077
---

# lsc/ui: the caret stays where the user had it when the app rewrites a field's text

From the caret design's write half (Q6).

1. What changed. When a render writes a focused text field's `value:`
   and no edit of the field waits for the app, the caret goes:
   1. where it was, when the new text has the same length as the old
      (an app that upper-cases what is typed);
   2. otherwise, through the rewrite as one edit: before the changed
      part it stays, after it it keeps its distance from the end, and
      inside it goes to the changed part's end.
   It went to the start of the changed part. This applies on a page whose
   code reaches `on_input:` or `selection:`, which carries the caret
   runtime; on any other page the caret goes where it went.
2. What they see. Typing in the middle of a field whose app upper-cases
   or reformats the text keeps the caret after what was typed, where it
   jumped back before.
3. Who it hits. An app that relied on the caret landing at the start of
   its change.
4. What to do. To put the caret somewhere else, pass `selection:`.

## Behaviour change

When a render rewrites a focused text field's text, on a page that carries
the caret runtime, a rewrite that keeps the length keeps the caret's
offset, and any other carries the caret through it as one edit; before,
the caret went to the start of the changed part.

Not loud: ☑️ the caret design's Q6 call (its tentative gavel row,
Option 5): where the caret lands is a run-time answer to where the user
typed, which no compile error can see.
