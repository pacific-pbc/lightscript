---
kind: behaviour
fix: none
pr: 33971
---

# Several `--target dom` islands on one page keep apart, and history is one island's

1. What changed. A server's page may load several page modules, each
   from its own `<script type="module">` with its own `data-lsc-root`
   (compiler/lsc2/carried/jsgen-runtime-dom.js, header item 5). At
   `main`, each reads the page's other such scripts, and does not start
   (its script marked `data-lsc-host="failed"`, one console line) when:
   1. its root is another island's, holds one or is inside one;
   2. its script and another island's both carry `data-lsc-title`,
      `data-lsc-html` or `data-lsc-history`, the page-wide grants: each
      of the two refuses;
   3. its `data-lsc-history` holds a value.

   On a page with several islands, only the one whose script carries
   `data-lsc-history` pushes or replaces the URL and hears Back and
   Forward. The islands count the modal scroll lock together, so the last
   to close its modal puts back the `overflow` the first found, and a
   page shortcut (a binding on a view's top element, with focus on the
   body) fires in no island while another island has a layer open. With
   focus on the body, Escape closes the top layer of the island whose
   newest layer opened last; before, a modal in another island stopped
   both.
2. What they see. A page with two islands whose roots nest, for example:

   ```
   lsc: this island's root holds the root of another island's script, https://app.example/b.mjs: two islands' roots sit apart, neither inside the other
   ```

   An island without `data-lsc-history` beside another island gets a
   `sandbox` IoError from `dom.links.push` and `dom.links.replace`:
   "this page has several islands, and history is the one's whose script
   has data-lsc-history".
3. Who it hits. A page that loads two page modules at once: none in this
   repository or in a downstream UI library, whose galleries load one
   each. A page with one module is unchanged.
4. What to do. Give each island a root of its own, beside the others'.
   Grant the title, `<html>`'s attributes and history to one island each,
   with `data-lsc-history` (no value) on the script of the island that
   owns the URL.

## Behaviour change

A page that loads several `--target dom` modules: an island whose root
nests with or is another island's, or whose script shares a
`data-lsc-title`, `data-lsc-html` or `data-lsc-history` grant with
another island's, no longer starts; beside another island, only the one
whose script carries `data-lsc-history` moves the URL or hears Back and
Forward (next release). Pages with one module are unchanged.

Not loud: ☑️ the islands meet only on the page the server writes, which
no compile error can see; each refusal is a console line and a script
marked `failed` at load.
