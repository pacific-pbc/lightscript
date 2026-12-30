# web-platform-tests html/syntax/parsing

`resources/` holds the tree construction tests of
[github.com/web-platform-tests/wpt](https://github.com/web-platform-tests/wpt)
at commit c9d94e6d524849876b44601154fb674b3f62915f (Dec 11, 2026): every
`.dat` file of `html/syntax/parsing/resources/` (62 files, 1973 cases) and
that folder's `README.md`, which describes their format. `LICENSE.md` is
the repository's license, the 3-Clause BSD License. Nothing here is edited.
The folder's `.js` and `.py` files, which run the tests in a browser, are
not vendored.

These are html5lib-tests' tree construction tests: html5lib-tests' commit
224991e (June 2026) moved its `tree-construction/` folder here, and WPT
keeps it up to date with the Living Standard (processing instructions, and
`<select>` parsed in the "in body" insertion mode), so they are vendored
from WPT rather than from html5lib-tests' last copy.

lib/html/tests runs every `.dat` file through lsc/html's tree builder and
reports a count per file (lib/html/README.md, "Tree construction").

To refresh from another commit:

```sh
git clone --filter=blob:none --sparse https://github.com/web-platform-tests/wpt.git /tmp/wpt
git -C /tmp/wpt checkout <commit>
git -C /tmp/wpt sparse-checkout set html/syntax/parsing
cp /tmp/wpt/html/syntax/parsing/resources/*.dat /tmp/wpt/html/syntax/parsing/resources/README.md tests/html/wpt-parsing/resources/
cp /tmp/wpt/LICENSE.md tests/html/wpt-parsing/LICENSE.md
```

then update the commit above, the provenance lines in lib/html, and the
counts pinned in lib/html/tests/tree.lsc.
