---
kind: behaviour
fix: none
pr: 8260
---

# The pieces of `split`, `lines`, `fields` and `graphemes`, and large pieces or pieces of pieces from `trim` and `slice`, share their text, so a kept piece keeps the whole text in memory; `s.compact()` copies one out

From the design for substrings that share their source's buffer,
steps 2 and 3.

1. What changed. `s.split(sep)`, `s.split(sep, limit: n)`, `s.lines()`,
   `s.fields()` and `s.graphemes()` no longer copy each piece into a
   block of its own (`s.chars()` still gives each character a block or a
   static one-byte text, as before): each piece counts `s`'s block and reads
   its bytes there; an empty piece is the empty text, which keeps no
   block, and a piece whose place in its block is past 2147483647 bytes,
   as only a text grown past 2 GB by appends can have, is a copy. A piece
   of a piece shares the same block. The texts are the same; only memory
   and speed change. A `Bytes` split still copies, but `s.bytes()` of a
   piece shares the block whatever its offset: a `Bytes` carries the offset
   too. So `now b.wipe()` of `s.slice(..).bytes()`
   now zeroes those bytes of `s`, where it zeroed a copy before (while `s`
   or another piece holds the block, exactly the piece's own bytes; as the
   block's sole holder, from the piece's start to the capacity; a piece that
   starts at `s`'s start zeroes all of the block, as `s.bytes()` does), and the
   `Bytes` of a piece of a literal is static, so its wipe gives
   `InvalidError` where it gave `null`. `trim`, `trimStart`, `trimEnd`,
   `slice`, `stripPrefix`,
   `stripSuffix`, `cut`, `takeBytes`, `takeChars`, `sliceChars` and
   `lastChar` share too when the piece is at least a sixteenth of the
   buffer's capacity, and when the text itself is a piece past its
   block's first byte and under a sixteenth of its buffer's used bytes,
   as a short line of a long split text is; else they copy as before,
   and an empty result is the empty text, which keeps no block. The node
   target's strings, V8's, may already share this way.
2. What they see. Splitting is faster and allocates one list instead of
   a block per non-empty piece: read_split's split of a 10 MiB text into 86,752
   lines no longer copies the 10 MiB. A program that keeps a few pieces
   and drops the text keeps the whole text in memory, and `mem.taken()`
   and a `--memory` budget count it: ten lines kept of a 1 GB file hold
   the 1 GB, and so do ten trimmed lines, `line.trim()`, kept of it.
3. Who it hits. A long-running program that keeps small pieces of large
   inputs: a cache of one field per line of a large file, or a key taken
   from each of many large documents.
4. What to do. Copy what you keep with `s.compact()` (its own entry,
   docs/upgrading/next/string-compact.md), which
   gives `s` as a text alone in its block on native (a copy of a piece; a
   text that already is costs nothing and is `s` itself; the empty text
   keeps no block):
   `now names.push((line.split(",").get(0) ?: "").compact())`. On node it is
   the text itself. Go's substrings work the same way (`strings.Clone`).

## Behaviour change

The pieces of `split`, `lines`, `fields` and `graphemes` share
their text's memory instead of copying it (the substring design, steps 2
and 3), and so do `trim`, `slice` and the other piece methods for a piece
of at least a sixteenth of its buffer's capacity, or of a text that is
a piece past its block's first byte and under a sixteenth of its
buffer's used bytes, as a short line of a long split text is. A piece kept
after its text is dropped keeps the whole text alive, a kept trimmed line
its whole file, counted by `mem.taken()` and a `--memory` budget.
`s.compact()` copies a piece into a block of its own; a text that already
is alone in its block costs nothing.

Not loud: ☑️ the texts a program sees are the same, only how much memory
a kept piece holds changes, which no compile error can see
(the maintainers' decision, Nov 13, accepts this trade, Go's,
with `compact()` and this entry).
