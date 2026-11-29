---
n: 14
kind: new
fix: none
pr: lsc/stdlib-dev-ux
---

# Diagnostics and tools (S2-19)

1. What changed. `lsc check --lib <source>` checks a library, whose
   `main` is optional; `lsc doc <name>.<member>` prints one symbol's doc,
   as `lsc doc List.join`, `lsc doc fs.readTextStrict` or `lsc doc json.parse`,
   and `lsc doc path` lists a package's items (`lsc doc commands`).
2. What they see. An unknown name, method, field, type, label,
   capability, operation or module item gets a `help:` line that names
   the one it most likely means, as
   ``did you mean `length`?``, before the menu it had. A misspelt label
   of a number's `text`, of `proc.output` or of a Reader, as `radx:`,
   `timout_ms:` or `max_byte:`, is now named in the error line itself,
   "unexpected argument label `radx`: write `radix:`", as the other
   names for those labels already were. "no `fn main()` found" gains a
   help line: `lsc check` and `lsc run` name `lsc check --lib`; a native
   `lsc build` and `lsc ir` also name `lsc build --target node`;
   and `lsc build --target node --main` says to build without `--main`.
   (`lsc fmt --write` no longer refuses a library: since an earlier release it compared
   the library's IR before and after formatting, and since docs/upgrading/next/the-command-line-lsc-fmt-an-entry-with.md it
   compares each file's syntax tree.) A test that compares
   lsc's own error text needs the new lines; a program that compiled
   still compiles.
3. Who it hits. A test that compares lsc's own error text.
4. What to do. Take the new lines.
