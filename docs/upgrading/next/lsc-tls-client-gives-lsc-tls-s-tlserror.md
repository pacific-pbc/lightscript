---
kind: break
fix: none
pr: 8113
---

# `lsc/tls_client` gives lsc/tls's `TlsError`: `tls_client.TlsError` is now `tls.TlsError`

From a code-quality sweep, unit 5.

1. What changed. lsc/tls_client kept byte-for-byte copies of lsc/tls's
   `TlsError` and its host check, so a program saw two error types with
   the same fields: lsc/tls's, from `tls.parseRoots` and
   `tls.serverKey`, and lsc/tls_client's, from `tls_client.connect` and
   `https.fetch`. The copies are gone. Wherever lsc/tls_client and
   lsc/https gave `tls_client.TlsError` (as `tls_client.connect`,
   `https.fetch` and `https.connect` do), they now give `tls.TlsError`,
   with the same `alert` and `message` as before. Nothing else changes
   type: a failure that was another error stays so, as a TLS record
   failure after the handshake is still an `IoError`
   (`InvalidDataError`), and the key schedule and X25519 keep their own
   errors. lsc/tls
   now also exports `normalizeHost`, `safeText` (how its messages quote
   a name) and its five certificate alerts
   (`alertBadCertificate`, `alertUnsupportedCertificate`,
   `alertCertificateExpired`, `alertUnknownCa` and
   `alertInternalError`).
2. What they see. Code that names `tls_client.TlsError`, in a type, an
   `is` test or a call, stops with:

   ```
   error: module `lsc/tls_client` has no item `TlsError`: check the name, or import another module
     help: `TlsError` is in `lsc/tls` now: `import lsc/tls` and write `tls.TlsError`
   ```

   `import lsc/tls_client.{TlsError}` gets the same error, and its help
   says to write `import lsc/tls.{TlsError}`.
3. Who it hits. Code that handles a TLS or https failure by its type.
   In LightScript (Nov 14): 9 files in 7 tools under tools/, 3 in the
   frozen downstream corpus, lib/https and its tests, and the TLS tests and
   docs; the same PR changes them all. Outside it, a downstream
   project's main (Nov 14) names `tls_client.TlsError` in three files,
   `agent/runner/s3.lsc`, `certs/core/http.lsc` and
   `front/loop/clients/clients.lsc`, which make the edit in item 4 when
   it takes this release. Two other downstream projects name neither type.
4. What to do. Write `tls.TlsError` for `tls_client.TlsError`, and add
   `import lsc/tls` where the file does not have it. Drop
   `import lsc/tls_client` from a file that used it only for the error.
   A union that named both, as `tls.TlsError | tls_client.TlsError`,
   keeps one `tls.TlsError`. A package that takes lsc/tls_client as a
   dependency (`Dep(name: "tls_client", ...)`) and names the error adds
   `Dep(name: "tls", ...)`. `lsc fix` does not rewrite it: its renames
   change a name within one module, not the module an item is in.
