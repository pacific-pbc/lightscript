---
kind: behaviour
fix: lsc fix
pr: 21049
---

# `lsc fix` writes its source-level rewrites where it stands aside or stops at an error, and puts the values in Python's `f"..."`

1. What changed.
   1. Where `lsc fix` stands aside (an error as the modules link, such as
      ``module `lsc/json` has no item `foo` ``, a name it does not rename
      as lsc does yet, and the rest docs/upgrading/next/lsc2-fix-stands-aside.md
      lists), or ends with an error before it wrote any file (a check
      error outside every function, an error as it loads a program's
      modules), it still writes the rewrites that read one file's text
      alone: old literals and syntax, as `'abc'` to `"abc"`, `f'{x}'` to
      `f'${x}'`, a plain `"...${x}"` to `f'...${x}'`, a keyword used as a
      name, `List<T>()`, `lo < x < hi` and the rest of `fxLegacySyntax`'s
      rules (compiler/lsc2/fix_past_stop.lsc lists them). It writes them
      in the sources you named (a file, or a folder's files), never in a
      module they import or a `--dep` folder, and makes none with `--dep`
      or `--saturate`. A rule that needs the program checked or linked,
      as a binding keyword, a wait or a capability, does not run. Each
      edit is listed, counted and logged as before, then the stand-aside
      line or the error follows, with the same exit status, 2 or 1 (`lsc`
      makes a stand-aside its error, status 1). `--check` writes nothing
      and names each file it would fix. It wrote nothing before.
   2. Python's `f"...{x}..."` with no `${...}` becomes `f'...${x}...'`
      where the file writes `x` elsewhere (`literal-prefixes` and
      `f-string-placeholders`); a format spec (`{x:.2f}`), `{{` or a name
      the file does not write keeps its error. It was an error `lsc fix`
      did not touch. Beside a `${...}`, such a `{x}` became `\{x}`, which
      prints the braces; it takes its `$` now too.
   3. A plain `"...${x}"` on a line before another error the old lexer
      refuses, as a `;`, `&&` or `r"..."`, becomes `f'...${x}'`, and that
      error stays; every such string kept its error before.
2. What they see. `lsc fix` on a program that imports a module and has a
   link error now lists and writes the literal and syntax edits, then
   prints the stand-aside line or the error, where it changed no file.
3. Who it hits. A script that took a stand-aside, or exit 1, to mean the
   files were untouched.
4. What to do. Read the files after `lsc fix`, whatever its exit status.

## Behaviour change

`lsc fix` writes the source-level rewrites of the named sources where it
stands aside or stops at an error before writing anything, and rewrites
Python's `f"..."` with its `{name}`s as values; it wrote nothing there
before (the fix-past-stop change).

Not loud: ☑️ what a script makes of `lsc fix`'s exit status and the files
it reads afterwards is outside any compile; tests/lsc_tune_fix_rules.rs
holds the new behaviour, as the entry for the partial write did.
