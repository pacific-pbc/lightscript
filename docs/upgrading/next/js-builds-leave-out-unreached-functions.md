---
kind: behaviour
fix: none
pr: 2790
---

# A node, JS or `dom` build leaves out the generated functions its code does not reach

1. What changed. `lsc build --target node`, `--target js` and `--target
   dom`, and `lsc run --target node`, leave out each generated function
   that no kept code names, as they already left out unused runtime: a
   page that draws one `lsc/icons` icon no longer ships the other 107,
   nor the `lsc/ui` and `lsc/page` functions it does not reach. A
   library keeps every export and what the exports reach. No program
   behaves differently: a function left out is one nothing in the module
   could call.
2. What they see. Smaller modules: the one-icon page goes from 85,519 to
   76,133 bytes gzipped, tests/dom_app's page from 85,621 to 83,732, and
   a deployment tool's node program from 300,569 to 254,493. A `--target js`
   library or a `dom` page that imports Ed25519 code, or code that needs
   a node module, and never reaches it now builds where the build
   refused it, as the refusal reads the module after the pass; nothing
   changes at run time. JS added to a built module after the build that
   calls an internal generated name, not an export, now gets
   ```
   ReferenceError: $f_helper is not defined
   ```
   where the program never called `helper` itself, and a `typeof
   $f_helper` there gives `"undefined"`.
3. Who it hits. No consumer: nothing in our downstream projects names
   a generated `$f_` function (searched Nov 7). lsc's own tests that add
   JS go through `compile_to_js_main_with_harness` and
   `compile_to_js_page_with_harness`, whose JS goes in before the pass.
4. What to do. Call a library's exports, not its internal names. To keep
   a function for JS of your own, export it from a library build.

## Behaviour change

A node, JS or `dom` build leaves out the generated functions its code
does not reach (next release). A
program, a page and a library's exports behave as before, and source
maps still place every line. Only JS appended to a built module after
the build that names an internal `$f_` function, not an export, can
notice: a call gets a ReferenceError there, and a `typeof` test gets
`"undefined"`. Find such JS by searching for `$f_` outside lsc's
output.

Not loud: ☑️ the compiler cannot see JS added to its output after the
build, and what it can see behaves the same; a call of a left-out
function fails with a ReferenceError rather than doing something else.
