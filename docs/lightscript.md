# LightScript in one page

LightScript is a compiled language with Python-like indented blocks.
The compiler proves arithmetic cannot overflow and indexes stay in
bounds, and functions declare what they touch (such as files or the
network). Run `lsc doc guide` for this page, or `lsc doc` for
`docs/reference.md`.

## Hello world

```lsc
fn main[log]():
  _ <= log.out("hello")
```

```output
hello
```

1. Save it as `main.lsc` and run `lsc run main.lsc`. Execution starts
   at `main`. `[log]` lists the capabilities the function uses
   (`log.out` writes stdout, `log.err` stderr). `<=` waits for
   something that can wait, such as output, and `_ <=` drops its
   result. `!` passes an error up to the caller. Errors explains `!`,
   Tasks, channels and services explains `<=`, and Capabilities and
   files explains `[log]`.

## Program shape

```lsc
// A comment. A block is indented two spaces.
fn limit() -> int:
  3

fn greet(name: str) -> str:
  "hello, " + name

fn main[log]():
  _ <= log.out(greet("ada"))
  if limit() > 2: _ <= log.out("one line")
```

```output
hello, ada
one line
```

1. A block evaluates to its last expression, or use `return x`.
2. Files hold only declarations: `fn`, `struct`, `type`, `interface`,
   `service`, `const limit = 64` and `import`.
3. Use camelCase for functions and snake_case for parameters, fields
   and bindings, or `lsc` warns.

## Values and bindings

```lsc
fn main[log]():
  name = "ada"
  let count = 0
  now count = count + 1
  mut xs: List<int in 0..9> = [1, 2]
  now xs.push(3)
  _ <= log.out(f'${name} ${count} ${xs.length()}')
  (label, n) = ("x", 9)
  _ <= log.out(label + n.text())
  _ <= log.out(0xff + 0b1 + 1_000)
```

```output
ada 1 3
x9
1256
```

| Form | Meaning |
| --- | --- |
| `x = e` | Immutable binding. |
| `let x = e` | Reassignable with `now x = e2`. |
| `mut xs = e` | Mutable in place (struct, List, Map or Bytes). |
| `let mut x = e` | Reassignable and mutable in place. |
| `x: T = e` | Binding with explicit type `T`. |

1. Every change starts with `now`: `now x = ...`, `now xs.push(...)`,
   `now m["k"] = v`. There is no `+=` or `++`. Use `let` for `str` and
   numbers (`mut` does not apply). `int in 0..9` is a range type (see
   Integers and ranges).
2. Only `f'...'` interpolates `${expr}`; bare `{x}` is an error,
   `\{x}` keeps braces, and `raw'...'` keeps backslashes. `.text()`
   converts to `str`.
3. Destructure tuples to read them (`pair.0` is an error):
   `(a, b) = pair`, `ps.sortedBy(((n, _)) => n)`,
   `for i, (k, v) in xs.enumerate():`, or `(a, b) <= f()`.

## Control flow

```lsc
fn sign(n: int) -> int:
  if n < 0: -1 elif n == 0: 0 else: 1

fn load(n: int) -> str:
  if n:
    | > 5: "busy"
    | == 0: "idle"
    | else: "ok"

fn tier(cents: int) -> str:
  if:
    | cents > 100_000: "gold"
    | else: "basic"

fn main[log]():
  _ <= log.out(sign(-5))
  _ <= log.out(load(9) + " " + load(0) + " " + tier(5))
  label = if sign(3) > 0: "pos" else: "neg"
  _ <= log.out(label)
  _ <= log.out(not (1 > 2) and (true or false))
  let i = 0
  while i < 10:
    now i = i + 3
    if i == 6: continue
    if i > 7: break
  _ <= log.out(i)
  xs = ["a", "b"]
  for j in xs.indices():
    _ <= log.out(j.text() + xs[j])
```

```output
-1
busy idle basic
pos
true
9
0a
1b
```

1. `if` is an expression. Pipe-case `if` takes arms like `| > 5:`,
   `| == 0:`, `| is T:` (see Unions) and `| else:`. There is no
   `match`, `switch` or `enum`.
2. Boolean operators are `and`, `or` and `not`.
3. Count with `for i in a.until(b):` (to `b-1`), `a.through(b)`,
   `xs.indices()` or `n.times():`. Write `for i, x in xs.enumerate():`
   instead of `for i, x in xs`.
4. `for x in xs` takes a List, Map, `Seq` (see Recursive types and
   generators) or Iterator. `xs.each(): x =>` takes the same, without
   `break` or `continue`.
5. A `while` loop that cannot end is an error (its condition reads
   unchanging bindings and nothing leaves via `break`, `return`, `!`
   or `yield`). Loop forever with `while true:`.

## Functions and closures

```lsc
struct Point:
  x: int in 0..100
  y: int in 0..100

fn grow(mut p: Point):
  now p.x = 50

fn sum(...xs: List<int in 0..100>) -> int:
  let t = 0
  for x in xs:
    now t = t.add(x, saturate)
  t

fn divmod(a: int in 0..100, b: int in 1..10) -> (int, int):
  (a / b, a % b)

fn main[log]():
  mut here = Point(x: 1, y: 2)
  grow(mut here)
  _ <= log.out(here.x)
  ys: List<int in 0..100> = [4, 5]
  _ <= log.out(sum(1, 2, ...ys))
  (q, r) = divmod~
    17
    b: 5
  _ <= log.out(q.text() + " " + r.text())
  base = 10
  addBase = x => x + base
  _ <= log.out(addBase(1))
  _ <= log.out([4, 1, 3].sortedWith((a, b) => b.compare(a)).get(0) ?: 0)
```

```output
50
12
3 2
11
4
```

1. A `mut` parameter changes the caller's value, as in `grow(mut here)`.
2. `...xs` is a rest parameter, and `...ys` spreads a list into it.
3. Closures are untyped: `x => e`, `(a, b) => e` or `=> e`; `.name`
   means `x => x.name`. A trailing block parameter like
   `body: (int) -> unit` is called as `each(xs): x => _ <= log.out(x)`,
   and its `return`, `!`, `break` and `continue` act on the caller.
4. If your function shares a built-in method's name (like `get` on a
   List) and takes that receiver too, `lsc` refuses `xs.get(...)` so
   the built-in cannot win silently; call `get(xs, ...)` or rename it.
5. `f~` at the end of a line opens an argument group: each deeper line
   is an argument, with no `)` to close. The example's `saturate`
   clamps overflow (see Integers and ranges), and `?:` gives a fallback
   on `null` (see Optional values).

## Integers and ranges

```lsc
type Score = int in 0..100

fn double(n: Score) -> int:
  n * 2

fn sum(xs: List<int>) -> int:
  let t = 0
  for x in xs:
    now t = t.add(x, saturate)
  t

fn main[log]():
  _ <= log.out(double(21))
  _ <= log.out(sum([1, 2, 3]))
  let i = 0
  while i < 10:
    now i = i + 1
  _ <= log.out(i)
  n = int.parse("41")
  if n is int and n < 1000: _ <= log.out(n + 1)
  big = 9_223_372_036_854_775_807
  _ <= log.out(big.add(1, saturate))
  _ <= log.out(big.add(1, checked) ?: -1)
  _ <= log.out(300.to(uint8, wrap))
  b: uint8 = 7
  _ <= log.out(int(b) + 1)
  _ <= log.out(-7 / 2)
  _ <= log.out(-7 % 3)
```

```output
42
6
10
42
9223372036854775807
-1
44
8
-3
-1
```

1. `int` is 64-bit, and `int in 0..100` is an inclusive range type.
   Other widths are `int8` to `int128` and `uint8` to `uint128`.
2. The compiler must prove `+`, `-`, `*`, `-a` and `abs()` cannot
   overflow and divisors are non-zero. Otherwise:
   1. Give a range type: `n: int in 0..1000`.
   2. Guard it: `if n < 1000: now n = n + 1`.
   3. Name the overflow: `a.add(b, saturate)`, `a.sub(b, wrap)` or
      `a.mul(b, checked)` (returns `T | null`).
3. Summing an unranged `List<int>` needs `add(x, saturate)`; a loop
   counter bounded by `while` does not.
4. Widths do not mix. Use `int(b)` when the value always fits, or
   `x.to(T, wrap)`, `saturate` or `checked`.
5. `/` and `%` truncate toward zero. Integers also have `abs()`,
   `min(x)`, `max(x)` and bitwise methods: `bitAnd`, `bitOr`, `bitXor`,
   `bitNot`, `shiftLeft(n, wrap)` and `shiftRight(n)`.

## Strings

```lsc
fn main[log]():
  s = "Hello, World"
  _ <= log.out(s.length())
  _ <= log.out(s.indexOf(",") ?: -1)
  _ <= log.out(s.slice(0, 5) ?: "")
  _ <= log.out(s.replace("World", "there"))
  _ <= log.out(s.contains("World") and s.startsWith("He"))
  _ <= log.out(s.split(", ").length())
  _ <= log.out(" x ".trim().upper())
  let out = ""
  for c in "abc".chars():
    now out = c + out
  _ <= log.out(out)
  _ <= log.out("n=" + 42.text())
  n = int.parse("-42")
  if n is int: _ <= log.out(n)
  text = "
    two
      lines
  "
  _ <= log.out(text)
```

```output
12
5
Hello
Hello, there
true
2
X
cba
n=42
-42
two
  lines
```

1. `length()`, `indexOf` and `slice` count UTF-8 bytes; `chars()`
   splits into code points.
2. Strings cannot be indexed; use `slice`, `chars()` or `bytes()`.
3. `"a" + 1` is an error; write `"a" + 1.text()`.
4. `int.parse(s)` returns `int | ParseError` (optional sign and ASCII
   digits only).
5. Multi-line strings drop common indentation and first and last line
   breaks.

## Lists

```lsc
fn main[log]():
  mut xs: List<int in 0..9> = [3, 1, 2]
  now xs.push(4)
  _ <= log.out(xs.length())
  _ <= log.out(xs.get(9) ?: -1)
  if xs.length() > 0: _ <= log.out(xs[0])
  i = 1
  if i < xs.length(): now xs[i] = 7
  last = now xs.pop()
  _ <= log.out(last ?: -1)
  _ <= log.out(xs.contains(7))
  _ <= log.out(xs.sorted() == [2, 3, 7])
  let total = 0
  for d in xs.map(x => x * 2):
    now total = total.add(d, saturate)
  _ <= log.out(total)
  _ <= log.out([for x in xs: if x > 2: x].length())
  words = ["pear", "fig", "apple"]
  _ <= log.out(words.sortedBy(w => w.length()).get(0) ?: "")
  if [first, ...rest] := words: _ <= log.out(first + " " + rest.length().text())
```

```output
4
-1
3
4
true
true
24
2
fig
pear 2
```

1. `xs.get(i)` returns `T | null` and needs no proof.
2. `xs[i]` requires proof that `0 <= i < xs.length()` (an `if` or
   `while` guard while neither changes). `xs` must be a local name;
   bind a field first (`items = self.items`).
3. List methods are `length`, `get`, `slice`, `contains`, `concat`,
   `map`, `parallelMap`, `sorted`, `sortedBy`, `sortedWith`, `push`,
   `tryPush`, `pop`, `insert`, `remove` and `reserve`.
4. A List has no `text()`; use `join`.
5. `[for x in xs: if c: x]` filters. For several conditions in one
   item, write `| c: x` arms under `if:`; there is no `elif` here.

## Maps

```lsc
fn main[log]():
  mut ages = Map<str, int>()
  now ages["ana"] = 31
  now ages["bo"] = 40
  _ <= log.out(ages.get("ana") ?: 0)
  _ <= log.out(ages.has("cy"))
  now ages.remove("bo")
  for name, age in ages:
    _ <= log.out(name + "=" + age.text())
  mut counts = Map("a": 1)
  c = counts.get("a") ?: 0
  if c < 1000: now counts["a"] = c + 1
  _ <= log.out(counts.get("a") ?: 0)
  _ <= log.out(counts.keys().length())
```

```output
31
false
ana=31
2
1
```

1. `Map("ana": 31, "bo": 40)` builds a Map from `key: value` pairs. A
   key can be any value except a bare name: `ana: 31` is an error,
   `"ana": 31` uses the string, and `(ana): 31` uses the binding.
2. Types are inferred from pairs, or write `Map<str, int | null>("a": 1)`.
   An empty Map is `Map<str, int>()`; `Map(xs)` takes a List of
   `(key, value)` tuples.
3. Maps keep insertion order; a repeated key keeps its first place and
   last value. `for k in m` gives the keys.
4. Keys can be integers, `str`, bool, tuples of them, or structs
   declared `impl Key`.
5. `m.keys()`, `m.values()` and `m.entries()` return Lists.

## Structs and methods

```lsc
struct Counter:
  mut count: int in 0..1000
  label: str = "hits"

  fn shown(self) -> str:
    self.label + "=" + self.count.text()

  fn bump(mut self):
    c = self.count
    if c < 1000: now self.count = c + 1

struct Rect:
  w: int in 0..100
  h: int in 0..100

fn main[log]():
  mut c = Counter(count: 0)
  now c.bump()
  _ <= log.out(c.shown())
  p = Rect(w: 1, h: 2)
  q = Rect(...p, w: 9)
  _ <= log.out(q.w * q.h)
  _ <= log.out(p == Rect(w: 1, h: 2))
```

```output
hits=1
18
true
```

1. Construct structs with named fields; `Rect(...p, w: 9)` copies the
   rest. Defaults may call pure functions. `fn new` builds a struct
   with `Self(...)`.
2. A `mut` field changes through any binding. `mut` is shallow: other
   fields change only on a `mut` binding, `mut self` or `mut`
   parameter. Plain parameters, `self` and `for` variables are copies.
   Methods changing their receiver take `mut self` (`now c.bump()`).
3. `==` compares structs, tuples and lists by value.
4. `Secret<str>` prints, logs and interpolates as `(secret)`. Make one
   with `Secret(x)`, read it with `s.reveal()`, and run
   `lsc doc secrets` for its write rules.

## Optional values

```lsc
fn main[log]():
  name: str | null = null
  _ <= log.out(name ?: "anon")
  _ <= log.out(name?.upper() ?: "none")
  let cached: int | null = null
  now cached ?= 5
  _ <= log.out(cached ?: 0)
  x: int in 0..9 | null = 3
  if x is int: _ <= log.out(x + 1)
  if (k := [4, 5].get(1)) and k > 4: _ <= log.out(k)
  _ <= log.out([name?, "z"].length())
```

```output
anon
none
5
4
5
1
```

1. `T | null` is the optional type; there is no `T?` or `Option`.
2. `a ?: b` gives `b` when `a` is null. `a?.f()` calls `f` only when
   `a` is not null, and `now x ?= v` assigns `v` only when `x` is null.
3. `x is T` narrows `x`. In an `if` or `while` condition, `:=` binds a
   name and fails the condition on null.
4. `e?` inside a list literal skips the item when `e` is null.
5. `xs.get(0)`, `xs.last()`, `s.slice(i, j)`, and `stack.pop()` can
   return `null`, so write `xs.get(0) ?: ""`. `!` is for errors, not
   `null`.

## Errors

```lsc
// exit: 1
error struct TooBig:
  limit: int

error struct Missing:
  key: str

fn check(n: int in 0..100) -> int in 0..100 | TooBig:
  if n > 50: return TooBig(limit: 50)
  n

fn twice(n: int in 0..100) -> int | TooBig:
  v = check(n)!
  v * 2

fn lookup(m: Map<str, int>, key: str) -> int | Missing:
  v = m.get(key) ?: return Missing(key: key)
  v

fn main[log]() -> null | TooBig:
  _ <= log.out(twice(10)!)
  r = twice(60)
  if r is TooBig: _ <= log.out("limit " + r.limit.text())
  l = lookup(Map("a": 1), "b")
  if l is Missing: _ <= log.out("missing " + l.key)
  twice(99)!
  _ <= log.out("not reached")
  null
```

```output
20
limit 50
missing b
```

1. `error struct` declares an error type, returned as part of a union.
   There are no exceptions and no `Result`.
2. `e!` unwraps `e` or returns its error, which the function's return
   type must include. Errors are never dropped silently: write `f()!`
   to propagate one or `_ = f()` to ignore it.
3. `main` can return errors or an `int in 0..255` exit status. An error
   returned from `main` prints its trace to stderr and exits with
   status 1.
4. `e catch d` gives `d` when `e` is an error, so `b.text() catch ""`
   is a `str`. `?:` never catches errors, and `catch` binds tighter, so
   `v catch d ?: d` handles both.
5. There is no `assert` or `panic`; check with `if` and return an error.
6. Built-in errors include the `IoError` family (such as
   `NotFoundError(message, path)`), `TreeError(message, path)`,
   `Utf8Error`, `ParseError`, `ChannelClosed`, `NotFinite`, and
   `OutOfRange`.
7. Declare an error family with `error interface F:` and join it with
   `error struct E impl F:`.

## Capabilities and files

```lsc
fn save[fs.write](path: str, text: str) -> null | IoError:
  await fs.writeText(path, text)!
  null

fn main[fs, log, clock, env, args]() -> null | IoError:
  made <= fs.makeTempDir("doc-")
  dir = made!
  path = dir + "/note.txt"
  r <= save[fs.under(dir)](path, "hello\n")
  r!
  text <= fs.readTextStrict(path)
  _ <= log.out(text!.trim())
  names <= fs.list(dir)
  _ <= log.out(names!.length())
  info <= fs.info(path)
  _ <= log.out(info!.size)
  _ <= log.out(clock.nowMs() > 0)
  _ <= log.out(env.get("LSC_NO_SUCH_VAR")! ?: "unset")
  _ <= log.out(args.list().length())
  await fs.remove(path)!
  await fs.removeDir(dir)!
  null
```

```output
hello
1
6
true
unset
0
```

1. A function lists the capabilities it uses in brackets, such as
   `fn save[fs.write]`. Its caller must hold them; `main` gets them
   from the OS.
2. The capabilities are `fs` (`fs.read`, `fs.write`), `log`
   (`log.stdout`, `log.stderr`), `clock`, `random`, `task`, `proc`,
   `net`, `listen`, `args`, `env`, `stdio`, `signals`, `mem`, `gpu`,
   `camera`, and `cpu`.
3. A caller can pass a narrowed capability, such as
   `save[fs.under(dir)](...)`. Other narrowings are `fs.read.under(p)`,
   `proc.only(path)`, `net.only(host, Port(80))`, and `mem.split(n)` to
   allow at most `n` bytes in total.
4. Read text with `fs.readTextStrict(path)` (`str | IoError`) or bytes
   with `fs.readBytes`. Other file calls are `fs.writeText`,
   `fs.writeBytes`, `fs.appendText`, `fs.list`, `fs.info`, `fs.makeDir`
   (with `mode: 0o755`), `fs.rename`, and `fs.remove`. Each waits and
   returns `T | IoError`, while `fs.removeTree` returns
   `null | TreeError`. `fs.list` and `env.get` fail on non-UTF-8 text;
   use `fs.listRaw` and `env.getRaw` to get `Bytes`.
5. `fs.exists(path)` returns `bool | IoError`, and is `false` only when
   nothing exists at that path. There is no `args.get`
   or `clock.now`; use `args.list().get(i)` and `clock.nowMs()`.
6. Both bounds in `x <= random.int(0, 99)` must be integer literals.
7. A capability like `fs?` is optional: check `fs != null` or write
   `fs?.op()`.

## Unions

```lsc
struct Circle:
  radius: int in 0..1000

struct Square:
  side: int in 0..1000

type Shape = Circle | Square | .empty

fn area(shape: Shape) -> int:
  if shape:
    | is Circle: 3 * shape.radius * shape.radius
    | is Square: shape.side * shape.side
    | == .empty: 0

fn main[log]():
  shapes: List<Shape> = [Circle(radius: 2), Square(side: 3), .empty]
  for s in shapes:
    _ <= log.out(area(s))
```

```output
12
9
0
```

A union can act as an enum, where `.empty` is a case (see
`lsc doc cases`). A pipe-case `if` must cover every member or end with
`| else:`.

## Generics and interfaces

```lsc
struct Pair<A, B>:
  first: A
  second: B

interface Shape:
  fn area(self) -> int

struct Sq impl Shape:
  side: int in 0..100

  fn area(self) -> int:
    self.side * self.side

struct Rect:
  w: int in 0..100
  h: int in 0..100

  fn area(self) -> int:
    self.w * self.h

fn total<T fits Shape>(x: T) -> int:
  x.area()

fn main[log]():
  _ <= log.out(Pair(first: 1, second: "one").second)
  _ <= log.out(total(Rect(w: 2, h: 3)))
  shapes: List<Shape> = [Sq(side: 4) as Shape, Sq(side: 1) as Shape]
  for s in shapes:
    _ <= log.out(s.area())
```

```output
one
6
16
1
```

1. `<T: Shape>` requires a type declared `impl Shape`, while
   `<T fits Shape>` accepts any type with `Shape`'s methods. Combine
   bounds with `+`, as in `<T: Shape + Equal>`. Structs take bounds too.
2. `x as Shape` makes an interface value.
3. Built-in interfaces are `Key`, `Order` (`compare`), `Text`
   (`text()`), and `Iterator<T>` (`fn next(mut self) -> T | End`).
4. Interfaces can be generic, such as `interface Store<T>:` (see
   `lsc doc generics`).

## Recursive types and generators

```lsc
struct Tree:
  name: str
  kids: List<Tree>

fn size(t: Tree) -> int:
  let n = 1
  for k in t.kids:
    now n = n.add(size(k), saturate)
  n

fn evens(limit: int in 0..100) -> Seq<int>:
  let i = 0
  while i < limit:
    if i % 2 == 0: yield i
    now i = i + 1

fn main[log]():
  leaf = Tree(name: "leaf", kids: [])
  _ <= log.out(size(Tree(name: "root", kids: [leaf, leaf])))
  for n in evens(5):
    _ <= log.out(n)
  _ <= log.out(evens(10).collect().length())
```

```output
3
0
2
4
5
```

1. A struct can contain itself only through a `List` or `Map`;
   `next: Node | null` is rejected. For a linked list or graph, store
   nodes in a `List` and link them by index.
2. A function returning `Seq<T>` with `yield` is a generator. Call
   `.collect()` to make a `List`.

## Floats

```lsc
fn main[log]():
  f = 2.5
  _ <= log.out(f * 2.0)
  _ <= log.out(7.to(float64) / 2.0)
  _ <= log.out(f.to(int, round, saturate))
  _ <= log.out(16.0.sqrt())
  _ <= log.out(10.0.rem(3.0))
  v = float64.fromText("1.25")
  if v is float64: _ <= log.out(v)
```

```output
5.0
3.5
3
4.0
1.0
1.25
```

1. An `int` and a `float64` never mix in arithmetic; convert with
   `.to(...)`.
2. `%` is not defined on floats, so use `x.rem(y)`. Functions like
   `math.pow`, `math.sin`, and `math.pi` live in `math`, while `sqrt`
   is a method.

## Units

```lsc
unit chicken
unit MegabyteChicken = mb * chicken

fn main[log]():
  size = 3_mb
  _ <= log.out(f'${size + 4_mb} ${size * 4_chicken} ${size / 1_mb}')
  _ <= log.out(f'${1500_ms.to(s, truncate)} ${2_s.to(ms)} ${64_mb.to(mib, round)}')
```

```output
7 mb 12 MegabyteChicken 3
1 s 2000 ms 61 mib
```

1. `3_mb` has type `int<mb>`. Built-in units cover bytes (`b` through
   `gib`) and time (`ns` through `h`). `+`, `-`, and comparisons need
   the same unit on both sides, so write `d > 0_ms`.
2. Multiplying or dividing two units needs a result unit declared at
   the top level, such as `unit MegabyteChicken = mb * chicken`.
3. `x.to(u)` converts between units. To a coarser unit, pass a rounding
   mode (`truncate`, `round`, `floor`, or `ceil`). Write `x / 1_mb` for
   the plain count.

## Money

```lsc
fn main[log]():
  price = 19.99_usd
  _ <= log.out(f'${price * 3} ${price.mulRatio(825, 10_000, halfEven)}')
  _ <= log.out(10.00_usd.split(3).map(part => part.text()).join(", "))
  _ <= log.out(f'${price.minor()} ${1234 * 0.01_usd}')
```

```output
59.97 usd 1.65 usd
3.34 usd, 3.33 usd, 3.33 usd
1999 12.34 usd
```

1. `19.99_usd` is a `Money<usd>`, an exact `int` count of cents. Every
   lowercase ISO 4217 code is a currency, and a literal either omits
   decimals or includes all of them (`5_usd`, `500_jpy`). Money never
   uses floats.
2. `+`, `-`, and comparisons take one currency; `*` takes a plain count.
   `/` and `%` are disallowed. Use `mulRatio(n, d, mode)` or `split(n)`
   with rounding mode `halfEven`, `halfUp`, `down`, or `up`.

## Bytes

```lsc
fn checksum(b: Bytes) -> int:
  let t = 0
  let i = 0
  while i < b.length():
    now t = t.add(int(b[i]), saturate)
    now i = i + 1
  t

fn main[log]():
  b = "hi".bytes()
  _ <= log.out(checksum(b))
  _ <= log.out(b.hex())
  _ <= log.out(int(b.get(1) ?: 0))
  mut buf = Bytes.withCapacity(8)
  now buf.push(104)
  now buf.pushU32Be(258)
  _ <= log.out(buf.u32Be(1) ?: 0)
  _ <= log.out((b + buf).length())
  x: uint8 = 250
  _ <= log.out(x.add(10, wrap))
```

```output
209
6869
105
258
7
4
```

1. `b[i]` is a `uint8`, so convert it with `int(b[i])` to add it to an
   `int`.
2. A `for` loop does not iterate over `Bytes`; index them in a `while`
   loop.
3. `b.text()` returns `str | Utf8Error`.
4. Codecs combine `u16`, `u32`, `u64`, `i16`, `i32`, `i64`, `f32`, or
   `f64` with `Be` or `Le`, as in `b.i64Le(i)` and
   `now b.pushU16Be(x)`.

## Tasks, channels and services

```lsc
fn fib(n: int in 0..40) -> int:
  if n < 2: return n
  fib(n - 1).add(fib(n - 2), saturate)

fn produce(ch: Channel<int in 0..9>):
  items: List<int in 0..9> = [1, 2, 3]
  for i in items:
    _ <= ch.send(i)
  now ch.close()

service Counter:
  let count: int in 0..1000 = 0

  fn add(n: int in 0..10) -> int:
    if count <= 990: now count = count + n
    count

fn main[log, task]():
  h = task fib(20)
  x <= h
  _ <= log.out(x)
  [a, b] <= [task fib(10), task fib(15)]
  _ <= log.out(a.add(b, saturate))
  ch = Channel<int in 0..9>(capacity: 4)
  p = task produce(ch)
  let total = 0
  while v <:= ch.receive():
    now total = total.add(v, saturate)
  await p
  _ <= log.out(total)
  ns: List<int in 0..40> = [5, 6, 7]
  _ <= log.out(ns.parallelMap(n => fib(n)).length())
  c = Counter()
  await c.add(3)
  n <= c.add(4)
  _ <= log.out(n)
```

```output
6765
665
6
3
7
```

1. `task f(x)` starts a task and needs `task`. Every task must be
   waited for.
2. `x <= h` waits and binds the result; `await h` drops it. When `x` is
   already bound and the right side is not a call, `x <= y` on a block's
   last line is a comparison. A task block waits for every task started
   inside it. On failure, `tasks.all:` asks the others to stop, while
   `tasks.settle:` lets them finish. Put loops inside the block:

   ```lsc-fragment
   fn fetchAll[clock, task](ids: List<int>) -> int | IoError:
     tasks.all:
       for id in ids:
         task fetch(id)!
     ids.length()
   ```

   `tasks.all:` is a block call.
3. Built-in I/O takes `<=` or `await`: files, sockets, processes, log
   writes, draws and `clock.sleepMs`.
4. Calling your own function takes `<=`, `await` or `.await` (inside an
   expression) when any path in its body waits, or when it holds `fs` or
   `signals`. Functions holding `proc`, `net`, `listen`, `gpu` or
   `camera` may also use `<=`. On any other function, `<=` fails with
   "nothing to wait for", and `lsc fix` removes it.
5. `ch.receive()` returns `null` once closed and empty; `while v <:=`
   loops until then.
6. A `service` holds `let` state and runs one call at a time.
7. `task(stack: 1048576) f(x)` sets a task's initial stack size in bytes
   (4 KiB to 1 GiB).

## Processes

```lsc
fn main[proc, log]() -> null | IoError:
  p <= proc.start("/bin/echo", args: ["hi", "there"])
  child = p!
  now child.stdin.close()
  out <= child.stdout.reader().readText()
  code <= child.wait()
  _ <= log.out(out!.trim())
  _ <= log.out(code!)
  null
```

```output
hi there
0
```

1. A child starts with an empty environment unless `env: ["PATH=..."]`
   or `inherit: true` (which needs `env`) is passed, so bare names like
   `"git"` fail by default.
2. Read a `Stream` with `s.reader()` (`readText()`, `lines()`) and write
   with `s.writer()` (`writeText`, then `flush()`). After `args:`,
   `proc.start` also takes `env:`, `cwd:` and
   `confine: proc.grantsOf(names, best_effort: b)!`.
3. `net.connect(host, Port(443))`, `net.unix(path)` and
   `listen.tcp(Port(8080))` return a `Stream` or `Listener`
   (`lsc doc capabilities`). `Port(n)` requires `n` proven in
   `0..65535`, and `p.number` reads it back.
4. `fs.removeOnExit(path)` and `p.stopOnExit()` register exit cleanups
   that run newest first, even on abort or native `SIGTERM`. Call
   `now c.cancel()` to cancel one (`lsc doc capabilities`).

## Standard input

```lsc
fn main[stdio, log]() -> null | IoError:
  let lines = 0
  for line in stdio.input.reader().lines():
    if line! != "": now lines = lines.add(1, saturate)
  _ <= log.out(lines)
  null
```

```output
0
```

`stdio.input` and `stdio.output` are `Stream` values for fd 0 and fd 1.
The output above is for an empty stdin. `reader().readText()` reads all
input at once. Because `stdio` is a capability, nothing is imported.

## Modules

```lsc
import geometry
import geometry.{area}

fn main[log]():
  p = geometry.Point(x: 2, y: 3)
  _ <= log.out(geometry.dot(p, p))
  _ <= log.out(area(4))
// file: geometry/point.lsc
pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

pub fn dot(a: Point, b: Point) -> int:
  a.x * b.x + a.y * b.y

pub fn area(side: int in 0..1000) -> int:
  side * side
```

```output
13
16
```

1. Lines after `// file: geometry/point.lsc` live in that file beside
   `main.lsc`. Run the program with `lsc run dir/`.
2. All `.lsc` files in one directory share one namespace. Each `import`
   applies only to its own file, and `lsc fix` adds missing ones.
   `import a/b` refers to the directory `a/b` beside your sources.
3. Other modules see only `pub` items; modules in the same package also
   see `pub(package)` items.

## Packages and the standard library

```lsc
import lsc/json

fn main[log]() -> null | json.JsonError:
  doc = json.parse("{\"name\": \"ada\", \"tags\": [\"x\", \"y\"]}")!
  root = doc.root()
  _ <= log.out(doc.getString(root, "name")!)
  tags = doc.get(root, "tags") ?: -1
  for i in doc.items(tags):
    _ <= log.out(doc.string(i)!)
  mut w = json.jsonWriter()
  now w.objectStart()
  now w.key("ok")
  now w.bool(true)
  now w.end()
  _ <= log.out(w.text()!)
  null
```

```output
ada
x
y
{"ok":true}
```

1. Standard packages are built into `lsc` with no flags, including
   `lsc/json`, `lsc/http`, `lsc/regex` and `lsc/ui` (`lsc doc libraries`
   lists them all). Base64 encoding is `b.base64()` on `Bytes`.
2. A JSON `Doc` identifies each node by an `int`.
3. Use a local package with `lsc run main.lsc --dep mylib=../mylib` and
   `import mylib` (`lsc doc libraries` has other forms).
4. With a `package.lsc`, built-in standard packages stay available
   unless the manifest depends on `lsc` or the project has an `lsc/`
   folder. A dependency named `lsc/x` replaces only that package.
5. `lsc pkg add app lsc/json` adds a registry package to
   `app/package.lsc` at its newest release at least 3 days old, prints
   and grants its declared capabilities, and locks it.
   `lsc pkg update app lsc/json` updates it within its major line.
   `lsc/json@1.2.0` names an exact version of any age, and `lsc/json@2`
   a line.
6. Browser frontends use `lsc/ui` instead of React, JSX or npm, with
   pure `view` and `update` functions rendered by `lsc/page` on `dom`.

## Testing

Put unit tests in `x.test.lsc` files beside your code using `describe`
and `it` blocks. Each `it` runs alone after its `describe` setup, and
`!` on a failed check fails the test. Run them with `lsc test <dir>`;
builds without `--tests` skip them.

```lsc-fragment
// words.test.lsc
import lsc/testing.{expectEqual}

describe "countWords":
  it "skips double spaces":
    expectEqual(countWords("hello  world"), 2)!
```

You can also write a standalone test program whose `main` returns `null`
or `0` on success. Checks in `lsc/testing` return `null` on pass and an
error on failure, so `!` exits `main` with that error.

```lsc
import lsc/testing

fn main[log]() -> null | testing.Failure:
  testing.expectEqual(countWords("hello  world"), 2)!
  testing.expect(countWords("") == 0, "no words in an empty text")!
  _ <= log.out("ok")

fn countWords(text: str) -> int:
  let n = 0
  for w in text.split(" "):
    if w != "": now n = n.add(1, saturate)
  n
```

```output
ok
```

1. `lsc test` builds and runs every `*.test.lsc` file, every
   `test_*.lsc` file with a `main`, and every `tests/` folder under the
   current directory. It prints `PASS` or `FAIL` for each test and exits
   1 if any fail. Use `--filter words` to run fewer (`lsc doc testing`).
2. A failed check prints its file, line and both values.

## Commands

```sh
lsc run main.lsc                 # compile (cached) and run
lsc run src/ test.lsc -- a b     # several sources; program arguments after --
lsc check main.lsc               # parse and type-check only
lsc build main.lsc -o app        # a native binary
lsc test                         # run every test under this folder
lsc fmt --write main.lsc         # format in place; --check to verify
lsc fix main.lsc                 # rewrite old spellings; --fmt also formats
lsc migrate                      # after an upgrade: rewrite code for an older lsc
lsc refactor rename Point Vec2 .  # rename with every use, never with sed
lsc doc guide                    # this page
lsc doc integers lists           # reference topics; `lsc doc` lists them
```

1. `lsc run`, `check` and `build` make prod builds by default.
   `print(x)` works only in a dev build (`lsc run --dev main.lsc`, with
   `--dev` before the first source).
2. Pass `--memory 256_mib` (heap cap) and `--stack` before the first
   source on `lsc run`; flags after the source go to your program.
3. A failed compile ends with a relevant `lsc doc` topic, and most
   errors include a `help:` line.

## Names and reserved words

1. These keywords cannot name a binding, parameter, function or type:
   `fn` `if` `elif` `else` `while` `for` `return` `yield` `break`
   `continue` `pass` `let` `now` `true` `false` `and` `or` `not` `in`
   `struct` `interface` `impl` `fits` `enum` `match` `type` `mut` `error`
   `is` `null` `None` `End` `task` `service`.
2. `await`, `.then`, `import`, `pub`, `as` and `catch` (after a value)
   are contextual keywords only in those positions (`lsc doc keywords`
   lists all except `catch`).
3. A local or parameter named after a capability (`fs`, `log`) shadows
   it. Top-level types and functions cannot reuse built-in names like
   `int` or `Watch` (`lsc doc names`; `lsc fix` renames yours). No
   variable may be named `print` or `debugText`, and a built-in method
   wins over your function of the same name.

## Common errors

Each block fails `lsc check` with the message on its `// error:` line.

```lsc-error
// error: cannot prove that `+` does not overflow `int`
// fix: a range type (`n: int in 0..1000`), a guard (`if n < 1000:`), or `n.add(1, saturate)`.
fn next(n: int) -> int: n + 1
fn main(): pass
```

```lsc-error
// error: cannot prove that `xs[i]` is in bounds
// fix: `if i >= 0 and i < xs.length(): xs[i]`, or `xs.get(i) ?: 0`.
fn first(xs: List<int>, i: int) -> int: xs[i]
fn main(): pass
```

```lsc-error
// error: this loop never ends once it starts: nothing in it changes `i`, and nothing leaves it
// fix: `now i = i + 1` in the loop, or `while true:` for a loop that runs until the program stops.
fn main[log]():
  i = 0
  while i < 3:
    _ <= log.out(i)
```

```lsc-error
// error: expected `int`, found `uint8`
// fix: `int(b[0])`.
fn main():
  b = "hi".bytes()
  let t = 0
  if b.length() > 0: now t = t + b[0]
```

```lsc-error
// error: `fs.readTextStrict` waits for I/O; write `x <= fs.readTextStrict(...)`
// fix: `text <= fs.readTextStrict(path)`, then `text!`.
fn main[fs]():
  text = fs.readTextStrict("/tmp/x")
```

```lsc-error
// build: prod
// error: `print` is for dev builds
// fix: `_ <= log.out(x)` in `fn main[log]()`, or `lsc run --dev main.lsc`.
fn main():
  print(1)
```

## Deeper docs

1. [Integers and range proofs](m2-integers.md), and
   [proven indexing and memory](m4-strings-lists.md).
2. [Unions, `null`, errors and pipe-case `if`](m3c-unions.md).
3. [Capabilities and narrowings](m5-capabilities.md).
4. [Tasks, channels and services](m7-tasks.md).
5. [Processes and sockets](m8-processes-sockets.md),
   [files](m11-files.md) and [file handles](file-handle.md).
6. [Strings](m23-strings.md), [`Map`](m15-maps.md),
   [`Bytes`](n3-byte-buffers.md), [floats](m24-numbers.md),
   [units](m27-units.md) and [money](m28-money.md).
7. [Interfaces](m22-interfaces.md), [generators](m25-generators.md) and
   [recursive types](m26-recursive-types.md).
8. [Modules](p0-modules.md) and [packages](p1-manifests.md).
9. [Standard packages](l1-json.md), from JSON to the
   [web catalog](l11-catalog-web.md).
10. [`#!` scripts and the `lsc run` cache](script-mode.md).
11. [JS targets (`--target node`, `js`, `dom`)](j1-js-backend.md).
12. [VS Code syntax highlighting](../editors/README.md).
