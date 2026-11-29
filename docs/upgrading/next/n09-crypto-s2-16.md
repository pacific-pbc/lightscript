---
n: 9
kind: new
fix: none
pr: lsc/stdlib-crypto-more
---

# Crypto (S2-16)

1. What changed. `hash.sha256()` and `hash.sha512()` SHA-2 states with
   `update` and `finish`, `hmac.sha256`, `hmac.sha512`, `hmac.verify`,
   `hkdf.sha256`, `uuid.v7()`, `uuid.v4()`, `uuid.parse` and
   `uuid.format`, and `ed25519.generate()` (`lsc doc crypto`). The four
   namespaces are built-in names (docs/upgrading/next/builtin-names-reserved.md): a program's own top-level
   `hash`, `hmac`, `hkdf` or `uuid`, of any kind, and an import that
   binds one, is an error, and `lsc fix` renames it (`myHash`). A local
   or a parameter of the name still hides the namespace in its scope.
   `hash.sha256` takes one Bytes or none: `hash.sha256(key, message)` is
   refused with a pointer to `hmac.sha256(key, message)`.
2. What they see. A top-level item or an import of one of the four
   names is the error of docs/upgrading/next/builtin-names-reserved.md. An error's text names `ed25519.verify` where it
   named `lsc-builtin::ed25519::verify`. A test that compares that text
   needs the new name.
3. Who it hits. No consumer calls the namespaces. Project Q's
   and project E's `fn hash` and project F's `fn uuid` are renamed
   (docs/upgrading/next/builtin-names-reserved.md, point 4).
4. What to do. Run `lsc fix`.
