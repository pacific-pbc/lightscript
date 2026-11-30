# LightScript in one page

LightScript is a compiled language with indented, Python-like blocks.
The compiler proves that integer arithmetic can't overflow and that every
index is in bounds, and each function names what it may touch, such as
files or the network. This page tours the language from a first program
to tasks and tests; each program prints the output under it and each
error its message. `lsc doc guide` prints this page, and `lsc doc` the
full reference (docs/reference.md).

## Hello world

```lsc
fn main[log]():
  _ <= log.out("hello")
```

```output
hello
```

1. The program starts at `main`. `[log]` lets it write output:
   `log.out` writes a line to stdout and `log.err` to stderr. `_ <=`
   waits for the write and ignores its result.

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

1. The last expression of a block is its value. `return x` also works.
2. A file holds only declarations: `fn`, `struct`, `type`, `interface`,
   `service`, `const limit = 64` and `import`.
3. Functions are camelCase; parameters, fields and bindings are
   snake_case; `lsc` warns otherwise.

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
| `x = e` | a binding that never changes |
| `let x = e` | reassignable, with `now x = e2` |
| `mut xs = e` | a struct, List, Map or Bytes that changes in place |
| `let mut x = e` | both |
| `x: T = e` | with a type |

1. `now` marks every change: `now x = ...`, `now xs.push(...)`,
   `now m["k"] = v`. There is no `+=` or `++`.
2. `mut` does not apply to a `str` or a number: use `let`.
3. Only `f'...'` interpolates `${expr}`; `{x}` in one is an error, and
   `\{x}` keeps the braces. `raw'...'` keeps backslashes.
4. Read a tuple by destructuring it (`pair.0` is an error): `(a, b) = pair`;
   in a closure, `ps.sortedBy(((n, _)) => n)`; in a loop,
   `for i, (k, v) in xs.enumerate():`; waited, `(a, b) <= f()`.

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

1. `if` is an expression. A pipe-case `if` takes arms such as `| > 5:`,
   `| == 0:`, `| is T:` and `| else:`. There is no `match`, `switch` or
   `enum`.
2. The boolean operators are `and`, `or` and `not`.
3. Count with `for i in a.until(b):` (to `b-1`), `a.through(b)`,
   `xs.indices()` or `n.times():`. There is no `for i, x in xs`: write
   `for i, x in xs.enumerate():`.
4. `for x in xs` takes a List, a Map, a `Seq` or an Iterator, as does
   `xs.each(): x =>`, without `break` or `continue`.
5. A `while` loop that can never end is an error: its condition reads
   only bindings the body never changes, and nothing in it leaves
   (`break`, `return`, `!`, `yield`). Loop forever with `while true:`.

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

1. A `mut` parameter changes the caller's value: `grow(mut here)`.
2. `...xs` is a rest parameter; `...ys` spreads a list into it.
3. A closure is `x => e`, `(a, b) => e` or `=> e`, untyped; `.name` is
   `x => x.name`. A function may end with a block parameter,
   `body: (int) -> unit`: `each(xs): x => _ <= log.out(x)`. The block's
   `return`, `!`, `break` and `continue` are the caller's. A
   `(.Html) -> List<T>` block lists its `.h1(x)` calls. A `.f()` line
   after a block call's indented block chains onto the call.
4. No function may share a called built-in method's name, as `get`.
5. `divmod~` ending a line takes one argument per line below it.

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

1. `int` is 64-bit. `int in 0..100` is a range type; both ends are
   included. Other widths: `int8` to `int128`, `uint8` to `uint128`.
2. The checker must prove that `+`, `-`, `*`, `-a` and `abs()` do not
   overflow, and a divisor is not 0. If it cannot, do one of these:
   1. Give the parameter or field a range type: `n: int in 0..1000`.
   2. Guard the operation: `if n < 1000: now n = n + 1`.
   3. Name the overflow: `a.add(b, saturate)`, `a.sub(b, wrap)`,
      `a.mul(b, checked)`. `checked` gives `T | null`.
3. A sum over an unranged `List<int>` needs `add(x, saturate)`. A loop
   counter bounded by its `while` condition does not.
4. Widths do not mix. `int(b)` converts when the value always fits;
   otherwise write `x.to(T, wrap)`, `saturate` or `checked`.
5. `/` and `%` truncate toward zero.
6. Bits: `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft(n, wrap)`,
   `shiftRight(n)`. Also `abs()`, `min(x)`, `max(x)`.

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

1. `length()`, `indexOf` and `slice` count UTF-8 bytes. `chars()` splits
   into code points.
2. A string cannot be indexed: use `slice`, `chars()` or `bytes()`.
3. `"a" + 1` is an error: write `"a" + 1.text()`.
4. `int.parse(s)` gives `int | ParseError`. It takes an optional sign and
   ASCII digits only.
5. A string over several lines drops its common indentation and its first
   and last line breaks.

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

1. `xs.get(i)` gives `T | null` and needs no proof.
2. `xs[i]` needs a proof that `0 <= i < xs.length()`: an `if` or `while`
   condition around it, while neither `xs` nor `i` changes. `xs` must be
   a local name; for a field, bind it first: `items = self.items`.
3. The methods: `length`, `get`, `slice`, `contains`, `concat`, `map`,
   `parallelMap`, `sorted`, `sortedBy`, `sortedWith`, `push`, `tryPush`,
   `pop`, `insert`, `remove`, `reserve`.
4. A List has no `text()`: use `join`.
5. `[for x in xs: if c: x]` filters. With `elif`, an `if` item takes
   `| c: x` arms under `if:`.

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

1. `Map("ana": 31, "bo": 40)` makes a Map from pairs, `key: value`. A
   key is any value but a bare name: `ana: 31` is an error, `"ana": 31`
   keys the string and `(ana): 31` the binding's value. Over several
   lines, write one pair per line inside the `( )`.
2. The pairs give the type, or write it: `Map<str, int | null>("a":
   1)`. An empty Map is `Map<str, int>()`. `Map(xs)` takes a List of
   `(key, value)` tuples that code builds.
3. A Map keeps insertion order. A repeated key keeps its first place and
   its last value. `for k in m` gives the keys.
4. A key is an integer, `str`, bool, a tuple of them, or a struct
   declared `impl Key`.
5. `m.keys()`, `m.values()` and `m.entries()` give Lists.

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

1. Construct with named fields; `Rect(...p, w: 9)` copies the rest.
   Defaults may call pure functions. `fn new` builds a struct; inside,
   `Self(...)` is its literal.
2. A `mut` field changes through any binding; any other only as
   a direct field of a `mut` binding, `mut self` or a `mut` parameter
   (`mut` is shallow). Plain parameters, `self` and `for` variables are
   copies. A method that changes its receiver takes `mut self`:
   `now c.bump()`.
3. `==` compares structs, tuples and lists by value.
4. A `Secret<str>` prints, logs and interpolates as `(secret)`;
   `Secret(x)` makes one; `s.reveal()` reads it, and `lsc doc secrets`
   names its writes.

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

1. `T | null` is the optional type. There is no `T?` type and no
   `Option`.
2. `a ?: b` gives `b` when `a` is null. `a?.f()` calls `f` only when `a` is
   not null. `now x ?= v` sets `x` only when it is null.
3. `x is T` narrows. `:=` binds inside an `if` or `while` condition, and
   the condition fails on null.
4. `e?` inside a list literal skips the item when `e` is null.
5. `xs.get(0)`, `xs.last()`, `s.slice(i, j)` and `stack.pop()` may be
   `null`: write `xs.get(0) ?: ""`. `!` is for errors, not `null`.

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

1. `error struct` declares an error type. A function returns it as one
   member of a union. There are no exceptions and no `Result`.
2. `e!` gives `e`'s value, or returns its error from the function, whose
   return type must include it. An error is never dropped silently: write
   `f()!` to pass it on, or `_ = f()` to ignore it.
3. `main` may return errors, or an `int in 0..255` exit status. It
   prints an error and its trace on stderr (here `TooBig`) and exits
   with status 1.
4. `e catch d` gives `d` where `e` is an error, as `a ?: b` gives `b`
   for `null`: `b.text() catch ""` is a `str`. `?:` never replaces an
   error, and `catch` binds tighter, so `v catch d ?: d` replaces both.
5. No `assert` or `panic`: check with `if`, and return an error.
6. Built-in errors: the `IoError` family, as `NotFoundError(message, path)`;
   `TreeError(message, path)`, `Utf8Error`, `ParseError`, `ChannelClosed`,
   `NotFinite`, `OutOfRange`.
7. `error interface F:` declares a family; `error struct E impl F:` joins
   it.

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

1. A function lists the capabilities it uses, as `fn save[fs.write]`. Its
   caller must hold them. `main` gets them from the OS.
2. The capabilities: `fs` (`fs.read`, `fs.write`), `log` (`log.stdout`,
   `log.stderr`), `clock`, `random`, `task`, `proc`, `net`, `listen`,
   `args`, `env`, `stdio`, `signals`, `mem`, `gpu`, `camera` and `cpu`.
3. A caller may pass less: `save[fs.under(dir)](...)`. Other narrowings
   are `fs.read.under(p)`, `proc.only(path)`, `net.only(host, Port(80))` and
   `mem.split(n)`, at most n bytes in all.
4. Read a file as text with `fs.readTextStrict(path)`, a `str | IoError`
   (`fs.readBytes` for bytes). Other file calls: `fs.writeText`,
   `fs.writeBytes`, `fs.appendText`, `fs.list`, `fs.info`, `fs.makeDir`
   (with `mode: 0o755`), `fs.rename` and `fs.remove`. Each one waits, and
   gives `T | IoError`. `fs.removeTree` gives `null | TreeError`.
   `fs.list` and `env.get` fail on text not UTF-8; `fs.listRaw` and
   `env.getRaw` give its `Bytes`.
5. `fs.exists(path)` gives `bool | IoError`, `false` only when nothing is
   there. An `IoError`'s member names the cause, and its `path` the file.
   There is no `args.get` or `clock.now`: use `args.list().get(i)` and
   `clock.nowMs()`.
6. `x <= random.int(0, 99)` takes integer literals.
7. `fs?` is optional: check `fs != null`, or write `fs?.op()`.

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

A union serves as an enum; `.empty` is a case (`lsc doc cases`). A pipe-case
`if` must cover every member, or end with `| else:`.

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

1. `<T: Shape>` takes a type declared `impl Shape`; `<T fits Shape>`, any
   type with its methods; `<T: Shape + Equal>`, both. Structs take bounds
   too.
2. `x as Shape` makes an interface value.
3. Built-in interfaces: `Key` (map keys), `Order` (`compare`, for
   `sorted`), `Text` (`text()`, for `f'${x}'`) and `Iterator<T>`
   (`fn next(mut self) -> T | End`, for `for`).
4. `interface Store<T>:` is generic; `Store<int>` and `Store<str>`
   differ (`lsc doc generics`).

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

1. A struct may contain itself only through a `List` or a `Map`.
   `next: Node | null` is refused. For a linked list or a graph, keep the
   nodes in a List and link them by index.
2. A function that returns `Seq<T>` and uses `yield` is a generator.
   `.collect()` makes a List.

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

1. An `int` and a `float64` never mix in arithmetic. Convert with
   `.to(...)`.
2. `%` is not defined on floats: use `x.rem(y)`. `math.pow`, `math.sin`,
   `math.pi` and the others are in the `math` namespace; `sqrt` is a
   method.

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

1. `3_mb` is an `int<mb>`. Built-in units: `b`, `kb`, `mb`, `gb`, `kib`,
   `mib`, `gib`, `ns`, `us`, `ms`, `s`, `min`, `h`. `+`, `-` and the
   comparisons need one unit on both sides; write `d > 0_ms`.
2. `*` and `/` of two units need a unit for the result: declare it at the
   top level, as `unit MegabyteChicken = mb * chicken`.
3. `x.to(u)` converts; to a coarser unit it names `truncate`, `round`,
   `floor` or `ceil`. `x / 1_mb` is the plain count.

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

1. `19.99_usd` is a `Money<usd>`: an exact `int` count of cents. Each ISO
   4217 code is a currency, in lower case, and a literal has its decimal
   places or none: `5_usd`, `500_jpy`. Money never uses floats.
2. `+`, `-` and comparisons take one currency; `*` takes a plain count.
   `/` and `%` are errors: `mulRatio(n, d, mode)` and `split(n)` name how
   a fraction of a cent goes. Modes: `halfEven`, `halfUp`, `down`, `up`.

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

1. `b[i]` is a `uint8`: write `int(b[i])` to add it to an `int`.
2. A `for` loop does not take Bytes. Index them in a `while` loop.
3. `b.text()` gives `str | Utf8Error`.
4. The codecs are `u16`, `u32`, `u64`, `i16`, `i32`, `i64`, `f32` and
   `f64`, with `Be` or `Le`: `b.i64Le(i)`, `now b.pushU16Be(x)`.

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

1. `task f(x)` starts a task and needs the `task` capability. Every task
   must be waited for.
2. `x <= h` waits and binds the result; an `await h` statement drops it.
   As a block's last line, `x <= y` with `x` bound and no call on the
   right compares. A task block waits for each task it starts; on a
   failure, `tasks.all:` asks the others to stop and `tasks.settle:`
   lets each end first. A loop goes inside the block:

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
4. A call of your own function that waits takes `<=` or `await`, or
   `.await` inside a line. It waits when any path of its body may wait,
   as `drain`'s `<:=` does, or when it holds `fs` or `signals`; one that
   holds `proc`, `net`, `listen`, `gpu` or `camera` may take `<=`. On any
   other, `<=` is "nothing to wait for", and `lsc fix` drops it.
5. `ch.receive()` gives null once the channel is closed and empty.
   `while v <:= ...` loops until then.
6. A `service` holds `let` state and runs one call at a time.
7. `task(stack: 1048576) f(x)` gives a deep task a 1 MiB first stack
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

1. The child gets an empty environment unless `env: ["PATH=/usr/bin"]`
   or `inherit: true` (which needs `env`) gives one. So a bare name such
   as `"git"` fails by default.
2. A Stream reads and writes through `s.reader()` (`readText()`,
   `lines()`) and `s.writer()` (`writeText`, then `flush()`). More labels follow `args:`, as `env:`, `cwd:` and
   `confine: proc.grantsOf(names, best_effort: b)!`.
3. Sockets: `net.connect(host, Port(443))`, `net.unix(path)` and
   `listen.tcp(Port(8080))` give a Stream or a Listener (`lsc doc
   capabilities`). A port is a `Port`, not an `int`: `Port(n)` needs `n`
   proven in 0..65535, and `p.number` reads it back.
4. Cleanups: `fs.removeOnExit(path)` and `p.stopOnExit()` remove a path
   and stop a child when the program ends, even on an abort or, natively,
   a SIGTERM, newest first; `now c.cancel()` takes one back
   (`lsc doc capabilities`, "Cleanups").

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

`stdio.input` and `stdio.output` are Streams for fd 0 and fd 1; the test
runs this with an empty stdin. `reader().readText()` reads it all.
`stdio` is a capability, so nothing is imported.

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

1. The lines after `// file: geometry/point.lsc` are that file, beside
   `main.lsc`. Run the program with `lsc run dir/`.
2. All `.lsc` files in one directory share one namespace. An import binds
   only in its own file; `lsc fix` adds missing ones. `import a/b` names
   the directory `a/b` beside the sources.
3. Another module sees only `pub` names, and a module of the item's own
   package sees its `pub(package)` names too.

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

1. The standard packages are built into `lsc`, with no flag: `lsc/json`,
   `lsc/jsonpath`, `lsc/regex`, `lsc/http`, `lsc/csv`, `lsc/flags`,
   `lsc/ui` and more; `lsc doc libraries` lists them. Base64 is `b.base64()`
   on `Bytes`.
2. A JSON `Doc` names each node by an `int`.
3. A package in another directory comes in with
   `lsc run main.lsc --dep mylib=../mylib`, then `import mylib`
   (`lsc doc libraries` has the other forms).
4. With a `package.lsc`, the standard packages stay, unless it names a
   dependency `lsc` or holds an `lsc/` folder; an `lsc/x` row replaces `lsc/x`.
5. `lsc pkg add app lsc/json` adds a registry package to
   `app/package.lsc` at its newest release at least 3 days old, granted
   exactly the capabilities it declares, which it prints, and locks it.
   `lsc pkg update app lsc/json` raises it within its line;
   `lsc/json@1.2.0` names a version of any age, and `lsc/json@2` a line.
6. Browser frontends use `lsc/ui`, not React, JSX or npm: a pure
   `view` and `update`, drawn by `lsc/page` on the `dom` target.

## Testing

Tests go in `x.test.lsc` files beside the code, as `describe` and `it`
blocks. Each `it` runs alone, after its `describe` lines, and `!` on a
failed check fails it. `lsc test <dir>` runs them; a folder built
without `--tests` skips them.

```lsc-fragment
// words.test.lsc
import lsc/testing.{expectEqual}

describe "countWords":
  it "skips double spaces":
    expectEqual(countWords("hello  world"), 2)!
```

A failure prints its place, the values and a `rerun:` command. A test
program, the older form, is a program whose `main` returns `null` or `0`
when it passes. `lsc/testing` holds the checks: each gives `null` when it
holds and an error when it does not, so `!` after a check ends `main`
with that error. `lsc` does not read `// expect:` lines.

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

1. `lsc test` builds and runs every folder's test files, every
   `test_*.lsc` file with a `main`, and each `tests/` folder that is one
   program, under the current folder.
   It prints `PASS` or `FAIL` for each test, and exits 1 if any failed.
   `lsc test --filter words` runs fewer; `lsc doc testing` has the rest.
2. A failed check prints its file and line and the two values:
   `test_words.lsc:4: expected 2, actual 3`.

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

1. `lsc run`, `check` and `build` make a prod build. `print(x)` prints any
   value, but only in a dev build: `lsc run --dev main.lsc`, with `--dev`
   before the first source.
2. `--memory 256_mib` (a heap cap) and `--stack` go before the first
   source on `lsc run`. After it, they go to the program.
3. A failed compile ends with the `lsc doc` topic for it. Most
   errors carry a `help:` line with the fix.

## Names and reserved words

1. These keywords can't name a binding, parameter, function or type:
   `fn` `if` `elif` `else` `while` `for` `return` `yield` `break`
   `continue` `pass` `let` `now` `true` `false` `and` `or` `not` `in`
   `struct` `interface` `impl` `fits` `enum` `match` `type` `mut` `error`
   `is` `null` `None` `End` `task` `service`.
2. `await`, `.then`, `import`, `pub`, `as` and `catch` (after a value)
   are keywords only in those places. `lsc doc keywords` lists them all
   except `catch`.
3. A local or parameter named after a capability (`fs`, `log`) hides
   that capability. Top-level types and functions can't reuse a built-in
   name such as `int` or `Watch` (`lsc doc names` lists them; `lsc fix`
   renames yours). No variable may be called `print` or `debugText`, and
   a built-in method wins over your function of the same name.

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

1. docs/m2-integers.md: range proofs. docs/m4-strings-lists.md: proven
   indexing and the memory budget.
2. docs/m3c-unions.md: unions, `null`, errors and the pipe-case `if`.
3. docs/m5-capabilities.md: capabilities and narrowings.
4. docs/m7-tasks.md: tasks, channels and services.
5. docs/m8-processes-sockets.md, docs/m11-files.md and
   docs/file-handle.md: processes, sockets and files.
6. docs/m23-strings.md, docs/m15-maps.md, docs/n3-byte-buffers.md and
   docs/m24-numbers.md: the string, Map, Bytes and float details.
   docs/m27-units.md: units of measure. docs/m28-money.md: money.
7. docs/m22-interfaces.md, docs/m25-generators.md and
   docs/m26-recursive-types.md: interfaces, generators and recursive types.
8. docs/p0-modules.md and docs/p1-manifests.md: modules and packages.
9. docs/l1-json.md to docs/l11-catalog-web.md: the standard packages.
10. docs/script-mode.md: `#!` scripts and the `lsc run` cache.
11. docs/j1-js-backend.md: `--target node`, `js` and `dom`.
12. editors/README.md: syntax highlighting for VS Code.
