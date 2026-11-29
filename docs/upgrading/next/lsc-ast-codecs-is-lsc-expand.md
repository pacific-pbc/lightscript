---
kind: break
fix: none
pr: 21084
---

# `lsc ast --codecs` is now `lsc expand`, which groups the codecs by model

1. What changed. `lsc ast --codecs <file>` printed the typed JSON codecs
   that linking writes for a program's `json.decode<T>` and
   `json.encode<T>` calls, as one block. `lsc expand <file>` prints the
   same code grouped by target (`wire`, the readers and writers; `check`,
   each `@check` call) and by model, with a table of the aliases the code
   names, and the same bytes for the same program, so a review can diff
   it. `--type T` prints one model and the shared functions it calls;
   `--target wire` or `--target check` one target. It prints what a prod
   build derives.
2. What they see. `lsc ast --codecs main.lsc` exits 1 with:

   ```
   error: `lsc ast --codecs` is now `lsc expand main.lsc`, which prints the codecs grouped by target and model
     help: `--target wire` prints the readers and writers alone, and `--type T` one model (docs/upgrading)
   ```

3. Who it hits. Scripts and tests that ran `lsc ast --codecs`. In this
   repo, tests/js_source_maps.rs and tests/compiler_lsc2_codecs.rs moved
   to `lsc expand` in the same change. `lsc fix` rewrites LightScript
   source, not scripts, so there is no automatic fix.
4. What to do. Run `lsc expand <file>` where you ran `lsc ast --codecs
   <file>`: it prints the same functions, `@check` calls under `// target
   check`. A line that starts with `fn ` still starts each function, a
   `json.codec<T>()` value's struct starts with `struct `, and lines
   starting `//` head each target and model.
