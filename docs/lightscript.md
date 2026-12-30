# LightScript in one page

**LightScript by example, for experienced programmers.** A runnable tour
from familiar expressions to proven arithmetic and indexing, explicit
mutation, typed errors, capabilities, and structured concurrency.

LightScript compiles directly to native x86_64 and arm64 machine code, and
to JavaScript for Node and browsers. The syntax is indentation-based. Each
example is complete unless marked as a fragment; TypeScript highlighting
is only an approximation.

## Hello world and the edit loop

Save this as `main.lsc`, then run `lsc run main.lsc`. The compiler caches
unchanged builds; execution begins at `main`.

```ts lsc
// Two spaces indent a block. Capabilities live in square brackets.
fn main[log]():
  // Logging is a statement: no error to unwrap and no wait to hide.
  log("hello, LightScript")
```

```output
hello, LightScript
```

- `[log]` grants output, not disk, network, environment, or process access.
  A function with no capability list cannot acquire those powers itself.
- `log(x)` is `log.info(x)`. It never fails or suspends at the call site;
  lost stdout/stderr output instead makes the run's exit status nonzero.
  Use `stdio.output.write(bytes)` when you need an explicit `IoError`.
- `lsc check main.lsc` type-checks without generating a binary;
  `lsc build main.lsc -o app` makes a native executable. `lsc fmt --write
  main.lsc` applies the standard formatter. See [installation](install.md)
  for the current distribution status.

## Values, bindings, and visible mutation

Bindings are immutable by default. Unlike JavaScript's `let`, LightScript's
`let` permits reassignment but still requires `now` at every assignment;
`mut` independently permits in-place changes to a container or struct.

```ts lsc
fn main[log]():
  name = "Ada"
  let visits = 1
  // The change is visible even when scanning just the left margin.
  now visits = visits + 1

  // `mut` permits push; `let mut` also permits replacing the whole list.
  let mut labels: List<str> = ["draft"]
  now labels.push("reviewed")
  now labels = ["published"]

  // Tuples are destructured, not read through numeric field names.
  (title, version) = ("guide", 2)
  log(f'${name}: ${visits} visits')
  log(title + " v" + version.text())
  log(labels.join(", "))
  // Raw strings preserve backslashes; only f-prefixed strings interpolate.
  log(raw'path\to\file')
```

```output
Ada: 2 visits
guide v2
published
path\to\file
```

- `x = value` binds once; `let x = value` allows `now x = other`.
  `mut xs = [...]` permits `now xs.push(value)` but not rebinding `xs`.
  For numbers and strings, use `let`, not `mut`.
- An annotation follows the name: `count: int = 3` binds the integer `3`.
  Functions use camelCase; bindings, parameters, and fields use snake_case.
- `f'v${2}'` produces `"v2"`; `raw'\n'` produces a backslash and `n`,
  whereas `"\n"` produces a newline. `"a" + 1` is a compile error;
  `"a" + 1.text()` produces `"a1"`. There is no implicit string coercion.

## Expressions, dispatch, and loops

A block evaluates to its last expression; `return` exits early. `if` is an
expression too, with `elif` rather than `else if`, and pipe arms provide
pattern dispatch without a separate `switch` or `match` construct.

```ts lsc
fn signLabel(n: int) -> str:
  if n < 0: "negative" elif n == 0: "zero" else: "positive"

fn traffic(queued: int) -> str:
  // Each arm compares the same subject. The fallback makes this exhaustive.
  if queued:
    | == 0: "idle"
    | > 5: "busy"
    | else: "ready"

fn main[log]():
  log(signLabel(-2) + ": " + traffic(7))
  label = if true and not false: "yes" else: "no"
  log(label)
  for n in 1.until(5):
    if n == 2: continue
    if n == 4: break
    log(n)
  let attempts = 0
  while attempts < 3:
    // The loop condition gives the checker a bound for the increment.
    now attempts = attempts + 1
  log(attempts)
```

```output
negative: busy
yes
1
3
3
```

- `1.until(4)` iterates over `1, 2, 3`; `1.through(4)` also includes `4`.
  Boolean operators are `and`, `or`, and `not`, not `&&`, `||`, and `!`.
- `for value in xs` visits values; `for i, value in xs.enumerate()` gives
  index/value pairs. A loop whose condition never changes and which has
  no exit is rejected; an intentional endless loop is `while true:`.

## Integers, ranges, and deliberate overflow

`int` is a signed 64-bit integer. Ordinary arithmetic needs a compile-time
proof of safety, not a runtime overflow check; range annotations make the
proof cheap and keep it close to the business rule it expresses.

```ts lsc
// Both endpoints are inclusive. Callers must supply a value in this range.
type Percent = int in 0..100

fn doubled(percent: Percent) -> int:
  percent * 2

fn main[log]():
  log(doubled(21))
  largest = 9_223_372_036_854_775_807
  // A computation that may overflow names its policy instead.
  log(largest.add(1, saturate))
  log(largest.add(1, checked) ?: -1)
  byte: uint8 = 250
  log(byte.add(10, wrap))
  // Parsing returns a union; the guard narrows its successful branch.
  parsed = int.parse("41")
  if parsed is int and parsed < 1000: log(parsed + 1)
  log(-7 / 2)
  // Integer and floating-point arithmetic do not mix implicitly.
  log(7.to(float64) / 2.0)
```

```output
42
9223372036854775807
-1
4
42
-3
3.5
```

- `saturate` clamps to the type's endpoints, `wrap` wraps, and `checked`
  returns `null` on overflow. The same policies apply to `sub` and `mul`.
  An unbounded sum over a `List<int>` usually needs one of these methods.
- Widths run from `int8` through `int128` and `uint8` through `uint128`.
  `int(7.to(uint8, wrap))` produces `7`; `300.to(uint8, wrap)` produces
  `44`. A plain conversion is accepted only when the source always fits.
- Integer division truncates toward zero: `-7 / 2` produces `-3` and
  `-7 % 3` produces `-1`. Divisors must be proven nonzero. Float literals
  such as `2.5` have type `float64`; `2.5 * 2.0` produces `5.0`.

## Strings: bytes, scalar values, and graphemes

There is one string type, `str`, containing valid UTF-8. An index could
mean a byte, a Unicode scalar value, or a user-perceived character, so
LightScript deliberately has no `s[i]`: choose the unit explicitly.

```ts lsc
fn main[log]():
  word = "café"
  // The final é occupies two UTF-8 bytes, but one Unicode scalar value.
  log(word.length())
  log(word.charCount())
  log(word.bytes().length())
  log(word.byteAt(3) ?: 0)
  log(word.charAt(3) ?: "none")
  log(word.chars().join(" / "))
  log(word.slice(3, 5) ?: "invalid slice")
  // Offset 4 is inside é, not at a UTF-8 boundary: the result is null.
  log(word.slice(0, 4) ?: "invalid slice")
  log(word.indexOf("é") ?: -1)

  // A combining accent is a separate scalar, but part of one grapheme.
  accented = "e\u{301}"
  log(f'${accented.charCount()} scalars, ${accented.graphemes().length()} grapheme')
  log("  tea,coffee  ".trim().replace("coffee", "cocoa").split(",").join(" + "))
```

```output
5
4
5
195
é
c / a / f / é
é
invalid slice
3
2 scalars, 1 grapheme
tea + cocoa
```

- `length()`, `slice(from, to)`, and `indexOf(text)` use byte offsets.
  `slice` excludes its upper endpoint and returns `null` for bad bounds or
  a split UTF-8 sequence. `indexOf` returns `null` when no match exists.
- `byteAt(index)` reads one UTF-8 byte directly (`uint8 | null`), and
  `charAt(index)` reads one Unicode scalar value (`str | null`); both
  return `null` for a negative or out-of-range index without allocating a
  list.
- `chars()` returns a `List<str>` of Unicode scalar values; `codePoints()`
  returns their numeric values, and `charCount()` counts them.
  `graphemes()` groups extended grapheme clusters: the closer choice for
  cursor movement, though display width is a different question again.
- Search and equality do not normalize implicitly: `"é" == "e\u{301}"`
  produces `false`; `"é" == "e\u{301}".nfc()` produces `true`. Case and
  normalization follow Unicode 17.0.0, independently of the host locale.
- Multiline literals put the opening quote at the end of a line and the
  closing quote on its own line. Common indentation and the opening and
  closing newlines are stripped; the two text lines `a` and `b` produce
  `"a\nb"`. This also works with `f'...'` and `raw'...'`.

## Lists and bounds proofs

A `List<T>` stores values of one element type. `.get(i)` is the convenient
choice for uncertain input; bracket indexing is reserved for places where
the compiler can prove the index is in range.

```ts lsc
fn main[log]():
  mut scores: List<int in 0..100> = [30, 10, 20]
  now scores.push(40)
  // A missing element is an ordinary optional value, not a crash.
  log(scores.get(99) ?: -1)
  if scores.length() > 0:
    log(scores[0])
    now scores[0] = 35
  // indices() carries a bounds proof for this unchanged list.
  for i in scores.indices():
    log(f'${i}: ${scores[i]}')
  passing = scores.filter(n => n >= 20).map(n => n * 2)
  log(passing.map(n => n.text()).join(", "))
  words = ["pear", "fig", "apple"]
  log(words.sortedBy(w => w.length()).join(", "))
  for i, word in words.enumerate():
    if i == 1: log(word)
```

```output
-1
30
0: 35
1: 10
2: 20
3: 40
70, 40, 80
fig, pear, apple
fig
```

- Bounds proofs are about a particular list and index: changing either
  can invalidate one.
- `filter`, `map`, and `sortedBy` return new lists. `push`, `pop`,
  `insert`, and `remove` change a mutable list and require `now`.
  `last = now scores.pop()` binds `40`, or `null` if the list is empty.
- Lists compare by value: `[1, 2] == [1, 2]` produces `true`. They have no
  implicit text form: use `map` and `join` as above. The comprehension
  `[for n in [1, 2, 3]: if n > 1: n]` produces `[2, 3]`.

## Maps and stable iteration

`Map<K, V>` preserves insertion order. Lookups return `V | null`, so the
missing-key policy is visible at the use rather than hidden in indexing.

```ts lsc
fn main[log]():
  mut stock = Map("tea": 3, "coffee": 2)
  previous = stock.get("tea") ?: 0
  // The guard proves the addition safe even though Map values are int.
  if previous < 100: now stock["tea"] = previous + 1
  now stock["cocoa"] = 1
  now stock.remove("coffee")
  for name, count in stock:
    log(f'${name}: ${count}')
  log(stock.has("coffee"))
  log(stock.get("missing") ?: 0)
  log(stock.keys().join(", "))
```

```output
tea: 4
cocoa: 1
false
0
tea, cocoa
```

- An empty map needs types: `Map<str, int>()`. Pairs infer them:
  `Map("tea": 3)` has a string key and integer value. A key expression
  uses parentheses, as in `Map((name): 3)`; a bare `name:` is not a key.
- Replacing a value preserves its key's place. `keys()`, `values()`, and
  `entries()` return lists; `for key in stock` visits keys alone.

## Optional values and narrowing

Optionality is a union with `null`, not an `Option` wrapper. `?:` supplies
a fallback, `?.` conditionally calls a method, and a successful `is` or
`:=` guard narrows the value for the guarded code.

```ts lsc
fn main[log]():
  nickname: str | null = null
  log(nickname ?: "guest")
  log(nickname?.upper() ?: "no nickname")

  // := binds only when get returns a non-null element.
  if chosen := ["tea", "coffee"].get(1):
    log(chosen.upper())
  score: int in 0..100 | null = 42
  if score is int: log(score + 1)

  // Assign a default only when the binding still holds null.
  let cached: str | null = null
  now cached ?= "loaded"
  now cached ?= "ignored"
  log(cached ?: "empty")
```

```output
guest
no nickname
COFFEE
43
loaded
```

- `null ?: "guest"` produces `"guest"`; `"Ada" ?: "guest"` produces
  `"Ada"`. Fallbacks can exit early: `value ?: return null` returns when
  no value exists, leaving the rest of the function narrowed.
- `!` propagates errors, not nulls. Optional values and errors are distinct:
  use `?:` for a missing element and `catch` for a failed operation.

## Tagged unions and exhaustive dispatch

Unions can combine data-bearing structs and fieldless cases. Unlike a
class hierarchy, a closed union lets the checker require every alternative
to be handled where you dispatch on it.

```ts lsc
struct Found:
  title: str

struct Redirect:
  destination: str

type SearchResult = Found | Redirect | .missing

fn describeResult(result: SearchResult) -> str:
  // Each arm narrows result, so only that variant's fields are visible.
  if result:
    | is Found: "found: " + result.title
    | is Redirect: "go to: " + result.destination
    | == .missing: "not found"

fn main[log]():
  results: List<SearchResult> = [
    Found(title: "Language tour"),
    Redirect(destination: "/guide"),
    .missing
  ]
  for result in results:
    log(describeResult(result))
```

```output
found: Language tour
go to: /guide
not found
```

- `.missing` is a case value, not an untyped string. `type` also declares
  aliases, such as `type UserId = int in 1..1000000`; it is not a class.
- A pipe-case `if` covers all members or ends with `| else:`. Adding a
  member to a closed union can therefore reveal all incomplete dispatches.

## Structs, defaults, and methods

Structs are nominal value types, constructed with named fields. Methods
live inside the struct; changing a receiver requires both `mut self` in
the signature and `now` at the call.

```ts lsc
struct Counter:
  count: int in 0..1000
  label: str = "visits"

  fn shown(self) -> str:
    self.label + "=" + self.count.text()

  fn bump(mut self):
    // Save the field to give the range checker a stable subject.
    count = self.count
    if count < 1000: now self.count = count + 1

fn main[log]():
  mut counter = Counter(count: 0)
  now counter.bump()
  log(counter.shown())
  // Struct spread makes a modified copy, leaving the original alone.
  renamed = Counter(...counter, label: "requests")
  log(renamed.shown())
  log(counter == Counter(count: 1))
```

```output
visits=1
requests=1
true
```

- Plain parameters and `self` are copies. Pass a mutable argument with
  `mut value` when a function's parameter explicitly takes `mut`.
- A `mut` field can change even through a plain binding; ordinary fields
  require a mutable binding or receiver. Mutability is shallow, not a
  blanket permission to change everything reachable from a value.
- Recursive structs use `List<Node>` or `Map<K, Node>` indirection; a
  directly recursive `next: Node | null` field is rejected.

## Interfaces and generics

Interfaces describe methods; generic bounds choose nominal or structural
conformance. `T: Shape` requires a declared `impl Shape`, while
`T fits Shape` accepts any type with the required methods.

```ts lsc
interface Shape:
  fn area(self) -> int

struct Square impl Shape:
  side: int in 0..100

  fn area(self) -> int:
    self.side * self.side

struct Rectangle:
  width: int in 0..100
  height: int in 0..100

  fn area(self) -> int:
    self.width * self.height

fn measure<T fits Shape>(shape: T) -> int:
  shape.area()

struct Pair<A, B>:
  first: A
  second: B

fn main[log]():
  // Rectangle needs no nominal impl for this structural generic bound.
  log(measure(Rectangle(width: 3, height: 4)))
  boxed: Shape = Square(side: 5) as Shape
  log(boxed.area())
  log(Pair(first: 1, second: "one").second)
```

```output
12
25
one
```

- `as Shape` constructs an interface value; generic calls can instead keep
  the concrete type. Generic structs and interfaces can have type bounds.
- Built-in interfaces include `Text` (`text()`), `Order` (`compare`),
  `Key`, and `Iterator<T>` (`next`). Declaring `impl Text` opts a custom
  struct into interpolation; merely having a same-named method does not.

## Errors are values, propagation is explicit

An `error struct` joins a function's return union. There are no exceptions
or implicit stack unwinds: `!` returns an error to the caller, while
`catch` replaces an error with a local fallback.

```ts lsc
error struct MissingItem:
  name: str

fn priceOf(catalog: Map<str, int>, name: str) -> int | MissingItem:
  catalog.get(name) ?: return MissingItem(name: name)

fn quote(catalog: Map<str, int>, name: str) -> str | MissingItem:
  // The return type promises to propagate MissingItem if lookup fails.
  price = priceOf(catalog, name)!
  price.text() + " cents"

fn main[log]() -> null | MissingItem:
  catalog = Map("tea": 250)
  log(quote(catalog, "tea")!)
  log(quote(catalog, "coffee") catch "unavailable")
  result = priceOf(catalog, "cocoa")
  if result is MissingItem: log("missing: " + result.name)
  null
```

```output
250 cents
unavailable
missing: cocoa
```

- With no fields, write `error struct InvalidInput {}`. A plain `struct`
  in a union is data, not an error, so `!` does not propagate it.
- Errors cannot be silently dropped. Handle one, propagate it with `!`,
  or explicitly ignore it with `_ = operation()`. `main` may return an
  error; that prints a trace to stderr and exits with status 1.
- `int.parse("oops") catch 0` produces `0`; `int.parse("42") catch 0`
  produces `42`. `?:` does not catch `ParseError`. When handling a union
  containing both errors and null, `value catch fallback ?: other`
  handles the error first, then the missing value.
- There is no general `panic` or `assert`; validate with `if` and return
  a typed error. Allocation exhaustion and external process termination
  still impose real limits; compile-time proofs are not an OS guarantee.

## Functions, closures, and named arguments

Function results are annotated, and the last expression supplies the value.
Closures infer their parameter types; use named arguments where the label
explains a call better than position alone.

```ts lsc
fn greeting(name: str, punctuation: str = "!") -> str:
  "hello, " + name + punctuation

fn total(...values: List<int in 0..100>) -> int:
  let sum = 0
  for value in values:
    // The number of inputs is unbounded even though each input is small.
    now sum = sum.add(value, saturate)
  sum

fn main[log]():
  log(greeting("Ada", punctuation: "."))
  extras: List<int in 0..100> = [3, 4]
  log(total(1, 2, ...extras))
  suffix = " cents"
  // Captures can be read without threading them through every callback.
  shown = [10, 20].map(n => n.text() + suffix)
  log(shown.join("; "))
  pairs = [("long", 4), ("a", 1)]
  ordered = pairs.sortedBy(((label, _)) => label)
  for label, count in ordered:
    log(f'${label}=${count}')
```

```output
hello, Ada.
10
10 cents; 20 cents
a=1
long=4
```

- `...values` collects rest arguments; `...extras` spreads an existing
  list into a call. Closures use `x => expression`, `(x, y) => expression`,
  or `=> expression` for no parameters.
- `each(xs): x =>` passes a trailing block. Its `return`, `!`, `break`,
  and `continue` can act on the caller, unlike an ordinary closure.
- A function returning `Seq<T>` can `yield` values lazily. For example,
  `fn one() -> Seq<int>: yield 1` produces a sequence whose `.collect()`
  is `[1]`. Iteration works with lists, maps, sequences, and iterators.

## Modules and multi-file programs

A directory is a module; its `.lsc` files share a namespace. Imports are
file-local, so moving a function does not silently inherit another file's
imports. Public declarations opt in with `pub`.

```ts lsc
import geometry

fn main[log]():
  point = geometry.Point(x: 3, y: 4)
  log(geometry.squaredLength(point))
// file: geometry/point.lsc
pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

// Explicit ranges make both multiplications and the addition safe.
pub fn squaredLength(point: Point) -> int:
  point.x * point.x + point.y * point.y
```

```output
25
```

- Split at the `// file:` marker: the first part is `main.lsc`, the
  second is `geometry/point.lsc`. Run the directory with `lsc run .`,
  rather than passing only `main.lsc`.
- `import geometry.{Point}` imports a named declaration; `import a/b`
  refers to a nested module. `pub(package)` shares only within a package.
- Standard packages such as `lsc/json`, `lsc/http`, and `lsc/regex` ship
  with the compiler. A local dependency can be supplied with `--dep
  mylib=../mylib`; package manifests and registry locking are described
  in the [reference](reference.md#libraries).

## Tests are ordinary code with checked results

The testing library returns typed failures, so `!` turns a failed check
into a failed program. This standalone example runs the same way as the
others; unit-test blocks are shown immediately after it.

```ts lsc
import lsc/testing

fn countWords(text: str) -> int:
  let count = 0
  for word in text.split(" "):
    if word != "": now count = count.add(1, saturate)
  count

fn main[log]() -> null | testing.Failure:
  testing.expectEqual(countWords("hello  world"), 2)!
  testing.expectEqual(countWords(""), 0)!
  log("word counts passed")
  null
```

```output
word counts passed
```

Put this fragment in `words.test.lsc` beside the function's source:

```ts lsc-fragment
import lsc/testing.{expectEqual}

describe "countWords":
  it "skips empty fields":
    expectEqual(countWords("hello  world"), 2)!
```

- Run `lsc test .`. It discovers `*.test.lsc` files, standalone
  `test_*.lsc` programs, and `tests/` folders. `describe` groups setup;
  each `it` runs independently. Ordinary builds omit test blocks.
- Checks name the source location and compared values on failure.
  `lsc test --filter words` selects matching tests; `lsc doc testing`
  explains discovery and runner options.

## Capabilities and files

Capability lists are an authority boundary, not just documentation. A
helper accepting `fs.write` has no permission to read files; its caller
can further restrict the write capability to a directory.

```ts lsc
fn save[fs.write](path: str, text: str) waits -> null | IoError:
  await fs.writeText(path, text)!
  null

fn main[fs, env, args, clock, log]() waits -> null | IoError:
  // Use a fresh directory so the example never overwrites a user's file.
  made = fs.makeTempDir("guide-").await
  dir = made!
  path = dir + "/note.txt"
  // save has write access only within this directory, not main's full fs.
  saved = save[fs.under(dir)](path, "hello\n").await
  saved!
  text = fs.readTextStrict(path).await
  log(text!.trim())
  names = fs.list(dir).await
  log(names!.length())
  log(clock.nowMs() > 0)
  log(args.list().length())
  // Avoid printing environment data; only test an absent, example-only name.
  log(env.get("LSC_GUIDE_UNSET_EXAMPLE")! ?: "unset")
  await fs.remove(path)!
  await fs.removeDir(dir)!
  null
```

```output
hello
1
true
0
unset
```

- Waiting functions declare `waits` after their parameter list. `await`
  marks each suspension at the call site; a capability does not itself
  replace the wait marker. Logging is a deliberate nonwaiting exception.
- File operations return unions with `IoError`; the examples wait for
  the result and propagate its error explicitly. `readTextStrict` rejects
  invalid UTF-8 instead of silently replacing bytes; `readBytes` returns
  raw `Bytes` when text decoding is not appropriate.
- Common capabilities include `fs`, `env`, `args`, `clock`, `log`,
  `task`, `proc`, `net`, `listen`, and `stdio`. A helper with none of
  them cannot read the environment or open a socket. Narrowings include
  `fs.read.under(dir)`, `proc.only(path)`, and `net.only(host, Port(443))`.
- `args.list()` returns the arguments after the program path (under
  `lsc run`, pass program arguments after `--`); `clock.nowMs()` returns
  a timestamp. The output above assumes no program arguments and no
  environment variable named `LSC_GUIDE_UNSET_EXAMPLE`.

## Tasks and explicit suspension

`task` starts concurrent work and requires the `task` capability. Tasks
belong to a scope, rather than being untracked background jobs; every
handle must be accounted for and scope exit waits for owned work.

```ts lsc
fn tally(values: List<int in 0..100>) -> int:
  let sum = 0
  for value in values:
    now sum = sum.add(value, saturate)
  sum

fn show[log](label: str, value: int):
  // This helper can log, but cannot launch tasks or access files.
  log(f'${label}: ${value}')

fn main[log, task]() waits:
  morning = task tally([10, 20])
  evening = task tally([5, 15])
  // Both tasks have started before either wait. Output order is deliberate.
  morning_total = morning.await
  evening_total = evening.await
  show("morning", morning_total)
  show("evening", evening_total)
```

```output
morning: 30
evening: 20
```

- `await handle` waits; `handle.await` can wait inside an expression.
  Waiting on a pure function that has nothing to wait for is an error.
  A function that suspends says `waits`, even without disk or network IO.
- `tasks.all:` and `tasks.settle:` are structured task blocks. On failure,
  `all` asks sibling tasks to stop; `settle` lets them finish. Cancellation
  is cooperative at waiting points, not arbitrary interruption of a pure
  computation. A task's own children finish before that task ends.
- See [the task reference](reference.md#tasks-channels-and-services) for
  deadlines, cancellation, and native/JavaScript scheduling differences.

## Channels and selection

A `Channel<T>` transfers values between tasks, with optional buffering.
Sends can fail with `ChannelClosed`; receives yield `null` once the channel
is closed and empty. `select` chooses one operation that can proceed.

```ts lsc
fn produce(channel: Channel<str>) waits:
  _ = channel.send("tea").await
  _ = channel.send("coffee").await
  now channel.close()

fn main[task, log]() waits:
  channel = Channel<str>(capacity: 2)
  producer = task produce(channel)
  // Binding after await leaves null handling separate and easy to see.
  first = channel.receive().await
  second = channel.receive().await
  await producer
  log((first ?: "closed") + ", " + (second ?: "closed"))
  // Closed-and-empty receives are ready immediately; no clock is needed.
  select:
    await channel.receive():
      log("channel drained")
    else:
      log("not ready")
```

```output
tea, coffee
channel drained
```

- The producer explicitly discards send errors here because it owns the
  only closer and closes only after sending. In application code, handle
  `ChannelClosed` when a receiver may close early.
- Each select arm waits on its operation; `else`, if present, is last
  and makes selection nonblocking. Without it, the task waits until an
  arm can proceed. Only the winning arm takes a value.
- For an unknown-length stream, repeatedly bind `value =
  channel.receive().await`, then stop on null.

## Services serialize state

A service holds state and processes one call at a time. Callers wait for
service methods; the serialization boundary is explicit, unlike putting a
hidden mutex inside an otherwise ordinary-looking helper.

```ts lsc
service Counter:
  let count: int in 0..1000 = 0

  fn add(amount: int in 0..10) -> int:
    if count < 990: now count = count + amount
    count

fn main[log]() waits:
  counter = Counter()
  first = counter.add(3).await
  second = counter.add(4).await
  log(first)
  log(second)
```

```output
3
7
```

- Service methods see the service's `let` fields. Every update still
  needs `now`; serialization is not a license for implicit mutation.

## Bytes, units, and exact money

Use `Bytes` for binary data, units for dimensioned counts, and `Money`
for currency values. None relies on an implicit string conversion or a
floating-point approximation of decimal currency.

```ts lsc
fn main[log]():
  bytes = "hi".bytes()
  log(bytes.hex())
  // A byte is uint8, not int. Decoding UTF-8 can return Utf8Error.
  log(int(bytes.get(1) ?: 0))
  log(bytes.text() catch "invalid UTF-8")
  log(2_s.to(ms))
  log(1500_ms.to(s, truncate))
  price = 19.99_usd
  log(price * 3)
  // Splitting preserves the exact total, including the leftover cent.
  log(10.00_usd.split(3).map(part => part.text()).join(", "))
```

```output
6869
105
hi
2000 ms
1 s
59.97 usd
3.34 usd, 3.33 usd, 3.33 usd
```

- Byte indexing needs the same bounds proof as a list. `bytes.text()`
  returns `str | Utf8Error`. Codec methods include `u32Be(offset)` and
  `now buffer.pushU32Be(value)`; use an explicit endian order for formats.
- Built-in units cover byte sizes and time. `3_mb + 4_mb` produces
  `7 mb`; adding `3_mb` to `4_ms` is a type error. Converting to a coarser
  unit needs a rounding mode, as above, so discarded precision is visible.
- Money stores an exact integer number of minor units: `19.99_usd.minor()`
  produces `1999`. Currencies do not mix. Ratio calculations name their
  rounding rule, such as `halfEven`; money division uses `mulRatio` or
  `split` instead of the `/` operator.

## What the compiler catches

These are intentionally invalid programs. Each `// error:` names the
message the documentation tests check; each `// fix:` gives a repair.
They fail before execution rather than leaving a surprise for a rare
production input.

### Arithmetic without a proof

```ts lsc-error
// build: prod
// error: cannot prove that `+` does not overflow `int`
// fix: bound n with `int in 0..1000`, guard it, or use `n.add(1, saturate)`.
fn next(n: int) -> int:
  n + 1
fn main(): pass
```

With `n: int in 0..1000`, `n + 1` has a provable maximum of `1001`.

### Indexing without a proof

```ts lsc-error
// error: cannot prove that `xs[i]` is in bounds
// fix: use `xs.get(i) ?: 0`, or guard both the lower and upper bounds.
fn at(xs: List<int>, i: int) -> int:
  xs[i]
fn main(): pass
```

`[10].get(2) ?: 0` produces `0`. A successful bounds guard permits bracket
indexing without introducing a fallible runtime access.

### Mutation without its marker

```ts lsc-error
// error: `count` is already declared; use `now count = ...` to reassign it
// fix: write `now count = 2` to make the reassignment explicit.
fn main[log]():
  let count = 1
  count = 2
  log(count)
```

`let` permits reassignment; it does not make the marker optional. The
repaired program logs `2`.

### A helper without the required capability

```ts lsc-error
// error: `log.info` needs `log`; `announce` does not hold it
// fix: declare `fn announce[log]()` and grant log at each caller.
fn announce():
  log("ready")
fn main(): pass
```

Adding `[log]` grants logging, not file or network access. A capability
signature is enforced along the call chain, not inferred as ambient power.

### Different integer widths

```ts lsc-error
// error: expected `int`, found `uint8`
// fix: convert the byte with `int(byte)`; the repaired result is 7.
fn main[log]():
  byte: uint8 = 7
  number: int = byte
  log(number)
```

A width conversion is explicit even when it is lossless. The same rule
keeps an accidental mix of float, unit, or currency types from silently
changing a calculation's meaning.

## Next steps

- `lsc doc` lists reference topics; `lsc doc strings` or `lsc doc tasks`
  prints one, and `lsc doc guide` prints this entire tour offline.
- [The reference](reference.md) specifies syntax, capabilities, collection
  methods, standard libraries, and commands. [The complete guide](lightscript-complete.md)
  adds more examples and edge cases; [examples/](../examples/) contains
  programs to build on rather than disconnected syntax fragments.
- [JavaScript targets](j1-js-backend.md) explains `--target node`, `js`,
  and `dom`; [editor setup](../editors/README.md) covers syntax highlighting.
- [Upgrade notes](upgrading/) document breaking changes. `lsc fix` applies
  mechanical repairs and `lsc migrate` records a compiler upgrade. Expect
  evolution: the language is young, and compatibility is not frozen.
