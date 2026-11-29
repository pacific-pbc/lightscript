---
kind: behaviour
fix: none
pr: 26311
---

# lsc/web: `web.decodeRoute` reads a multipart form into plain and file fields

1. What changed.
   1. `web.decodeRoute<U>(routed)` reads a `multipart/form-data` body
      with `web.readMultipart` (default `MultipartLimits`): its plain
      fields fill the route struct's fields as a urlencoded form's do, and
      its files fill fields of type `web.MultipartFile`, `web.MultipartFile
      | null` or `List<web.MultipartFile>` by their JSON names
      (docs/l10-web.md, "Multipart forms", item 6).
   2. `web.BadRequest` has two fields with defaults: `status` (400, or a
      multipart refusal's 415 or 413) and `multipart` (the
      `web.MultipartRefused`, or null); `.problem()` gives the refusal's own
      problem when it has one.
   3. `web.MultipartRefused` has `field: str = ""`, the plain field a
      `.value` or `.repeated` refusal names, which its 400 problem carries
      as `field`.
2. What they see. Nothing fails to compile: the new fields have defaults.
3. Who it hits. A route whose app lets it take a multipart body
   (`app.anyBody`): it was refused with a 400 `malformed_form` and is now
   read.
4. What to do. Nothing; to take files, give the route's struct a
   `web.MultipartFile` field and raise the server's
   `RequestLimits.body_bytes`.

## Behaviour change

A `multipart/form-data` body sent to a route whose app lets it take one
(`app.anyBody`) is read by `web.decodeRoute` rather than refused with 400
`malformed_form`; a body `readMultipart` refuses as a whole answers with
its own status (415, 413 or 400 `malformed_multipart`) through
`BadRequest.problem()`.

Not loud: ☑️ it is a run-time answer to a request's body, which no compile
error can see.
