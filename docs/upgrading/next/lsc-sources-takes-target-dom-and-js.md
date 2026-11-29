---
kind: new
fix: none
pr: 12591
---

# `lsc sources` takes `--target dom` and `--target js`

A follow-up of the target marks of the tool that bumps consumers' lsc pins.

1. What changed. `lsc sources` lists the files a build reads. It took
   `--target node` and refused `--target dom` and `--target js`, as the
   Rust lsc did. It now takes both and lists what a page's build, or a
   `js` build, reads: the named file, and the module files that build
   for that target. That means unmarked files and `.js.lsc` files, plus
   `.dom.lsc` files for `dom`. `.node.lsc` and `.native.lsc` files are
   not listed.
2. What they see. These commands now list files where they printed:

   ```
   error: `--target dom` works only with `build` and `check`, not `sources`
   error: `--target js` works only with `build`, not `sources`
   ```

   The other commands that refused them still do, and their messages now
   name `sources` among the commands that take them. For example, `lsc schema
   --target dom` says: "`--target dom` works only with `build`, `check`
   and `sources`, not `schema`".
3. Who it hits. The tool that bumps consumers' lsc pins, which lists each source's
   files with `lsc sources`. A consumer with a `.dom.lsc` or `.js.lsc`
   main could not record its migrations.
4. What to do. Nothing.
