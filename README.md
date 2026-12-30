# LightScript

LightScript is a compiled language for code that is easy to read and hard to misread. It combines Python-like indented blocks with static types, capability security, and compile-time proofs for integer arithmetic and list indexing. Its self-hosted compiler emits native x86_64 and arm64 machine code directly—no LLVM, clang, or C toolchain—and JavaScript for Node and browsers.

## Why LightScript, why now?

Python makes business logic approachable. Go makes the edit-build-run loop quick. Rust makes native speed and memory safety compatible. We want those properties together, with a different emphasis: **a reader should be able to see a function's authority and a line's effects without following the whole call graph.**

That matters more when humans and coding agents produce, review, and run much more code. A parser should not gain access to the network because a dependency happens to have it. A small refactor should not hide a new suspension point or a discarded error. Reading a helper's signature should tell you whether it can touch files, environment variables, or other processes.

LightScript makes that contract part of the language:

- **Authority is explicit.** `fn parse(text: str)` has no I/O capabilities. `fn save[fs.write](...)` can write files; its caller must supply that authority and can narrow it to a directory.
- **Effects are local.** `now` marks mutation, `await` marks suspension, and `!` propagates errors while `catch` handles them. Logging is an infallible statement, not an exception disguised as a print call.
- **Safety is checked before running.** Ordinary integer arithmetic must be proven not to overflow; direct list indexing must be proven in bounds. When a proof is unavailable, choose an explicit arithmetic policy or an optional lookup rather than a runtime overflow panic or out-of-bounds crash.

The aim is not fewer keystrokes at any cost. Rote code is cheap; understanding what it can do is not. Range annotations and explicit effects spend a little source text to make programs easier to audit and compilers less dependent on expensive inference and optimization.

## Design principles

1. **Readable business logic, explicit machinery.** Immutable bindings are the default. Rebinding and in-place mutation are separate choices, and both require `now` at each change. Errors are typed union values, not hidden control flow.
2. **Least authority, all the way down.** Functions declare capabilities, callers pass them, and callees can receive less than their callers hold. There is no FFI or `unsafe` escape hatch for bypassing this model.
3. **Prove it or name the alternative.** `int in 0..100` communicates an invariant the compiler can use. Unbounded addition chooses `saturate`, `wrap`, or `checked`; a lookup that might miss returns `T | null`.
4. **Fast programs and fast feedback.** Native code and short builds are both design goals. The compiler and runtime are implemented in LightScript, giving us control of the whole path. This is not a claim that every program already builds faster than Go or runs faster than Rust; see the [build measurements](docs/compile-speed.md) and [runtime measurements](docs/runtime-speed.md).
5. **A small core with useful batteries.** One formatter, UTF-8 strings, collections, structured concurrency, and standard-library packages for everyday work such as JSON, HTTP, and command-line parsing. Prefer ordinary names and methods to new syntax.
6. **Change loudly, not silently.** The language is evolving. Breaking changes should fail with a useful migration message; `lsc fix` performs mechanical rewrites where it can. Compatibility is not a reason to preserve a bad design.

## A taste of LightScript

These are complete programs. Save any one as `main.lsc` and run `lsc run main.lsc`. Comments explain the parts that differ from familiar languages. The TypeScript highlighting is an approximation; these examples are LightScript, not TypeScript.

### Put invariants in types

A range type includes both endpoints. Here the compiler knows the multiplication fits in `int`; it needs no runtime overflow check.

```ts lsc
fn doubleScore(score: int in 0..100) -> int:
  // The result is in 0..200, well inside a signed 64-bit int.
  score * 2

fn main[log]():
  log(doubleScore(42))
  largest: int = 9_223_372_036_854_775_807
  // This addition cannot be proven safe, so choose its behavior.
  log(largest.add(1, saturate))
  // checked returns null on overflow; ?: supplies the fallback.
  log(largest.add(1, checked) ?: -1)
```

```output
84
9223372036854775807
-1
```

Removing the bound does not turn a proof into a runtime check. It makes the program fail to compile:

```ts lsc-error
// build: prod
fn doubleScore(score: int) -> int:
  score * 2

fn main[log]():
  log(doubleScore(42))
// error: cannot prove that `*` does not overflow `int`
// fix: bound score with `int in 0..100`, or write `score.mul(2, checked)` and handle null.
```

### Model choices and failures as values

Structs are nominal types. A union can combine structs and named tags; testing a member narrows its type inside that branch. Errors are ordinary values too, but a dropped error is a compile error.

```ts lsc
struct PercentOff:
  rate: int in 0..100

struct FlatOff:
  cents: int in 0..1000

type Discount = PercentOff | FlatOff | .regular
error struct MissingProduct {}

fn quote(product: str, discount: Discount) -> int | MissingProduct:
  if product != "tea": return MissingProduct()
  gross = 500
  // Each branch can read only the fields of the matching type.
  if discount:
    | is PercentOff: gross * (100 - discount.rate) / 100
    | is FlatOff: (gross - discount.cents).max(0)
    | == .regular: gross

fn main[log]() -> null | MissingProduct:
  buyer: str | null = null
  // ?: handles null. catch handles an error. Neither is implicit.
  log("buyer: " + (buyer ?: "guest"))
  // ! returns any MissingProduct to our caller; otherwise it gives int.
  log(quote("tea", PercentOff(rate: 10))!)
  log(quote("absent", .regular) catch 0)
  null
```

```output
buyer: guest
450
0
```

There is no implicit string-number conversion: `"a" + 1` is a compile error; `"a" + 1.text()` produces `"a1"`. Interpolation uses `f'hello ${name}'`; raw strings use `raw'...'`.

### Concurrency without ambient authority

Starting work and waiting for it are distinct operations. Tasks have structured lifetimes: a function's scope joins the tasks it starts rather than leaving detached work behind.

```ts lsc
fn doubleScore(score: int in 0..100) -> int:
  // No capabilities: this helper cannot read files or use the network.
  score * 2

fn report[log.stdout](label: str, score: int):
  // Only stdout: not stderr, files, the environment, or new tasks.
  log(f'${label}: ${score}')

fn main[log, task]() waits:
  online_task = task doubleScore(42)
  store_task = task doubleScore(17)
  // Suspension is visible here and declared with waits above.
  online_score = online_task.await
  store_score = store_task.await
  // Pass only the stdout portion of our broader log capability.
  report[log.stdout]("online", online_score)
  report[log.stdout]("store", store_score)
```

```output
online: 84
store: 34
```

`log(x)` itself never waits or returns an error; a lost stdout/stderr write still makes the run fail. Use `stdio.output.write(b)` when the program needs to handle an `IoError` explicitly.

## Where LightScript is today

LightScript is young, changing quickly, and used to build its own compiler and applications. Native and JavaScript targets exist, but platform and library coverage are not interchangeable, and compiler bugs remain possible. Compile-time proofs are not a claim that the operating system cannot kill a process or refuse memory.

There are deliberate costs: explicit effects and bounds take more writing, there is no direct C-library interop, and the ecosystem is much smaller than those of established languages. We are optimizing for readable, auditable programs and a fast development loop, not drop-in compatibility with an existing stack.

Public binary releases are not published yet. Building from source requires an existing `lsc` seed release. See [installation](docs/install.md) for the current setup and bootstrap details.

Once `lsc` is available:

```sh
lsc run main.lsc          # compile and run
lsc check main.lsc        # type-check without building
lsc build main.lsc -o app # produce a native executable
lsc test                 # run the project's tests
lsc fmt --write main.lsc  # use the standard formatter
lsc doc guide            # read LightScript by example in your terminal
```

Start with **[LightScript by Example](docs/lightscript.md)** for a runnable tour. The **[reference](docs/reference.md)** covers syntax, capabilities, the standard library, and commands; **[examples/](examples/)** contains larger programs. See [editor support](editors/README.md) for syntax highlighting and [upgrading](docs/upgrading/) for language migrations.

## License

LightScript is licensed under the Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
