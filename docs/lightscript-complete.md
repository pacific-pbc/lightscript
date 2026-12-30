# LightScript, complete, by example

LightScript is a compiled language with Python-like blocks. The checker
proves that integer arithmetic does not overflow and each index is in
bounds. A function names the capabilities it uses, such as files or the
network. This page is the whole language and its standard library, each
section with a short example that CI runs, and the mistakes agents make
most, each with its error and the right form. It is meant to be read
whole, as a model's context. `lsc doc guide` is a shorter page;
docs/reference.md (`lsc doc <topic>`) has every detail.

## Hello world

```lsc
// run: lsc run --dev main.lsc
fn main():
  print("hello")
```

```output
hello
```

1. `main` is the entry point. With `--dev`, `print(x)` writes any
   value; keep `print` when fixing. Prod needs `log(x)` and `[log]`.

Rules that break most programs (each checked with `lsc check`):

1. Strings: `"..."` is plain (no interpolation); `f'...${x}...'` interpolates, with `${x}`, never `{x}`; a plain `'...'` is an error; `char'x'` is a code point.
2. Indent with spaces (2 per level), never tabs. A line goes one level deeper only after a line ending in `:`, a block call's `x =>` or an `f~`; inside brackets and multi-line strings it is free. Any other deeper line is `unexpected indent`.
3. Write `and`, `or`, `not`; `&&`, `||` and `!x` are errors.
4. To reassign: `let x = 1`, then `now x = 2`. A second plain `x = 2` is an error.
5. There is no `match`: use a pipe-case `if` (see Control flow).
6. Comparisons do not chain: `a < b and b < c`, not `a < b < c`.

## Program shape

```lsc
// run: lsc run --dev main.lsc
// A comment. A block is indented two spaces.
fn limit() -> int:
  3

fn greet(name: str) -> str:
  "hello, " + name

fn main():
  print(greet("ada"))
  if limit() > 2: print("one line")
```

```output
hello, ada
one line
```

1. The last expression of a block is its value. `return x` also works.
2. A file holds only declarations: `fn`, `struct`, `type`, `interface`,
   `service`, `const limit = 64` and `import`.
3. Functions are camelCase; parameters, fields and bindings snake_case.

## Values and bindings

```lsc
// run: lsc run --dev main.lsc
const limit = 64
type Score = int in 0..100

fn main():
  print(0x1f + 0o10 + 0b101 + 1_000)
  name = "ada"
  let count = 0
  now count = count + 1
  mut xs: List<int in 0..9> = [1, 2]
  now xs.push(3)
  print(f'hi ${name} ${count} ${xs.length()} ${limit}')
  print("A\u{42}\t|")
  print(char'A')
  (label, n) = ("x", 9)
  print(label + n.text())
  let mut ys = [1]
  now ys.push(2)
  now ys = [9]
  s: Score = 5
  print(ys)
  print(s)
```

```output
1044
hi ada 1 3 64
AB	|
65
x9
[9]
5
```

| Form | Meaning |
| --- | --- |
| `x = e` | a binding that never changes |
| `let x = e` | reassignable: `now x = e2` |
| `mut xs = e` | a struct, List, Map, Set or Bytes changed in place |
| `let mut x = e` | both |
| `const limit = 64` | a top-level build-time constant |

1. `now` marks every change: `now x = ...`, `now xs.push(...)`, `now m["k"] = v`, `now p.x = 1`. There is no `+=` or `++`. A second `x = ...` is an error: use `let` and `now`.
2. `mut` does not apply to a `str` or a number: use `let`. The checker names the keyword a binding needs, and `lsc fix` writes it.
3. A `const` (top level, `pub const` to export) holds a literal, another constant, `T.min`/`T.max`, or `+ - * / %`, comparisons, `and`, `or`, `not` on them. An untyped integer constant fits any integer type, so it may bound `int in 0..limit`.
4. A float needs digits on both sides of `.` (`1.0`, never `.5`).
5. Escapes `\n \t \\ \" \{ \} \u{41}`. Only `f'...'` interpolates `${expr}`; `{x}` in one is an error (write `${x}`, or `\{x}` to keep the braces). `raw'...'` keeps backslashes; `char'A'` is the code point, an `int`.
6. A tuple is read by destructuring, never `pair.0`: `(a, b) = pair`; in a closure `ps.sortedBy(((n, _)) => n)`; in a loop `for i, (k, v) in xs.enumerate():`; waited `(a, b) <= f()`.
7. `now p.f = v` and `now p.xs.push(x)` need the last field `mut` or the path inside a `mut` binding. `insert`, `remove` and `p.xs[i] = v` on a field need a `mut` local: copy out, change, assign back.

## Control flow

```lsc
// run: lsc run --dev main.lsc
struct Circle:
  radius: int in 0..1000

struct Square:
  side: int in 0..1000

type Shape = Circle | Square

fn area(s: Shape) -> int:
  if s:
    | is Circle: 3 * s.radius * s.radius
    | is Square: s.side * s.side

fn load(n: int) -> str:
  if n:
    | > 5: "busy"
    | else: "ok"

fn tier(c: int) -> str:
  if:
    | c > 100_000: "gold"
    | else: "basic"

fn sign(n: int) -> int:
  if n < 0: -1 elif n == 0: 0 else: 1

fn main():
  print(area(Circle(radius: 5)))
  print(load(9) + tier(5) + sign(-5).text())
  let i = 0
  while i < 10:
    now i = i + 3
    if i == 6: continue
    if i > 7: break
  print(i)
  for x in [1, 2]: print(x)
  for k, v in Map("a": 1): print(k + "=" + v.text())
  for (s, n, ok) in [("b", 2, true)]: print(f'${s}${n}${ok}')
  for j in 0.until(2): print(j)
  for j, w in ["p", "q"].enumerate(): print(w + j.text())
  3.times(): print("hi")
  if (y := [5].first()) and y > 0: print(y)
  print(not (1 > 2) and (true or false))
  print([for x in [3, 1, 2, 4]: if x > 1: x])
  print([for x in [3, 0, 2]: if x > 2: x elif x > 0: 1 else: 0])
```

```output
75
busybasic-1
9
1
2
a=1
b2true
0
1
p0
q1
hi
hi
hi
5
true
[3, 2, 4]
[3, 0, 1]
```

1. There is no `match`, `switch` or `enum`: use a union of structs and a
   pipe-case `if`. Arms are `| is T:`, a comparison on the subject
   (`| > 5:`, `| == 3:`) or `| else:`. On a union the arms must cover every
   member or end with `| else:`. A bare `if:` takes boolean arms.
2. `if` is an expression: `x = if ok: 1 else: 2`. When its value is used,
   `else` is required. A statement `if` needs no `else`.
3. `and`, `or`, `not` are the boolean operators; there is no `&&`, `||`, `!x`.
4. `:=` binds inside a condition (`if (y := f(3)) and y > 0:`). `while v <:= ch.receive():`
   waits, binds and ends when the value is `null`. If the value may also be
   an error (a stream's `read`), the body must stop at it (`if v is IoError: break`),
   pass it up (`v!`) or branch on it, else the loop is an error.
5. `for x in xs` takes a List, a Map (its keys), Bytes (each `uint8`), a Set,
   or an Iterator. `for k, v in` takes a Map or a list of pairs;
   `for (a, b, c) in rows` takes tuples apart (2 to 8 names). `xs.each(): x =>`
   does the same without `break` or `continue`.
6. Ranges: `for i in a.until(b):` (to `b-1`), `a.through(b)` (includes `b`),
   `xs.indices()`, `n.times():` (no parameter; `break` and `continue` are
   errors, `return` and `!` leave the function). `a` and `b` are integers of
   one type, each evaluated once. An end not past the start gives no passes;
   there is no descending range and no step. A range is not a value:
   `0.until(5).map(...)` is an error. `0..n` is a parse error (`lsc fix` writes
   `until`).
7. `xs.indices()` or `a.until(xs.length())` proves `xs[i]` while the body does not change `xs`.
8. A `while` whose condition (not literal `true`) reads only names and operators that the body never changes, with no `break`, `return` or `!`, is an error: change a name in the loop, or write `while true:`.
9. `[for x in xs: if c: x]` is a list comprehension. Items: a value, `x?`
   (nothing when `null`), `...xs`, `for`, and `if` with `elif`/`else`
   (shown above) or with `|` arms under `if:` (no subject).
10. `pass` is the empty statement. `break` and `continue` act on the innermost loop (no labels).

```lsc-error
// error: unexpected character `&`
// fix: use `and`
fn f(a: bool, b: bool) -> bool:
  a && b
```

## Integers and ranges

```lsc
// run: lsc run --dev main.lsc
fn area(w: int in 0..10_000, h: int in 0..10_000) -> int:
  w * h

fn main():
  print(area(3, 4))
  big = 9_223_372_036_854_775_807
  print(big.add(1, saturate))
  print(big.add(1, checked) ?: -1)
  print((-7).remEuclid(3))
  print(255.text(radix: 16))
  print(7.text(width: 3, fill: "0"))
  print(int8.parse("200"))
```

```output
12
9223372036854775807
-1
2
ff
007
ParseError(message: "int8 out of range", at: 2)
```

1. Types: `int` (= `int64`), `int8`..`int128`, `uint8`..`uint128`. `int in 0..100` is a range type (ends included). `int8.max` is a bound (no `int.MAX`).
2. The checker must prove that `+`, `-`, `*`, `-a`, `abs()` and `pow(n)` do not overflow and that a divisor is not 0. It proves from range types, comparisons (`if n < 1000:` narrows `n`), `while i < limit:` loops whose body ends `now i = i + 1`, and `for` loops.
3. If it cannot, range the parameter: `n: int in 0..1000`; guard: `if n < 1000: now n = n + 1`; or name the overflow: `a.add(b, saturate)`, `a.sub(b, wrap)`, `a.mul(b, checked)`; `checked` gives `T | null`. A sum over an unranged `List<int>` needs `add(x, saturate)`.
4. Widths do not mix. `int(b)` converts when the value always fits; otherwise `x.to(T, wrap)`, `x.to(T, saturate)` or `x.to(T, checked)`.
5. `/` and `%` truncate toward zero; `x.remEuclid(d)` is never negative. `x.pow(n, saturate)` needs `n` proven 0 or more. `clamp(lo, hi)` needs `lo <= hi` proven; `x.max(lo).min(hi)` does not.
6. Bits: `bitAnd`, `bitOr`, `bitXor`, `shiftLeft(n, wrap | checked)`, `shiftRight(n)`, `countOnes()`.
7. `n.text()` is decimal; `n.text(radix: 2..36, width: w, fill: "0")` pads left.
8. `T.parse(s)` and `T.parse(s, radix: r)` give `T | ParseError`: optional sign, digits, nothing else.
9. A code point has `isLetter()`, `isDigit()`, `isUpper()`, `isLower()`, `isWhitespace()` and ASCII forms `isAsciiLetter()`, `isAsciiDigit()`, ...; `c.codePointText()` is the one-character `str`, or `OutOfRange`.

```lsc-error
// error: cannot prove that `+` does not overflow `int`
// fix: range the parameters, or write `a.add(b, saturate)`
fn add(a: int, b: int) -> int:
  a + b

fn main[log]():
  log(add(1, 2))
```

## Floats

```lsc
// run: lsc run --dev main.lsc
fn main():
  f = 2.5
  print(f * 2.0)
  print(f.to(int, round, saturate))
  print(16.0.sqrt())
  print(math.pow(2.0, 10.0))
  print(0.125.text(decimals: 2))
  print(float64.fromText("1."))
```

```output
5.0
3
4.0
1024.0
0.12
ParseError(message: "invalid float", at: 2)
```

1. Types `float64` and `float32`. A float never mixes with an `int`: `7.to(float64)`. To an int: `f.to(int, round)` gives `int | NotFinite | OutOfRange`; add `saturate` for `int`. Modes: `truncate`, `round`, `floor`, `ceil`.
2. Methods: `isNan`, `abs`, `sqrt`, `floor`, `ceil`, `round`, `rem`, `min`, `max`. `%` is not defined: use `x.rem(y)`.
3. `math.sin`, `cos`, `atan2`, `exp`, `log`, `log10`, `pow`, `hypot`, `math.pi`. No `math.sqrt` (use `x.sqrt()`) and no `math.atan`.
4. Floats are not map keys. `float64.max`, `epsilon`, `infinity`, `nan`; no `float64.min`.
5. `float64.fromText(s)` takes `42`, `-1.5`, `2.5e-3`, `inf`; not `.5` or `1.`.
6. `f.text(decimals: d)` rounds half to even; `width:`, `fill:` pad.

## Units

```lsc
// run: lsc run --dev main.lsc
unit chicken
unit MegabyteChicken = mb * chicken

fn wait(d: int<ms>) -> str:
  f'waited ${d}'

fn main():
  size = 3_mb
  print(f'${size + 4_mb} ${size * 4} ${(size * 4) / size}')
  print(f'${size * 4_chicken}')
  print(wait(1_s.to(ms)))
```

```output
7 mb 12 mb 4
12 MegabyteChicken
waited 1000 ms
```

1. A literal takes a unit after `_`: `3_mb`; a type takes one: `int<ms>`. Built in: `b`, `kb`, `mb`, `gb`, `kib`, `mib`, `gib`, `ns`, `us`, `ms`, `s`, `min`, `h`.
2. `unit chicken` (base) and `unit MegabyteChicken = mb * chicken` (derived) go at the top level.
3. `+`, `-`, `%` and comparisons need one unit on both sides; a plain number takes no unit. `*` and `/` by a plain number scale.
4. `x.to(u)` converts within a dimension; to a coarser unit name `truncate`, `round`, `floor` or `ceil`. Units go off by `x / 1_mb`.

## Money

```lsc
// run: lsc run --dev main.lsc
fn main():
  price = 19.99_usd
  print(f'${price * 3} ${price.mulRatio(825, 10_000, halfEven)} ${price.minor()}')
  print(10.00_usd.split(3).map(part => part.text()).join(", "))
  print(price.add(5.00_usd, checked) ?: 0.00_usd)
```

```output
59.97 usd 1.65 usd 1999
3.34 usd, 3.33 usd, 3.33 usd
24.99 usd
```

1. `Money<usd>` is an exact count of the minor unit; any lower-case ISO 4217 code works. A literal has the currency's places or none: `19.99_usd`, `5_usd`; `1.5_usd` is an error.
2. `+`, `-` and comparisons take one currency and need an overflow proof, or `a.add(b, checked | saturate)`. `*` takes a plain count; money times money, `/` and `%` are errors: use `x.mulRatio(n, d, halfEven | halfUp | down | up)` or `x.split(n)`.
3. `x.minor()` is the plain count.

```lsc-error
// error: `/` on `Money<usd>` can leave a fraction of a minor unit, so money has no `/`
// fix: `x.mulRatio(1, 3, halfEven)`, or `x.split(3)` to share it out
fn main[log]():
  log(f'${10.00_usd / 3}')
```
## Strings

```lsc
// run: lsc run --dev main.lsc
fn main():
  s = "Hello, World"
  print(f'${s.length()} ${s.indexOf(",") ?: -1} ${s.indexOf("o", from: 5) ?: -1}')
  print(s.slice(0, 5) ?: "")
  print(s.split(", "))
  print(s.replace("World", "there"))
  print(s.contains("World") and s.startsWith("He"))
  print(" x ".trim().upper())
  for line in "a=1\r\nb=2\n".lines():
    if pair := line.cut("="):
      (key, value) = pair
      print(key + ":" + value)
  print("--v".stripPrefix("--") ?: "none")
  print(" a\tb\n".fields())
  print("x=1=2".split("=", limit: 2))
  for c in "Ab1".codePoints():
    print(f'${c} ${c.isLetter()} ${c.isAsciiDigit()}')
  t = "héllo😀"
  print(f'${t.length()} ${t.charCount()} ${t.utf16Count()} ${t.takeChars(2)} ${t.sliceChars(1, 3)} ${t.lastChar() ?: ""} ${t.takeBytes(2)}')
  print(f'${t.byteAt(2) ?: 0} ${t.charAt(5) ?: ""}')
  print("=".repeat(5))
  print(char'A'.codePointText())
  print(int.parse("-42"))
  print(int.parse("4 2"))
  text = "
    two
      lines
  "
  print(text)
```

```output
12 5 8
Hello
["Hello", "World"]
Hello, there
true
X
a:1
b:2
v
["a", "b"]
["x", "1=2"]
65 true false
98 true false
49 false true
10 6 7 hé él 😀 h
169 😀
=====
A
-42
ParseError(message: "invalid int", at: 1)
two
  lines
```

1. `str` offsets (`length`, `indexOf`, `slice`) count UTF-8 bytes; `slice` gives `null` inside a character. `indexOf(t, from: n)` and `split(sep, limit: n)` need labels; `from:` is nonnegative.
2. No `s[i]`: `byteAt(i)` gives a UTF-8 byte (`uint8 | null`); `charAt(i)` gives a code point (`str | null`). Negative or past-end `i` gives `null`. Loop over `chars()`, `codePoints()` (`List<uint32>`) or `bytes()`.
3. Search: `contains`, `startsWith`, `endsWith`, `indexOf`, `lastIndexOf`. Cut: `slice(a, b)`, `slice(a)`, `split(sep)`, `lines()` (no `\r`), `fields()` (white space), `chars()`, `graphemes()`, `cut(sep)`, `stripPrefix(p)`, `stripSuffix(p)`.
4. Also: `trim()`, `trimStart()`, `trimEnd()`, `lower()`, `upper()`, `replace(a, b)`, `repeat(n)`, `charCount()`, `utf16Count()`, `takeChars(n)`, `sliceChars(from, to)`, `takeBytes(n)` (no split character), `takeUtf16(n)` (at most `n` UTF-16 units, no split pair), `lastChar()`, `s.to(str in 1..64)` (by length, `| null`).
5. `x.text()` converts a number or bool. `float64.fromText(s)` and `T.parse(s)` give `T | ParseError`. `"a" + 1` needs `"a" + 1.text()`; `<` and `==` compare strings.
6. Multi-line strings drop common indentation and first/last line breaks.
7. Quotes: `"..."` is plain (no interpolation); `f'...${x}...'` interpolates; plain `'...'` is an error; `char'x'` is a code point.

```lsc-error
// error: `{x}` in an f-string prints the braces
// fix: write f'${x}'
fn main():
  x = 1
  print(f'{x}')
```

## Bytes

```lsc
// run: lsc run --dev main.lsc
fn main():
  b = "hi".bytes()
  print(b)
  print(b.hex())
  print(b.get(5))
  let t = 0
  for x in b:
    now t = t.add(int(x), saturate)
  print(t)
  mut buf = Bytes.withCapacity(8)
  now buf.push(104)
  now buf.pushU32Be(258)
  print(buf.u32Be(1) ?: 0)
  print((b + buf).length())
  print(Bytes.fromHex("6869")?.text() ?: "bad")
  head = "GET / HTTP/1.1\r\n\r\nbody".bytes()
  print(head.indexOf("\r\n\r\n".bytes()) ?: -1)
  print(head.startsWith("GET ".bytes()))
  mut out = Bytes(size: 2, fill: 0x2d)
  now out.pushUtf8("hé")
  print(out.base64())
  print(Bytes.fromBase64("LS1ow6k=") == out)
  print(Bytes.fromBase64("LS1ow6k"))
  print(Bytes([0x61, 0xff]).textLossy())
```

```output
Bytes(6869)
6869
null
209
258
7
hi
14
true
LS1ow6k=
true
ParseError(message: "the length is not a multiple of 4", at: 7)
a�
```

1. `b[i]` (proven in bounds) and `b.get(i)` give `uint8` and `uint8 | null`: write `int(b[i])` to add. `for x in b` visits each byte; there is no `for i, x in b`: use a `while` with a counter.
2. `a + b` joins. `b.slice(from, to)`, `slice(from)` give `Bytes | null`. `indexOf`, `lastIndexOf` (needle is `Bytes`: `s.bytes()`), `contains`, `startsWith`, `endsWith`, `split(sep)`.
3. `b.text()` gives `str | Utf8Error`; `textLossy()` never fails. `hex()`, `base64()`, `base64Url()` (`pad: true | false`). 
4. Build: `Bytes()`, `Bytes([0x7f])`, `Bytes(size: n, fill: x)` (`n` proven in `0..2147483647`), `Bytes.withCapacity(n)`, `Bytes.fromHex(s)` (`| null`), `Bytes.fromBase64(s)`, `fromBase64Url(s)` (`| ParseError`; `lenient: true` skips white space).
5. Changing, all with `now` on a `mut` binding: `push`, `append(other)`, `pushUtf8(s)`, `pushVarint(n)`, `set(i, x)` (`bool`), `truncate(n)` (`bool`), `clear()`.
6. Codecs `u16`, `u32`, `u64`, `i16`, `i32`, `i64`, `f32`, `f64` with `Be` or `Le`: read `b.u32Be(i)` (`T | null`), write `now b.pushU16Le(x)`, `now b.setF32Le(i, x)`.

## Lists

```lsc
// run: lsc run --dev main.lsc
fn main():
  mut xs: List<int in 0..9> = [3, 1, 2]
  now xs.push(4)
  last = now xs.pop()
  print(last ?: 0)
  print(xs.get(9) ?: -1)
  print(xs.slice(0, 2) ?: [])
  i = 1
  if i < xs.length(): now xs[i] = 7
  if xs.length() > 0: print(xs[xs.length() - 1])
  let j = 0
  while j < xs.length():
    print(xs[j])
    now j = j + 1
  now xs.insert(0, 5)
  if xs.length() > 1: print(now xs.remove(1))
  if [first, ...rest] := [0, ...xs]: print(rest)
  ns: List<int> = [3, 8, 1, 9]
  print(ns.fold(0, (t, n) => t.add(n, saturate)))
  print(ns.filter(n => n > 2).map(n => n.text()).join("+"))
  for k, w in ["a", "b"].enumerate(): print(f'${k}${w}')
  print(["a", "b"].zip(ns))
  print(ns.sortedBy(n => n % 5))
```

```output
4
-1
[3, 1]
2
3
7
2
3
[5, 7, 2]
21
3+8+9
0a
1b
[("a", 3), ("b", 8)]
[1, 3, 8, 9]
```

1. `xs.get(i)` is `T | null`, no proof needed. `xs[i]` is `T` and needs `0 <= i < xs.length()` proven, as does `now xs[i] = x`. `xs` may be a local, field path (`self.xs`), or indexed list (`g[r]`); bind other expressions (`xs = f()`). `xs.isEmpty()` proves nothing: check `xs.length() > 0`, or use `xs.first()`.
2. Proofs: an `if` or `while` condition around the index (`i >= 0 and i < xs.length()`) while neither `xs` nor `i` changes; `if i + 1 < xs.length():` proves `xs[i + 1]`. `push` keeps earlier proofs; `insert(i, x)` needs `0 <= i <= length()` proven.
3. `sum()` adds when the total provably fits; else `sum(wrap)`, `sum(saturate)` or `sum(checked)` (gives `T | null`).
4. Methods: `length`, `isEmpty`, `get`, `first`, `last` (`T | null`), `contains`, `indexOf`, `findIndex` (`int | null`), `slice(a, b)`, `slice(a)` (`List | null`), `concat`, `sorted`, `reversed`, `take(n)`, `drop(n)`, `repeat(n)`, `join(sep)`, `sortedBy(x => key)`, `sortedWith((a, b) => a.compare(b))`, `min`, `max` (`T | null`), `minBy`, `maxBy`, `sum`, `fold(start, (t, x) => e)`, `enumerate`, `zip(ys)`, `unique`, `map`, `flatMap`, `flatten`, `filter`, `find`, `any`, `all`, `count`, `each`; changing: `now xs.push(x)`, `insert(i, x)`, `pop()` (`T | null`), `remove(i)` (`T`, `i` proven), `truncate(n)` (`bool`: keeps the first `n` elements and gives `true`, or gives `false` and changes nothing for an `n` below 0 or past `length()`; on x86_64 Linux with the growable default heap it gives the room back where 1 MiB or more of elements stays, which `Bytes`' `truncate` does not).
5. A List has no `text()` and `f'${xs}'` is an error: use `xs.map(x => x.text()).join(", ")`. `now xs = xs.concat(ys)` needs `let xs` (or `let mut`). `mut out = xs` copies.
6. An empty `[]` needs a type: `xs: List<int> = []` (`List<int>()` is an error).

## Maps

```lsc
// run: lsc run --dev main.lsc
fn main():
  mut ages = Map<str, int>()
  now ages["ana"] = 31
  now ages["bo"] = 40
  print(ages.get("ana") ?: 0)
  print(ages.getOr("cy", 0))
  print(ages.has("cy"))
  print(ages.lookup("cy"))
  now ages.remove("bo")
  print(ages.keys())
  print(ages.values())
  for k, v in ages.entries(): print(k)
  print(Map("b": 1, "a": 2, "b": 3))
  name = "cy"
  print(Map((name): 1, "dee": 2).keys())
  mut groups = Map<str, List<int>>()
  mut v = groups.getOr("x", [])
  now v.push(1)
  now groups["x"] = v
  print(groups)
```

```output
31
0
false
End
["ana"]
[31]
ana
{"b": 3, "a": 2}
["cy", "dee"]
{"x": [1]}
```

1. `Map("a": 1, "b": 2)` builds from `key: value` pairs. A key is any expression but a bare name: `a: 1` is an error; write `"a": 1` or `(a): 1`. A repeated key keeps its first place and last value. The pairs give the types, or write `Map<K, V>("a": 1)`; `Map<K, V>()` is empty. `Map(xs)` takes a List of `(key, value)` tuples.
2. A Map keeps insertion order. A key is an integer, `str`, bool, a tuple of them, or a struct declared `impl Key`; never a float.
3. `m.get(k)` is `V | null`; `m.lookup(k)` is `V | End` and tells a stored `null` from a missing key; `m.getOr(k, d)` is a `V`.
4. Methods: `length`, `get`, `lookup`, `getOr`, `has`, `keys`, `values`, `entries` (Lists, copies), `each(): (k, v) =>`, `now m.remove(k)`, `now m[k] = v`.
5. `now m[k].push(x)` is an error: copy out, change, store back (as above).

## Sets

```lsc
// run: lsc run --dev main.lsc
fn main():
  mut seen = Set<str>()
  print(now seen.add("pear"))
  print(now seen.add("pear"))
  now seen.remove("pear")
  odd = Set([7, 3, 7, 1])
  low = Set([1, 2, 3])
  print(odd.toList())
  print(odd.union(low))
  print(odd.intersection(low))
  print(odd.difference(low))
```

```output
true
false
[7, 3, 1]
Set{7, 3, 1, 2}
Set{3, 1}
Set{7}
```

1. `Set<T>()` is empty, `Set(xs)` holds a list's elements. There is no set literal and no index. A Set keeps insertion order; `==` ignores order.
2. Methods: `length`, `isEmpty`, `has`, `toList`, `each(): x =>`, `union`, `intersection`, `difference`, `now s.add(x)` (`true` if new), `now s.remove(x)`.

## Iterators and generators

```lsc
// run: lsc run --dev main.lsc
struct Countdown impl Iterator<int>:
  mut remaining: int

  fn next(mut self) -> int | End:
    if self.remaining <= 0: return End
    result = self.remaining
    now self.remaining = self.remaining.sub(1, saturate)
    result

fn evens(limit: int in 0..100) -> Seq<int>:
  let i = 0
  while i < limit:
    if i % 2 == 0: yield i
    now i = i + 1

fn main():
  for n in Countdown(remaining: 2): print(n)
  print(evens(10).collect())
```

```output
2
1
[0, 2, 4, 6, 8]
```

1. A struct that `impl Iterator<T>` has `fn next(mut self) -> T | End`; `return End` ends it. `for x in it:` and `it.each(): x =>` read it.
2. A function returning `Seq<T>` that uses `yield` is a generator. A `Seq` is read once; `.collect()` makes a List. A generator takes no `mut` parameter.
## Functions and closures

```lsc
struct Point:
  x: int in 0..100

fn grow(mut p: Point):
  now p.x = 50

fn sum(...xs: List<int in 0..100>) -> int:
  let t = 0
  for x in xs:
    now t = t.add(x, saturate)
  t

fn box(w: int in 0..10, h: int in 0..10 = 1, d: int in 0..10 = 1) -> str:
  f'${w}x${h}x${d}'

fn each(xs: List<int in 0..9>, body: (int in 0..9) -> unit):
  for x in xs:
    body(x)

fn firstOver(xs: List<int in 0..9>) -> int:
  each(xs): x =>
    if x > 4: return x
  -1

fn main[log]():
  mut here = Point(x: 1)
  grow(mut here)
  log(here.x)
  ys: List<int in 0..100> = [4, 5]
  log(sum(1, 2, ...ys))
  log(box(3, d: 9))
  addBase = x => x + 10
  log(addBase(1))
  log(firstOver([1, 5, 7]))
```

```output
50
12
3x1x9
11
5
```

1. `fn name[caps](params) -> T:`; `[log, fs]` lists the capabilities the
   body uses. The last expression is the value; `return` leaves early.
   Functions camelCase, bindings snake_case.
2. A parameter name is its label: `box(3, d: 9)`. Labels follow positional
   arguments (`area(width: 3, 4)` is an error), in parameter order when one
   is a call or an expression.
3. A default follows the type (`h: int = 1`): a literal, constant, case,
   `null`, `[]`, empty `Map<K, V>()`. It cannot read another parameter
   (use `n: int | null = null`, then `n ?: m`).
4. `mut p: Point` changes the caller's value; the caller writes
   `grow(mut here)`. Only struct, List, Map, Set, Bytes; `p: mut Point`
   is an error.
5. `...xs: List<T>` is a rest parameter; `...ys` spreads a list into it.
6. `f~` ending a line takes one argument per line below it, one level
   deeper (as a statement or right of `=`, `<=`, `return`); else use `( )`.
7. A closure is `x => e`, `(a, b) => e` or `=> e`: no types, one
   expression body. It captures only plain bindings (not `let` or `mut`):
   bind a copy first (`n_now = n`).
   `.name` is `x => x.name`, as in `users.map(.name)`; `.age >= 18` is
   not an accessor, write `x => x.age >= 18`.
8. A block function ends with `body: (int) -> unit` (or `(T) -> R`). The
   call writes the block after `:`, `each(xs): x =>`, lines below; its
   `return`, `!`, `break` and `continue` are the caller's. A method call
   keeps `()`: `q.each(): row =>`. List, Set, Map have `each`; `break`
   there is an error, use `for`.
9. `x.get(0)` is the built-in even if you define `get`; call yours as
   `get(x, 0)`.

## Structs and methods

```lsc
struct Counter:
  mut count: int in 0..1000
  label: str = "hits"

  fn shown(self) -> str:
    self.label + "=" + self.count.text()

  fn bump(mut self):
    now self.count = 1

struct Name:
  text: str

  fn new(text: str) -> Name:
    Self(text: text.trim())

fn main[log]():
  mut c = Counter(count: 0)
  now c.bump()
  log(c.shown())
  c2 = Counter(...c, label: "x")
  log(c2.shown())
  log(Name("  ada ").text)
```

```output
hits=1
x=1
ada
```

1. `Counter(...c, label: "x")` copies the rest from any value with the fields.
   Field defaults follow parameter defaults; in a generic struct a default
   must fit every `T` (`next: T | null = null` yes, `value: T = 0` no).
2. A `mut` field changes through any binding; other fields only on a
   `mut` binding, `mut self` or `mut` parameter (others are copies). A
   method that changes its receiver takes `mut self`: `now c.bump()`.
3. A method takes `self` first; without it, call by type name: `Name.parse(text)`.
4. `fn new(...)` guards construction: `Name(...)` calls it; inside,
   `Self(field: ...)` is the plain literal. It may return a union with an
   error.
5. `==` compares structs, tuples and lists by value. `Secret(x)` prints
   as `(secret)`; `s.reveal()` reads it.

## Optional values

```lsc
fn main[log]():
  name: str | null = null
  log(name ?: "anon")
  let cached: int | null = null
  now cached ?= 5
  log(cached ?: 0)
  x: int in 0..9 | null = 3
  if x is int: log(x + 1)
  if (k := [4, 5].get(1)) and k > 4: log(k)
  log([name?, "z"].length())
```

```output
anon
5
4
5
1
```

1. `T | null` is the optional type (no `T?`, no `Option`). A miss gives
   `null` (`xs.get(9)`, `m.get(k)`, `s.indexOf(t)`): write `i is null`,
   never `i == -1`.
2. `a ?: b` gives `b` when `a` is null; `a?.f()` calls only when not null;
   `now x ?= v` sets `x` only when null. `a == b` takes a `T` and a
   `T | null`.
3. `x is T` tests and narrows (`x is not T` too). `:=` binds in an `if`
   or `while` condition, which fails on null. `e?` in a list skips null.

A `T | null` is not a `T`, and `!` does not unwrap it:

```lsc-error
fn main[log]():
  xs: List<int in 0..9> = [1, 2]
  v: int in 0..9 = xs.get(0)
  log(v)
// error: expected `int`, found `int in 0..9 | null`
// fix: `xs.get(0) ?: 0`, or `if v is int:` first
```

```lsc-error
fn main[log]():
  xs = [1, 2]
  v = xs.get(0)!
  log(v)
// error: nothing to bubble: `xs.get(0)` has no error type
// fix: `xs.get(0) ?: 0`, or `xs.get(0) ?: return`
```

## Errors

```lsc
// exit: 1
error struct TooBig:
  limit: int

error interface StoreError:
  message: str

error struct Missing impl StoreError:
  message: str

fn twice(n: int in 0..100) -> int in 0..200 | TooBig:
  if n > 50: return TooBig(limit: 50)
  n * 2

fn load(key: str) -> int | StoreError:
  if key == "a": return Missing(message: "no key")
  1

fn main[log]() -> null | TooBig:
  r = twice(60)
  if r is TooBig: log("limit " + r.limit.text())
  for key in ["a", "b"]:
    l = load(key)
    if l:
      | is Missing: log("gone")
      | is StoreError: log(l.message)
      | is int: log(l)
  log(twice(70) catch -1)
  twice(99)!
  log("not reached")
  null
```

```output
limit 50
gone
1
-1
```

1. `error struct` declares an error type, returned as a union member;
   with no fields it is `error struct BadAmount {}`. No exceptions,
   `Result`, `assert` or `panic`: check with `if` and return an error.
2. `e!` returns `e`'s error members from the function (its return type
   must hold them) and gives the rest. A waited call is `await f()!`.
   `!` on a value with no error is `nothing to bubble` (see above).
3. No statement may drop an error: write `f()!`, handle it, or discard on
   purpose with `_ = f()` (`_ <= f()` for a wait).
4. `e catch d` gives `d` where `e` is an error, as `?:` does for `null`:
   `b.text() catch ""`. `?:` never replaces an error; `v catch d ?: d`
   replaces both. In a generic function test `v is ParseError`.
5. `x is E` narrows; after `if r is TooBig: return r`, `r` is the rest.
   `main` may return errors (printed to stderr, exit 1) or an `int in 0..255`.
6. `error interface F:` lists fields every member has; members `impl F`.
   `x is F` matches all; a pipe-case over a family needs `| else:`.
7. Built-in: `IoError(message, path)` family (`NotFoundError`,
   `TimedOutError`; test `e is NotFoundError`), `ParseError(message, at)`
   (from `int.parse`, `float64.fromText`, `lsc/time`), `Utf8Error`,
   `CancelledError`, `OutOfMemory`, `ChannelClosed`; your struct may not reuse these names. `e.trace()` gives
   a list.

## Unions

```lsc
struct Circle:
  r: int in 0..99

type Shape = Circle | .empty

fn size(s: Shape) -> int:
  if s:
    | is Circle: s.r
    | == .empty: 0

fn main[log]():
  log(size(Circle(r: 3)))
```

```output
3
```

1. `type Name = A | B | .c` names a union. A pipe-case `if` covers every
   member (`| is T:`, `| == .c:`) or ends with `| else:`; a missed member
   or a repeated arm is an error. `x is T` narrows in an `if` or after an
   early `return`.

## Cases

```lsc
type Effect = .read | .write | .destructive

fn hint(e: Effect) -> str:
  if e:
    | == .read: "readOnly"
    | else: "other"

fn main[log]():
  log(hint(.destructive))
  e = Effect.write
  log(f'${e} ${e == .write}')
  effects: List<Effect> = [
    .read,
    .write,
  ]
  log(effects.map(.text()).join(","))
```

```output
other
write true
read,write
```

1. `type T = .a | .b` declares cases (snake_case, no fields, only in a
   `type`); for fields use a struct in a union.
2. `T.a` works anywhere. `.a` alone needs an expected type (parameter,
   field, typed binding, return, element, `?:` fallback, `==` operand,
   pipe-case arm). `e = .read` is an error: write `Effect.read` or
   `e: Effect = .read`.
3. Cases of different types never compare; no `<`, no number.
4. `x.text()` and `f'${x}'` give `"read"`.
5. In brackets a line starting with `.` continues the line above (list
   cases one per line, trailing `,`).

```lsc-error
type Effect = .read | .write

fn main[log]():
  e = .read
  log(e.text())
// error: `.read` names a case, but no type with cases is expected here
// fix: `e = Effect.read`, or `e: Effect = .read`.
```

## Generics and interfaces

```lsc
interface Shape:
  fn area(self) -> int

struct Sq impl Shape:
  side: int in 0..100

  fn area(self) -> int:
    self.side * self.side

struct Rect:
  w: int in 0..100

  fn area(self) -> int:
    self.w

fn firstOf<T>(xs: List<T>) -> T | null:
  xs.get(0)

fn total<T fits Shape>(x: T) -> int:
  x.area()

fn main[log]():
  log(firstOf([4, 5]) ?: 0)
  log(total(Rect(w: 6)))
  one = Sq(side: 3) as Shape
  if one is Sq: log(one.side)
  log((one as Rect) is null)
```

```output
4
6
3
true
```

1. `<T: Shape>` takes a type declared `impl Shape`; `<T fits Shape>`, any
   type with the methods; `+` joins bounds.
2. `x as Shape` makes an interface value; `one is Sq` narrows; `one as
   Rect` is the `Rect` or `null`.
3. A call never writes type arguments: `openRecords<State>(d)` is an
   error, write `r: Records<State> = openRecords(d)`. Only `Map<K, V>()`,
   `Set<T>()`, `Channel<T>(capacity: n)`, `json.decode<T>` and
   `json.encode<T>` take them.
4. Built-in interfaces: `Key`, `Order` (`compare`), `Text` (`text()`),
   `Equal` (`==` on a bare `T`), `Iterator<T>` (`fn next(mut self) -> T | End`).

## Recursive types

A struct contains itself only through a `List` or `Map`
(`kids: List<Tree>`); `next: Node | null` is refused. Link graph nodes by index.
## Tasks, channels and services

```lsc
// run: lsc run --dev main.lsc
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

fn slow[clock](ms: int in 0..100000) -> int:
  await clock.sleepMs(ms)
  ms

fn main[task, clock]():
  h = task fib(20)
  x <= h
  print(x)
  ch = Channel<int in 0..9>(capacity: 4)
  p = task produce(ch)
  let total = 0
  while v <:= ch.receive():
    now total = total.add(v, saturate)
  await p
  print(total)
  c = Counter()
  await c.add(3)
  n <= c.add(4)
  print(n)
  print(within(ms: 50, slow(20000)).await)
  empty = Channel<int>(capacity: 1)
  select:
    v <= empty.receive():
      print("got")
    await clock.sleepMs(5):
      print("timeout")
```

```output
6765
6
7
TimedOutError(message: "timed out", path: null)
timeout
```

1. `task f(x)` starts a task and needs the `task` capability. Every task
   must be waited for: `x <= h`, `await h`, `h.await` or a task block.
2. `x <= h` waits and binds the result; an `await h` statement drops it
   and needs a result with no error member (else `await f()!` or
   `_ <= f()`). `f().await` waits inside a line.
3. Built-in I/O takes `<=` or `await`: files, sockets, processes, Stream
   writes and `clock.sleepMs` (a log line never waits). Your own function
   waits when any path of
   its body may wait. On a function that doesn't, `<=` is "nothing to wait
   for"; a plain call of one that waits is an error. `lsc fix` repairs both.
4. `tasks.all:` and `tasks.settle:` are block calls that wait for every
   task the block starts; on a failure `tasks.all:` asks the others to
   stop and `tasks.settle:` lets them end:

   ```lsc-check
   fn fetch[clock](id: int) -> int | IoError:
     await clock.sleepMs(1)
     id

   fn fetchAll[clock, task](ids: List<int>) -> int | IoError:
     tasks.all:
       for id in ids:
         task fetch(id)!
     ids.length()

   fn main[clock, task]() -> null | IoError:
     _ <= fetchAll([1, 2])
     null
   ```

   `task f(x)!` as a block statement drops the handle and passes the error
   up; a kept handle with `!` is an error.
5. `Channel<T>(capacity: n)`, `sent <= ch.send(v)` gives
   `null | ChannelClosed`; `ch.receive()` gives `T | null`, null once
   closed and empty; `now ch.close()` closes. `ch.receive(timeout_ms: t)`
   adds `TimedOutError` and needs `clock`. `ch.trySend(v)` and
   `ch.tryReceive()` never wait but take `<=`.
6. `r <= h.cancel()` asks a task to stop and waits for it: its result if it
   ended first, else `CancelledError`. A task stops at its next wait.
7. `within(ms: n, f(x))` runs a call for at most `n` ms and gives its result
   or `TimedOutError`; it needs `task` and `clock`. An I/O call's own
   `timeout_ms:` gives `TimedOutError` too.
8. `select:` runs the first arm whose wait can go on: `v <= ch.receive():`,
   `r <= ch.send(x):`, `r <= h:`, `await clock.sleepMs(n):`,
   `n <= t.next():` (Ticker), `await s.acquire():` (Semaphore). `else:`
   last runs at once when nothing is ready. An arm takes no `!` and no
   `timeout_ms:`: bind, then `r!` in the body.
9. `t = clock.tickerMs(n)`; `k <= t.next()` gives the ticks due.
   `s = Semaphore(permits: n)`: `await s.acquire()`, `s.tryAcquire()`,
   `s.release()`. `xs.parallelMap(f, limit: n)` runs at most `n` calls at
   once and `f` may wait; plain `xs.parallelMap(f)` is for pure `f`.
10. A `service` holds `let` or `mut` state, is made by `S()` and runs one
    call at a time. Change state with `now x = ...`; a call waits like any
    other: `await c.add(3)` or `n <= c.add(4)`.

## Capabilities

```lsc
fn save[fs.write](path: str, text: str) -> null | IoError:
  await fs.writeText(path, text)!
  null

fn main[fs, log, random, env, args]() -> null | IoError:
  made <= fs.makeTempDir("doc-")
  dir = made!
  path = dir + "/note.txt"
  r <= save[fs.under(dir)](path, "hello\n")
  r!
  text <= fs.readTextStrict(path)
  log(text!.trim())
  n <= random.int(7, 7)
  log(n!)
  log(env.get("LSC_NO_SUCH_VAR")! ?: "unset")
  log(args.list().get(0) ?: "no args")
  await fs.remove(path)!
  await fs.removeDir(dir)!
  null
```

```output
hello
7
unset
no args
```

1. A function lists the capabilities it uses, as `fn save[fs.write]`; its
   caller must hold them. `main` gets them from the OS. `lsc run --grant
   fs.read.under=./data --grant log prog.lsc` gives `main` less. `lsc fix`
   drops an unused one.
2. The names: `fs` (`fs.read`, `fs.write`), `log` (`log.stdout`,
   `log.stderr`), `clock`, `random`, `task`, `proc` (`proc.read`), `net`, `listen`, `args`, `env`, `stdio` (`stdio.output`,
   `stdio.error`), `signals`, `mem`, `gpu`, `camera`, `keychain` (macOS), `dom` and `storage` (browser only).
3. A caller may pass less: `fs.under(p)`, `fs.read.under(p)`,
   `fs.write.under(p)`, `proc.only(path)`, `net.only(host, Port(80))`,
   `env.with(["K=v"])` (for tests). A call outside the narrowing is a
   `SandboxError`.
4. The operations:
   - `log(x)` (`log.info`), `log.warn(x)`, `log.error(x)`, `log.debug(x)`:
     plain statements, no value, no wait. `print` is `--dev` only.
   - `clock.nowMs()`, `clock.monoMs()`, `clock.monoNs()`: no wait.
     `clock.sleepMs(ms)` waits. There is no `clock.now`.
   - `random.int(lo, hi)` (the checker must prove `lo <= hi`),
     `random.bytes(n)`, `random.token(bytes: n)`: wait, `| IoError`.
   - `args.list()`; there is no `args.get`: write
     `args.list().get(i) ?: ""`. Parse flags with `lsc/flags`.
   - `env.get(name)` (`str | null | IoError`), `env.list()`,
     `env.cwd()`, `env.homeDir()`, `env.tempDir()`; read-only, no
     `env.set`. Host facts (`env.host`): `env.hostname()`, `env.cpuCount()`,
     `env.memory()`.
   - `net.connect(host, Port(n))`, `net.unix(path)`: a `Stream`.
     `listen.tcp(Port(n))`, `listen.unix(path)`: a `Listener` with
     `l.accept(timeout_ms: t)` and `l.port()`. `Port(n)` needs `n` proven in
     0..65535; `Port(0)` picks a free one.
   - `stdio.input`, `stdio.output`, `stdio.error`: Streams for fd 0, 1, 2;
     `stdio.prompt(q)`; `stdio.readSecret(q)` reads with echo off;
     `stdio.inherited(fd: n)`, a `Stream` for an fd from 3 to 9 that a
     parent left open (a pipe, a socket or a file).
   - `signals.next(timeout_ms: t)`: `"hup"`, `"int"` or `"term"`.
   - Stream methods: `s.read(max: n)`, `s.write(bytes)`, `s.close()`,
     `s.reader()`, `s.writer()`, `s.isTerminal()`.
   - Less common: `keychain.*`, `mem.budget()`, `gpu.*`, `camera.*`.
5. `lsc run --os-sandbox prog.lsc` (Linux) holds the program and its
   children to the capabilities `main` lists.

## Files

```lsc
// run: lsc run --dev main.lsc
fn main[fs]() -> null | IoError | TreeError:
  made <= fs.makeTempDir("doc-files-")
  root = made!
  await fs.makeDirs(root + "/conf/app")!
  await fs.writeAtomic(root + "/conf/app/key", "secret", mode: 0o600)!
  await fs.writeText(root + "/a.txt", "hello")!
  await fs.appendText(root + "/a.txt", " world")!
  await fs.copyFile(root + "/a.txt", root + "/b.txt")!
  await fs.rename(root + "/b.txt", root + "/c.txt")!
  text <= fs.readTextStrict(root + "/c.txt")
  print(text!)
  found <= fs.exists(root + "/b.txt")
  print(found!)
  info <= fs.info(root + "/a.txt")
  print(info!.kind + " " + info!.size.text())
  names <= fs.list(root)
  print(names!.sorted())
  for entry in fs.walk(root):
    if entry is DirEntry: print(entry.name + " " + entry.info.kind)
  await fs.removeTree(root)!
  null
```

```output
hello world
false
file 11
["a.txt", "c.txt", "conf"]
a.txt file
c.txt file
conf dir
app dir
key file
```

1. Reads (`fs.read`): `fs.readTextStrict(p)` (`str | IoError`), `fs.readBytes`,
   `fs.info(p)`, `fs.exists(p)`, `fs.list(dir)`, `fs.walk(dir)`,
   `fs.glob(dir, "**/*.lsc")`, `fs.realPath`.
2. Writes (`fs.write`): `fs.writeText`, `fs.writeBytes` (both take
   `createNew: true`), `fs.writeAtomic(p, data, mode: m)`,
   `fs.appendText`, `fs.rename(a, b, noReplace: true)`,
   `fs.copyFile(a, b, overwrite: true)`, `fs.remove`, `fs.removeDir`,
   `fs.removeTree` (gives `null | TreeError`), `fs.makeDir(p, mode: 0o755)`
   (`mode:` required), `fs.makeDirs(p)`, `fs.makeTempDir(prefix)`,
   `fs.makeTempFile(prefix)`, `fs.symlink`, `fs.chmod`.
3. Each call waits and gives `T | IoError`; `fs.exists` is `false` only
   for "not found". Test a cause with `e is NotFoundError`, not its
   message. `fs.info`'s `kind` is `"file"`, `"dir"`, `"link"`, `"socket"`,
   `"pipe"` or `"other"`, with `size`, `mode`, `modifiedMs`.
4. For a big or held file: `fs.open(path)` gives a `FileHandle`;
   `fs.lock(p, timeout_ms: t)` a `FileLock`.

## Streams and standard input

```lsc
// run: lsc run --dev main.lsc
fn main[stdio]() -> int in 0..255:
  let count = 0
  for line in stdio.input.reader().lines():
    if line is IoError: return 1
    if line != "": now count = count.add(1, saturate)
  print(count)
  w = stdio.output.writer()
  _ <= w.writeLine("done")
  _ <= w.flush()
  0
```

```output
0
done
```

1. `r = s.reader()` makes a buffered `Reader` of any Stream that reads
   (`stdio.input`, a socket, `p.stdout`). Its calls wait: `r.readLine()`
   (`str | End | IoError`), `r.readUntil(delim)`,
   `r.readAll()`, `r.readText()` and `for line in r.lines():` (each item a
   `str | IoError`; `End` ends the loop). Once a Reader has read a Stream,
   read it only through the Reader. `while line <:= r.readLine()` does not
   compile: `End` is not `null`; loop with `lines()`.
2. `w = s.writer()` makes a buffered `Writer`: `w.write(bytes)`,
   `w.writeText(t)`, `w.writeLine(t)` and `r <= w.flush()`. Flush before you
   drop a socket or `p.stdin`. A Writer has no `close`: flush it, then
   `now s.close()`. Write each Stream one way (`print`/`log(x)` or a Writer).
3. `line <= stdio.prompt("Name? ")` writes the question on stderr and reads
   one line (`str | End | IoError`). Once a Reader holds `stdio.input`, read
   every line through it.
4. `?:` gives a `null` a value: `xs.get(0) ?: ""`, never `xs.get(0)!`.

## Processes

```lsc
// run: lsc run --dev main.lsc
fn main[proc]() -> null | IoError:
  out <= proc.output("/bin/sh", args: ["-c", "echo hi; echo oops >&2; exit 3"], timeout_ms: 10000)
  o = out!
  print(f'${o.status} ${o.stdout.length()} ${o.stderr.length()}')
  p <= proc.start("/bin/cat", args: [], env: ["LANG=C"])
  child = p!
  await child.stdin.write("piped".bytes())!
  now child.stdin.close()
  text <= child.stdout.reader().readText()
  code <= child.wait(timeout_ms: 5000)
  print(text! + " " + code!.text())
  null
```

```output
3 3 5
piped 0
```

1. `proc.output(path, args: [...], timeout_ms: t)` runs to the end and gives
   a `ProcessOutput` with `status`, `stdout` and `stderr` (`Bytes`);
   `input: bytes` feeds stdin. `proc.start(path, args: [...])` gives a
   `Process`: `p.stdin`, `p.stdout`, `p.stderr` (Streams, so `.reader()`
   and `.writer()`), `p.pid`, `p.wait(timeout_ms: t)` (exit status); `args:` is required (`args: []` for none), and `proc.output` also needs `timeout_ms:`. Read or
   redirect `stdout` and `stderr`: a full pipe holds the child.
2. The child gets an empty environment: no `PATH`, so a bare `"git"`
   fails. Use an absolute path, `env: ["PATH=/usr/bin:/bin"]`, or
   `inherit: true` (needs `env`) or `inherit: ["HOME", "PATH"]`, with
   `unset:`.
3. More labels of `proc.start`: `cwd:`, `stdin:`, `stdout:`, `stderr:` (a
   path, or another child's Stream for a pipeline), `append:`, `detach:`,
   `stop_grace_ms:` (SIGTERM, then SIGKILL), `contain: true` (the child
   and all it starts, for `p.killTree(force: true)`).
4. A stopped task kills its children; `p.stopOnExit()` stops a child when
   the program ends. `proc.sendSignal(p, "hup")` (`hup`, `int`, `quit`,
   `stop`, `cont`), `proc.alive(pid)`, `proc.exec(path, args: [...])`;
   `proc.list()`, `proc.info(pid)` need `proc.read`.

## Modules

```lsc
import geometry
import geometry.{area}

fn main[log]():
  p = geometry.Point(x: 2, y: 3)
  log(geometry.dot(p, p))
  log(area(4))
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

1. Lines after `// file: geometry/point.lsc` are that file; run `lsc run dir/`.
2. `import a/b` names the directory `a/b` beside the sources. All `.lsc` files in a directory share one namespace.
3. An import binds only in its own file; `lsc fix` adds missing ones.
4. Another module, of any package (`--dep`, `lsc/...`), sees only `pub` names (and its own package's `pub(package)` ones); the files of one module see all of its items.
5. A local may not take the name of an import of its own file: rename it, or `import lsc/path as paths`.

## Packages and the standard library

Built-in packages are `lsc/<name>`, imported with no flag (`lsc doc libraries` lists them). Base64 is built in: `b.base64()`, `b.base64Url()`, `Bytes.fromBase64(s)`; `import lsc/base64` is an error.

Another package: `lsc run main.lsc --dep mylib=../mylib` then `import mylib`, or a `deps.lsc` in the root folder (`[Dep(name: "mylib", path: "../mylib")]`). `lsc pkg add app lsc/json` adds a registry package. A browser frontend is `lsc/ui` with `lsc/page`. Also: `lsc/regex` (`re = regex.compile(p)!` with error `regex.RegexError`; `re.find(s)` gives a match or `null`, `m.text()`), `lsc/path` (`path.join`), `lsc/url`, `lsc/retry`, `lsc/bigint`, `lsc/testing`, `lsc/sqlite`, `lsc/web`, `lsc/sha256` (`sha256.sha256Text(s)`).

## Random numbers, secrets and crypto

```lsc
// run: lsc run --dev main.lsc
fn main[random]() -> null | IoError:
  n <= random.int(1, 6)!
  print(n >= 1 and n <= 6)
  key <= random.bytes(32)!
  mut rng = random.seeded(42)
  print(now rng.int(1, 6))
  print(hash.sha256("abc".bytes()).finish().hex().slice(0, 16) ?: "")
  print(hmac.verify(key, "msg".bytes(), hmac.sha256(key, "msg".bytes())))
  null
```

```output
true
3
ba7816bf8f01cfea
true
```

1. `random.int(lo, hi)` (both included), `random.bytes(n)`, `random.token(bytes: n)`, `random.hex(bytes: n)` wait (`<=`) and give `IoError` on failure. The checker must prove `lo <= hi`: `random.int(0, n - 1)` needs `if n > 0:` first.
2. `random.seeded(seed)` gives a repeatable `Rng` (no capability, not for secrets): keep it in a `mut` binding; `now rng.int(lo, hi)`, `rng.float()`, `rng.shuffle(mut xs)`.
3. Compare secrets and MACs with `a.equalSecret(b)` on `Bytes`, never `==`.
4. `Secret(x)` makes a `Secret<T>`; `print`, `${s}` and logs write `(secret)`. `s.reveal()` gives the value; `stdio.output.writeSecret(s)` writes a `Secret<Bytes>` (`log(s.reveal())` is an error). No `==`, no map key.
5. Crypto needs no import: `hash.sha256/512`, `hmac.sha256`, `hmac.verify`, `uuid.v4()`, `uuid.v7()`, `ed25519.generate()`, `ed25519.verify`, `crypto.chacha20Poly1305Seal/Open(key, nonce, aad, data)`, `aes128GcmSeal/Open`, `fernetEncrypt/Decrypt`, `p256Sign/Verify`, `rs256Sign/Verify`. Failures are `crypto.CryptoError`.

## JSON

```lsc
// run: lsc run --dev main.lsc
import lsc/json

struct Item:
  name: str
  qty: int in 0..100
  note: str | null

fn main() -> null | json.JsonError | json.DecodeError:
  doc = json.parse("{\"name\": \"ada\", \"age\": 36, \"nick\": null}")!
  root = doc.root()
  print(doc.getString(root, "name")!)
  print(doc.getIntOr(root, "height", 0))
  print(doc.optString(root, "nick")! ?: "no nick")
  print(doc.getInt(root, "height") is json.JsonError)
  items = json.decode<List<Item>>("[{\"name\": \"pen\", \"qty\": 2}]")!
  print(json.encode<List<Item>>(items))
  bad = json.decode<Item>("{\"name\": 7, \"qty\": 200}")
  if bad is json.DecodeError:
    for p in bad.problems: print(p.path + " " + p.code)
  null
```

```output
ada
0
no nick
true
[{"name":"pen","qty":2,"note":null}]
/name wrong_type
/qty out_of_range
```

1. The only error types are `json.JsonError` (`at`, `path`, `message`) and `json.DecodeError`; there is no `json.Kind` (`doc.kind(i)` gives a `str`: `"null"`, `"bool"`, `"number"`, `"string"`, `"list"`, `"object"`).
2. `json.parse(text)` gives a `Doc | JsonError`. A node is an `int`: `doc.root()`, `doc.get(i, key)` (`int | null`), `doc.items(i)`, `doc.keys(i)`, `doc.len(i)`.
3. For X in `String`, `Int`, `Float`, `Bool`: `getX(i, key)` gives `T | JsonError`; `getXOr(i, key, fallback)` gives `T`; `optX(i, key)` gives `T | null | JsonError`. `doc.string(i)`, `int`, `float`, `bool` read a node. `getString(...) ?: ""` keeps the error: write `getStringOr`.
4. `json.decode<T>(text)` and `json.encode<T>(v)` (`indent: n` lays it out) work for structs, lists, `Map<str, T>`, `T | null`, ranges, `Bytes`, `Secret<T>` and tagged unions. Decoding ignores unknown members and gives every problem in a `DecodeError` (`problems`, each with `path`, `code`, `expected`). A `T | null` or defaulted field may be absent.
5. Struct labels: `@wire("name")` renames a field, `@wire(case: camel)`, `@wire(unknown: reject)`, `@check(fn, "what")`. A union of structs is tagged by `type` (or `@wire(tag: "kind")`).
6. Writer: `mut w = json.jsonWriter()`; `now w.objectStart()`, `key`, `string`, `int`, `end`; `w.text()`.

## Flags

```lsc
// run: lsc run --dev main.lsc
import lsc/flags

fn cli() -> flags.Command:
  flags.command("clip", "An agent runtime.").flag(flags.intFlag("max-steps", 10, "the most steps").min(1)).flag(flags.boolFlag("verbose", false, "say more").short("v")).arg(flags.restArgs("prompt", "the prompt"))

fn main() -> null | flags.FlagError:
  read = flags.parse(cli(), ["-v", "fix", "bug"])
  if read is flags.Help: return null
  if read is flags.FlagError:
    print(read.kind + ": " + read.message)
    return null
  print(f'${read.getBool("verbose")!} ${read.getInt("max-steps")!} ${read.getList("prompt")!.join(" ")}')
  null
```

```output
true 10 fix bug
```

1. In `main[args, log]`, `flags.parse(cli(), args.list())` gives `Parsed | Help | FlagError`; handle `Help` (`.text`) and `FlagError` first: `getBool` exists only on `Parsed`.
2. Flags: `boolFlag(name, default, help)`, `intFlag`, `stringFlag`, `listFlag(name, help)`; `.short("v")`, `.min(n)`, `.choices([...])`, `.required()`. Positionals: `arg`, `optionalArg`, last `restArgs`. Each call returns a copy; `.subcommand(c)` nests.
3. `getBool/getInt/getString/getList(name)` give `T | FlagError`; `optInt` etc. give `null` when absent.
4. `FlagError.kind` is `unknownFlag`, `missingValue`, `invalidValue`, ...

## Time

```lsc
// run: lsc run --dev main.lsc
import lsc/time

fn main[clock]() -> null | ParseError:
  start = clock.monoMs()
  await clock.sleepMs(20)
  print(clock.monoMs() - start >= 20)
  t = time.parse("2026-11-02T09:30:00-05:00")!
  print(t.strftime("%a %e %b %Y, %I:%M %p %:z"))
  print(t.date().addMonths(3).text())
  print(time.parseDurationMs("1h30m")!)
  null
```

```output
true
Mon  2 Nov 2026, 09:30 AM -05:00
2027-02-02
5400000
```

1. Instants are `int` milliseconds since 1970 (`clock.nowMs()`); `clock.monoMs()` is for durations. `lsc/time` reads no clock. There is no `clock.now`.
2. `time.parse(s)` gives a `Timestamp | ParseError`; `t.date()`, `hour()`, `minute()`, `second()`, `t.strftime(pattern)`, `time.formatDurationMs(ms)`.
3. `Date`: `time.Date(year:, month:, day:)`, `parseDate`, `addDays/addMonths/addYears`, `weekday()` (Monday 1), `dayOfYear()`; `time.formatMs(ms)` writes UTC RFC 3339.
4. `time.zone("America/New_York")!`, `time.civil(ms, zone)`. There is no local zone.

## HTTP

`lsc/https` makes a whole request in one call; it needs `net, clock, random, fs.read, env, task`. `lsc/http` speaks HTTP/1.1 over a connection you open.

```lsc-check
import lsc/http
import lsc/https
import lsc/tls

fn main[net, clock, random, fs.read, env, task, log]() -> null | http.HttpError | IoError | tls.TlsError | ParseError:
  got <= https.fetch(https.get("https://api.github.com/"))
  r = got!
  log(r.status)
  null
```

`https.get(url)` / `https.request(method, url)` give a `FetchRequest`; `.header`, `.withBody(bytes)`, `.withTimeout(ms)`, `.withRedirects(n)` (off by default). `https.fetch(req)` gives a `FetchResponse`: `status`, `headers` (`get(name)`), `body` (`Bytes`); any status is an answer. Errors: `ParseError`, `http.HttpError`, `tls.TlsError`, `IoError`.

## Other libraries

- `csv`: `csv.parse(text)` gives `List<List<str>> | ParseError`, `parseMaps` uses the header row, `csv.write(rows)` gives `str`; `parseWith` / `writeWith` take options. The error is the built-in `ParseError` (`at`, `message`): `csv.ParseError` is an error. Fields are `str`.
- `toml`: `toml.parse(text)` gives a `Table`, `write(table)`. `gzip`: `gzip(b, level)`, `gunzip(b, max_bytes)`, `crc32(b)`.
- `log`: `import lsc/log as logger`; `logger.new()` gives a `Logger` (`info`, `warn`, `error`).
## Names

```lsc
// run: lsc run --dev main.lsc
struct MyWatch:
  path: str

fn get(path: str) -> int: path.length()

fn main():
  hash = 7
  print(get("x"))
  print(hash)
  print(MyWatch(path: "/tmp").path)
```

```output
1
7
/tmp
```

1. A top-level struct, error, interface, type, function, service or
   import takes no built-in name (`Watch`, `Order`, `Key`, `Set`, `Task`,
  `Port`, `within`, `hash`, `uuid`...; all in `lsc doc
   names`). `lsc fix` renames it (`MyWatch`) with every use.
2. A local, parameter or loop binding may take one (`hash = 7`), but
   never `print` or `debugText`. A capability name (`fs`, `log`...) given
   to a local hides the capability. A built-in method beats your function
   of its name: call yours as `join(words, ",")`. Rename with
   `lsc refactor rename`, never `sed`.
3. These words are reserved by the language, so none can be a name:
   `fn` `if` `elif` `else` `while` `for` `return` `yield` `break`
   `continue` `pass` `let` `now` `true` `false` `and` `or` `not` `in`
   `struct` `interface` `impl` `fits` `enum` `match` `type` `mut`
   `error` `is` `null` `None` `End` `task` `service`.

## Testing

Tests are `x.test.lsc` files beside the code, of `describe` and `it`
blocks. Each `it` runs alone, after the `describe` lines above it. `!` on
a check fails the test; a test has no return type. An `it` names its
capabilities: `it "reads" [fs.read]:`.

```lsc-fragment
// words.test.lsc
import lsc/testing.{expect, expectEqual}

describe "countWords":
  it "skips double spaces":
    expectEqual(countWords("hello  world"), 2)!
  it "is zero when empty":
    expect(countWords("") == 0, "empty text has no words")!
```

1. `lsc test [dir|file[:line]]` builds tests (dev build, `print` works),
   runs them in parallel, prints `PASS`/`FAIL`, `expected X, actual Y` and
   a `rerun:` line, and exits 1 on any failure. Flags: `--filter text`,
   `--name 'full name'`, `--list`, `--timeout 30s`, `--verbose`.
2. `test_*.lsc` files with a `main` are tests too. `*.test.lsc` is left
   out of builds without `--tests`.
3. `expectEqual(actual, expected)` compares with `==`; `"1"` and `1`
   differ. `testing.skip("why")!` skips a test.

## Commands

```sh
lsc run main.lsc                 # build (cached) and run; prod build
lsc run --dev main.lsc -- a b    # dev build (print works); program args after --
lsc check main.lsc               # type-check only; `lsc check dir/` checks a folder
lsc build main.lsc -o app        # native binary
lsc test                         # every test under this folder
lsc fmt --write main.lsc         # format in place (--check to verify)
lsc fix main.lsc                 # rewrite old spellings, imports, binding keywords
lsc refactor rename Point Vec2 . # a function, type, field or method, every use
lsc doc guide                    # the shorter guide; `lsc doc` lists topics; `lsc doc List.join`
```

1. Flags such as `--dev` and `--memory 256_mib` go before the first
   source; after it they go to the program.
2. A failed `check`, `build` or `run` runs `lsc fix --errors-only` itself,
   lists its edits and logs them to `.lightscript/fix.log`: read them,
   your source changed. In a prod build it also rewrites each `print` of
   a number, a bool or a string as `log(x)`. A `build` or
   `check` that passes only after that exits 3: run it again. `lsc test`
   never fixes. It writes only the program's own folder (an error in a
   dependency's gets a hint to run `lsc fix <folder>`) and nothing in a
   tree whose root holds `.lsc-no-autofix`. `--no-fix` or `LSC_FIX=off`
   stops it.
3. Most errors carry a `help:` line and name the `lsc doc` topic.

## Common errors

Most frequent first. Each block fails `lsc check`; `// fix:` is the right
form. Run `lsc fix` first when its help says so.

```lsc-error
// error: a plain `'...'` is reserved
// fix: `"hi"`; `f'...'` interpolates, `char'x'` is a code point.
fn main():
  s = 'hi'
```

```lsc-error
// error: unexpected indent
// fix: indent deeper only after a line ending in `:`, `=>` or `~`; two spaces per level.
fn main():
  s = "hi"
    t = 2
```

```lsc-error
// error: `{n}` in an f-string prints the braces
// fix: `f'n is ${n}'`; a plain `"..."` never interpolates. `lsc fix` writes it.
fn main():
  n = 3
  s = f'n is {n}'
```

```lsc-error
// error: expected `,` or a new line, found `n`
// fix: join with `+` or one f-string: `f'a ${n}'`.
fn main():
  n = 3
  print("a" n)
```

```lsc-error
// error: unexpected character `&`
// fix: `a and b`, `a or b`, `not a`; no `&&`, `||`, `!x`, `? :`, `;` or `++`.
fn main():
  ok = true && false
```

```lsc-error
// error: nothing to bubble: `xs.get(0)` has no error type
// fix: `!` passes up an error; a `null` takes `xs.get(0) ?: 0` or `?: return`.
fn main():
  xs = [1]
  x = xs.get(0)!
```

```lsc-error
// error: `main` takes no parameters
// fix: `fn main[args]():`; the `args` capability holds the program's arguments.
fn main(args: List<str>): pass
```

```lsc-error
// error: `match` was removed; use a pipe-case `if`
// fix: `if x == 1:` / `elif` / `else`.
fn main():
  x = 1
  match x:
    1: pass
```

```lsc-error
// error: `x` is already declared as an immutable binding; to change it, declare it with `let x = ...` and write `now x = ...`
// fix: `let x = 1`, then `now x = 2`. There is no `+=` or `++`: `now n = n + 1`.
fn main():
  x = 1
  x = 2
```

```lsc-error
// error: comparison operators cannot be chained; use `and`
// fix: `0 < a and a < 5`.
fn main():
  a = 1
  if 0 < a < 5: pass
```

```lsc-error
// error: cannot infer the element type of `[]`; add a `List<T>` type annotation
// fix: `xs: List<int> = []`.
fn main():
  xs = []
```

```lsc-error
// error: cannot prove that `+` does not overflow `int`
// fix: `now total = total.add(x, saturate)`, or bound with a range type or an `if`.
fn main():
  let total = 0
  for x in [1, 2]:
    now total = total + x
```

```lsc-error
// error: this `==` is always false: the value is `int in 0..2147483647 | null`, never -1
// fix: `indexOf` gives `int | null`: `if i is null:`, never `i == -1`.
fn main():
  i = "abc".indexOf("z")
  if i == -1: pass
```

```lsc-error
// error: cannot prove that the list index is in bounds
// fix: bind `xs = "a,b".split(",")`, then `xs.get(0) ?: ""`, or check `0 < xs.length()` first and read `xs[0]`.
fn main():
  first = "a,b".split(",")[0]
```

```lsc-error
// error: expected `int`, found `ParseError | int`
// fix: `n = int.parse("5")!` in `fn main() -> null | ParseError:`, or `int.parse("5") catch 0`.
fn main():
  n = int.parse("5")
  m = n + 1
```

```lsc-error
// error: the error of `f()` is dropped: pass it up with `f()!`
// fix: `f()!`, handle it, or `_ = f()` to drop it on purpose.
fn f() -> int | IoError: 1
fn main():
  f()
```

```lsc-error
// error: `fs.readTextStrict` waits for I/O; write `x <= fs.readTextStrict(...)`
// fix: `text <= fs.readTextStrict(path)`.
fn main[fs]():
  text = fs.readTextStrict("/tmp/x")
```

```lsc-error
// error: `print` is for dev builds
// fix: `log(x)` in `fn main[log]()` (helpers need `[log]` too), or `lsc run --dev`.
// build: prod
fn main():
  print(1)
```

```lsc-error
// error: unknown function `len`
// fix: `xs.length()`, `s.length()`; also `xs.sorted()`, `n.text()`, `xs.enumerate()`.
fn main():
  n = len([1, 2])
```

1. Change a list with `now xs.push(3)` on a `mut xs`. A map is `Map("a": 1)`, never `{...}`; an optional is `T | null` with
   `?:`, `?.` and `is null`, never `T?`. Errors are values: `error struct
   E`, `-> T | E`, `e!`, `e catch d`. A file holds only `fn`, `struct`,
   `error struct`, `interface`, `service`, `const`, `type` and `import`.
2. I/O waits are explicit: `x <= f()`, and every `task f()` is waited
   for. `main` returns the exit status (`-> int in 0..255`); no `exit`.
3. `return` in a function with a value needs one (`return 0`): a bare
   `return` there is `expected int, found unit`. Methods take `()`:
   `xs.length()`, never `xs.length`.
