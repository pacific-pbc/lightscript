---
kind: break
fix: none
pr: 39554
---

# Beside your own `setModifiedNs` that takes a `FileHandle`, `f.setModifiedNs(ns)` is an error that names both

1. What changed. A `FileHandle` has a built-in `setModifiedNs(ns)`,
   which sets the held file's modified time to the nanosecond
   (docs/file-handle.md, "Times"). A program's own function
   `setModifiedNs` whose first parameter takes a `FileHandle` was reached
   by `f.setModifiedNs(...)` before. Now that call is the error every
   newer built-in method gives beside such a function: lsc never switches
   a call from your function to a built-in method unannounced.
2. What they see.

   ```
   main.lsc:7:13: error: `held.setModifiedNs(...)` is `FileHandle`'s built-in method `setModifiedNs`, not your function `setModifiedNs`, which takes this receiver too
     help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `setModifiedNs(held, ...)`; `lsc migrate` does not rewrite it
     help: or, to call `FileHandle`'s method `setModifiedNs` here, rename your function (`lsc doc names`, "Methods and your own functions")
   ```

3. What to write. To call your function, write the plain call,
   `setModifiedNs(f, ns)`. To call the built-in method, rename your
   function. Neither `lsc fix` nor `lsc migrate` writes either: which one
   a call means is not known.
4. A call that compiled before and called your function is now this
   error, and only beside such a function of yours. A call of any other
   `FileHandle` method is unchanged.
