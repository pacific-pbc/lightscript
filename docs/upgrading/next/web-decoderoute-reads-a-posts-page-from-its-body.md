---
kind: new
fix: none
pr: 30954
---

# `web.decodeRoute` reads a POST's `limit` and `cursor` from its body; `web.decodeCursor` is public

From the web library's work: one of our APIs serves its lists as POSTs with
JSON bodies (`POST /v1/session/list {"limit":50}`), which `decodeRoute`
read no page from, so the app paged by hand with a private copy of the
`c1.` decoder.

1. What changed.
   1. For a route whose method is not GET and whose request struct has
      `page: web.PageAsk` (or `| null`), `web.decodeRoute` reads `limit`
      and `cursor` from the body: a JSON object's members (`limit` a whole
      number, `cursor` text, `null` absent) or a form's fields, checked as
      `web.pageAsk` checks the query's (`invalid_limit`, `invalid_cursor`,
      `max_limit`). Where the body has neither, the query is read as
      before. A GET reads the query exactly as before.
   2. `limit` and `cursor` are then the page's names on such a route: a
      body or form field of either name is never the struct's, so a struct
      field whose JSON name is either is now a build error, unless the path
      or a `@cookie` fills it. Each name is read
      on its own: the body's value where the body has one, else the query's.
   3. `web.decodeCursor(cursor) -> str | http.Problem` is the inverse of
      `web.nextCursor`: the position, or a 400 `invalid_cursor` for text
      that is not `c1.` and unpadded base64url of a non-empty UTF-8
      position. It has no size bound of its own, as `pageAsk` has none.
2. What they see. A POST paging route that got a `limit` or `cursor` in
   its body used to ignore it (the first page, the default limit); it now
   pages by them, and a bad one is a 400.
3. Who it hits. A POST paging route whose struct has a body field with the
   JSON name `limit` or `cursor` no longer builds (a path or `@cookie` field
   of that name still builds). The error names the field
   and the route. A search of LightScript and its downstream projects finds
   none. Give the field another JSON name with `@wire("<other>")`.
4. What to do. Nothing for a GET. For a POST list, drop the hand-written
   paging and read `page.limit` and `page.position`.

## Behaviour change

`web.decodeRoute` reads a non-GET paging route's `limit` and `cursor`
from the body (next release). A POST paging route whose body carried
`limit` or `cursor` used to get the first page and the default limit; it
now pages by them. A struct field read from the body whose JSON name is
either no longer builds; a path or `@cookie` field of that name still does.

Loud: `tests/help/route-body-page-limit.lsc` (and
`tests/help/route-body-page-cursor.lsc`) hold the error the old struct now
gets. The body read itself is not loud: ☑️ it is a run-time read of a
request body, which no compile error can see.
