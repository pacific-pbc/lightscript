---
kind: behaviour
fix: none
pr: 39007
---

# dom.page: no text into a `<style>` or `<script>`, and no style value that loads a URL

1. What changed. In a classic page script (`x.script.lsc`), the membrane now refuses with a
   `SandboxError`:
   1. `dom.page.setText` on a `<style>` or `<script>` element, or on a text node in one, and
      `dom.page.append` into one. The browser runs that text, so a script could inject CSS
      into the page.
   2. A `dom.page.setStyle` value holding `url(`, `image(`, `image-set(`, `cross-fade(`,
      `element(`, `src(` or `paint(` in any case, or a backslash, which CSS reads as an
      escape. Such a value could make the page load a URL of the script's choosing.
2. What they see. A script that did either now ends with `ScriptError: SandboxError: ...`
   naming the rule, and the page works on without it.
3. Who it hits. A search of the repositories that build page scripts, on Dec 4, found none
   that calls `setText`, `setStyle` or `append` outside tests; the drafts script calls none of
   them.
4. What to do. Set a class or a data attribute (`write attr`), and keep URLs in the page's own
   stylesheet.

## Behaviour change

`dom.page.setText` and `dom.page.append` refuse a `<style>` or `<script>` element, and
`dom.page.setStyle` refuses a value that could load a URL (`url(` and the like, or a
backslash). Each is a `SandboxError` at run time.

Not loud: ☑️ both are values only the running page has, which no compile error can see; the
compiler's grants are unchanged.
