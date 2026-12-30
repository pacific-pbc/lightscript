---
kind: behaviour
fix: none
pr: 40639
---

# Typed JSON codec bodies are named by their type, as `typedDecodeH0123456789abcdef`

1. What changed. The bodies lsc writes under a program's typed JSON
   entries (each type's decoder, encoders, host readers and `@check`
   calls, and the `TypedJson` aliases they name) used to be numbered by
   the order the program met their types, as `typedDecode3`. The same
   type's body took another number in another program, and one name could
   hold two texts in two programs. Now each is named by a hash of its
   type (a `@check` call by a hash of its function's linked name), `H`
   and 16 hex digits, as `typedDecodeH0123456789abcdef`, the
   same name and text in every program that holds the type, and the
   bodies are written in the order of their names. A sure type's thin
   encoder, which a route's request calls, is `typedEncodeThinH…`, apart
   from its full body, `typedEncodeH…`. The entries keep their names
   (`typedDecodeTextMe3b0c442n0`). Should two types' hashes give one
   name, the program is named by count, as before, and a build with
   `LSC_BUILD_CACHE_LOG=1` says `codec names: by count`.
2. What they see. `lsc expand` prints the new names
   (`type TypedJsonH0123456789abcdef = Release` where it printed
   `type TypedJson0 = Release`). `--symbols` and other symbol listings
   show them too, and a stripped binary's codec functions can come in
   another order. What a program does, and every message it prints, stay
   the same.
3. Who it hits. Scripts or tests that match codec body names in
   `lsc expand` output or in a symbol listing. In this repo,
   tests/json_typed/codecs/*.txt and tests/compiler_lsc_codecs.rs changed
   in the same PR.
4. What to do. Match the new names, or set `LSC_CODEC_NAMES=count`, the
   kill switch for one release, which names them by count as before in
   what `lsc check`, `lsc build`, `lsc expand` and `lsc fix` link.
   `LSC_CODEC_PER_MODULE=off` names them by count too.

## Behaviour change

`lsc expand` and symbol listings name typed JSON codec bodies and aliases
by a hash of their type (as `typedDecodeH0123456789abcdef`), where they
numbered them by the order the program met their types (next release).
`LSC_CODEC_NAMES=count` gives the old names in builds and in `lsc expand`.

Not loud: ☑️ only generated names in tool output and symbols change;
source that compiled still compiles and runs the same, so no compile
error can point at it.
