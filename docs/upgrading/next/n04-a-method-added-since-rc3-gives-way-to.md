---
n: 4
kind: break
fix: lsc migrate
pr: 
---

# A built-in method always wins over your function

1. What changed. N5 to N13 add methods to built-in types: String's
   `lines`, `fields`, `cut`, `stripPrefix`, `stripSuffix` and
   `codePoints`; an integer's `pow`, `remEuclid`, `clamp`, `countOnes`,
   `leadingZeros`, `trailingZeros` and character classes (`isLetter`,
   `isDigit`, `isAsciiDigit` and the rest); List's `fold`, `sum`, `min`,
   `max`, `sortedBy`, `reversed`, `take`, `drop`, `enumerate` and `zip`;
   Map's `getOr`; Bytes' `base64`, `base64Url` and `pushUtf8`; a
   Stream's `writer`; a task's `cancel` (N3); and `lsc/time`'s new
   methods, `Timestamp`'s `date`, `hour`, `minute`, `second`, `compare`
   and `strftime` and each of `Date`'s (N12). Main's Nov 4 draft of this
   release let each of them give way to a program's own function of its
   name that takes the receiver, so
   `x.clamp(0, 9)` beside `fn clamp(x: int, lo: int, hi: int)` called
   yours. That rule is gone. A later decision makes every built-in method
   win, these included (docs/upgrading/next/builtin-methods-win.md; docs/reference.md, "Methods and your own
   functions").
2. What they see. A method call that reached your function with the
   release, as `x.clamp(0, 9)` above, is now a compile error that names
   both, in every module, for a function imported by name
   (`import util.{clamp}`) and for a module's own; docs/upgrading/next/builtin-methods-win.md shows it. lsc
   will not switch such a call to the built-in without a word.
   lsc-89a37e35's `lsc migrate` writes the plain call, `clamp(x, 0, 9)`,
   which calls yours as the release did; a changing call gets `mut`, as
   `pushUtf8(mut b, s)` (its rule `builtin-methods-win`; `lsc fix` leaves
   the call and says to run `lsc migrate`). So too for `lsc/time`: beside
   a function of yours named `hour` that takes a `time.Timestamp`,
   `t.hour()` is an error, and lsc-89a37e35's `lsc migrate` writes
   `hour(t)` (N12). A function of the name that does not take the
   receiver leaves the built-in method, with no error. One old
   spelling is left for you: `xs.sortWith(f)` beside your own
   `sortedWith` that takes the List stays an error whose help says to
   rename that function first, and `lsc fix` leaves it (N21).
3. Who it hits. Every consumer has functions of these names: project F's
   `drop`, `take`, `fold`, `isDigit`, `isLetter`, `lines`, `fields` and
   `cut`; project P's `drop`, `isDigit`, `isLower`, `lines` and
   `stripSuffix`; project Q's `take` and six `fields`; project N's `fields`;
   project Z's `fold`; project E's `reversed` (N5, N6). The scans
   found each called plainly, so none gets the error (docs/upgrading/next/builtin-names-migration-proof.md).
4. What to do. Run `lsc migrate --from <your lsc>`, or `lsc migrate`
   where the project has a `lightscript.migrated`. To call the built-in method where a
   function of yours takes the receiver, rename yours.
