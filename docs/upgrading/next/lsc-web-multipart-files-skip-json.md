---
kind: behaviour
fix: none
pr: 26397
---

# lsc/web: a multipart form's files reach a route's struct without JSON; `@check` on a file field is an error

1. What changed. `web.decodeRoute` reads a route struct from a multipart
   form with a placeholder in each `web.MultipartFile` field, then puts
   the files in, so a file's bytes are never written as base64. Peak
   memory at the default limits fell from about 150 MB to about 31 MB.
   `web.readMultipart` walks the body by offsets and copies each part
   once.
2. What they see. A `@check` on a `web.MultipartFile` field of a route
   struct that `web.decodeRoute` reads is a compile error at the call.
   A route struct's `fn new` or struct-level `@check` sees each file
   field's placeholder (an empty file, `null` or `[]`) for a multipart
   form, not the file.
3. Who it hits. No struct in this repository: file fields came in
   just before this change.
4. What to do. Check a file in the route's handler.

## Behaviour change

For a multipart form, a route struct's `fn new` and struct-level `@check`
see an empty placeholder in each file field rather than the file.

Not loud: ☑️ what a `fn new` or struct `@check` sees is a run-time value,
which no compile error can see; the one rule that would only ever see
the placeholder, a `@check` on a file field, is a compile error
(tests/help/route-file-check.lsc).
