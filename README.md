# LightScript

LightScript is a compiled language with Python-like syntax whose compiler
catches the bugs that usually reach production: integer overflow,
out-of-bounds indexes, unhandled errors and missing values. Each function
also names what it may touch, such as files, the network or the clock.
`lsc` compiles it to native code for x86_64 and arm64, with no LLVM, and to
JavaScript for node and the browser.

## A first look

This program prices shopping carts that arrive as JSON. Save it as
`main.lsc` and run `lsc run main.lsc`.

```lsc
import lsc/json

// A struct is a plain value. A range type bounds an integer, so the
// compiler can prove that `qty * cents` never overflows.
struct Item:
  name: str
  qty: int in 1..100
  cents: int in 0..100_000

struct Cart:
  customer: str
  items: List<Item>
  coupon: str | null

struct PercentOff:
  percent: int in 0..100

struct AmountOff:
  cents: int in 0..10_000

// A union: a discount is a percentage, a fixed amount, or none.
type Discount = PercentOff | AmountOff | .none

// An error is a value, returned as one member of a union.
error struct UnknownCoupon:
  code: str

fn discountFor(code: str | null) -> Discount | UnknownCoupon:
  if code:
    | is null: .none
    | == "TEN": PercentOff(percent: 10)
    | == "FIVER": AmountOff(cents: 500)
    | else: UnknownCoupon(code: code)

fn subtotal(items: List<Item>) -> int:
  let sum = 0
  for item in items:
    now sum = sum.add(item.qty * item.cents, saturate)
  sum

fn total(cart: Cart) -> int | UnknownCoupon:
  sum = subtotal(cart.items)
  discount = discountFor(cart.coupon)!
  off = if discount:
    | is PercentOff: sum.mul(discount.percent, saturate) / 100
    | is AmountOff: discount.cents
    | == .none: 0
  sum.sub(off, saturate).max(0)

fn dollars(cents: int) -> str:
  rest = cents % 100
  pad = if rest < 10: "0" else: ""
  f'$${cents / 100}.${pad}${rest}'

fn describe(cart: Cart) -> str:
  names = cart.items.map(item => item.name).join(", ")
  t = total(cart)
  if t:
    | is int: f'${cart.customer} (${names}): ${dollars(t)}'
    | is UnknownCoupon: f'${cart.customer}: no coupon called ${t.code}'

fn main[log]() -> null | json.DecodeError:
  carts = json.decode<List<Cart>>(raw'
    [
      {"customer": "ada", "coupon": "TEN", "items": [
        {"name": "tea", "qty": 3, "cents": 450},
        {"name": "scone", "qty": 2, "cents": 325}]},
      {"customer": "bo", "coupon": "FIVER", "items": [{"name": "cake", "qty": 1, "cents": 600}]},
      {"customer": "cy", "coupon": null, "items": [{"name": "pie", "qty": 4, "cents": 250}]},
      {"customer": "dee", "coupon": "FREE", "items": []}
    ]
  ')!
  lines = [for cart in carts: describe(cart)]
  // Decoding checks the types' ranges too: a qty of 0 is refused.
  bad = json.decode<Item>(raw'{"name": "pie", "qty": 0, "cents": 99}')
  note = if bad is json.DecodeError: bad.message else: "decoded"
  _ <= log.out([...lines, note].join("\n"))
  null
```

It prints:

```output
ada (tea, scone): $18.00
bo (cake): $1.00
cy (pie): $10.00
dee: no coupon called FREE
$.qty: expected an int in 1..100, found a number out of range
```

What it shows:

1. **Proven arithmetic.** `qty` is at most 100 and `cents` at most
   100,000, so `item.qty * item.cents` compiles as it is. A running sum
   has no such bound, so the code says what happens at the limit:
   `sum.add(x, saturate)` stops at the largest `int`.
2. **Unions and exhaustive `if`.** A `Discount` is one of three cases, and
   `if discount:` must handle every one of them, or it doesn't compile.
3. **Errors as values.** `discountFor` returns a discount or an
   `UnknownCoupon`. `!` passes an error up to the caller, and `describe`
   handles it. There are no exceptions, and no error is dropped silently.
4. **No null surprises.** `coupon: str | null` may be missing, and the
   compiler makes the code check before using it.
5. **Capabilities.** `main[log]` may write output and nothing else: no
   files, no network, no clock. A function that reads files says
   `[fs.read]`, and its caller can narrow that to one folder.
6. **A batteries-included library.** `json.decode<List<Cart>>` checks the
   JSON against the types, ranges included, and says where it failed.

## Install

`lsc` is one binary per platform, with the standard library and these
docs built in. No release is published publicly yet, so there is no
public download, and `lsc update` has no public release feed to install
from; [docs/install.md](docs/install.md) has the status and how to build
`lsc` from this repository.

## Use

```sh
lsc run main.lsc            # compile (cached) and run
lsc check main.lsc          # type-check only
lsc build main.lsc -o app   # a native binary
lsc test                    # run every test under this folder
lsc fmt --write main.lsc    # format in place
lsc doc guide               # the language in one page
```

A `.lsc` file whose first line is `#!/usr/bin/env -S lsc run` runs as a
script once it is executable, and a second run of an unchanged script
skips the compile ([docs/script-mode.md](docs/script-mode.md)).
`lsc --help` lists every command.

## Learn the language

1. [docs/lightscript.md](docs/lightscript.md): the language in one page,
   by example (`lsc doc guide`). Start here.
2. [docs/reference.md](docs/reference.md): the full reference for the
   language, capabilities, standard library and commands (`lsc doc`).
3. [docs/lightscript-complete.md](docs/lightscript-complete.md): every
   feature with a short example, sized for a coding agent's context.
4. [docs/upgrading/](docs/upgrading/): what changed between releases, and
   `lsc migrate`, which updates your code.
5. [editors/README.md](editors/README.md): syntax highlighting for
   VS Code.

## Build and test

`lsc` is written in LightScript and builds itself: a pinned release
compiles the compiler, which then rebuilds itself and must produce the
same bytes. [docs/install.md](docs/install.md) has the steps.

`cargo nextest run` runs the test suites in `tests/`. Every program in
`tests/programs/` must print its `// expect:` lines, every program in
`tests/errors/` must fail with its `// error:` message, and the examples
in this README and the language docs must print what they show.

## License

Apache-2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
