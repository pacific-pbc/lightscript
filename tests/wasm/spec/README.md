# The WebAssembly core spec tests

`core/` holds the `.wast` files of `test/core/` in
[github.com/WebAssembly/spec](https://github.com/WebAssembly/spec) at the
tag `wg-2.0` (commit fffc6e12fa454e475455a7b58d3b5dc343980c10), the
WebAssembly 2.0 release, apart from `simd/`, which lsc/wasm doesn't run,
and the suite's Python runner. `LICENSE` is that folder's license, Apache
2.0. Nothing here is edited.

lib/wasm/tests runs them through lsc/wasm and reports a count per file
(docs/wasm-vm.md, "The spec tests").

To refresh them from another tag:

```sh
git clone --depth 1 --branch <tag> --filter=blob:none --sparse https://github.com/WebAssembly/spec.git /tmp/spec
git -C /tmp/spec sparse-checkout set test/core
cp /tmp/spec/test/core/*.wast tests/wasm/spec/core/
cp /tmp/spec/test/LICENSE tests/wasm/spec/LICENSE
```

and update the tag and commit above.
