---
kind: break
fix: none
pr: 30594
---

# Beside your own `info`, `flock` or `unflock` that takes a `FileHandle`, `f.info()`, `f.flock()` and `f.unflock()` are an error that names both

1. What changed. A `FileHandle`'s `info`, `flock` and `unflock` are
   newer than lsc's last Rust release. A program's own function of one
   of those names whose first parameter takes a `FileHandle` was reached
   by `f.info()`, `f.flock(...)` or `f.unflock()` there. Since those
   methods came in, the built-in method has won over it with no word.
   Now the call is the error every newer built-in method gives beside
   such a function (a follow-up): lsc never switches a call from
   your function to a built-in method unannounced.
2. What they see.

   ```
   main.lsc:7:15: error: `opened.flock()` is `FileHandle`'s built-in method `flock`, not your function `flock`, which takes this receiver too
     help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `flock(opened)`; `lsc migrate` does not rewrite it
   ```

3. What to write. To call your function, write the plain call,
   `flock(f)`. To call the built-in method, rename your function.
   Neither `lsc fix` nor `lsc migrate` writes either: which one a call
   means is not known.
4. A call that compiled before and called the built-in method is now
   this error, and only beside such a function of yours. A call of any
   other `FileHandle` method is unchanged by this entry; `setModifiedNs`,
   newer still, is the same error beside your own `setModifiedNs`
   (docs/upgrading/next/a-file-handles-set-modified-ns-beside-your-own-function.md).
