---
kind: new
fix: none
pr: 40333
---

# A same-origin link may end in `#` and an id

For a data table's sort links, which go back to the table.

1. What's new. An `a`'s `href` that is a same-origin path, as
   `/t?q=x&sort=total#lsc-app-rows`, may end in `#` and one id.
   `data-lsc-links` is matched against the path and query alone, so a
   page that declares `/t?q=*&sort=*` takes the link. The fragment is
   written as it is, neither rooted nor scoped as a bare `#id` link is,
   since it may name an id on another page. So a link to an element on
   this page names its id as the page writes it: `ui.id("rows")` under
   root `app` is `lsc-app-rows`, and the link ends `#lsc-app-rows`;
   `#rows` would land on no element. An id in a component instance,
   `lsc-<root>-<mount>-<id>`, can't be named this way, since the view
   doesn't know its mount number. `ui.check`, `ui.html` and the page's
   membrane all take the link.
2. What's refused. A fragment that is not one id, by the rule a bare
   `#id` link takes (a letter, then up to 63 letters, digits, `_` or
   `-`): an empty one, a second `#`, a query inside the fragment, as
   `/t?q=x#rows?sort=total`, and the rest, with:

   ```
   a: href "/t?q=x#rows?sort=total" ends in a fragment that is no id: after the path and query, write `#` and an id, a letter then up to 63 letters, digits, _ or -
   ```

   A grant pattern still holds no `#`. A download link's whole `href`
   is still held to `data-lsc-saves`, so it takes no fragment, and a
   form's `action` and an image's `src` are held whole to their grants,
   as before.
3. What to do. Nothing: only links refused before change. A link that
   put its query after the `#` moves it before, and names the id as
   written: `/t?q=x&sort=total#lsc-app-rows` for `ui.id("rows")` under
   root `app`.
