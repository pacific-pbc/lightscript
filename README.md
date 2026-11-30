# LightScript

LightScript is a compiled programming language with Python-like indented blocks, built around security and predictability. The compiler proves that integer arithmetic cannot overflow and every list index is in bounds, so arithmetic and indexing cannot fail at run time, while each function declares the capabilities it uses and every wait, error, and mutation shows at the call site. `lsc` compiles LightScript directly to native x86_64 and arm64 code with no LLVM, clang, or C toolchain, and to JavaScript for Node and the browser.

Save the program below as `main.lsc` and run `lsc run main.lsc`.

```lsc
struct PercentOff:
  rate: int in 0..100

struct FlatOff:
  cents: int in 0..1000

type Discount = PercentOff | FlatOff | .regular

struct Item:
  sku: str
  qty: int in 1..100
  price: int in 0..1000
  discount: Discount
  buyer: str | null = null

  fn totalCents(self) -> int:
    gross = self.qty * self.price
    d = self.discount
    if d:
      | is PercentOff: gross * (100 - d.rate) / 100
      | is FlatOff: (gross - d.cents).max(0)
      | == .regular: gross

error struct UnknownSku:
  sku: str

fn tallyBatch(items: List<Item>, catalog: Map<str, str>) -> Map<str, int> | UnknownSku:
  mut totals = Map<str, int>()
  for item in items:
    category = catalog.get(item.sku) ?: return UnknownSku(sku: item.sku)
    prev = totals.get(category) ?: 0
    // Unbounded sums must name their overflow behavior.
    now totals[category] = prev.add(item.totalCents(), saturate)
  totals

fn printSummary[log](label: str, totals: Map<str, int>):
  for category, cents in totals:
    log(f'${label} ${category}: ${cents} cents')

fn main[log, task]() -> null | UnknownSku:
  catalog = Map("tea": "drinks", "coffee": "drinks", "mug": "goods")
  online = [
    Item(sku: "tea", qty: 3, price: 450, discount: PercentOff(rate: 10), buyer: "ada"),
    Item(sku: "coffee", qty: 1, price: 600, discount: .regular, buyer: "lin"),
    Item(sku: "mug", qty: 2, price: 900, discount: FlatOff(cents: 150))
  ]
  store = [
    Item(sku: "coffee", qty: 2, price: 600, discount: .regular),
    Item(sku: "mug", qty: 1, price: 900, discount: .regular, buyer: "sam")
  ]
  // Tally both batches concurrently, then wait for each result.
  online_task = task tallyBatch(online, catalog)
  store_task = task tallyBatch(store, catalog)
  online_res <= online_task
  store_res <= store_task
  await printSummary("online", online_res!)
  await printSummary("store", store_res!)
  buyers = online.concat(store).map(item => item.buyer ?: "guest")
  log("buyers: " + buyers.join(", "))
  null
```

```output
online drinks: 1815 cents
online goods: 1650 cents
store drinks: 1200 cents
store goods: 900 cents
buyers: ada, lin, guest, guest, sam
```

### What to notice

- Functions declare the exact [capabilities](docs/lightscript.md#capabilities-and-files) they need, so `printSummary[log]` can write output without access to tasks, files, or the network.
- The checker uses range types such as `int in 0..1000` to prove that arithmetic cannot overflow, while a sum it cannot bound names its overflow rule with `.add(..., saturate)` in [integers and ranges](docs/lightscript.md#integers-and-ranges).
- `Discount` is a [union](docs/lightscript.md#unions) handled by an exhaustive pipe-case `if` that narrows each member inside its branch.
- `UnknownSku` is a typed [error](docs/lightscript.md#errors) returned in a union, and `!` passes it up to `main`.
- Optional values use `T | null` with `?:` for a fallback in [optional values](docs/lightscript.md#optional-values), while `mut` and `now` mark every mutation.
- `Item` is a value [struct with a method](docs/lightscript.md#structs-and-methods) and default field values.
- `task` starts concurrent work, `<=` waits and binds a result, and `await` waits on a call that does I/O and drops its result in [tasks, channels and services](docs/lightscript.md#tasks-channels-and-services).

Read the whole language on one page in [docs/lightscript.md](docs/lightscript.md), or consult the full reference in [docs/reference.md](docs/reference.md).

## Getting lsc

Public binary releases are not published yet. Once public releases exist, binaries will be published for Apple silicon Macs (`aarch64-apple-darwin`) and Linux on arm64 or x86_64 (`aarch64-unknown-linux-gnu` and `x86_64-unknown-linux-gnu`), and `lsc update` will keep an installed `lsc` on the newest one. See [docs/install.md](docs/install.md) for installation details.

Building from source also requires an existing `lsc` release as a seed.

## Commands

```sh
lsc run main.lsc          # compile and run, caching unchanged builds
lsc check main.lsc        # parse and type-check without building
lsc build main.lsc -o app # build a native binary (--target node --main for a Node program)
lsc test                  # run *.test.lsc files, test_*.lsc programs and tests/ folders
lsc fmt --write main.lsc  # format source files
lsc migrate               # after moving to a newer lsc: record it, or name a due migration
lsc fix main.lsc          # apply the rewrites compile errors suggest
lsc doc                   # print the reference (lsc doc guide for the one-page guide)
lsc --help                # list all commands and flags
```

`lsc run` caches native builds in `${XDG_CACHE_HOME:-$HOME/.cache}/lsc/run/`, so running an unchanged program again skips compilation. A `.lsc` file starting with `#!/usr/bin/env -S lsc run` can also be marked executable and run directly, as described in [docs/script-mode.md](docs/script-mode.md). For breaking changes across releases, see [docs/upgrading/](docs/upgrading/): each breaking change produces a compile error that says what to write, and `lsc fix` applies what it can; `lsc migrate` records the lsc your project has moved to.

## Building from source

Building `lsc` from this checkout uses an existing `lsc` release as `<seed>`. The release named in `release-hashes/bootstrap.pin` is the seed the project keeps able to build this checkout, and a recent release usually works too.

```sh
<seed> build compiler/lsc2 -o stage1
./stage1 --write-home --commit $(git rev-parse HEAD) -o home
./stage1 build --home home compiler/lsc2 -o lsc
./lsc --version     # lsc <the commit>
```

The `--write-home` step packs `lib/`, `runtime/`, and the other support files into the final binary so it reports `lsc <commit>`. Release builds run this same chain for each target and verify that stage 2 rebuilds itself byte for byte.

## Tests

To test LightScript code, run `lsc test`. It runs the `it` blocks in `*.test.lsc` files beside your code, plus `test_*.lsc` programs and `tests/` folders, in parallel (`lsc doc testing`).

To run the compiler's own test suites in `tests/*.rs`, run `cargo nextest run`. Every program in `tests/programs/` is compiled, executed, and checked against its `// expect:` lines, while every program in `tests/errors/` must fail with its `// error:` message. By default, the suite builds and tests the `lsc` binary from this checkout using `LSC_TEST_SEED` or the `lsc` on `PATH` as the seed. Set `LSC_TEST_COMPILER` to test an existing `lsc` binary instead.

## Documentation

- [docs/lightscript.md](docs/lightscript.md) walks through the whole language by example on a single page.
- [docs/reference.md](docs/reference.md) is the complete reference covering the language, capabilities, standard library, and commands.
- [docs/install.md](docs/install.md) explains how to get and update `lsc`.
- [docs/upgrading/](docs/upgrading/) collects migration notes for breaking changes across releases.
- [docs/script-mode.md](docs/script-mode.md) covers executable `#!` scripts and the `lsc run` build cache.
- [editors/README.md](editors/README.md) provides syntax highlighting setup for VS Code.
- [examples/](examples/) contains runnable LightScript programs.

## License

LightScript is licensed under the Apache License 2.0. See [LICENSE](LICENSE) for the full text and [NOTICE](NOTICE) for third-party notices.
