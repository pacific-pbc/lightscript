---
kind: break
fix: none
pr: 30026
---

# A flag read by a literal name that nothing in the program declares, or with the wrong getter for its declaration, is an error

1. **What changed.** `read.getBool("dry")` and the other lsc/flags getters
   (`getInt`, `getString`, `getList`, `optBool`, `optInt`, `optString`)
   now need a declaration somewhere in the program: a `boolFlag`,
   `modeFlag`, `intFlag`, `stringFlag`, `listFlag`, `arg`, `optionalArg` or
   `restArgs` call with the same literal name and a kind that getter reads.
   Without one, the read is an error at `lsc check`. Before, a read like
   that failed only at run time, and a program that wrote
   `read.getBool("dry") catch false` turned a renamed flag into a quiet
   `false`. lsc/flags marks its functions with the new `@declares` and
   `@reads` annotations (the flags declared names
   design; docs/l8-flags.md,
   "Reading values").
2. **What they see.** For a name nothing declares, ``error: `getBool("verbos")`
   reads a bool, but nothing in this program declares `verbos`; did you mean
   `verbose`? (a misread fails at run time, or reads as the fallback a `catch`
   gives)``, or, with no near name, ``; declare it with `boolFlag("verbos",
   ...)` or `modeFlag("verbos", ...)` ``. For a name declared with another
   kind, ``error: `getBool("limit")` reads a bool, but `limit` is declared
   as an int: read it with `getInt("limit")` or `optInt("limit")` ``, with
   a `note:` line under it that gives the declaration's file, line and
   column.
3. **Who it hits.** A program with a misspelled or renamed flag read, and
   a test that misreads on purpose to check the run-time error. On the four
   mains at the change, it hit no program; lsc/flags' own tests were the
   only misreads, and they read through a function now.
4. **What to do.** Read the declared name with its getter, or declare the
   flag. A test that wants the run-time error passes the name through a
   function or a variable: the check reads only a string literal. A
   program that declares its flags through a helper, with a name that
   isn't a literal, is not checked for that kind (the flags design,
   which lists the tools where that is so today).

Loud: tests/errors/flags-read-undeclared.lsc
