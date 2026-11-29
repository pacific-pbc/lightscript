---
n: 47
kind: new
fix: none
pr: 691
---

# Compression: `lsc/gzip`, and three compiler changes with it

On main, in the gzip batch. Nothing that compiled stops compiling, and no program does
anything different.

1. What changed.
   1. A new package, `lsc/gzip` (`lsc doc gzip`, docs/lib-gzip.md):
      `gzip.gzip(b, level)` and `gzip.gunzip(b, max_bytes)`, raw
      `deflate`/`inflate`, the zlib format's `zlib`/`unzlib`, `crc32`
      and `adler32`, the same bytes on native and node. It declares no
      capabilities. Reading always takes a cap on its output.
   2. `lsc build --target node` writes an integer conversion such as
      `int(i)` of a 32-bit `i` as a number where it fits, and the index
      of `b.get(i)` as it is, where it wrote a new bigint for each. The
      program does the same; its byte loops run faster.
   3. A label on a call that takes none, as `gzip.gzip(b, level: 9)` or
      `area(3, height: 4)` for your own `fn area(width, height)`, is the
      same error as before, now with a help line: "`gzip.gzip` takes its
      arguments in order, with no labels: drop `level:`". Where the call
      is a type's literal with a field left unlabeled, as
      `Point(1, y: 2)` or `json.JsonError(0, message: m, path: p)`, the
      help asks for the missing label instead: "`Point` is a type, so
      label every argument with its field's name, as `y:` is".
   4. A native build copies a list literal of 16 or more integer
      constants, such as a lookup table, from a constant in the
      executable, where it stored each element in turn. The list is the
      same; a function that makes one is faster to call (lsc/gzip's
      256-entry CRC-32 table: about 20 µs a call before, well under 1 µs
      now), since its stack bound no longer grows with the literal.
2. What they see. Nothing, unless they pin generated output: the
   JavaScript of `lsc build --target node` (point 1.2) and `lsc ir`
   output for long integer literals (point 1.4) change.
3. Who it hits. One downstream app carries its own DEFLATE code
   (591 lines); it keeps working. lsc/gzip's bytes
   are not always that encoder's, so a hash pinned over gzip output
   changes when the asset is made again with it: in that app's
   messages asset manifest, five of the ten `gzip_sha256` values change
   and `thread.mjs` grows by one byte. Data gzipped before reads back
   the same.
4. What to do. Nothing is needed. A project that carries its own
   DEFLATE code can drop it for `import lsc/gzip`, with `ParseError` and
   `IoError` in place of its own error type, and make any pinned gzip
   output again.
