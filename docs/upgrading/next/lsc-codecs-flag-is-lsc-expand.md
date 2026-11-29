---
kind: break
fix: none
pr: 24831
---

# `lsc --codecs` is now `lsc expand`, as `lsc ast --codecs` is

1. What changed. The bare `lsc --codecs <file>` flag (lsc2's own, kept
   from before `lsc ast --codecs`) printed a program's typed JSON codecs
   as one block. It is gone: `lsc expand <file>` prints the same code,
   grouped by target and model.
2. What they see. `lsc --codecs main.lsc` exits 1 with:

   ```
   error: `lsc --codecs` is now `lsc expand main.lsc`, which prints the codecs grouped by target and model
     help: `--target wire` prints the readers and writers alone, and `--type T` one model (docs/upgrading)
   ```

3. Who it hits. Scripts that ran `lsc --codecs`; nothing in this repo
   did. `lsc fix` rewrites LightScript source, not scripts, so there is no
   automatic fix.
4. What to do. Run `lsc expand <file>` where you ran `lsc --codecs
   <file>`.
