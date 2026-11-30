---
n: 37
kind: break
fix: lsc migrate
pr: lsc/naming
---

# A negative integer literal `from:` in `indexOf` is an error

1. What changed. `s.indexOf(t, from: n)` (N5) still finds the first
   match at byte `n` or after it, so a negative `n` searches from 0, as
   Kotlin's, Java's and JavaScript's `indexOf` treat a negative start. A
   negative integer literal, as `from: -3`, is now a compile error, since
   it most often comes from Python, where `s.find(t, -3)` counts back
   from the end (in code points, where `from:` counts bytes). A computed
   `from:` is unchanged.
2. What they see, on native, on node and from lsc2:

   ```
   error: a String's `indexOf` counts `from:` from the start, so a negative `from:` searches from 0: write `from: 0`
     help: to search the last 3 bytes, write `from: s.length() - 3`; lsc-89a37e35's `lsc migrate` wrote `from: 0` in code written before this error, which searches as that call did
   ```

3. Who it hits. Nobody found: no program in lsc, its lib or the nine
   consumers passes `from:` (scanned Nov 5).
4. What to do. For code written before this error, run `lsc migrate`,
   which writes `from: 0`, the search the call made. `lsc fix` leaves
   it (rule `negative-from`, a migration), since for new code `from: 0`
   would be a guess. Where you meant to search only the end of the text,
   write `from: s.length() - 3` for its last 3 bytes instead; for its
   last 3 characters, count their bytes first, as Python counts code
   points.
