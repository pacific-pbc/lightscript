---
kind: break
fix: none
pr: 2103
---

# `js.Value` is the built-in JS value, so a file that imports a module as `js` cannot also name `js.Value`

From unit R2 of the React/npm interop design (docs/j1-js-backend.md, "Foreign values: `js.Value` and JS
function fields").

1. What changed. In lsc2, which becomes `lsc`, `js.Value` is now a built-in type: any JS value, in a program
   built for a JS target. The Rust `lsc` is unchanged. Before, in a file that imported a
   module as `js` (`import js`, or `import m as js`), `js.Value` named
   that module's `Value` type. Now that file gets a compile error at
   `js.Value`, never the other type in silence.
2. What they see.

   ```
   app.lsc:3:13: error: `js.Value` is the built-in JS value, and this module also imports a module as `js`
     help: rename the import, as `import m as m_js`, and write `m_js.Value` for that module's type
   ```

3. Who it hits. A file that binds a module as `js` and names its
   `Value` type. A search of the lightscript repository and
   the company's other checkouts found no file that imports a module as `js`.
4. What to do. Rename the import, as `import js as m_js`, and write
   `m_js.Value` for that module's type. `lsc fix` does not rewrite it.
   Loud: the error above (`tests/node_js_values.rs`,
   `refusals_say_what_to_write`).
