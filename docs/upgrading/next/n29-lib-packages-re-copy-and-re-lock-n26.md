---
n: 29
kind: break
fix: none
pr: lsc/shims-libs
---

# lib packages: re-copy and re-lock (N26 to N28)

1. What changed. `lib/base64` is gone (N26). `lib/json` (N27),
   `lib/sha256` (N28), and `lib/http`, `lib/jsonpath` and
   `lib/catalog_server` (N26) changed, so their tree hashes did. Here
   every lock that recorded one was written again: lib/http,
   lib/jsonpath, lib/catalog_server, lib/websocket, lib/crdt, lib/ot,
   lib/tls and their tests, lib/json's and lib/sha256's tests,
   lib/url/tests, compiler/lsc2, compiler/codegen, compiler/macho and
   tests/catalog/diagnostics-api. `lsc pkg lock --check` passes on
   every package here that has a lock.
2. What they see. A vendored copy of one of these packages with a lock
   written against an earlier copy: `lsc pkg lock --check` names the
   package whose hash moved. A vendored `lib/base64`, or a copy of
   `lib/http`, `lib/jsonpath` or `lib/catalog_server` that still
   depends on one, is N26's error.
3. Who it hits. Project C (`lib/json`, `lib/sha256`, `lib/http`,
   `lib/catalog_server`, `lib/base64`) and project E (`lib/json`,
   `lib/jsonpath`, `lib/base64`).
4. What to do. Copy the packages again from the release in one change,
   as each `VENDORED.md` says, without `lib/base64`; update the list in
   `VENDORED.md` (and project C's `VENDORED.tree`); and run `lsc pkg lock`
   in each package that records them.
