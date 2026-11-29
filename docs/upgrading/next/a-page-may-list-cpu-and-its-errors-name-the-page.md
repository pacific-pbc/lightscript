---
kind: new
fix: none
pr: 2487
---

# A page may list `cpu`, and a page's errors name the page

From `lsc/frontend-page-fu` (the follow-ups of M6 U1).

1. What changed. A `--target dom` page may list `cpu`: `cpu.noYield:` is
   a plain block on every JS target, which has no safe points to skip,
   as it already was for `--target node` and `--target js`. A runtime
   error that stops a page's scheduler now says "runtime error on the dom
   target", not "on the node target", and a `main` that does not wait
   starts the same line with `lsc: `, as every other. A page's refusal
   of `keychain`, `camera` or `gpu` sends the code to a `.native.lsc`
   file, and of `arch` or `irq` to `--target aarch64-none`, since node
   has none of them either. The refusal of `dom` on another target, from
   `lsc check`, `build`, `run` or `test`, names the file to rename,
   `main.dom.lsc` for `main.lsc`, rather than `<name>.dom.lsc`; `lsc fix`,
   `migrate`, `catalog --dump` and `schema` still say `<name>.dom.lsc`.
   The help for `x <= f(...)` in a head counts a function `f` that lists
   `keychain` or `storage` as one that can wait, as it does one that
   lists `fs`.
   A JS library's `caps` refuses `dom` and `storage` as a page's, and
   `keychain` as one that cannot cross an export yet, rather than as
   unknown.
2. What they see. These messages:

   ```
   error: target `native` has no `dom`, which `main` lists: name the file `main.dom.lsc`, or build with `--target dom`
   error: target `dom` has no `keychain`, which `main` lists: a page has none, and nor does node; put the code that needs `keychain` in a `.native.lsc` file, and build it for native
   ```

   and, on a page's console, `lsc: main: runtime error on the dom target: ...`.
3. What to do. Nothing: a page that built before builds the same, and a
   page that lists `cpu` now builds.

## Behaviour change

The text of four errors, of a page's runtime-error console line and of
`caps`'s refusal of `dom`, `storage` and `keychain`, and a page that
lists `cpu` builds where it was refused. Not loud: ☑️ no program that
built before builds differently or stops building: the changes are in
the text of errors and of a console line, which no compile error can
flag, and a page that lists `cpu` builds where it was refused.
