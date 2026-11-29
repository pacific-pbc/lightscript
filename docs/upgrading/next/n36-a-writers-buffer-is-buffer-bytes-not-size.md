---
n: 36
kind: break
fix: lsc fix
pr: lsc/naming
---

# A Writer's buffer is `buffer_bytes:`, not `size:`

1. What changed. `s.writer(size: n)` (N11) names its label for what it
   counts and in what unit, as `max_bytes:` does:
   `s.writer(buffer_bytes: n)`, from 0 to 16777216 (16 MiB). The value
   and what it does are the same. The camelCase spelling,
   `bufferBytes:`, comes with every other label's when the roadmap's
   label rename lands.
2. What they see, on native, on node and from lsc2:

   ```
   error: `writer` takes `buffer_bytes:` now, not `size:`
     help: `lsc fix` rewrites it
   ```

3. Who it hits. A program written against N11. None of the nine
   consumers calls `writer(` (scanned Nov 5).
4. What to do. Run `lsc fix`, which renames the label and keeps its
   value (rule `writer-buffer-bytes`, a fix).
