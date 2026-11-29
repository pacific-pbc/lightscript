---
kind: new
fix: none
pr: 1992
---

# A `--target dom` page carries only the runtime it uses, and writes a source map

1. What changed. `lsc build --target dom` keeps only the runtime and page
   tail the page's code reaches, without the runtime's comments, as node
   and JS builds have since `node-modules-carry-only-the-runtime-they-use`.
   A page that writes one text went from 480,968 bytes (139,486 gzipped)
   to 63,650 (15,771), and tests/dom_app's page, which runs lsc/page's
   loop, from 686,712 (184,312) to 367,642 (83,706). The page also
   writes an ECMA-426 source map, `<out>.mjs.map`, beside `<out>.mjs`,
   and the module gains a last line,
   `//# sourceMappingURL=<name>.mjs.map`, as in
   `node-and-js-builds-write-a-source-map`. Chrome's DevTools then shows
   a page's stack at its `.dom.lsc` lines.
2. What they see. The module is smaller, and its runtime has no comments.
   A file named `<out>.mjs.map` beside the output is replaced, unless the
   build read it, which fails the build:

   ```
   error: building main.dom.lsc would overwrite it; pass `-o <out>`
   ```

   A page module served without its map gets a DevTools warning that the
   map did not load. JS appended to a built page that calls the runtime's
   own functions, such as `$domPatch`, finds them gone unless the page's
   code reaches them; nothing outside the module could call them before,
   as a page has no exports. The refusal of a page that signs or verifies
   with Ed25519 now reads the shaken module, as `--target js`'s does, so a
   page that only tests `is Ed25519Key` or makes an `Ed25519Error`, which
   reach no `node:crypto` code, now builds and runs; one that signs,
   verifies or makes a key is refused as before.
3. What to do. Serve `<out>.mjs.map` with the page's module, or leave it
   out where the `.lsc` file names and line numbers should not be served;
   the map carries no source text. A test that drives the page's runtime
   itself builds the page with `lsc::compile_to_js_page_with_harness`.

## Behaviour change

A `--target dom` build that builds unchanged writes a smaller module,
without the runtime's comments or the runtime its code never calls, and
one more file, `<out>.mjs.map`, and its module gains a last line,
`//# sourceMappingURL=<name>.mjs.map`. What the page does is unchanged.

Not loud: ☑️ the change is in the files a build writes, which no
LightScript compile error can reach (the page-shaking design).
