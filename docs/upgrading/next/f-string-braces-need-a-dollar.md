---
kind: break
fix: lsc migrate
pr: 3732
---

# `{key}` in an f-string is an error: write `${key}`, or `\{key}` to keep the braces

From unit 5 of the block-calls-in-expressions design.

1. What changed. Only `${...}` interpolates, so `f'{key}: ${value}'`
   printed `{key}: ` and the value, with no word. Now, in an f-string,
   `{` then a name or a dotted path (`{key}`, `{row.name}`) then `}`, not
   right after a `$`, is a compile error, whatever the name, so a
   misspelled `{nmae}` is caught too. Every other brace is text as
   before: JSON such as `f'{"port": ${port}}'`, `{ key }`, `{}`, `{0}`,
   and any brace in a plain `"..."`. `\{` and `\}` are new escapes for a
   brace in every string that takes escapes (not a raw string); before,
   each was "unknown string escape", so no program changes meaning. The
   rule is in lsc and lsc2, and both `lsc fmt`s write `\{` back wherever
   a `{` in an f-string starts such a pattern.
2. What they see.

   ```
   main.lsc:2:3: error: `{key}` in an f-string prints the braces
     help: write `${key}` to put in its value, or `\{key}` to keep the braces
   ```

3. Who it hits. A search of the f-strings in this repository's tracked
   `.lsc` files found 7 such strings, all meant as literal
   placeholders or git revision syntax: `{jobs}` and `{host}` in
   the CI host picker (3 strings), `{tree}` in compiler/lsc2/update.lsc,
   `{commit}` in a merge-queue tool, and `{disp32}` in
   compiler/x86_64/tests (2). The files that older releases compile
   (tools/ and compiler/lsc2) moved the text into a plain string, as
   `mark = "{jobs}"` then `${mark}`, or `... + "{host} first; "`;
   compiler/x86_64/tests took `\{`. A downstream checkout has none.
4. What to do. Run `lsc migrate` (migration `f-string-braces`): it writes
   `\{` at each such `{`, which prints the braces as the old code did,
   and prints each edit. `lsc fix` writes `${key}`
   (`f-string-placeholders`) only where the file writes that name
   elsewhere and the project's lightscript.migrated is absent or lists
   `f-string-braces`; elsewhere it leaves it: read each one, and write
   `${key}` where you meant the value. A file that an older lsc must
   still compile, which reads `\{` as an unknown escape, moves the text
   out of the f-string instead: `f'... ' + "{key}" + f' ...'`.
   Loud: the error above (`tests/help/f-string-brace-name.lsc`).
