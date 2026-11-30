---
n: 5
kind: new
fix: none
pr: lsc/stdlib-strings-more
---

# Strings (S2-07)

1. What changed. `s.lines()`, `s.fields()`, `s.cut(sep)`,
   `s.stripPrefix(p)`, `s.stripSuffix(p)`, `s.slice(from)`,
   `s.indexOf(t, from: n)`, `s.split(sep, limit: n)`, `s.codePoints()`,
   and an integer's character classes, as `c.isLetter()` and
   `b.isAsciiDigit()` (`lsc doc strings`).
2. What they see. A test that compares lsc's own error text needs the new
   lines; no program that compiled stops compiling, and none changes what
   it does:
   1. `s.slice(from)` compiles, where it was "`slice` takes 2 arguments,
      found 1". `s.indexOf(t, 3)` and `s.split(sep, 2)` say to write the
      label, `from:` or `limit:`, where they said "takes 1 arguments,
      found 2".
   2. The `help:` line that lists a String's or an integer's methods
      under "unknown method" lists the new ones too, and `for c in s`
      on a String names `for c in s.codePoints():` in its help.
3. Who it hits. Beside a function of yours named `lines`, `fields`,
   `cut`, `stripPrefix`, `stripSuffix`, `codePoints` or a class name, as
   `isDigit`, that takes the receiver, `s.lines()` or `c.isDigit()` is an
   error where it is in scope, in any module, and lsc-89a37e35's
   `lsc migrate` writes `lines(s)` (N4). The scans found such functions in
   every consumer: project Q's six `fn fields`, project F's `isDigit`,
   `isLetter`, `lines`, `fields` and `cut`, project P's `isDigit`,
   `isLower`, `lines` and `stripSuffix`, project N's `fields`, and lsc's own
   lib/flags, lib/url and tools. Each is called plainly, as
   `isDigit(c)`, and none with method syntax, so each builds as before.
4. What to do. Nothing; a test of lsc's error text takes the new lines.
