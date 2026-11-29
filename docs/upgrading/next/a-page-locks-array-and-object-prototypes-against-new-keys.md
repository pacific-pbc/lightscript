---
kind: behaviour
fix: none
pr: 4778
---

# A page's module makes `Array.prototype` and `Object.prototype` non-extensible

1. What changed. A page (`lsc build --target dom`) now runs
   `Object.preventExtensions` on `Array.prototype` and
   `Object.prototype` as its module loads, before its own code runs, so
   its list appends can skip their prototype checks. Their existing keys
   stay writable and configurable, and `Function.prototype` and every
   other prototype stay as they were. A program (`--target node --main`)
   already locked both, and more; a library (`--target node`, `--page`)
   still locks nothing.
2. What they see. A script on the same page that runs after the module
   and adds a new key to either object:

   ```text
   TypeError: Cannot add property write, object is not extensible
   ```

   in strict code (a module, or `Object.defineProperty` anywhere); in a
   sloppy-mode script an assignment of a new key is ignored.
3. Who it hits. A page that loads another script after its LightScript
   module, where that script extends `Array.prototype` or
   `Object.prototype` with a new name, as an old polyfill for a method the
   browser lacks would. No page in this repo does (examples/trip-ui,
   lib/page's and tests/dom_*'s pages load no other script after it).
4. What to do. Load such a script before the page's module: the lock
   only refuses keys added after it. A polyfill that replaces an existing
   method by assignment or `Object.defineProperty` still works; one that
   deletes the method and then adds it again fails at the add. A script whose order the page cannot set, such as
   a browser extension's or a tag manager's late tag, cannot add such a
   key on the page; tell the LightScript maintainers if one needs to
   (the change keeps a step back).

## Behaviour change

A page's module now makes `Array.prototype` and `Object.prototype`
non-extensible as it loads (next release). A script
on the same page that runs later and adds a new key to either object gets
a `TypeError` in strict code, and its assignment is ignored in sloppy
code; replacing an existing method still works. Load such a script before
the page's module.

Not loud: ☑️ the code that changes is another script on the page, not
LightScript, which no compile of the page can see (a cost weighed when the change was made).
