---
kind: behaviour
fix: none
pr: 34129
---

# A `--target dom` page module stops whole when it fails, and the page can unmount it

1. What changed. A page module (an island) now stops whole
   (compiler/lsc2/carried/jsgen-runtime-dom.js, header item 6):
   - each of its tasks is asked to stop;
   - each open dialog, popover or sheet closes and gives focus back;
   - every listener it set on the document, the window, its root and its
     script goes, and its sign-out channel (`lsc-signed-out`) closes, so
     another page's later sign-out no longer reaches it.

   It stops this way when its `main` fails, and when the page dispatches
   `lsc-unmount` on its script:

   ```
   document.querySelector('script[src="/thread.dom.mjs"]').dispatchEvent(new Event("lsc-unmount"))
   ```

   A failed island's root keeps its last view, marked
   `data-lsc-host="failed"`, as before. An unmounted island's root gets
   back the server's paint and its own values of the style properties
   the module set on it, marked
   `data-lsc-host="unmounted"`.
2. What they see. A page whose `main` fails with a dialog open now sees
   the dialog close and the page's scroll lock go. Before, the dialog stayed
   open over a page that no longer answered. A call from the stopped
   island's code, if any still runs, gets a `sandbox` IoError, "the page's
   root failed" or "the page unmounted this island".
3. Who it hits. A page that read a failed module's open dialog as still
   open: none in this repository.
4. What to do. Nothing for a failed module. To end an island, dispatch
   `lsc-unmount` on its script. If the module may not have loaded yet,
   first set `data-lsc-unmount` on the script: an event dispatched before
   the module loads reaches no listener, and an island whose script
   carries the attribute when its `main` would start never starts, its
   root keeping the server's paint, marked `data-lsc-host="unmounted"`
   (its script is marked when `main` holds no `dom` or names no root that shows text, or one that is, holds or sits inside another island's root, whose mark stays).

## Behaviour change

A `--target dom` module whose `main` fails now closes its open dialogs,
popovers and sheets, gives focus back, releases its scroll lock and
removes its listeners from the document, the window and its root; its
root still keeps its last view (next release). A page may end a module
with an `lsc-unmount` event on its script, which puts the server's paint
back in its root.

Not loud: ☑️ a failure and an unmount happen at run time in the browser,
which no compile error can see.
