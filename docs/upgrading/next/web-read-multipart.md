---
kind: new
fix: none
pr: 26109
---

# A multipart form reader in lsc/web

1. What changed. New in lsc/web:
   `web.readMultipart(content_type, body, limits)` reads a
   `multipart/form-data` body, as a browser's form with a file input
   sends it, into its plain fields and its files, or gives a
   `web.MultipartRefused` whose `.problem()` is the RFC 9457 answer: 415
   `unsupported_media_type`, 413 `content_too_large` or 400
   `malformed_multipart` with a `reason`. Its limits are one struct,
   `web.MultipartLimits` (the body, the part count, each part's headers
   and each plain field's value), with defaults from a UI library's
   photo upload. `web.multipartBoundary` and `web.formDisposition` read
   the two headers it needs (docs/l10-web.md, "Multipart forms").
2. What they see. Nothing that compiled changes.
3. Who it hits. No one: the names are new, and lsc/web's names are
   reached through `web.`.
4. What to do. Nothing. An app that read multipart bodies with its own
   code, as a UI library's photo form does, can call this instead, and
   raises its server's `RequestLimits.body_bytes` to at least the
   limits' `body_bytes`.
