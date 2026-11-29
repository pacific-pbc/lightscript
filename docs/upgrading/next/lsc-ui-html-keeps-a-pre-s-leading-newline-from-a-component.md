---
kind: behaviour
fix: none
pr: 3459
---

# `ui.html` keeps a `<pre>`'s leading newline when a component's view or a kid comes first

From a review (lib/ui/html.lsc).

1. What changed. The HTML parser drops a newline just after `<pre>`, so
   `ui.html` writes a newline that starts a pre's content twice. It did
   so only for the pre's own text: when a component's view or a kid in a
   slot came first and started with a newline, the first paint lost it.
   Now `ui.html` writes what the pre holds first and doubles a newline
   that starts it, wherever it comes from; a layer the page draws itself
   (a dialog, a popover), which the paint leaves out, no longer hides a
   newline in the text after it either.
2. What they see. `ui.html(ui.pre([], [ui.component(c, [], [])]))`, where
   `c`'s view is the text `"\nx"`, writes `<pre>\n\nx</pre>` where it
   wrote `<pre>\nx</pre>`, and the page shows the newline.
3. Who it hits. Servers that paint a `<pre>` led by a component or a
   kid. A search of the consumers' checkouts found none outside this
   repository.
4. What to do. Nothing. A test that compares such a paint whole sees the
   new bytes.

## Behaviour change

`ui.html` of a `<pre>` whose first child is a component's view or a kid
starting with a newline writes the newline twice, so the first paint keeps
it (next release).

Not loud: ☑️ the change is in the HTML a server writes, which parses to
the tree the browser's own render draws; no compile error can reach it.
