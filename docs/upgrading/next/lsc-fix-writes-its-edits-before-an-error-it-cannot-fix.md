---
kind: behaviour
fix: lsc fix
pr: 20247
---

# `lsc fix` writes the edits it made in one named file even when an error it cannot fix is left, and has new rewrites

1. What changed.
   1. In one named file, fixed without `--dep`, a syntax error that no
      rule rewrites no longer stops
      `lsc fix` from writing. The old spellings and syntax rewrites it
      made before that error are written, each listed, then the error is
      printed at its line, and it exits 1, as before. It wrote nothing
      before. `--check` still writes nothing. A folder, several files or a
      run with `--dep` still write nothing at such an error.
   2. New rewrites, each where it has one answer:
      - `{name}` in an f-string becomes `${name}` (`f-string-placeholders`),
        where the file writes that name elsewhere and the project's
        lightscript.migrated is absent or lists `f-string-braces`;
      - `xs = List<T>()` becomes `xs: List<T> = []`, and a labelled
        `items: List<T>()` becomes `items: []` (`empty-list-literal`);
      - `lo < x < hi` becomes `lo < x and x < hi` where the middle operand
        is names, numbers and `.`, and nothing negates the chain
        (`chained-comparisons`);
      - Python's `f"... ${x}"` becomes `f'... ${x}'` (`literal-prefixes`).
2. What they see. `lsc fix main.lsc` on a file with one fixable error and
   one it cannot fix exits 1, as before, and the file now holds the fix;
   its summary names each rule, and the error left follows.
3. Who it hits. A script that ran `lsc fix` and took exit 1 to mean the
   file was untouched. Since an earlier breaking release, a `{name}` in an
   f-string has been an error, so code that builds today has none; a
   project whose record predates that release keeps the error and is told to
   run `lsc migrate`.
4. What to do. Read the file after `lsc fix`, whatever its exit status.

## Behaviour change

`lsc fix` of one named file writes the syntax edits it made before an
error it cannot rewrite, then prints that error and exits 1; it wrote
nothing before. `lsc fix` also rewrites an f-string's `{name}`,
`List<T>()`, a chain of comparisons and Python's `f"..."`, which were
errors before.

Not loud: ☑️ what a script makes of `lsc fix`'s exit status and the file
it reads afterwards is outside any compile; `tests/lsc_tune_fix_rules.rs`
holds the new behaviour (the language team).
