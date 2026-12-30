# html5lib-tests

`tokenizer/` holds the `tokenizer/` folder of
[github.com/html5lib/html5lib-tests](https://github.com/html5lib/html5lib-tests)
at commit c5495c539ca8a79c3c5107f5f14010bcff9a35d5 (Nov 5, 2026): its 14
`.test` files and its `README.md`, which describes their format.
`LICENSE` is the repository's license, MIT. Nothing here is edited.

lib/html/tests runs every `.test` file through lsc/html's tokenizer and
reports a count per file (lib/html/README.md, "html5lib-tests").

At that commit the repository no longer has `tree-construction/`: its
commit 224991e moved the tree construction tests to the
web-platform-tests repository (`html/syntax/parsing`), so they are not
vendored here.

To refresh from another commit:

```sh
git clone --filter=blob:none --sparse https://github.com/html5lib/html5lib-tests.git /tmp/h5t
git -C /tmp/h5t checkout <commit>
git -C /tmp/h5t sparse-checkout set tokenizer
cp /tmp/h5t/tokenizer/* tests/html/html5lib-tests/tokenizer/
cp /tmp/h5t/LICENSE tests/html/html5lib-tests/LICENSE
```

then update the commit above, the provenance lines in lib/html, and the
counts pinned in lib/html/tests/main.lsc.
