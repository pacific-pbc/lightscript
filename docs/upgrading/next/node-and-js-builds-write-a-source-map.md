---
kind: new
fix: none
pr: lsc/frontend-m5
---

# Node and JS builds write a source map, `<out>.mjs.map`

From `lsc/frontend-m5`
(the JS source-maps and page-builds design).

1. What changed. `lsc build --target node` and `--target js`, library or
   program, write an ECMA-426 source map, `<out>.mjs.map`, beside
   `<out>.mjs`, and the module gains a last line,
   `//# sourceMappingURL=<name>.mjs.map`, where `<name>` is the last part
   of `<out>`. The rest of the module's bytes are unchanged. Node maps
   `Error.stack` to `.lsc` files and lines under
   `node --enable-source-maps`; Chrome's DevTools and bundlers that read
   maps (esbuild, Vite) use it too (docs/j1-js-backend.md, "Source
   maps").
2. What they see. A file named `<out>.mjs.map` beside the output is
   replaced, unless the build read it, which fails the build:

   ```
   error: building lib.lsc would overwrite it; pass `-o <out>`
   ```

   A build two of whose outputs are links to one file fails after
   writing, naming the output that did not read back as written.
   A step that copies or publishes `<out>.mjs` alone still works; the
   module's comment then names a map that is not there, which node
   ignores and Chrome's DevTools notes as a warning. A step that compares
   the module's bytes with an earlier build's sees the new last line, and
   two builds to different names now differ in it.
3. What to do. Copy or publish `<out>.mjs.map` with the module, or leave
   it out where the `.lsc` file names and line numbers should not be
   served; the map carries no source text. To compare two builds'
   modules, build them to one name in two folders.

## Behaviour change

A node or JS build that builds unchanged writes one more file,
`<out>.mjs.map`, replacing any file of that name beside the output that
the build did not read, and its module gains a last line,
`//# sourceMappingURL=<name>.mjs.map`. The module's code is unchanged.

Not loud: ☑️ the change is in the files a build writes and a comment
line, which no LightScript compile error can reach
(the same design).
