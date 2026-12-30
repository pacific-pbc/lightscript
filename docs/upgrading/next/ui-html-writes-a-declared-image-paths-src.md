---
kind: behaviour
fix: none
pr: 38685
---

# `ui.html` writes the `src` of an image at a path `Grants.images` declares

A server's page could not show a photo the app serves: `ui.html` wrote an
image at a declared path with no `src`, for the client to load once it
mounted, and a page that never mounts a client (a server's page alone)
showed nothing.

1. What changed.
   1. `ui.html` writes an `img`'s `src` when it is a same-origin path (one
      `/`, not `//`) that a pattern in `Grants.images` matches, as the
      check matches it, so the first paint shows the image before any
      script. A `data:image/` URL is written as before. A path only
      `Grants.reads` declares is still written with no `src`, and the
      client loads it through `fetch` once it mounts. An undeclared path,
      an `https:` URL and `//host/...` are refused as before.
   2. The membrane notes each declared image path the first paint loaded,
      or still loads, as the root mounts, and an image the app's view
      shows at one takes that path as its `src`, which the browser serves
      from the paint's load, with no second request. A path the paint
      could not show (a CSP without `'self'`, a 404), or whose image fails
      after, loads through `fetch` (`redirect: "error"`, shown from a
      `blob:` URL), as for any other path, and a failure there is a
      `broken` record.
2. What they see. `ui.html(ui.img(src: "/files/photos/c_42/p1.jpg", alt:
   "Bag"), grants)` with `images: ["/files/photos/*/*.jpg"]` gives
   `<img alt="Bag" src="/files/photos/c_42/p1.jpg">`; it gave
   `<img alt="Bag">`. The browser now requests the path while it parses
   the page, and follows a redirect from it.
3. Who it hits. A page that paints a declared image path and sends a CSP
   whose `img-src` has no `'self'`, as `img-src blob: data:`: the browser
   refuses the paint's image (a CSP violation, which a `report-to`
   reports) and the mounted page shows it through `fetch`, as before. A
   test that compared `ui.html`'s output for such an image.
4. What to do. A page that paints declared image paths sends a CSP whose
   `img-src` is `'self'`, with `blob:` and `data:` for the client's
   images, and no other host, so the browser refuses a redirect off the
   origin (CSP checks a redirect's origin, never its path). A granted
   image path answers directly, not with a redirect. lsc/ui writes no CSP:
   the page's server does. A page that keeps `img-src blob: data:` and
   wants no violation declares those paths in `reads` instead of
   `images`, and the client loads them as before.

## Behaviour change

`ui.html` writes the `src` of an image at a same-origin path that
`Grants.images` declares, where it wrote none (next release), and the
mounted page shows such an image from the paint's load. Under a CSP
whose `img-src` lacks `'self'` the browser refuses the paint's image and
the client loads it through `fetch`, as before.

Not loud: ☑️ the change is in the HTML a server's page sends and in what
the browser then loads, which no compile error can see; the tree, the
grants and every check are unchanged.
