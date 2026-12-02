# LightScript reference

One page for writing a LightScript program, for a reader who knows Rust or
TypeScript. `tests/reference_doc.rs` runs every `lsc` example here with
`lsc run main.lsc` (`lsc run .` for an example of several files), or with
the command on its `// run:` line, and compares its output. It checks
every `lsc-error` example's message, and fails if a capability operation
the checker knows is not named on this page. For a short tour by example,
read `lsc doc guide` (docs/lightscript.md).

1. Run a program with `lsc run main.lsc`, or `lsc run dir/` for a
   directory of `.lsc` files. It writes output with `log(x)` in
   `fn main[log]()`. `print(x)` needs a dev build: `lsc run --dev main.lsc`.
2. Use a package from `lib/` with `import lsc/json`. It needs no flag, as
   long as the program has no `package.lsc`.
3. The checker proves that integer arithmetic does not overflow and that
   each index is in bounds. Most first errors come from this:
   `lsc doc integers` and `lsc doc common` show the fixes. One check
   reports each of these proof errors that it finds, each call that is
   missing its wait or waits for nothing, and each loop that goes round
   with an error, in source order, and stops at any other error.
4. A function names each capability it uses, as in `fn main[fs, log]()`.
   Code without a capability cannot touch files, the network, the clock
   or other processes.
5. Function names, and bindings that hold a closure, are camelCase, as
   `fn countWords`. Parameter, field and other binding names are
   snake_case, as `first_name: str` and `let word_count = 0`: `lsc`
   warns on `wordCount`. A `// allow: naming` line turns those warnings
   off for the code in its own file, as for fields a wire format spells.
   `lsc` also warns on a `?:` whose value has one type that is never
   null, as `s ?: ""` on a `str`: its fallback never runs. A
   `// allow: redundant-coalesce` line turns that warning off in its file.

## Program shape

```lsc
// A comment. A block is indented; `:` may also take one statement.
fn greet(first_name: str) -> str:
  "hello, " + first_name

fn main[log]():
  log(greet("ada"))
  log(42)
  if true: log("one line")
```

```output
hello, ada
42
one line
```

1. `fn main` is the entry point. Its capabilities go in `[...]` before the
   parameters.
2. The last expression of a block is its value. `return x` also works.
3. `log(x)` writes a number, bool or str to stdout and needs `log`. It
   is `log.info(x)` for short, and like `print(x)` it is a plain
   statement, with no value and no wait; a failed one makes the exit
   status nonzero (item 6). `log.warn(x)` and `log.error(x)` write to
   stderr the same way, and a plain `log.debug(x)` is one too.
   `log.out(x)` and `log.err(x)` write the same lines but wait and give
   `null | IoError`, the write's error: `_ <= log.out(x)` drops it on
   purpose, and `await log.out(x)!` passes it up. For a List or a
   struct, build a str first, or write `log.debug(x)`: any value that
   holds data, as `print`
   shows it, to stderr, in any build. `debugText(x)` gives that line as a
   str, in any build and with no capability: `debugText([1, 2])` is
   `[1, 2]`. A str alone is itself, as `print` writes it, and in quotes
   inside another value: `debugText(["a"])` is `["a"]`. The built-in levels
   are `log.info`, `log.warn` and `log.error` (item 3); for `key=value`
   fields and JSON lines, use the `lsc/log` package: `lsc doc logging`.
4. `print(x)` prints any value and needs no capability, but only in a dev
   build: `lsc run --dev main.lsc`, with `--dev` before the first source.
   `lsc run`, `lsc check` and `lsc build` without `--dev` refuse it. An
   example on this page that uses `print` starts with the line
   `// run: lsc run --dev main.lsc`; the others run with `lsc run main.lsc`.
   `lsc fix --prod` rewrites a `print` of a number, a bool or a str to
   `_ <= log.out(x)`, which writes the same line on standard output; a
   failed prod `lsc build`, `check` or `run` makes that edit itself where
   its fix is on (item 19 of "Commands"), and a `print` of any other value
   stays its error.
5. `main` returns `null`, an exit status `int in 0..255`, or error structs.
   A returned error prints its name on stderr, with `: message` if it has
   a `message` field, then each other field on a line of its own, as
   `  at: test_sum.lsc:7`, with the value as `log.debug` shows it, and the
   program exits with 1. A field that `print` cannot show, such as a
   channel or a key, is left out. Each Stream Writer's held bytes are
   written before it (`lsc doc streams`).
6. A write of standard output or standard error that fails, by any route
   (`print`, `log.out`, `log.err`, a Stream's write, a Writer's call or
   its write at exit), makes the exit status nonzero when `main` gives
   none of its own. The first one decides: 141 for a broken pipe (EPIPE),
   as `prog | head -1` gives once `head` has gone, the status a shell
   shows for a program that SIGPIPE ended, with nothing written; 1 for
   any other failure, such as a full disk or a write with `timeout_ms:`
   that runs out (its output is lost), after one line on stderr, `a
   write to standard output failed: IoError: ` and its message (or
   `standard error`; with no line when stderr itself failed). A call
   written with its wait still gets its `IoError`, so `_ <= log.out(x)`
   gives it to the caller; a plain level or `log.debug` gives none, and
   `print` still loses the line,
   and the program runs on. A nonzero status or an error that `main`
   returns wins. A socket's or a child's `p.stdin`'s broken pipe is that
   Stream's alone. In full, the order is: `main`'s own status or
   returned error; then another Stream's Writer, a socket's or a
   child's `p.stdin`'s, that fails at exit, which makes the status 1;
   then the first failed write of standard output or standard error;
   then lines a plain log call lost under `log.into` (a full or closed
   channel), which make the status 1 with one note on standard error,
   such as `log.into: 3 log lines lost: channel full`. So another
   Stream's Writer that fails at exit beats an earlier broken pipe on
   standard output (141).
7. A file holds declarations, such as `fn`, `struct`, `const`, `type` and
   `import`, not bindings. A constant is `const limit = 64` (`lsc doc
   values`).
8. A line ends at `\n`, or `\r\n`. A file may not hold any other control
   character but a tab, nor U+2028 or U+2029, anywhere, comments
   included: tools disagree on whether some of them end a line, and a
   reader cannot see the rest. In a string, write its escape, as
   `"\u{1b}"` or `"\r"`; `lsc fix` rewrites a file that holds one.
9. A comment is `#` or `//` to the end of the line, on a line of its own
   or after code. A line that is exactly `###` opens a block comment and
   the next such line closes it; an unclosed one is an error. `//` is the
   old spelling, which a coming `lsc fmt` rewrites to `#`. LightScript has no `/* */`.
10. A docstring documents the item, method or field on the line below
    it: `'''Parse one row.'''`, or `'''` on its own line, the text, then
    `'''`. `lsc doc` reads it. One written as a function's first body
    line, or indented under a field, means the same, and `lsc fmt` moves
    it above. A docstring anywhere else is an error. `lsc schema`'s
    descriptions and the Catalog publish only `///` docs for now: a
    docstring is held back from them until a reviewed opt-in.
    `lsc fix --docstrings` turns the comment blocks above
    items and fields into docstrings, and leaves `///` blocks. A file it
    can't read or that doesn't parse, a file it would rewrite that has a
    setuid, setgid or sticky bit, and one whose rewrite would not parse,
    or that `lsc fmt` would refuse where it formats the file as it is,
    are not written: each gets an error line, and the run exits 1. A
    write that fails also gets an error line and exit 1, but may have
    replaced the file before it failed, so the tool reads the file back
    and the line says which it found: its old text, the rewrite (counted
    as written), or neither, or nothing it could read (uncertain).
    Otherwise it exits 3 when `--check` finds a file it would change, or
    when `--exit-changed` changed one. `--check` writes nothing, so it
    reports only the errors found before a write, not those of the write
    itself.

## Values and bindings

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  print(0x1f + 0o10 + 0b101 + 1_000)
  name = "ada"
  print(f'hi ${name}, ${1 + 2}')
  print(raw'a\nb')
  print("A\u{42}C")
  print(char'A')
  print(("x", 9))
  (label, n) = ("x", 9)
  print(label + n.text())
  let count = 0
  now count = count + 1
  print(count)
  mut xs: List<int in 0..9> = [1, 2]
  now xs.push(3)
  print(xs)
```

```output
1044
hi ada, 3
a\nb
ABC
65
("x", 9)
x9
1
[1, 2, 3]
```

| Form | Meaning |
| --- | --- |
| `x = e` | an immutable binding |
| `let x = e` | reassignable: `now x = e2` |
| `mut xs = e` | the value (a struct, List, Map or Bytes) changes in place |
| `let mut x = e` | both |
| `x: T = e` | with a type |
| `type Score = int in 0..100` | a type alias |
| `const limit = 64` | a constant of the file, known when it builds |

1. Integer literals are `int` (64-bit). A float literal needs a digit on
   each side of `.`: `1.0`, never `.5`.
2. Escapes are `\n`, `\t`, `\\`, `\"`, `\{`, `\}` and `\u{41}`. Only
   `f'...'` interpolates `${expr}`. In an `f'...'`, `{` then a name or a
   dotted path then `}`, not right after a `$`, is an error whatever the
   name, since it would print its braces: `f'{key}: ${v}'` is "`{key}` in
   an f-string prints the braces", whose help says to write `${key}` for
   its value or `\{key}` to keep the braces. Other braces are text, as
   in `f'{"port": ${port}}'` and `"{key}"`.
   lsc-89a37e35's `lsc migrate` wrote `\{` in code written for an earlier lsc, which
   printed the braces (`f-string-braces`); `lsc fix` writes `${name}`
   (`f-string-placeholders`) where the file writes that name elsewhere and
   the project's lightscript.migrated is absent or lists `f-string-braces`,
   and otherwise leaves it; and `lsc fmt` writes `\{` back wherever a `{`
   starts such a pattern.
   `raw'...'` and `raw#'...'#` keep backslashes. `char'A'` is the code
   point, an `int`.
3. `now` marks every change: `now x = ...`, `now xs.push(...)`,
   `now m["k"] = v`, `now p.x = 1`. There is no `+=` or `++`: write
   `now x = x + 1`.
4. `mut` does not apply to a str or a number. Use `let`.
5. `true`, `false` and `null` are values. `pass` is the empty statement.
6. A tuple's parts are read by destructuring: `(a, b) = pair`. There is no
   `pair.0`. A closure's parameter, a `for` head's part after its first
   name, and a waited tuple destructure too: `ps.sortedBy(((name, _)) =>
   name)`, `for i, (k, v) in xs.enumerate():`, `(a, b) <= f()`.
7. A line that starts with `(` starts a new statement after a binding
   (`v = f(x)`, `v = if c: 1 else: 2`), an assignment (`now x = 1`), a
   `return`, a wait (`await f()`, `x <= f()`), an `if`, `for` or `while`,
   or when it is a tuple, such as `(a, b)`. So a block may end with
   `(a + b) * 2` after any of them. The statement that the line follows
   is the one at the line's indentation: a block whose last line is
   `print(v)`, or a binding whose `else:` value is a call, ends before
   it. Inside brackets, a line that starts with a tuple at an item's own
   indentation starts the next item, as `("b", 2)` under `("a", 1)` in a
   List, or `(1, 2): "a"` in `Map(...)`. After an expression statement at
   that indentation, a bare value or call such as `show` or `f(x)`, it
   could call that value, so `lsc` refuses it ("this line could call the
   value that ends the line above"): bind its value first, as in `v = (a +
   b).text()`, or, inside brackets, end the item above with a comma.
   Inside brackets, a line at an item's own indentation that starts with
   `+` adds to that item, as `"total: "` then `+ n.text()` in a call's
   arguments; in a list literal or a call's arguments, one that starts
   with `(` or `[` is the next item, as `[1, 2]` under `f(x)`. One that
   starts with `-` could subtract or start an item `-x`, so `lsc` refuses
   it ("this line could continue the item above or start a new one"),
   with a help line that names the line's first token: end the line
   above with a comma, or put the expression it continues in parentheses
   (a label stays outside: `a: (xs[0])`). So does a `(` or
   `[` line under a collection `for` or `if` item (in its body, or back
   at the list's indentation after it), in any other bracket list (a
   struct literal's fields, a parameter's default, `Map(...)`'s pairs),
   and a `+`, `-`, `(` or `[` line after a parameter's type. The older
   exceptions stay: a line that starts with a tuple, and a line after an
   item that a `?` skips when null, start the next item. Inside brackets,
   a line that starts with an operator no expression starts with (`==`,
   `!=`, `<`, `>`, `<=`, `>=`, `and`, `or`, `*`, `/`, `%`, `?:`) continues
   the expression above, at any indentation, as `and b < c` under `a`
   in a call's arguments. This applies to binary uses of these tokens;
   `and:` and `or:` still start fields.
8. A changing method changes a field of a binding in place: `now
   self.out.push(b)`, `now w.bits.emit(1)`, `now p.seen.add(x)`, and an
   interface's `mut self` method, as `now h.sink.put(1)` on a field
   `mut sink: Sink`. The rule is `now p.f = v`'s: the last field is
   `mut`, or the path is one field of a `mut` binding (a method's `mut
   self` too). A list's `insert` and `remove`, an iterator's `next`, a
   `Hasher`'s `add` and an index write (`now p.xs[i] = v`) take a
   binding: copy the field into a `mut` local, change it, and assign it
   back. On node each such change copies the field, as that copy-out
   does, so a loop of changes to a list or `Bytes` field is quadratic
   there (20,000 `now e.log.push(i)` take seconds): in a hot loop on
   node, copy the field into a `mut` local before the loop and assign it
   back after.
9. `const name = value` goes at the top level of a file. The value is
   known when the program builds: a literal, another constant, an integer
   type's `min` or `max`, or `+ - * / %`, comparisons, `and`, `or` and
   `not` on them, as in `const day_ms = 24 * hour_ms`. Integer arithmetic
   is exact, and a division by zero is an error. An integer constant
   without a type fits whatever integer type its use needs, as a literal
   does, so it may bound a range type (`int in 0..limit`), size a channel
   (`Channel<int>(capacity: workers)`) or give a field's default.
   `pub const` lets another module write `config.limit`. A constant cannot
   change, and a local may take its name.
10. A computed constant: `const name: T = value` names its type, and its
    value is worked out at its first read, so it may call your functions, as in
    `const words: regex.Regex | regex.RegexError = regex.compile("^[a-z]+$")`.
    The value uses no
    capability, never waits, and its type holds only data (it fits
    `Equal`). Nothing it reaches may read the constant again, print, read
    an error's trace or ask whether memory is short (`tryPush`,
    `tryConcat`, `Bytes.tryWithCapacity`), and `callerLocation()` has no
    caller there. `[irq]` code and a `gpu fn` cannot read it, and a range
    bound or a default needs a constant without a type. A `!` in the value
    makes the error the constant's value, so its type includes the error.
    Every later read gives the value of the first read, kept for the rest
    of the process. Natively, tasks that read it first at once each work it
    out, the first to finish keeps its value, and no read waits. Computed
    constants are on in every build; `--unstable-computed-const`, which
    turned them on before, is refused ("computed constants are on by
    default: drop `--unstable-computed-const`").

## Control flow

```lsc
// run: lsc run --dev main.lsc
struct Circle:
  radius: int in 0..1000

struct Square:
  side: int in 0..1000

type Shape = Circle | Square

fn area(shape: Shape) -> int:
  if shape:
    | is Circle: 3 * shape.radius * shape.radius
    | is Square: shape.side * shape.side

fn load(n: int) -> str:
  if n:
    | > 5: "busy"
    | else: "ok"

fn tier(cents: int) -> str:
  if:
    | cents > 100_000: "gold"
    | else: "basic"

fn sign(n: int) -> int:
  if n < 0: -1 elif n == 0: 0 else: 1

fn outside(n: int) -> bool:
  n < 0 or n > 9

fn main[log]():
  print(area(Circle(radius: 5)))
  print(load(9))
  print(tier(5))
  print(sign(-5))
  print(not outside(3) and outside(12))
  let i = 0
  while i < 10:
    now i = i + 3
    if i == 6: continue
    if i > 7: break
  print(i)
  xs: List<int in 0..9> = [1, 2, 3]
  for x in xs: print(x * 10)
  for k, v in Map("a": 1): print(k + "=" + v.text())
  for (s, n, ok) in [("b", 2, true)]: print(f'${s}${n}${ok}')
  print([for x in [3, 1, 2, 4]: if x > 1: x])
  print([for x in [3, 0, 2]: if x > 2: x elif x > 0: 1 else: 0])
```

```output
75
busy
basic
-1
true
9
10
20
30
a=1
b2true
[3, 2, 4]
[3, 0, 1]
```

1. There is no `match` and no `enum`. Use a union of structs and a
   pipe-case `if`. Arms are `| is T:`, a comparison (`| > 5:`, `| == 3:`),
   or `| else:`. On a union, the arms must cover every member, or end with
   `| else:`.
2. A bare `if:` takes boolean arms. `if` is an expression:
   `x = if ok: 1 else: 2`.
3. `:=` binds inside a condition: `if (y := f(3)) and y > 0:`, and
   `while v <:= ch.receive():`, which ends when the value is `null`.
   1. In a head, `x <= f()` with no `x` in scope, whose body or the rest
      of whose head reads `x` (as a pipe-case `if`'s `| is T:` or `| > 2:`
      arm reads its subject), is `x <:= f()`: it waits and binds. With
      `x` in scope, it compares. With `x` read nowhere, as a misspelled
      name is, it compares too, so the error is the unknown name, with the
      name it may misspell.
   2. A `while` binding stops only at `null`. Where its value can also be
      an error, as a stream's `read` gives `Bytes | IoError | null`, each
      path through the body that goes round again must stop at the error
      (`if v is IoError: break`), pass it up (`v!`), or go through a
      branch written for the error; otherwise the loop is an error.
      `while v <:= s.read(max: n)!:` returns the error.
      1. A branch written for the error is one that `is` tests chose and
         where `v` can hold only errors: the then-branch of
         `v is IoError` (as a polling loop's `if v is TimedOutError: continue`,
         or `if v is IoError: log(v.message)`, which logs and goes
         on), the `else:` of `v is Bytes`, also at the end of an `elif`
         chain, an `| is IoError:` arm, or an `| else:` arm after the
         success arms. An `else:` whose only line is an `if` is an
         `elif`.
      2. Testing only the success type handles nothing: with
         `if v is Bytes: log(v.length())` and no `else:`, a read that
         keeps failing goes round forever, so it is an error. Nor does an
         `is` used as a value (`seen = v is IoError`), an `elif` with no
         `else:` after `v is Bytes`, or a test that may not run, as one
         inside a closure or an inner loop that may not run. A `break` in
         an inner loop leaves only that loop, so
         `if v is IoError: break` there goes on with the outer loop.
      3. An `if` whose value is used must have its `else:`, so that
         `else:` counts only when it leaves the round with `continue`,
         `break` or `return`. `x = if v is Bytes: v.textLossy() else: ""`
         gives a default whatever the error, and is an error;
         `x = if v is Bytes: v.textLossy() else: continue` skips it. The
         same holds for the `| else:` of a pipe-case `if` whose value is
         used.
      4. The rule sees the error members that the loop's own code names. In
         a generic function, `while v <:= ch.receive():` on a
         `Channel<T>` compiles even when a caller's `T` holds an
         `IoError`; `Channel<T | IoError>` is checked.
4. `for x in xs` takes a List, a Map (its keys), Bytes (each byte, a
   `uint8`), a `Seq` or an Iterator.
   `for k, v in` takes a Map or a list of pairs, and
   `for (a, b, c) in rows` takes each tuple of a list apart, with 2 to 8
   names, with or without the parentheses. A list comprehension's `for`
   takes one name or two.
5. A range loop is `for i in a.until(b):`, from `a` up to but not
   including `b`; `for i in a.through(b):`, which includes `b`; or
   `for i in xs.indices():`, which is `for i in 0.until(xs.length()):`. `a` and `b` are integers of one type (a
   literal takes the other end's), each evaluated once, `a` before `b`.
   When the end is not past the start the range is empty: there are no
   descending ranges and no step. `through` tests before it steps, so
   `a.through(int.max)` ends without an overflow, and `continue` goes on
   to the next integer. The checker reads the loop as `while i < n:`
   does: `i` runs from `a`'s least value to `b`'s greatest less 1
   (`through`: `b`'s greatest), so `i + 1` needs no mode;
   `xs.indices()`, and `a.until(xs.length())` with `a` at least 0, prove
   `xs[i]` while the body changes no `xs`; and a counter the body steps
   is bounded by the passes the ends' checked ranges allow (`b`'s
   greatest less `a`'s least, plus 1 for `through`), as a `while` loop's
   counter is.
   A list comprehension's head takes the same forms. `n.times():` runs
   its block `n` times, none for `n` of 0 or less; the block takes no
   parameter, `return` and `!` in it leave the function, and `break` and
   `continue` are errors, as in an `.each` block. A range is not yet a
   value: `0.until(5).map(...)` is an error that names the `for` form.
   `for i in 0..n:`, `0..<n` and `0..=n` are parse errors, and `lsc fix`
   rewrites them to `0.until(n)`, `0.until(n)` and `0.through(n)` (rule
   `range-loops`). For each element of a list and
   its index, write `for i, x in xs.enumerate():`.
6. A `while` loop that can never end once it starts is an error, as an
   unproven overflow is. That is a loop whose condition is not the literal
   `true`, reads only names, fields, indexes, literals, operators and type
   tests (no call and no wait), and reads only locals and parameters of
   the function; whose body changes none of those names (no `now` whose
   target starts with one, and no `mut` argument of one); and whose body
   has no way out: no `break` of this loop (one in a nested loop leaves
   that loop), no `return`, no `!`, no `yield` and no `asm`, in a
   statement or inside an expression, as in `?: break`. Such a loop either
   never runs or never ends. The error names the condition's bindings:
   change one in the loop, or leave it; a loop meant to run until the
   program stops is `while true:`, inside an `if` with the old condition
   where it matters. A call in the condition, a service's state and a
   module's constants (which are functions) pass, since a call may see
   state that changes elsewhere. A `while` inside a task block follows the
   same rule.
7. `[for x in xs: if cond: expr]` is a list comprehension. A list item
   may be a value, `x?` (the value of `x`, or nothing when it is
   `null`), `...xs`, `for x in xs: item` or `if cond: item`, and each
   arm of a `for` or an `if` is a list item too.
   1. An `if` item takes `elif` and `else` arms:
      `[if big: "lg" elif small: "sm" else: "md"]`. The condition runs
      once, and the arm taken adds its items; with no `else`, a failed
      condition adds none. The `else` arm sees the condition narrowed
      false, as an `if` statement's does, but not the names the
      condition binds with `:=`. The list's element type takes each
      arm's.
   2. On the arm's line, an `elif` or `else` joins the nearest `if`
      that has none yet: `[if a: if b: x else: y]` gives `y` when `a`
      holds and `b` does not. One that starts a line joins the `if`
      whose line starts at its column, as an `if` expression's does:

      ```lsc-fragment
      fn classes(big: bool) -> List<str>:
        [
          "px-4"
          if big: "text-lg"
          else: "text-sm"
        ]
      ```

      When the lines of two `if`s at its bracket depth start there, one
      of them an `if` item, it is the error "ambiguous `else`: put the
      inner `if` on its own line"; when none does, it is the error "an
      `else` that starts a line goes at the indent of its `if`'s line".
   3. An `if` item may take `|` arms instead, as a pipe-case `if` does:
      `if:`, then each arm on a line of its own, further in than the
      `if`'s line and all at one column, `| cond: item`, with
      `| else: item` last. It is the item `if`, `elif` and `else` make:

      ```lsc-fragment
      fn classes(big: bool, wide: bool) -> List<str>:
        [
          "px-4"
          if:
            | big: "text-lg"
            | wide: "text-md"
            | else: "text-sm"
        ]
      ```

      A `|` line at the arms' column always starts the next arm, so
      `| else:` never joins an `if` inside an arm. The arms take no subject:
      `if x:` with `|` arms is an error, so test the value in each arm,
      as `| x > 5:`. An arm after `| else:` is "unreachable case", and
      `if:` with only `| else:` is an error.
   4. `lsc fmt` writes an `if` item that has an `else` and one condition
      on one line, `if c: a else: b`, when it fits, holds no comment,
      neither arm holds an `if`, and it is not in the arm of an `if` item
      with no `elif` or `else`;
      every other `if` item with an `elif` or `else` takes `|` arms.
8. The boolean operators are the words `and`, `or` and `not`. There is no
   `&&`, `||` or `!x`.
9. `cpu.cold:` marks a block that rarely runs, such as an error path: a
   native build moves it out of the hot path (after the function's other
   code, or on macOS into a separate cold function), so the common path
   runs straight on. It changes only speed, so it needs no capability,
   and what may run around it may run in it. Put it at the top of the
   branch that is rare: the rest of the code it starts in is cold too,
   so at the top of a function body it marks the whole function rare.
   Node and lsc's native code ignore it.

   ```lsc
   fn total[log](xs: List<int>) -> int:
     let sum = 0
     for x in xs:
       if x < 0:
         cpu.cold:
           log.error("negative: " + x.text())
       now sum = sum.add(x, saturate)
     sum

   fn main[log]():
     log(total([3, -1, 4]).await)
   ```

   ```output
   6
   ```

## Functions and closures

```lsc
// run: lsc run --dev main.lsc
struct Point:
  x: int in 0..100
  y: int in 0..100

fn grow(mut p: Point):
  now p.x = 50

fn sum(...xs: List<int in 0..100>) -> int:
  let t = 0
  for x in xs: now t = t.add(x, saturate)
  t

fn divmod(a: int in 0..100, b: int in 1..10) -> (int, int):
  (a / b, a % b)

fn main[log]():
  mut here = Point(x: 1, y: 2)
  grow(mut here)
  print(here.x)
  ys: List<int in 0..100> = [4, 5]
  print(sum(1, 2, ...ys))
  (q, r) = divmod(17, 5)
  print(q)
  print(r)
  double = x => x * 2
  print(double(21))
  small: List<int in 0..9> = [3, 1, 2]
  print(small.map(x => x * 10))
  words = ["pear", "fig", "apple"]
  print(words.sortedBy(w => w.length()))
  print([4, 1, 3].sortedWith((a, b) => b.compare(a)))
```

```output
50
12
3
2
42
[30, 10, 20]
["fig", "pear", "apple"]
[4, 3, 1]
```

1. A `mut` parameter changes the caller's value; the caller writes
   `grow(mut here)`. Only a struct, List, Map or Bytes may be `mut`.
   `mut` goes before the name, never in the type: `account: mut Account`
   is an error, which `lsc fix` rewrites to `mut account: Account`, as
   it does for a field or a local.
2. `...xs: List<T>` is a rest parameter. `...ys` spreads a list into it.
3. A closure is `x => e`, `(a, b) => e` or, with no parameters, `=> e`:
   `lazy = => load()`, and `=> => x` gives a closure. `() => e` compiles
   with a note, and `lsc fix` writes `=> e`. Its parameters take no
   types. Pass closures to built-in methods (`map`, `parallelMap`,
   `filter`, `find`, `findIndex`, `any`, `all`, `count`, `fold`,
   `sortedBy`, `sortedWith`, `.then.map`) or bind them to a name.
   A user function takes code as a block instead (item 4).
   Where a closure is expected, `.name` is the accessor `x => x.name`, as
   in `users.map(.name)` (`lsc doc cases`, item 10). A closure that is
   never called, as a statement or as the last line of a branch or block
   whose value is dropped (`tasks.all: => task work()`), is an error: its
   body would never run. A closure body is one expression. For several
   steps, write a named `fn` and call it, `(a, b) => byTotal(a, b)`, or put
   the steps in an `if` expression's indented branches. A closure
   captures only constants: bind a copy first (`limit_now = limit`), which
   `lsc fix` writes where it can (the error's help says when).
4. A block function takes code as its last parameter, which has a block
   type: `body: (int) -> int`, `body: (str, int) -> bool`, or
   `body: () -> unit`. A call writes the block after its `:`:
   `each(xs): x =>` and the block's lines below, or one statement on the
   same line; `(a, b) =>` for two or more parameters, in their `( )` as
   a closure's (`: a, b =>` is an error that says so), and the lines at
   once for none. `f(): () =>` and `f(): =>` compile as `f():` with a
   note, and `lsc fix` removes the arrow; a block whose one statement is
   a closure writes it in `( )`, as `f(): (=> x)`. A call with a block
   is a whole statement, or the whole value after `=`, `<=`, `return` or
   `now x =`, or it stands inside brackets (6 below). The arguments
   before the block take labels as in any call (item 9), and the block
   fills the block parameter however they are written:
   `inBatches(ids, size: 2): batch =>`
   or `inBatches(ids: ids, size: 2): batch =>`. A method call keeps its
   `()` before the `:`: `q.each(): row =>`. The last example of this
   section shows each form.
   1. The block runs in the caller. Its `return` and `!` leave the
      caller's function, and its `break` and `continue` reach the
      caller's loop. The callee's own `return` ends only the call. The
      call's other arguments run in the caller too, before the callee's
      code, with the caller's capabilities. A block whose type gives
      exactly `unit` takes a last `await f()!` line as a statement, as
      on any other line; where it gives a union, as `unit | int`, its
      last line is its value.
   2. The callee can only call its block, as in `body(x)`, or pass it on
      from another call's block, as in `each(xs): x => body(x)`. A call
      of the block takes no wait mark: the block's own lines carry theirs.
   3. The checker treats a block as a loop body that runs any number of
      times, zero included, so a fact about a caller's binding that the
      block changes must hold on every run. For the same reason a block
      cannot use a caller's binding that holds a task: wait for it
      outside the call, or start the task inside the block.
   4. A type parameter that only the block fixes takes the block's last
      value's type, as `R` in `map` below.
   5. Each call copies the block function in place. So a block function
      cannot call itself with a block, and it cannot yet hold `task`, take
      a `mut` parameter, be a generator, an interface method or a service
      method, or give or take a task or a `Seq` through its block.
   6. Inside `( )`, `[ ]`, a call's arguments, a `~` group's lines or
      `${...}`, a block call may stand anywhere, as an argument, an item
      or an operand: `log(q.collect(): n => n.upper())`,
      `[q.first(): r => r.id, 0]`, `(q.collect(): n =>
      n.upper()).join(", ")`. Its block is one statement that starts on
      the call's line and ends where a closure's body ends: at the `,`,
      `)` or `]` at its depth, or at a new line at its item's
      indentation. The statement may wrap over lines inside the
      brackets, and a line that starts with `.` chains onto the
      statement, as after a closure's body (M19), not onto the block
      call. A second statement is an error: bind the call first, as in
      `names = q.collect(): n =>` and its lines. Only `:` opens such a
      block, never `{`. Its `!` and `return` leave the function that
      wrote it, a closure's when it stands in that closure's body.
      Outside brackets, a block call as an operand goes in `( )`:
      `1 + (q.sum(): r => r.size)`. The `:` of a head inside brackets
      (a comprehension's `for` and `if`, an `if` expression) ends the
      head, and so does a Map pair's, so `Map(f(x): v)` is the key
      `f(x)`; a block call there goes in `( )`, as `Map((f(x): y =>
      y): v)`, while a pair's value needs none.
   7. A List, Set, Seq or Iterator has the built-in block method
      `each`, as does a struct that implements an `Iterator<T>` and has
      no method `each` of its own: `xs.each(): x =>` runs its block once
      for every element, as the loop `for x in xs:` does, which lsc
      writes in its place. A Map's block takes the key and the value,
      `ages.each(): (name, age) =>`. The call gives no value, so it is a
      statement of its own. Its block's `return` and `!` leave the
      function, as in any block, but a `break` or `continue` in it,
      outside a loop of the block's own, is an error that says to loop
      with `for x in xs:`. A struct's own `each`, as `q.each(): row =>`,
      keeps its calls and its block's `break` and `continue`.
   8. When the block is on indented lines and the call is its statement's
      whole value, a line right after the block that starts with `.` and
      calls a method, at the indentation of the call's `:` line, chains
      onto the call's value, as the chain after the call in `( )` would:
      `names = q.collect(): n =>`, its lines, then `.join(", ")`. A run
      of such lines chains link by link, and a link with its own block,
      `.map(): r =>`, takes chain lines in turn. The statement's own wait
      waits for the whole chain, so a call that waits takes `.await`
      before its `:`, as in `names = q.collect().await: n =>`. A bare
      case line, `.yes`, stays a case. After a block on the call's line
      or in `{ }`, or after a block call that is no whole value, a `.`
      line keeps its meaning (item 5): bind the call first to chain
      there. `tasks.all:`, `tasks.settle:`, `cpu.noYield:`, `cpu.cold:`
      and `defer:` take no chain line.
5. A block type may name a receiver first, with a dot: `(.Html) ->
   List<Node>` or `(.Html, str) -> List<Node>`. The callee passes the
   receiver first, `body(h)` or `body(h, s)`, and the block's `x =>`
   names only the parameters after it. The receiver example below shows
   each rule.
   1. In the block, a statement that starts with `.` calls a method of
      the receiver, `.h1(x)`, and is an item: the block's value is the
      list of its items' values, in order, so the block type's result is a
      `List`, and each item's method must give a value. Where that
      `List`'s element is a type parameter, the items fix it, as a list
      literal's elements do. Other statements run as usual. A method with
      no other argument and a block keeps no `()`: `.ul:`. A `.name` with
      no call after it is no item but a case ("Cases"); alone on a line
      of the block, it is an error that says to write `.name(...)`.
   2. The receiver has no name. A `.` item reaches the nearest receiver
      block through `if`, `elif`, `else`, pipe-case arms and `for`
      bodies. Any other block hides it, with an error that names that
      block: a block with no receiver, a closure, a `while` loop or a task
      group. An inner receiver hides an outer one: a method the inner one
      lacks is an error, never a call on the outer one.
   3. A `.` item is a statement, never a value: `x = .h1("a")` is an
      error, as is an item in an `if` whose value is used.
   4. `.f(x)!` passes an error up from the function that wrote the
      block, as any `!` there does; without `!`, an item that may be an
      error needs a list type that holds the error.
   5. A `.` item cannot call a method that changes its receiver (`mut
      self`, or `push` on a List): a receiver block builds a list and
      changes nothing.
   6. A line that starts with `.` under a line, indented deeper, is
      "unexpected indent": end the line above with `:` to open a block,
      or wrap a chain in `( )` to continue it.
   7. Inside brackets (item 4.6), a receiver block holds one item or
      statement too, as `log(page("Menu"): title => .li(title))`.
   8. After a `.` item's own block, as `.ul:` and its lines, the next `.`
      line is the next item. After any other statement's block call on
      indented lines, it is a chain line (item 4.7), which the checker
      refuses where an item would reach a receiver: bind the block call
      before the receiver block's call, or put a line that is no `.`
      line, such as `pass`, between the block and the item.
6. Function names, and bindings that hold a closure, are camelCase.
   Parameter and other binding names are snake_case; `lsc` warns
   otherwise, but in a file with a `// allow: naming` line. Such a line
   is a comment that starts at column 1, and it names lints, apart by
   commas or spaces; `naming` is the one lint, and another name gets a
   warning. Any other comment that names a lint after `allow:`, as
   `  // allow: naming`, `//allow: naming` or one after code on its
   line, turns nothing off and gets a warning that says so. A line of a
   multiline string is no comment, so it is neither.
7. A function may share a name with a built-in method (`get`,
   `length`, `push`...), but `x.get(0)` calls `x`'s built-in method
   `get`: where your function `get` takes `x` too, the call is an error,
   and `get(x, 0)` calls yours ("Names", "Methods and your own
   functions").
8. `callerLocation()` gives, as a str, the file and line of the call
   to the free function it is written in: `test_sum.lsc:7`. Each call of
   that function passes it as a hidden last argument, so a call may pass
   one more argument, a str, to stand in for its own place, as a helper
   passes on its own `callerLocation()`. It is an error in `main`, in a
   method and in a function with a rest parameter. `lsc/testing`'s checks
   report their caller's line this way (`lsc doc testing`). A node
   library's export of such a function takes only its visible parameters,
   and a call from JavaScript gives `(JavaScript)` as its place. `lsc fmt
   --write` compares each file's syntax tree, and `lsc fix --fmt` the
   program's IR with every place the same, so formatting that moves a
   call's line still writes.

```lsc
fn here() -> str: callerLocation()

fn whereFrom(at: str) -> str: here(at)

fn main[log]():
  log(here().endsWith(":6"))
  log(whereFrom("elsewhere.lsc:3"))
```

```output
true
elsewhere.lsc:3
```

```lsc
fn each(xs: List<int in 0..9>, body: (int in 0..9) -> unit):
  for x in xs:
    body(x)

fn twice(x: int in 0..9, body: (int in 0..9) -> int in 0..9) -> int in 0..9:
  body(body(x))

fn map<T, R>(xs: List<T>, body: (T) -> R) -> List<R>:
  mut out: List<R> = []
  for x in xs:
    now out.push(body(x))
  out

fn firstOver(xs: List<int in 0..9>, limit: int in 0..9) -> int:
  each(xs): x =>
    // A block's `return` leaves `firstOver`, not `each`.
    if x > limit: return x
  -1

fn main[log]():
  let total = 0
  each([1, 2, 3]): x =>
    now total = total.add(x, saturate)
  log(total)
  y = twice(2): n => n.min(4) + 1
  log(y)
  log(firstOver([1, 5, 7], 4))
  words = map([1, 2]): n =>
    n.text() + "!"
  log(words.join(" "))
  log((map([3, 4]): n => n.text()).join("+"))
  ys: List<int in 0..9> = [1, 2, 3, 4]
  for i in ys:
    each([2]): x =>
      // `continue` reaches the `for` around the call.
      if x == i: continue
    if i == 3: break
    log(i)
```

```output
6
4
5
1! 2!
3+4
1
```

```lsc
struct Html:
  depth: int in 0..100

  fn li(self, text: str) -> str:
    "<li>" + text + "</li>"

  fn ul(self, body: (.Html) -> List<str>) -> str:
    "<ul>" + body(self).join("") + "</ul>"

fn page(title: str, body: (.Html, str) -> List<str>) -> str:
  "<h1>" + title + "</h1>" + body(Html(depth: 0), title).join("")

error struct Empty:
  at: int

struct Form:
  depth: int in 0..100

  fn field(self, name: str) -> str | Empty:
    if name == "": return Empty(at: self.depth)
    name + "=?"

fn fields(body: (.Form) -> List<str>) -> List<str>:
  body(Form(depth: 0))

fn query(names: List<str>) -> str | Empty:
  parts = fields():
    for name in names:
      // `!` passes the error up from `query`.
      .field(name)!
  parts.join("&")

fn main[log]():
  drinks = ["tea", "milk"]
  html = page("Menu"): title =>
    .ul:
      for drink in drinks:
        .li(drink)
    if drinks.length() > 1:
      .li(title + " ends")
  log(html)
  log(query(["a", "b"]) catch "empty")
  log(query(["a", ""]) catch "empty")
```

```output
<h1>Menu</h1><ul><li>tea</li><li>milk</li></ul><li>Menu ends</li>
a=?&b=?
empty
```

9. A parameter's name is its label. A call may label any argument after
   its positional ones, as `area(3, height: 4)`. Each parameter takes
   exactly one argument, labeled or in its place, but one with a default
   may be left out (item 11).
   The arguments run in the order they are written, so labels may come
   out of the parameters' order only where no argument runs code: where
   each is a literal with no `${}`, a name, a field such as `p.x`, a
   closure, or a list, tuple or struct literal of those. Anything else, a
   call, an f-string or `x + 1` included, may run code of the program's,
   so its call writes the labels in the parameters' order, or binds the
   value to a name on the line before. A method's parameters after
   `self`, an interface method's included, are its labels too. A closure
   takes its arguments in order, without labels, and so does a function
   with a rest parameter.
   `Point(x: 1, y: 2)` names a struct's fields, not a function's
   parameters. A built-in's labels, as
   `fs.writeText(path, text, createNew: true)`, are its own.

```lsc
// run: lsc run --dev main.lsc
struct Box:
  side: int in 0..10

  fn scaled(self, by: int in 0..10, plus: int in 0..10) -> int:
    self.side * by + plus

fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn noted[log](name: str, value: int in 0..100) -> int in 0..100:
  print(name)
  value

fn main[log]():
  print(area(3, 4))
  print(area(3, height: 4))
  print(area(height: 4, width: 3))
  print(Box(side: 2).scaled(plus: 1, by: 5))
  height = noted("height", 4)
  width = noted("width", 3)
  print(area(height: height, width: width))
```

```output
12
12
12
11
height
width
12
```

```lsc-error
fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn main[log]():
  log(area(width: 3, 4))
// error: an argument without a label cannot follow a labeled one
// fix: `area(width: 3, height: 4)`, or `area(3, 4)`
```

```lsc-error
fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn main[log]():
  log(area(3, heigth: 4))
// error: unexpected argument label `heigth`
// fix: `height:`, as the help line says
```

```lsc-error
fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn noted[log](name: str, value: int in 0..100) -> int in 0..100:
  log(name)
  value

fn main[log]():
  log(area(height: noted("height", 4), width: noted("width", 3)))
// error: `area` takes `width` before `height`: write its labels in that order here
// fix: `area(width: noted("width", 3), height: noted("height", 4))`, or bind each value to a name on the line before
```

10. `f~` at the end of a line opens an argument group: each line below
    it, one level deeper, is one of `f`'s arguments, and the group ends at
    the first line no deeper than the `f~` line. So a call with long
    arguments, or with a group or a Map in them, takes one per line with
    no `)` to close. Labels and Map pairs follow the rules of `( )`, and an
    argument line may be a group itself, after its label or key. A group
    is a whole statement, the whole right side of `=`, `<=`, `now x =` or
    `return`, or the call after `now`, `await` or `task` there. Anywhere
    else, as in an operand, an `if` head or brackets, and on one line, a
    call keeps `( )`. The callee is a name or a dotted path, with type
    arguments or capabilities if it has them: `log.out~`,
    `Map<str, int>~`, `save[fs.under(dir)]~`. Nothing follows a group:
    to chain on its value or pass its error up with `!`, write `( )`. A
    call that takes a `:` block keeps `( )` too. `lsc fmt` keeps each call
    as it is written: it never turns `( )` into a group, or a group into
    `( )`.

```lsc
// run: lsc run --dev main.lsc
struct Limits:
  body_bytes: int
  timeout_ms: int

struct Config:
  port: int
  headers: Map<str, str>
  limits: Limits

fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn main[log]():
  c = Config~
    port: 8080
    headers: Map~
      "x-frame-options": "DENY"
      "cache-control": "no-store"
    limits: Limits(body_bytes: 1_000_000, timeout_ms: 5_000)
  print(c.headers.length())
  print~
    area~
      3
      height: 4
```

```output
2
12
```

```lsc-error
fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn main[log]():
  log(area~ 3, 4)
// error: `~` ends its line: on one line, write `area(3, 4)`
// fix: `area(3, 4)`, or `area~` with one argument per line below it
```

```lsc-error
fn area(width: int in 0..100, height: int in 0..100) -> int:
  width * height

fn main[log]():
  x = area(3, 4) + area~
    1
    2
  log(x)
// error: a `~` group stands at the head of a line; here, write `area(` and `)`
// fix: `area(1, 2)`, or bind the group to a name on the lines before
```

11. A parameter may give a default after its type, `height: int = 1`,
    and a call may leave it out: positional arguments fill the parameters
    from the first, and labels may skip any with a default, as
    `box(3, depth: 9)`. A default follows a field default's rules: a
    literal, a constant, a case (`tier: Tier = .commit`, or
    `Tier.commit`; `lsc doc cases`), `null`, `[]`, an empty
    `Map<K, V>()`, or a struct's literal of these (`lsc doc structs`).
    Each call that leaves the parameter out gets its own copy, so a `[]`
    is never shared. Outside a generic function, a default may also be
    any expression that uses no capability, waits for nothing and can't
    fail, such as `limit() * 2`: it runs once in each call that leaves
    the parameter out, in the scope of the module that declares it.
    One that reads another parameter is an error: take
    `n: int | null = null` and write `n ?: m` in the body.
    1. Where the type names a type parameter, the default is `null` or
       `[]`, as `on_click: M | null = null`.
    2. A block parameter's default is `[]`, for a block whose result is a
       List: a call with no block gets a block with no items.
    3. A `mut` parameter, an interface method's parameter, and a function
       with a rest parameter or that calls `callerLocation()` take no
       default.
    4. A method's defaults fill a `.` item of a receiver block by the
       receiver's type. Any other method call is filled by the method's
       name, where every method of the name that takes the arguments
       gives the same defaults and no built-in method has the name;
       otherwise write the argument.
    5. A node library's export takes `undefined` for a `null` default,
       and the last parameters with `null` defaults are optional in its
       `.d.mts`.

```lsc
// run: lsc run --dev main.lsc
fn box(width: int in 0..10, height: int in 0..10 = 1, depth: int in 0..10 = 1) -> str:
  f'${width}x${height}x${depth}'

type Tier = .commit | .alt

fn button(label: str, tier: Tier = .commit) -> str:
  f'${label}:${tier}'

struct Html:
  depth: int in 0..100

  fn p(self, text: str, class: str | null = null) -> str:
    shown = class ?: ""
    if shown == "": f'<p>${text}</p>' else: f'<p class="${shown}">${text}</p>'

fn div(class: str = "box", body: (.Html) -> List<str> = []) -> str:
  f'<div class="${class}">' + body(Html(depth: 0)).join("") + "</div>"

fn main[log]():
  print(box(3))
  print(box(3, depth: 9))
  print(button("save") + " " + button("undo", tier: .alt))
  print(div())
  html = div(class: "page"):
    .p("one")
    .p("two", class: "lead")
  print(html)
```

```output
3x1x1
3x1x9
save:commit undo:alt
<div class="box"></div>
<div class="page"><p>one</p><p class="lead">two</p></div>
```

```lsc-error
fn box(width: int in 0..10, height: int in 0..10) -> str:
  f'${width}x${height}'

fn main[log]():
  log(box(width: 3))
// error: the call of `box` has no argument for `height`
// fix: `box(width: 3, height: 1)`, or give `height` a default: `height: int in 0..10 = 1`
```

12. A function takes at most 53 parameters, counting those lsc adds: one
    for a result it returns in memory (a `str`, a List, a struct or
    another aggregate), one for a faulting `gpu` function's fault word,
    one for a service method's state, and one for each
    capability it holds where the program narrows one. The error says how
    many lsc added. When a function's stack
    segment runs out, its call moves to a new one, and the move holds
    every argument in the last 2 KiB of the old segment, beside the work
    of the move itself. A function with more parameters than that holds
    is a build error: "`f` takes 54 parameters, more than a function can
    take and still move to a new stack segment when its own runs out:
    pass some of them together in a struct". A small function that calls
    no function of its own never moves, so it is not limited. One
    that nothing in the program reaches is a warning, not an error, so a
    library's importer is not stopped by a function it never calls; bare
    metal still refuses every such function.

## Structs and methods

```lsc
// run: lsc run --dev main.lsc
struct Counter:
  mut count: int in 0..1000
  label: str

  fn shown(self) -> str:
    self.label + "=" + self.count.text()

  fn bump(mut self):
    c = self.count
    if c < 1000: now self.count = c + 1

struct Rect:
  w: int in 0..100
  h: int in 0..100

struct Config:
  port: int in 1..65535 = 8080
  host: str = "localhost"

fn main[log]():
  mut c = Counter(count: 0, label: "hits")
  now c.bump()
  print(c.shown())
  p = Rect(w: 1, h: 2)
  print(Rect(...p, w: 9))
  print(Config(port: 9))
  print(Config().port)
```

```output
hits=1
Rect(w: 9, h: 2)
Config(port: 9, host: "localhost")
8080
```

1. Construct with named fields. `Rect(...p, w: 9)` copies the other fields
   from `p`, which may be any value that has them, as in
   `Rect(...load(), w: 9)`: another struct, an interface value, or the
   struct with other type arguments. It is read once, before the named
   fields. A value that waits is bound first: `r <= load(path)`, then
   `Rect(...r, w: 9)`.
2. A field declared `mut` changes through any binding. Any other field
   changes only as a direct field of a `mut` binding, `mut self` or a
   `mut` parameter: `mut` is shallow. A plain parameter, plain `self` and
   a `for` variable are copies, so a change through them stays there. A
   method that changes its receiver takes `mut self` and is called as
   `now c.bump()`.
3. `struct Empty {}` has no fields.
4. `port: int = 8080` gives a field a default, which a literal that leaves
   the field out takes; `Config()` builds a struct whose every field has
   one. A default is known when the program builds: a literal, a
   constant, a case (`theme: Theme = .dark`, or `Theme.dark`), `null`,
   `[]`, an empty Map, or a literal of a struct whose fields are these
   or have defaults, as `tls: Tls = Tls()` or
   `w: json.JsonWriter = json.JsonWriter()`. A field whose type names a type
   parameter takes a default that fits whatever the parameters are, as
   `out: List<M> = []`, `next: T | null = null` or
   `seen: Map<K, int> = Map<K, int>()`; `value: T = 0` is an error, since
   `0` is no `T` for every `T`. A generic struct's literal and an
   interface's field take none. Outside a generic struct, a default may
   also be any expression that uses no capability, waits for nothing and
   can't fail, as `message: str = usageText()`: it runs once in each literal that leaves the
   field out, after the given values and in field order, in the scope of
   the module that declares it, and never where the field is given;
   `json.decode` runs it only for a missing member. It cannot read
   another field. One that uses a capability, waits or gives an error
   union is a compile error that says so. With `...p`, every field the literal
   does not name comes from `p`, so `p` must have each of them, even one
   with a default; a named field wins over `p`.
5. A struct guards what it is built from with a `fn new(...)` that takes
   no `self`. Outside the struct,
   `Usage(...)`, with labels or positional arguments, calls it, and so
   do `shapes.Usage(...)`, `Usage.new(...)` and `json.decode`, whose
   `new` must take the fields by name; a `new` that fails there is a
   `refused` problem. Inside the struct, `Self(field: ...)` is the
   field-by-field literal, with its defaults, and `Self(...self, f: x)`
   copies with changes; `Usage(...)` there calls `new` too, except
   inside `new` itself, where it is an error. A `new` may return
   `Usage | TooLong`, and then every `Usage(...)` gives the union. A
   spread or a label that is not `new`'s from outside, and `Self(...)`
   outside a struct, are compile errors. A struct's other functions
   with no `self` are called by the type's name, `Usage.parse(text)`.

## Optional values, unions and errors

```lsc
// run: lsc run --dev main.lsc
error struct TooBig:
  limit: int

fn check(n: int in 0..100) -> int in 0..100 | TooBig:
  if n > 50: return TooBig(limit: 50)
  n

fn twice(n: int in 0..100) -> int | TooBig:
  v = check(n)!
  v * 2

fn main[log]():
  print(twice(10))
  r = twice(60)
  if r is TooBig: print(r.limit)
  print(r)
  xs = [4, 5]
  print(xs.get(9) ?: 0)
  let cached: int | null = null
  now cached ?= 5
  now cached ?= 6
  print(cached ?: 0)
  name: str | null = "ada"
  print(name?.upper() ?: "none")
  print(check(70) catch -1)
  print(name == "ada" and "ada" == name)
```

```output
20
50
TooBig(limit: 50)
0
5
ADA
-1
true
```

1. `T | null` is the optional type. `a ?: b` gives `b` when `a` is null.
   `a?.f()` calls `f` only when `a` is not null. `now x ?= v` sets `x` only
   when it is null. `a == b` and `a != b` take a `T` and a `T | null` in
   either order, a `float64` and a `float64 | null` too, and `null` equals
   no value.
2. `a catch b` gives `b` when `a` is an error: it replaces the error
   members of `a`'s type as `?:` replaces `null`, so `b.text() catch "?"`
   is a `str` and `doc.getString(i, key) catch ""` is one too. `b`
   runs only for an error. `catch` binds tighter than `?:`:
   `v catch d ?: e` replaces the error, then `null`. A value that is never
   an error is refused, as `!` refuses one. In a generic function, a value
   with a type parameter member, as `T | ParseError`, is refused too: a
   call may give `T` an error type, which `catch` would replace as well.
   Test the error by name there: `if v is ParseError: d else: v`. After a
   wait, `catch` applies to the waited result, as `!` does:
   `t <= load(p) catch ""` waits for `load`, then replaces its error.
   `catch` is a word only after a value, so a binding may still be named
   `catch`.
3. `error struct` declares an error type. A function returns it as one
   member of a union.
4. `e!` returns the error members of `e` from the function, and gives the
   rest. The function's return type must include those errors. `main` may
   return errors too: `fn main[fs, log]() -> null | IoError:` writes an
   error it returns to standard error, with its trace, and exits with
   status 1. "Error traces" below says what the trace holds.
5. Every error is handled, passed up or dropped on purpose. A statement
   that drops a value with an error member does not compile: a call
   `f()` or `m.f()`, a wait `await f()`, `<= f()`, `await h` or
   `f().await`, the last line of a loop's body or a branch of a dropped
   `if`, and the last line of a function that returns nothing or is a
   generator. The error says what to write:
   "the error of `f(...)` is dropped: pass it up with `f(...)!`, handle
   it, or drop it on purpose with `_ = f(...)`".
   1. `_ = e`, `_: T = e` and `_ <= e` (for a wait) drop the value on
      purpose. They bind no name, so a block may have any number of
      them, and `_` cannot be read. `let _` and `mut _` are errors. As
      a name does, `_` holds its value to the end of the block, so
      `_ <= fs.lock(p, timeout_ms: 0)!` keeps the lock until then.
   2. An error kept as data counts too: `now m.remove(k)` on a
      `Map<int, Bad>` gives a `Bad`.
   3. lsc-89a37e35's `lsc migrate` wrote `_ = f()` or `_ <= f()` at each, in code
      written before this rule, which keeps what the program did;
      its `--bubble-errors` wrote `f()!` where the function's
      return type holds the error (Commands, item 10.7). `lsc fix` writes
      neither: in code written today, the choice is yours.
   4. A statement whose value is dropped and that can do nothing does not
      compile: a literal, a name, a field read, `-x`, `not x` or an
      operator on such (`3`, `x`, `a.b`, `a + 1`, `a == b`), in the same
      places as above. A bare `3` that meant `return 3` stopped the
      branch from returning. The error says: "this value is dropped and
      does nothing", and the help names `return`, `_ = `, deleting the
      line, and `pass` for a branch's end (a branch of an `if` with an
      `else` that held only a `null` keeps one type with `pass`). A call, an index read, `is`, `fits` and an f-string are not judged,
      and the last line of a block whose value is used is its value.
6. `x is T` tests and narrows a union. After `if r is TooBig: return r`,
   `r` is the other members. A test that can never be true is an error,
   "this test is never true: `T` is not a member of `U`; delete the
   test", where `U` is the type `x` was declared with: `n is str` on
   an `int | null`, or `1.0 is Key`. `x is not T` there is "always
   true". Delete the test, and with `is` the code it guards. A loop's
   body is checked once per pass, so a test that only its first pass
   sees as dead, as of `y = x` in the loop after `x` was tested above
   it, is no error. Where another error stops the check inside a loop,
   the dead tests that loop's passes found so far wait for the check
   after it is fixed. A generic type, an interface value and a `Seq` are
   not checked, since what they hold is known only when the program
   runs. An error family is: it holds only the structs that join it.
   Where `T` is a built-in's name and `U` holds your item that
   `lsc fix` renamed from it, as `r is TimedOutError` on an
   `int | MyTimedOutError`, the error says "this `is TimedOutError` is
   always false", its help names `MyTimedOutError`, and `lsc fix` writes
   `MyTimedOutError` there ("Names: built-in names and your own", item 3).
   A comparison that can never hold is an error the same way: `==` or
   `!=` between a negative literal and a value whose type is one integer
   and `null`, where the integer's range holds no negative number, as
   `i == -1` on `s.indexOf(t)`'s `int in 0..2147483647 | null`: "this
   `==` is always false: the value is `int in 0..2147483647 | null`,
   never -1". A missing position is `null`, so write `i is null` for
   `i == -1` and `i is int` for `i != -1`, or `not s.contains(t)` and
   `s.contains(t)` for the call itself.
7. Built-in errors: the family `IoError(message, path)` and its 22
   members, such as `NotFoundError` and `TimedOutError`,
   `TreeError(message, path)`, `Utf8Error(message, validUpTo)`,
   `ParseError(message, at)`, `CancelledError(message)`,
   `OutOfMemory(message)`, `ChannelClosed`, `NotFinite`, `OutOfRange`.
   "Built-in errors" below
   gives their fields.

### Error families

```lsc
// run: lsc run --dev main.lsc
error interface StoreError:
  message: str
  key: str

error struct Missing impl StoreError:
  message: str
  key: str

error struct Locked impl StoreError:
  message: str
  key: str
  holder: str

fn load(key: str) -> int in 0..9 | StoreError:
  if key == "a": return Missing(message: "no such key", key: key)
  if key == "b": return Locked(message: "locked", key: key, holder: "job 7")
  1

fn total() -> int | StoreError:
  load("c")!.add(load("a")!, saturate)

fn main[log]():
  for key in ["a", "b", "c"]:
    r = load(key)
    if r:
      | is Locked: print("held by " + r.holder)
      | is StoreError: print(r.message + ": " + r.key)
      | is int: print(r)
  e = total()
  print(e)
```

```output
no such key: a
held by job 7
1
Missing(message: "no such key", key: "a")
```

1. `error interface` declares a family of errors: the fields every member
   has, and no methods. An `error struct` joins it with `impl`, restating
   the fields. A struct may join several families, and only an error
   struct with no type parameters may join one.
2. A family named in a type stands for any of its members. A member fits
   where the family is expected, with no `as`, and `!` passes a family up
   as it does a member.
3. `x is StoreError` matches every member. `x is Missing` matches one
   member, and `x is OtherFamily` a member that joins both.
4. A family is open: a package can add a member to it. So a pipe-case
   needs a case for the family, or `| else:`; a case for each member it
   has today is not enough.
5. The family's fields read on any value of it, and on a union of its
   members. `print` and `main` show the member the value holds.
6. A member holds only data that `print` shows.
7. A member named on its own stays a plain struct value. Where a family is
   expected, the member is copied into a box with a table that names it;
   on node, the value is the member's own object. A node library export
   does not take or return a family yet, as it does not a union.
8. `IoError` is a built-in family. "Built-in errors" below lists its
   members.

### Built-in errors

| Error | Fields | From |
| --- | --- | --- |
| `IoError` | `message: str`, `path: str \| null` | a capability call: `fs`, `proc`, `net`, `listen`, `keychain`, and the methods of their handles. It is a family: the value is one of the members below, which says what failed |
| `Utf8Error` | `message: str`, `validUpTo: int` | `b.text()` and `lsc/utf8`'s strict decoder, which decode Bytes the program holds: "invalid UTF-8"; `validUpTo` counts the bytes before the first sequence that is not valid UTF-8. `b.textLossy()` never gives one. Text read from I/O that is not UTF-8 is an `InvalidDataError` instead |
| `ParseError` | `message: str`, `at: int` | `float64.fromText(s)`: "invalid float" with `at` the byte offset where `s` stops being a number (its length when it ends too soon), or "float out of range" at 0; `int.parse(s)` and the other integer types' `parse`, read left to right with the first failure winning: "invalid int" in the same way, or "int out of range" at the digit that takes the value past the type, even when a byte after it does not fit ("invalid uint8", "uint8 out of range" for `uint8.parse(s)`); `lsc/time`'s `parse`, `parseMs` and `parseNs` and `lsc/url`'s `parse` and `decodeComponent`, with `at` a byte offset into the text; `lsc/csv`'s readers, with the row and column at the start of `message` and `at` a byte offset |
| `CancelledError` | `message: str` | `h.cancel()` on a task that it stopped ("cancelled"), or a program's own error for work that was called off; "cancelled" when not given |
| `OutOfMemory` | `message: str` | `mem.request(n)` when the system refuses the room or the heap's reserve is spent ("Memory budgets"); "out of memory" when not given |

Test an `IoError` by its member, as in `e is NotFoundError`: the
`message` text is for people and stays as it was ("file I/O failed",
"not found", "permission denied", "I/O failed: connection refused
(ECONNREFUSED)"). `path` is the path the call was given: `from` for
`fs.rename`, `a` for `fs.swap`, the link for `fs.symlink`, the new name for `fs.link`, the program for `proc.start`
(also when its `cwd:` or a redirect is what failed: the member says why),
the socket for `net.unix` and `listen.unix`, `from` for `fs.copyFile`
and `fs.clone` unless the error is at `to` (`fs.clone`'s `unsupported` is
at `to`), the directory for `fs.makeTempDir` and
`fs.makeTempFile` with `dir:`; it is `null` for `net.connect`,
`listen.tcp`, `listen.inherited`, `fs.makeTempDir` and `fs.makeTempFile` without `dir:`, and
a handle's methods, and for `within(ms: n, f(x))` past its deadline. A
literal builds a member: `OtherIoError(message: "m")` has path `null`, and
`TimedOutError()`, `CancelledError()` and `OutOfMemory()` have their usual
message. `IoError(message: "m")` is the error "an error family has no
constructor", and `lsc fix` writes the member its `kind:` named, or
`OtherIoError`. Every other field of a built-in error is given in a literal:
`ParseError(message: m, at: i)` and `Utf8Error(message: m, validUpTo:
n)`, since no default can say where text stopped fitting, so
`ParseError()` or `ParseError(at: 3)` is the error "`ParseError` needs
field `message`". A `FileInfo` literal, such as a test's fake, gives
every field, `modifiedNs`, `uid`, `gid`, `links` and `changedNs` too,
except `modifiedMs`, which it derives from `modifiedNs`.

| Member | When |
| --- | --- |
| `NotFoundError` | the path, program or socket does not exist (ENOENT), the path given to an `fs` call (both of `fs.rename`'s, `fs.swap`'s and `fs.link`'s, and `fs.symlink`'s target as well as its link), `proc.start`, `net.unix` or `listen.unix` is empty, with the message "the path is empty", or `env.homeDir()` or `env.configDir()` found no home |
| `ExistsError` | the path or the keychain item already exists (EEXIST) |
| `PermissionError` | the operating system refused it (EACCES, EPERM), or the keychain did: the program is not on the item's access list |
| `SandboxError` | a narrowing refused it: `fs.under`, `proc.only`, `net.only`, `net.onlyPath`, `listen.onlyPath`; `listen.inherited` refuses any narrowing of `listen` or `net` |
| `IsDirError` | the path is a directory where a file was needed (EISDIR) |
| `NotDirError` | a directory was needed (ENOTDIR) |
| `NotEmptyError` | the directory is not empty (ENOTEMPTY) |
| `IsLinkError` | the path is a symbolic link that the call does not follow, or a path that follows too many links (ELOOP) |
| `CrossDeviceError` | the paths are on different file systems (EXDEV) |
| `UnsupportedError` | the file system or platform does not support it |
| `InvalidError` | an argument is not valid: a mode, a prefix, a port, an offset (EINVAL), a `net.unix` or `listen.unix` path longer than the system takes, as "unix socket path is 136 bytes; the limit is 103", or a keychain name that is empty or holds a NUL byte |
| `TooLargeError` | the result does not fit the memory budget or the largest `Bytes` (`fs.readBytes` of a file past 2147483647 bytes), or `proc.output`'s `max_bytes:` |
| `TimedOutError` | a `timeout_ms:` or `within(ms: n, f(x))` ran out ("timed out", path `null`), or the connection timed out (ETIMEDOUT) |
| `RefusedError` | nothing listens there (ECONNREFUSED) |
| `ClosedError` | the other end or the handle is closed (EPIPE, ECONNRESET, ENOTCONN) |
| `UnreachableError` | no route to the network or host (ENETUNREACH, EHOSTUNREACH) |
| `AddressInUseError` | the address or port is taken (EADDRINUSE) |
| `HostNotFoundError` | the host name does not resolve |
| `InvalidDataError` | the data is not in the expected form, such as text that is not UTF-8 |
| `UncertainError` | the call may have changed something before it failed, so whether it did is unknown: a waited `close` of a `FileHandle` or `DirHandle` that gave EIO or EINTR (the descriptor is gone either way, and whether the data landed is unknown), and a DirHandle's `rename` or `remove` whose renameat or unlinkat gave EIO or EINTR (the name may or may not have changed). The message names the errno, as "uncertain: input/output error (EIO)"; test the member, never the message (docs/file-handle.md, "Uncertain") |
| `SecretInOutputError` | a write to standard output held a registered secret, and scrub-on-write refused it whole ("a secret reached standard output: refused"; "Secrets", item 7). It never names the value or where it was |
| `OtherIoError` | any other failure. Where an `fs` call, `fs.removeTree`, a file or directory handle, a socket, a stream, a `log` or `random` call, a process call (`proc.sendSignal`, a tree's kill or wait, a child's pipe used the wrong way, EBADF) or the note a failed standard output leaves at exit got an error number the runtime gives no kind (EEXIST and EISDIR keep their kinds' texts), the message names it, words first: "I/O failed: no space left on device (ENOSPC)", or "I/O failed: errno 135" for a number with no words of ours; a refusal of the runtime's own, with no error number, such as a write that wrote nothing, stays a bare "I/O failed"; a start names its path too, "proc.start \"/x\": text file busy (ETXTBSY)" |

One form names an error number in a message: words first, the name last
in parentheses, "I/O failed: invalid argument (EINVAL)" (the language
team's ruling, Nov 24). A native program's runtime gives the kind of an
error whose code is 0 by matching its message against a table of rows
(compiler/lsc/io_kinds.lsc, `ioMessageKinds`), so an `fs` call's error
whose message is exactly a row of that table takes that row's kind:
EINVAL `InvalidError`, EPIPE and ECONNRESET `ClosedError`, ELOOP
`IsLinkError`, ETIMEDOUT `TimedOutError`, ECONNREFUSED `RefusedError`,
EADDRINUSE `AddressInUseError`; any other is `OtherIoError`, as is a
message that names a path before the words, such as a lock call's,
"I/O failed: open /x/lock: invalid argument (EINVAL)".
compiler/lsc/io_errno_rows.test.lsc fails if a native `errno_` row
spells an errno unlike `ioMessageKinds`; node's copies in
compiler/lsc/carried are not checked by it. Test the member, never the
message.

Rulings on these errors (the maintainers, November 2026; they may be revisited):

1. `proc.selfPid()` is the name of this program's own process id, so
   that `pid` names a child's, `p.pid`. `proc.pid()` is a compile error,
   "`proc.pid` is now `proc.selfPid`", as every renamed built-in's old
   spelling is, and `lsc fix` rewrites it.
2. `lsc/time` and `lsc/url` refuse text with the built-in `ParseError`.
   They never shipped a `TimeError` or a `UrlError`: the November 2026
   stdlib merge switched both before any release.
3. `json.JsonError` stays a type of its own for now. Besides a parse
   failure at a byte offset, it reports a value of the wrong type and a
   missing key along a path (`doc.getString(i, key)`), which a
   `ParseError` has no field for; `json.encode<T>` adds `path`, the
   JSONPath of the value it is about. `json.decode<T>` gives a
   `json.DecodeError`, which holds every problem of the text.
   A literal names all three, as any struct literal does:
   `json.JsonError(at: 0, message: m, path: "")` is an error about no
   part of a document. A literal without `path` is an error whose help
   says what to write, and lsc-89a37e35's `lsc migrate` added `path: ""` to code written
   before it was required (RC3 added it itself; docs/upgrading/2026-11.md,
   "Next release").

A sandbox refusal and the operating system's are told apart only by
the member: both say "permission denied". Under `fs.under`, a path that
leads out of the narrowing, through `..` or a link, a dangling link
included, is a `SandboxError`; one inside it that does not exist fails as
with no narrowing, a `NotFoundError`. An `IoError` has no `kind`: `e.kind`
is an error whose help names the member to test, and `lsc fix` rewrites
`e.kind == "notFound"` to `e is NotFoundError`, `!=` to `is not`, and a
pipe-case on `e.kind` to one on `e`.

```lsc
// run: lsc run --dev main.lsc
// A missing file gives a default; any other IoError goes up with `!`.
fn load[fs](path: str) -> str | IoError:
  text <= fs.readTextStrict(path)
  if text is NotFoundError: return "(none)"
  text!

fn main[fs, log]():
  r <= load("/nonexistent-dir/notes.txt")
  print(r)
  e <= fs.readTextStrict("/nonexistent-dir")
  if e is IoError: print(e)
  p = float64.fromText("1.5x")
  if p is ParseError: print(p.at)
  print(TimedOutError())
```

```output
(none)
NotFoundError(message: "file I/O failed", path: "/nonexistent-dir")
3
TimedOutError(message: "timed out", path: null)
```

```lsc-error
fn gone(e: IoError) -> bool:
  e.kind == "notFound"
fn main(): 0
// error: `IoError` has no field `kind`
// fix: `e is NotFoundError`, which `lsc fix` writes; `lsc doc optional` lists the members.
```

```lsc-error
fn save[fs](text: str):
  await fs.writeText("/tmp/notes.txt", text)
fn main(): pass
// error: the error of `await fs.writeText(...)` is dropped: pass it up with `await fs.writeText(...)!`, handle it, or drop it on purpose with `_ <= fs.writeText(...)`
// fix: `fn save[fs](text: str) -> null | IoError:`, then `await fs.writeText("/tmp/notes.txt", text)!` and `null`
```

A program's own struct, alias, interface or service cannot take the name
of a built-in type: one of these errors, `ProcessOutput`, `FileInfo`, or
a type such as `Watch` or `Stream` ("Names"). The error names the
built-in, and its `help:` lines give the built-in's fields and the name
`lsc fix` gives yours.

```lsc-error
struct TimedOutError {}
fn main(): 0
// error: `TimedOutError` is a built-in name, so your `struct TimedOutError` cannot take it: rename yours
// fix: `lsc fix` renames it to `MyTimedOutError`; or delete it and use the built-in `TimedOutError()`, with message "timed out".
```

### Error traces

```lsc
// run: lsc run --dev main.lsc
error struct TooBig:
  limit: int

fn check(n: int in 0..100) -> int in 0..100 | TooBig:
  if n > 50: return TooBig(limit: 50)
  n

fn twice(n: int in 0..100) -> int | TooBig:
  v = check(n)!
  v * 2

fn main[log]():
  r = twice(60)
  if r is TooBig:
    for place in r.trace(): print(place)
    print(r == TooBig(limit: 50))
```

```output
check (main.lsc:6)
twice (main.lsc:10)
true
```

1. Every error value carries a trace: the places it passed through, oldest
   first. Each place is `function (file:line)`, or `function (line N)`
   when the file is not known. The file is named from the program's
   folder (the folder of the file you run or build, or the folder you
   name), so `lsc run tools/x.lsc` gives `x.lsc:6` and a module's file
   `m/m.lsc:5`, however the path was written, natively and on node. For
   several sources the folder is the root folder the loader settles on,
   as `lsc check` reads them: the folder that holds them all, or, where
   some named files belong to a module of a dependency it folds in, the
   folder of the sources that stay root sources. A file outside that
   folder is named by its real path from the nearest folder at or above
   the program's folder that holds a `.git` (so one tool's dependency on
   another's source is `tools/other/pkg/cli.lsc`), and one outside that folder by
   its absolute real path; with no `.git`, from the deepest folder that
   holds the program's folder and every such file. A package lsc carries
   keeps its logical name. A
   page build (`--page`) of one library names its files from that
   library's folder; one of several libraries names every file as
   written. `callerLocation()` still gives the file as written.
2. The trace starts where the error is made: an error literal such as
   `TooBig(limit: 50)`, or the built-in call that failed, such as a read
   of a missing file or a parse of a bad number. A value held as an error
   family, such as an I/O error held as `IoError`, takes places as the
   member it holds does.
3. Each `!` that passes the error up adds its place. So do a wait for a
   task, as `x <= h` or `h.await!`, and a built-in call that hands over an
   error from another task, such as a channel's `receive`, and a `select`
   arm that takes an error, including the `ChannelClosed` of a send. A
   call of your own function adds nothing: its error has its trace
   already.
4. A place is not added twice in a row, so a call and its `!` on one line
   give one place.
5. A trace keeps at most 32 places: the first 16 and the last 16. It
   counts the ones it drops.
6. `e.trace()` gives the places as a `List<str>`. When some were
   dropped, the 17th item is `... N more`. It works on an error, an error
   family and a union of them. Your error's own method `trace`, and a
   function `trace` of your own module that takes the error, win over it.
   One imported by name does not: as beside any built-in method,
   `e.trace()` is then an error that says to write `trace(e)` (`lsc doc
   names`).
7. The trace is not a field. `==`, `hash`, Map and Set keys, `print`,
   `debugText` and JSON ignore it, so two errors with the same fields are
   equal wherever they came from.
8. When `main` returns an error, its report ends with the trace: one line
   `  at function (file:line)` per place, the last one `main`'s own `!`
   (docs/m12-exit-status.md).
9. Code in the built-in modules adds no places, so a trace shows only your
   program's lines.

## Cases: named values of a type (`lsc doc cases`)

```lsc
// run: lsc run --dev main.lsc
type Effect = .read | .write | .destructive

type Access = .read | .admin

struct Circle:
  radius: int in 0..1000

type Shape = Circle | .empty

struct Op:
  path: str
  effect: Effect = .read

fn hint(op: Op) -> str:
  if op.effect:
    | == .read: "readOnly"
    | == .destructive: "destructive"
    | else: "none"

fn main[log]():
  op = Op(path: "/notes", effect: .destructive)
  print(hint(op))
  print(hint(Op(path: "/")))
  e = Effect.write
  print(e.text())
  print(f'${e} ${e == .write} ${e != .read}')
  mut counts = Map<Effect, int>()
  now counts[.write] = 2
  print(counts.get(.write) ?: 0)
  effects: List<Effect> = [
    .read,
    .write,
  ]
  print(effects.contains(.read))
  print(effects.map(.text()))
  shapes: List<Shape> = [Circle(radius: 1), .empty]
  print(shapes)
  print(op)
  print(Access.read)
```

```output
destructive
readOnly
write
write true true
2
true
["read", "write"]
[Circle(radius: 1), Shape.empty]
Op(path: "/notes", effect: Effect.destructive)
Access.read
```

1. `type T = .a | .b | .c` declares a type of cases: named values with
   no fields. A case name is snake_case, and a type names each case once.
   A union may mix cases with other types, as `type Shape = Circle |
   .empty`, in place of a unit struct such as `struct Empty {}`. A case
   is declared only in a `type`: `fn f(x: .a | .b)` is an error. `.await`
   and `.then` cannot be cases, since `T.then` is the language's own form.
2. `T.a` is the case `a` of `T`, anywhere; `type E = Effect` is the same
   type, so `E.read` is `Effect.read`. `.a` alone is a case of the type
   expected where it is written: a typed parameter, field, binding or
   `now` change, a return value, a List, Set or Map element of a known
   type, a Map key, `?:`'s fallback, `==` or `!=` with a value of the
   type, and a pipe-case arm, `| == .a`. Anywhere else, as `e = .read`,
   it is an error that says to write `Effect.read`. A type parameter
   gives no expected type: `xs.push(.read)` works on a `List<Effect>`,
   but `first(.read, e)`, with `fn first<T>`, needs `Effect.read`, since
   an accessor (item 10) could fit there too. A case is known when the
   program builds, so it may be a parameter's or a field's default, as
   `effect: Effect = .read` or `= Effect.read`, a case of a union that
   mixes cases with other types too, as `shape: Shape = .empty`.
3. A case belongs to the type that declares it. `Effect.read` and
   `Access.read` are different values, and `==` between an `Effect` and
   an `Access` is an error. A union of both, `type Either = Effect |
   Access`, holds both, so `.read` there is an error that asks for
   `Effect.read` or `Access.read`; `Either` declares no cases of its own,
   so `Either.read` is an error too. `==`, `!=`, a Map key and a Set
   element compare the type and the case. Cases have no order: `<` is an
   error.
4. `x.text()` gives a case's name, `"read"`, and so does `f'${x}'`;
   `print` shows its type too, `Effect.read`. A case has no number a
   program can read, and no fields: `x.case` is an error.
5. A pipe-case `if` on a value that holds cases covers each case with
   `| == .a`, or ends with `| else:`. A case it misses is an error,
   "`if` does not handle `.destructive`", and an arm for a case already
   handled is "unreachable case".
6. A value of a type of cases only is the smallest unsigned integer that
   holds its cases: a `uint8` for up to 256 of them, a `uint16` for up to
   65,536, the most a type may declare. In a union with other types, its
   cases are one more member of the union.
7. Inside brackets, a line that starts with `.` continues the line above
   (M19), so cases one per line end each line but the last with `,`, as
   `lsc fmt` writes them; or write the type, `Effect.write`. Without the
   comma, `.write` reads a field of `.read`, an error that says so.
8. A case with fields is not built yet: `.rgb(r: uint8)` in a `type` is
   an error that says to declare `struct Rgb:` and write `Rgb` in the
   union.
9. JSON writes and reads a case as its name, `"read"`, so reordering
   the cases never changes stored data, in a field, a List, a Map's
   values, `T | null` and at the top. Decoding a name the type does not
   have is an error, `out_of_range`, as for a union's tag. A union of
   types of cases is a name too, unless a name is a case of two of them:
   that union has no JSON form. `type Maybe = .yes | null` is a name or
   `null`. A union that mixes cases with other types, and a Map keyed by
   a case, have none yet.
10. Where a closure is expected, as by `map`, `filter` or `sortedBy`,
    `.name` is an accessor, the closure `x => x.name`: `users.map(.name)`.
    So is a chain of fields and methods on it, as `.name.length()` or
    `.adult()`. This is the one rule for a leading dot: inside brackets, a
    line that starts with `.` continues the line above; where a closure
    is expected it is an accessor; where a type with cases is expected it
    is a case. Anywhere else, and where both could fit, as for a type
    parameter, it is an error that says to write `T.name` or
    `x => x.name`. An accessor has no operators: for `.age >= 18`, write
    `x => x.age >= 18`. `users.map .name` reads `users.map.name`, a
    field, so it is an error too.

```lsc-error
type Dependent = .destroy | .nullify

fn main[log]():
  d: Dependent = .destory
  log(d.text())
// error: `Dependent` has no case `.destory`
// fix: `.destroy`, which the help line names.
```

```lsc-error
type Effect = .read | .write

fn main[log]():
  e = .read
  log(e.text())
// error: `.read` names a case, but no type with cases is expected here
// fix: `e = Effect.read`, or `e: Effect = .read`.
```

```lsc-error
type Effect = .read | .write | .destructive

fn score(e: Effect) -> int:
  if e:
    | == .read: 1
    | == .write: 2

fn main[log]():
  log(score(.read))
// error: `if` does not handle `.destructive`
// fix: add `| == .destructive: 3`, or end with `| else: 0`.
```

## Generics and interfaces

```lsc
struct Pair<A, B>:
  first: A
  second: B

fn firstOf<T>(xs: List<T>) -> T | null:
  xs.get(0)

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
  log(Pair(first: 1, second: "one").second)
  log(firstOf([4, 5]) ?: 0)
  log(total(Rect(w: 2, h: 3)))
  shapes: List<Shape> = [Sq(side: 4) as Shape, Sq(side: 1) as Shape]
  log(shapes.length())
  one = Sq(side: 3) as Shape
  if one is Sq: log(one.side)
  rect = one as Rect
  if rect is null: log("null")
```

```output
one
4
6
2
3
null
```

1. `<T: Shape>` takes only a type declared `impl Shape`. `<T fits Shape>`
   takes any type with the right methods.
2. `x as Shape` makes an interface value. An interface may also list
   fields (`name: str`). `one is Sq` tests what an interface value
   holds, and where it holds a `Sq`, `one` is one; `one as Rect` gives the
   `Rect` it holds, or `null`. Such a test is an error where the type does
   not conform to the interface. A value narrowed this way cannot change
   in place: bind a copy, `mut copy = one`, and change that. Neither can a
   binding whose type is a type parameter, `mut y = x` with `x: T`,
   narrowed by `y is Sq`, where a call makes `T` an interface that may
   hold a `Sq`: the error names the call. A generic
   struct's instance is told apart by its type arguments: a `Box<str>`
   is no `Box<int>`. A value inside an interface keeps its type arguments
   but not their ranges, so a `Box<int in 0..200>` inside is a `Box<int>`
   to a test, and a test or `as` that names a range there,
   `one is Box<int in 0..5>`, is an error: test for `Box<int>` and check
   the value. So is such a test of a value whose type is a type parameter
   (`x is Box<int in 0..5>` with `x: T`), which a vtable or a bound may
   make an interface value. A struct that holds a `Channel`, a closure or
   a `GpuBuffer` of its type arguments (`Pipe<int>` with `ch:
   Channel<T>`) cannot be named there either, since a `Pipe<int in 0..5>`
   inside would pass: test for a struct with no type arguments.
   Before this change such a test was always false
   (docs/upgrading/next/interface-downcasts.md).
3. An interface takes type parameters as a struct does:
   `interface Store<T>:` with `fn get(self) -> T` and `fn put(self, x: T)
   -> Store<T>`. It is always written with all its arguments, which are
   exact, ranges included: a `Store<int in 0..5>` is no `Store<int>`, either
   way. A struct implements it with its own parameters if it likes,
   `struct Cell<T> impl Store<T>:`, and implements one interface once.
   `Store<int>` and `Store<str>` are two types: `x as Store<int>` boxes,
   and a union of the two tells its members apart. An `error interface`
   takes none. A struct whose field holds a generic interface instance of
   its parameter (`sink: Sink<T>`) is no wider with a wider argument: a
   `Wrap<int in 0..5>` is no `Wrap<int>`. A test or `as` inside an
   interface value that names such a struct is an error where the
   instance holds an `int` or a `str`, as for a channel above.
4. Bounds. A type parameter takes several, joined by `+`: `<C:
   Component<S, M> + Equal>`, all `:` or all `fits` (`T fits Shape +
   Text`), each interface once. It has every bound's fields and methods,
   in any position: `x.f` reads a bound's field `f` and `x.f()` calls a
   bound's method `f`, whichever bound comes first. Two bounds that
   require one field or method must require the same one, with their
   arguments put in, or the bound is an error; an `Iterator<T>` bound
   requires `fn next(mut self) -> T | End`, and an interface bound's
   `next` beside it may list more errors or capabilities, so there
   `x.next()` is the first of the two bounds' `next`. A struct's type
   parameters take bounds as a function's do, and a bound may name the
   struct's other parameters in any order: `struct Live<C: Component<S, M>
   + Equal, S, M>`. Its methods have them, so `self.props.up(...)` and
   `self.props == other.props` work. Every type that names the struct
   with arguments meets them, where it is written: a struct's or a
   service's field, a parameter, a result, a local, an alias, a literal,
   an empty list or map, a `json.decode<T>` type, the target of `is`,
   `as`, `fits` or a `| is` case, and a channel's element type.
   `Live<Plain, int, str>` is an error when `Plain` does not impl
   `Component<int, str>`, and generic code that names `Live<C, S, M>`
   repeats the bounds it needs, as in Rust: the error names the one left
   out.
5. A call infers a bound's type arguments from the `impl` clause of the
   type its parameter takes: below, `start(Counter(name: "a"))` gives `S =
   int` and `M = str`, through `Counter impl Component<int, str>`,
   and a generic struct's `impl` clause with its own arguments put in
   (`Toggle<Msg> impl Component<bool, Msg>`) or a caller's own bound
   gives them too. So does a struct literal, `Live(props: c, state: s)`.
   A parameter that the `impl` clause and an argument fix differently is
   an error that names both. A `fits` bound takes an interface with no
   type parameters, since a type may fit one for more than one argument
   list: write `S: Store<int>`, which a type declared `impl Store<int>`
   meets.
6. In a generic body, `x as Box<T>` narrows an interface value to the
   `Box` of the body's own arguments, or gives `null` (`is Box<T>` keeps
   its meaning). Each instance compares the marker of the value inside
   with its own target's, which names the type arguments without their
   ranges, so the instance must be one the marker tells apart: one whose
   arguments carry a range (`T` = `int in 0..9`), or whose struct holds a
   channel, closure, `GpuBuffer` or generic interface instance of an
   `int` or a `str` through them, is an error at the `as` that names
   what gives it those arguments: a call, a method table (`p as Shape`),
   a call through a bound, a `for` loop's `next`, an f-string's `text`, a
   map's `Key` methods, `==`'s `equals` or a sort's `compare`. The same
   routes reach a map whose key is a type parameter, so a `float` key
   there is an error too.
7. Built-in interfaces, of which Strings, Bytes, bools and every integer
   type have `Key` and `Order`, so `a.compare(b)` and `a.equals(b)` work
   on them:
   1. `Key`: map keys: `fn hash(self, mut into: Hasher)` and
      `fn equals(self, other: Self) -> bool`;
   2. `Order`: `fn compare(self, other: Self) -> Ordering`, used by
      `sorted`; `Ordering` is `int in -1..1`, with no named cases: test
      `c < 0`, `c == 0` or `c > 0`. `a.compare(b)` on numbers and strings
      gives -1, 0 or 1, and a `sortedWith` closure returns an `int` the
      same way;
   3. `Text`: `fn text(self) -> str`, used by `f'${x}'`;
   4. `Equal`: a type that holds only data, which every such type fits
      with no `impl`: numbers, bools, Strings, Bytes, and Lists, Maps,
      tuples, unions and structs of them. Under `<T: Equal>`, `a == b`,
      `xs.contains(a)`, `print(a)` and `debugText(a)` work on a `T`; on a
      `T` with no bound they are errors. A closure, a handle, a task or a
      channel does not fit;
   5. `Iterator<T>`: `fn next(mut self) -> T | End`, used by `for`.
8. A generic call takes its type arguments from its arguments, and from
   the type it is expected to have only for what they leave open. Where
   they give a type that a place which refuses a misfit does not take (a
   typed binding, a `return`, a function's last value, an argument, a
   list's element, as in `[...]`, `now xs.push(v)`, `now xs[i] = v` or
   `now m[k] = v`, or a struct's field), the call takes that place's
   type arguments instead, if every argument fits them, and a block
   call's block checks with them too. With `fn el<M>(on: M) -> Node<M>`, `fn form()
   -> Node<Msg>: el(Send())` is a `Node<Msg>`, where `Send()` alone picks
   `Node<Send>`. Otherwise the error is the misfit's, as before. An `if`
   or `match` branch's value, a closure's last value, and the value of
   `now x = v` or `now x.f = v` don't take part yet: there
   `el(Send())` stays a `Node<Send>`. Where such a place's type is a
   union, as a function's `Node<Msg> | null`, and the call's inference
   fails without it, the call infers again with the union's one member
   its result can be, `Node<Msg>`, and a misfit takes its hints from
   that member too. So an lsc/ui builder whose block needs `M`, as
   `ui.span(...): .add(n)`, can be returned as `ui.Node<M> | null` with
   no annotation. A name with no
   type gives a call none: `x = ui.span(...): .add(n)` fails with "cannot
   infer the type parameter `M` of `ui.span`: nothing in the call fixes
   it", and a typed name (`x: ui.Node<M> = ...`), a `return` or the
   function's last value fixes it. A call never writes its type
   arguments: `openRecords<State>(d)`
   and `Records<State>(dir: d)` are errors that say so, and the type
   goes where the value goes, as `r: Records<State> = openRecords(d)`.
   For a type's literal in a plain binding, `r = Records<State>(dir:
   d)`, `lsc fix` writes `r: Records<State> = Records(dir: d)`. Only
   `Map<K, V>()` and `Set<T>()`, which make an empty map or set,
   `Channel<T>(capacity: n)`, and lsc/json's `json.decode<T>(text)`,
   `json.encode<T>(value)` and `json.codec<T>()` take type arguments.

```lsc-error
struct Records<T>:
  dir: str
  items: List<T> = []

struct State:
  n: int in 0..10

fn openRecords<T>(d: str) -> Records<T>:
  Records(dir: d)

fn main[log]():
  r = openRecords<State>("x")
  log(r.dir)
// error: `openRecords<State>(...)`: LightScript has no explicit type arguments at a call
// fix: `r: Records<State> = openRecords("x")`
```

```lsc
// run: lsc run --dev main.lsc
fn same<T: Equal>(a: T, b: T) -> bool:
  a == b

fn main[log]():
  print(same([1, 2], [1, 2]))
  print(same("a", "b"))
```

```output
true
false
```

Bounds on a struct, and inference through `impl` (items 4 and 5):

```lsc
interface Component<S, M>:
  fn init(self) -> S
  fn up(self, s: S) -> M

struct Counter impl Component<int, str>:
  name: str

  fn init(self) -> int:
    0

  fn up(self, s: int) -> str:
    f'${self.name}=${s}'

struct Live<C: Component<S, M> + Equal, S, M>:
  props: C
  state: S

  fn up(self) -> M:
    self.props.up(self.state)

fn start<C: Component<S, M> + Equal, S, M>(c: C) -> Live<C, S, M>:
  Live(props: c, state: c.init())

fn main[log]():
  live = start(Counter(name: "a"))
  log(live.up())
  log(live.props == Counter(name: "a"))
```

```output
a=0
true
```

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

fn main[log]():
  for n in Countdown(remaining: 3): print(n)
  evens(5).each(): n => print(n)
  print(evens(10).collect())
```

```output
3
2
1
0
2
4
[0, 2, 4, 6, 8]
```

A function that returns `Seq<T>` and uses `yield` is a generator. A `Seq`
is read once; `.collect()` makes a List. `it.each(): x =>` reads a `Seq`
or an Iterator as `for x in it:` does ("Functions and closures", item
4.7). A generator runs on its own copy
of each argument, so it takes no parameter `mut`, `self` included:
bind `mut xs_copy = xs` in its body to change a copy, as `lsc fix` writes.

## Lists

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  mut xs: List<int in 0..9> = [3, 1, 2]
  now xs.push(4)
  last = now xs.pop()
  print(last ?: 0)
  print(xs.sorted())
  print(xs.slice(0, 2) ?: [])
  i = 1
  if i < xs.length(): now xs[i] = 7
  print(xs)
  if xs.length() > 0: print(xs[xs.length() - 1])
  let j = 0
  while j < xs.length():
    print(xs[j])
    now j = j + 1
  if [first, ...rest] := [0, ...xs]: print(rest)
```

```output
4
[1, 2, 3]
[3, 1]
[3, 7, 2]
2
3
7
2
[3, 7, 2]
```

```lsc
// run: lsc run --dev main.lsc
struct Job:
  name: str
  done: bool

fn main[log]():
  words = ["pear", "fig", "apple"]
  print(words.join(", "))
  print(words.indexOf("fig") ?: -1)
  print(words.first() ?: "none")
  print(words.last() ?: "none")
  print(words.isEmpty())
  ns: List<int> = [3, 8, 1, 9]
  print(ns.filter(n => n > 2))
  print(ns.find(n => n > 5) ?: -1)
  print(ns.findIndex(n => n > 5) ?: -1)
  print(ns.any(n => n > 8))
  print(ns.all(n => n > 0))
  print(ns.count(n => n > 2))
  jobs = [Job(name: "build", done: true), Job(name: "test", done: false)]
  print(jobs.filter(j => not j.done).map(j => j.name).join(" "))
  print(ns.map(n => n.text()).join("+"))
```

```output
pear, fig, apple
1
pear
apple
false
[3, 8, 9]
8
1
true
true
3
test
3+8+1+9
```

```lsc
// run: lsc run --dev main.lsc
struct Job:
  name: str
  hours: int in 0..100

fn main[log]():
  ns: List<int> = [3, 8, 1, 9]
  print(ns.fold(0, (total, n) => total.add(n, saturate)))
  print(ns.sum(saturate))
  digits: List<int in 0..9> = [6, 2, 6]
  print(digits.sum())
  print(ns.min() ?: -1)
  print(ns.max() ?: -1)
  words = ["pear", "fig", "apple"]
  for i, w in words.enumerate(): print(f'${i} ${w}')
  print(words.zip(ns))
  print(words.reversed())
  print(ns.take(2))
  print(ns.drop(3))
  jobs = [Job(name: "build", hours: 30), Job(name: "test", hours: 4)]
  print(jobs.sortedBy(j => j.hours).map(j => j.name))
  print(jobs.map(j => j.hours).sum())
  print(jobs.maxBy(j => j.hours)?.name ?: "none")
  print([[3, 8], [1]].flatten())
  print(digits.flatMap(d => [d, d * 10]).take(4))
```

```output
21
21
14
1
9
0 pear
1 fig
2 apple
[("pear", 3), ("fig", 8), ("apple", 1)]
["apple", "fig", "pear"]
[3, 8]
[9]
["test", "build"]
34
build
[3, 8, 1]
[6, 60, 2, 20]
```

| Method | Returns |
| --- | --- |
| `xs.length()` | `int` |
| `xs.isEmpty()` | `bool` |
| `xs.get(i)` | `T \| null` |
| `xs.first()`, `xs.last()` | `T \| null`; `null` for an empty list |
| `xs[i]` | `T`; `xs` must be a local name, and the checker must prove `0 <= i < xs.length()`. For a field, bind it first: `xs = self.xs`, or use `self.xs.get(i)` |
| `xs.contains(x)` | `bool` |
| `xs.indexOf(x)` | `int in 0..2147483647 \| null`: the first index whose element `==` `x` |
| `xs.slice(a, b)`, `xs.slice(a)` | `List<T> \| null`: the elements `a` up to `b`, or `null` for a negative, reversed or past-the-end range; `slice(a)` to the end |
| `xs.concat(ys)`, `xs.sorted()`, `xs.reversed()` | `List<T>`, a copy |
| `xs.take(n)`, `xs.drop(n)` | `List<T>`: the first `n` elements, or the ones after them; `n` is clamped to `0..xs.length()` |
| `xs.repeat(n)` | `List<T>`: the elements, in order, `n` times over; `[]` for `n` of 0 or less |
| `xs.join(sep)` | `str`: the elements of a `List<str>`, `sep` between each pair |
| `xs.sortedWith((a, b) => a.compare(b))`, `xs.sortedBy(x => key)` | `List<T>`, a sorted copy; `sortWith` and `sortBy` are their old names, which are errors that `lsc fix` rewrites |
| `xs.min()`, `xs.max()` | `T \| null`: the first least and the last greatest element by `Order`, as `sorted()` puts them; `null` for an empty list |
| `xs.minBy(x => key)`, `xs.maxBy(x => key)` | `T \| null`: the first element with the least key, and the first with the greatest; the key must fit `Order`; `null` for an empty list |
| `xs.sum()`, `xs.sum(mode)` | `T`, for a list of numbers; `0` for an empty list. See below |
| `xs.fold(start, (total, x) => e)` | the total: `start`, then each `e` in turn |
| `xs.enumerate()` | `List<(int, T)>`: each element with its index, from 0 |
| `xs.zip(ys)` | `List<(T, U)>`: the elements at each index both lists have |
| `xs.each(): x =>` | no value: a statement that runs its block for each element, as `for x in xs:` does, but with no `break` or `continue` ("Functions and closures", item 4.7) |
| `xs.unique()` | `List<T>`: each element once, at its first position; the elements must fit `Key`, as a set's do |
| `xs.map(x => e)`, `xs.parallelMap(x => e)` | `List<U>`; `parallelMap` needs `task` |
| `xs.flatMap(x => ys)` | `List<U>`: the lists the closure gives, joined in order; the closure returns a `List<U>` |
| `xs.flatten()` | `List<T>`: the lists of a `List<List<T>>`, joined in order, one level deep |
| `xs.parallelMap(x => e, limit: n)` | `List<U>`, at most `n` calls at once, whose closure may wait; needs `task` (Tasks, item 13) |
| `xs.filter(x => test)` | `List<T>`: the elements `test` accepts, in order |
| `xs.find(x => test)`, `xs.findIndex(x => test)` | `T \| null`, `int in 0..2147483647 \| null`: the first element `test` accepts |
| `xs.any(x => test)`, `xs.all(x => test)` | `bool`; `false` and `true` for an empty list |
| `xs.count(x => test)` | `int`: how many elements `test` accepts |
| `now xs.push(x)`, `now xs.tryPush(x)` | changes `xs`; a proof of `xs[i]` from before still holds; past 2^31 - 1 elements `push` stops the program natively with one line on standard error, and `tryPush` gives `null`; `tryPush` is a compile error on `--target node` |
| `now xs.insert(i, x)` | changes `xs`; `0 <= i <= xs.length()` must be proven; a proof of `xs[j]` from before still holds |
| `now xs.pop()` | `T \| null` |
| `now xs.remove(i)` | `T`; `i` must be proven in bounds, as for `xs[i]` |
| `now xs.reserve(n)` | no value: room for `n` additional elements, so that many pushes don't move the list (natively; on `--target node` it only runs `n`); the elements and their order stay, a proof of `xs[i]` from before still holds, `n` of 0 or less does nothing, and room past 2^31 - 1 elements, or more than the heap holds, stops the program natively, where on `--target node` it goes on. Where `xs` shares its buffer with another place, it takes the copy its next push would make, with the room |
| `now xs[i] = x` | changes `xs`; `i` must be proven in bounds |

An index is proven by an `if` or `while` condition around it, such as
`i >= 0 and i < xs.length()`, while neither `xs` nor `i` changes.
`if i + 1 < xs.length():` proves `xs[i + 1]` and `xs[i]`: a check on
`i + k` proves `i` plus any constant up to `k`. A constant
`n = xs.length()` stands for `xs.length()` there, as in
`while i < n:`, until `xs` changes; a `let` binding does not. Under
`if xs.length() > 0:`, `xs[xs.length() - 1]` is proven, and so is `xs[j]`
after `j = xs.length() - 1`. A list literal of n items proves an index
below n: a literal, as `xs[1]`, or a name whose range type ends below n, as
`i: int in 0..2`, or an immutable binding, as `k = 1`. Under
`if xs.length() > n:`, the same forms prove an index up to n. A copy, as
`mut out = xs`, keeps each proof on `xs` until `out` or the index
changes. An index starts at 0: `xs[-1]` is an error.

A `filter`, `find`, `findIndex`, `any`, `all` or `count` closure takes
one element and returns `bool`. It runs on the elements in order, in the
calling task, and may wait, as a `map` closure may; all but `filter` and
`count` stop at the first element that settles the answer. `indexOf`, like
`contains`, needs elements that support `==`. `xs.isEmpty()` does not
prove an index: write `if xs.length() > 0:` before `xs[0]`, or use
`xs.first()`.

`xs.sum()` adds integers when the checker can prove that the total fits
the element type, as for `List<int in 0..9>`, whose sum keeps a range.
Otherwise name what happens on overflow, as for `add`: `xs.sum(wrap)`,
`xs.sum(saturate)`, or `xs.sum(checked)`, which yields `T | null`. The mode
applies to the exact total, whatever the order: `[max, 1, -5]` sums to
`max - 4` in every mode. For `int32` and narrower, `xs.map(x =>
int(x)).sum()` cannot overflow. A float sum takes no mode: it adds from the
first element, in order, rounding each step, and is `0.0` for an empty
list.

A `minBy`, `maxBy` or `flatMap` closure runs once for each element, in
order, in the calling task, and may wait, as a `map` closure may.
`minBy` and `maxBy` compare the keys as `sortedBy` does, and on a tie
each keeps the first element, as Kotlin's, Ruby's and Python's do and as
a loop that tests `key > best` does. (`max()` keeps the last greatest
element, which for a built-in `Order` cannot be told from the first.)
`flatten` sizes its result once, and `flatMap` checks its running length
after each closure call; a result past 2147483647 elements stops the
program, as `concat` past it does, and `flatMap` stops right after the
call that takes it past, as a `concat` loop would. A
program's own function named `flatMap`, `flatten`, `minBy` or `maxBy`
that takes a List first is an error at a method call, which
lsc-89a37e35's `lsc migrate` rewrote to the plain call `flatten(xs)`.

`fold`'s total has the type `start` gives a binding, or the one the
context names, as `ys: List<int> = xs.fold([], (acc, x) => ...)`; the
closure's value must fit it, so a `null` start needs a binding, as
`start: int | null = null`. Its closure runs on the elements in order, in
the calling task, and may wait, as a `map` closure may.

A List has no `text()`, and `f'${xs}'` is an error: write
`xs.join(", ")` for a `List<str>`, and `xs.map(x => x.text()).join(", ")`
for numbers. `join` sizes its str once, so it takes linear time.
`now xs = xs.concat(ys)` appends in place when no other value shares `xs`,
so a loop of them takes linear time, as `push` does.

`[0].repeat(n)` is a list of `n` zeros, and `[[0]].repeat(3)` three
copies of `[0]`, each a value of its own. A list past 2147483647 elements
stops the program, as `concat` past it does, with one line on stderr:
"lsc: List.repeat: the result would be longer than 2147483647 elements".
A program's own function named `repeat` that takes a List first keeps
the call, as for a str's `repeat` ("Strings", item 10).

## Maps

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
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
  print(Map("b": 1, "a": 2))
  print(Map("b": 1, "a": 2, "b": 3))
  maybe = Map<str, int | null>("set": 1, "unset": null)
  print(maybe.lookup("unset"))
  name = "cy"
  print(Map((name): 1, "dee": 2).keys())
  print(Map((1, 2): "a").length())
```

```output
31
0
false
End
["ana"]
[31]
ana
{"b": 1, "a": 2}
{"b": 3, "a": 2}
null
["cy", "dee"]
1
```

| Method | Returns |
| --- | --- |
| `m.length()` | `int` |
| `m.get(k)` | `V \| null` |
| `m.lookup(k)` | `V \| End` |
| `m.has(k)` | `bool` |
| `m.keys()`, `m.values()`, `m.entries()` | `List<K>`, `List<V>`, `List<(K, V)>`, copies in insertion order |
| `m.each(): (k, v) =>` | no value: a statement that runs its block for each entry, as `for k, v in m:` does ("Functions and closures", item 4.7) |
| `now m.remove(k)` | `V \| null`: the value it held, or `null` when `k` was not a key |
| `now m.reserve(n)` | no value: room for `n` additional entries, so that many inserts of new keys don't grow the map (a large map with removed entries may still compact as it fills); the entries and their order stay, `n` of 0 or less does nothing, and room past 2^31 - 1 entries stops the program natively, where on `--target node` the call only runs `n` and goes on |

1. `Map("b": 1, "a": 2)` makes a Map from pairs, `key: value`, each
   key and value run once, in order. A repeated key keeps its first place
   and its last value. A key is any expression but a bare name: `b: 1` is
   a label and an error, so write `"b": 1` for the str or `(b): 1` for
   the binding. A key that is an `if` takes parentheses too. Over several
   lines, write one pair per line inside the `( )`.
2. The pairs give the key and value types, or `Map<K, V>("a": 1)` writes
   them. `Map<K, V>()` is empty. `Map(xs)` takes a List of `(key, value)`
   tuples that code builds; pairs and a List do not mix in one call.
   `lsc fmt` and `lsc fix` write a List of tuples written out in full,
   `Map([("a", 1)])`, as pairs.
3. A Map keeps insertion order. `length()` counts the entries.
4. A key is an integer, str, bool, a tuple of them, or a struct declared
   `impl Key`. A float is never a key.
5. `m.get(k)` yields `V | null`; `m.lookup(k)` yields `V | End`, so it
   tells a stored `null` from a missing key. A map whose values can be
   `End` has no `lookup`: test `m.has(k)` first. `m.getOr(k, fallback)`
   yields a `V`: the value at `k`, or `fallback` when `k` is missing. A
   stored `null` is a value. The fallback is computed before the call,
   whether `k` is there or not.
6. A value cannot change in place: `now m[k].push(x)` is an error. Copy
   it out, change it, and store it back: `mut v = m.getOr(k, [])`,
   `now v.push(x)`, `now m[k] = v`.

## Sets

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  mut seen = Set<str>()
  print(now seen.add("pear"))
  print(now seen.add("pear"))
  now seen.add("fig")
  print(seen.has("fig"))
  print(seen.length())
  now seen.remove("pear")
  now seen.add("pear")
  print(seen)
  for w in seen: print(w)
  odd = Set([7, 3, 7, 1])
  print(odd.toList())
  low = Set([1, 2, 3])
  print(odd.union(low))
  print(odd.intersection(low))
  print(odd.difference(low))
  print([3, 1, 3].unique())
```

```output
true
false
true
2
Set{"fig", "pear"}
fig
pear
[7, 3, 1]
Set{7, 3, 1, 2}
Set{3, 1}
Set{7}
[3, 1]
```

1. `Set<T>()` is an empty set and `Set(xs)` holds a list's elements. An
   element must fit `Key`, as a map key does. There is no set literal.
2. A Set keeps insertion order: an element added again keeps its place,
   and one removed and added again goes last. `for x in s:`, `[...s]`
   and `s.toList()` read that order, and print shows `Set{...}`. A set
   of pairs takes `for k, v in s:`.
3. A set is a value, as a map is: assignment copies, and `==` compares
   the elements in any order. A Set has no index.

| Method | Returns |
| --- | --- |
| `s.length()`, `s.isEmpty()` | `int`, `bool` |
| `s.has(x)` | `bool` |
| `s.toList()` | `List<T>`, in insertion order |
| `s.each(): x =>` | no value: a statement that runs its block for each element, as `for x in s:` does ("Functions and closures", item 4.7) |
| `s.union(t)` | `Set<T>`: `s`'s elements, then `t`'s that `s` lacks |
| `s.intersection(t)`, `s.difference(t)` | `Set<T>`: `s`'s elements that `t` has, or lacks, in `s`'s order |
| `now s.add(x)` | `bool`: `true` when `x` was not in `s` |
| `now s.remove(x)` | `bool`: `true` when `x` was in `s` |

## Strings

The string type is `str`. `String`, its old spelling, is an error since
its flag day, and `lsc fix` rewrites it.

For a multiline string, put the opening quote at the end of its line:

```lsc-fragment
message = "
  line one
  line two
"
```

The shared indentation is stripped, and the value is `"line one\nline two"`
(no opening or closing newline). The same form works with `f'`, `raw'`
and `raw#'` (closed by `'#`); raw strings do not interpret escapes or
interpolation. Put the closing delimiter on its own line. When an opening
quote instead shares its line with text, `lsc fix` can move that text to
the following line only where a standalone closer and consistent space
indentation make the repair mechanical; otherwise it leaves the error.

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  s = "Hello, World"
  print(s.length())
  print(s.indexOf(",") ?: -1)
  print(s.split(", "))
  print(s.slice(0, 5) ?: "")
  print(s.replace("World", "there"))
  print(42.text() + "!")
  n = int.parse("-42")
  if n is int: print(n)
```

```output
12
5
["Hello", "World"]
Hello
Hello, there
42!
-42
```

| Method | Returns |
| --- | --- |
| `length()` | `int`, in UTF-8 bytes |
| `contains(t)`, `startsWith(t)`, `endsWith(t)` | `bool` |
| `indexOf(t)`, `lastIndexOf(t)` | `int in 0..2147483647 \| null`, a byte offset |
| `indexOf(t, from: n)` | `int in 0..2147483647 \| null`, the first match at byte `n` or after |
| `slice(a, b)`, `slice(a)` | `str \| null`, by byte offsets; `slice(a)` to the end |
| `split(sep)`, `lines()`, `fields()`, `chars()`, `graphemes()` | `List<str>` |
| `split(sep, limit: n)` | `List<str>`, at most `n` pieces |
| `cut(sep)` | `(str, str) \| null` |
| `stripPrefix(p)`, `stripSuffix(p)` | `str \| null` |
| `codePoints()` | `List<uint32>` |
| `c.codePointText()` of an integer `c` | `str \| OutOfRange`: the one character whose code point is `c` (item 8) |
| `charCount()` | `int in 0..2147483647`: the characters, as `codePoints()` lists them |
| `utf16Count()` | `int in 0..2147483647`: the UTF-16 code units, as JavaScript's `length` counts them |
| `takeChars(n)`, `sliceChars(from, to)` | `str`: the first `n` characters, or those from `from` up to `to` |
| `takeBytes(n)` | `str`: the longest start of `s` of at most `n` UTF-8 bytes that cuts no character |
| `lastChar()` | `str \| null`: the last character; `null` for `""` |
| `compact()` | `str`: native, a text alone in its block, a copy unless `s` already is (then `s` itself, at no cost); node, the text itself (item 13) |
| `repeat(n)` | `str`: `s` written `n` times; `""` for `n` of 0 or less |
| `trim()`, `trimStart()`, `trimEnd()`, `lower()`, `upper()` | `str` |
| `replace(a, b)`, `nfc()`, `nfd()` | `str` |
| `bytes()` | `Bytes` |
| `s.to(str in 1..64)` | `str in 1..64 \| null`, by length |
| `a.tryConcat(b)` | `str \| null`: `a + b`, or `null` when the memory budget refuses it, where `a + b` stops the process; a compile error on `--target node` |

1. `+` joins two Strings. `"a" + 1` is an error: write `"a" + 1.text()`.
2. A str cannot be indexed. Use `slice`, `chars()` or `bytes()`.
3. `x.text()` converts a number or bool to a str. `<` and `==` compare
   Strings.
4. `int.parse(s)` gives `int | ParseError`. The text is an optional `+`
   or `-`, then ASCII digits `0` to `9`, and nothing else: no spaces, `_`
   or dot. A value outside `int` is a `ParseError` too: "int out of range"
   at the digit that takes it past, where other text is "invalid int" at
   the first byte that does not fit. The text is read left to right and the
   first failure wins, so `"99999999999999999999x"` is out of range at 18,
   not invalid at the `x`. Each integer type parses the same way,
   in any radix: `uint8.parse(s, radix: 16)` ("Integers").
   `float64.fromText(s)` gives `float64 | ParseError`, and takes `"42"`,
   `"-1.5"` and `"2.5e-3"` ("Floats").
5. `s.lines()` splits at each `\n`, without a `\r` just before it:
   `"a\r\nb\n"` gives `["a", "b"]`, with no empty line after a last line
   feed, and `""` gives `[]`. A `\r` alone stays in its line.
   `s.fields()` splits at each run of White_Space and gives no empty
   field: `" a\tb\n"` gives `["a", "b"]`.
6. `s.split(sep, limit: n)` gives at most `n` pieces, the last of them the
   rest of the text, as Go's `strings.SplitN`; `n` is proven at least 1.
   `s.cut(sep)` gives the text before the first `sep` and the text after
   it, or `null` when there is none; `s.cut("")` gives `("", s)`, as Go's
   `strings.Cut` does. `s.stripPrefix(p)` gives `s` without
   `p` at its start, and `null` when it does not start with `p`;
   `stripSuffix(p)` does so at the end.
7. `s.indexOf(t, from: n)` finds the first match at byte `n` or after it:
   a negative `n` searches from 0, an `n` inside a character from the
   next character, and an `n` past the end finds none. A negative
   integer literal, as `from: -3`, is an error: write `from: 0`, or
   `from: s.length() - 3` to search the last 3 bytes. The
   labels are required: `s.indexOf(t, 3)` and `s.split(sep, 2)` are
   errors.
8. `s.codePoints()` gives each character's code point, a `uint32`, as in
   `for c in s.codePoints():`. A `for` over a str itself is an error.
   The way back is `c.codePointText()`, on any integer: the one-character
   str whose code point is `c`, or `OutOfRange` for a negative value, a
   surrogate (U+D800 to U+DFFF) or one past U+10FFFF, which UTF-8 cannot
   write. So `for c in s.codePoints(): now out = out + c.codePointText()!`
   gives `s` again, and `char'A'.codePointText()` is `"A"`. A byte is the
   code point it holds, U+0000 to U+00FF: a `uint8` of 233 gives `"é"`.
   Python's `chr(c)` and JavaScript's `String.fromCodePoint(c)` are
   `c.codePointText()`.
9. Each integer has the character classes of the code point it holds:
   `isLetter()` (General_Category L), `isDigit()` (Nd), `isUpper()` and
   `isLower()` (the Uppercase and Lowercase properties) and
   `isWhitespace()` (White_Space), from the Unicode tables, and the ASCII
   classes `isAscii()`, `isAsciiLetter()`, `isAsciiDigit()`,
   `isAsciiHexDigit()`, `isAsciiAlphanumeric()`, `isAsciiUpper()`,
   `isAsciiLower()`, `isAsciiWhitespace()` (tab, `\n`, vertical tab, form
   feed, `\r` and space) and `isAsciiPunctuation()`, each false from 128
   up. A `uint8` or `int8` takes only the ASCII classes, as in
   `b.isAsciiDigit()` on a byte: from 128 up a byte is part of a longer
   UTF-8 sequence, not a code point. A negative value, or one past
   U+10FFFF, is in no class.
10. These methods came after programs could name their own functions
    so: beside a program's own function `lines`, `fields`, `cut`,
    `stripPrefix`, `stripSuffix`, `codePoints` or one of the classes that
    takes the receiver, `s.lines()` is an error, and lsc-89a37e35's `lsc migrate`
    wrote the plain call `lines(s)` in code written for an earlier lsc ("Names",
    "Methods and your own functions"). The same holds for one named
    `repeat`, `charCount`, `utf16Count`, `takeChars`, `takeBytes`,
    `sliceChars` or `lastChar`: beside a `fn repeat(s: str, n: int)`,
    `"-".repeat(3)` is an error and `repeat("-", 3)` calls yours. And for
    one named `compact`: beside a `fn compact(s: str)`, `s.compact()`
    is an error that says to write `compact(s)`, which calls yours;
    `lsc migrate` does not rewrite it (lsc's last Rust release, whose
    migration writes such calls, has no `compact`). And for one named
    `codePointText` that takes an integer: `c.codePointText()` is an error
    that says to write `codePointText(c)`, which calls yours, and `lsc fix`
    writes it so (`own-code-point-text`): no earlier lsc had the method.
11. `length()`, `indexOf` and `slice` count UTF-8 bytes, and `slice`
    gives `null` for an offset inside a character. The character methods
    count characters, code points as `codePoints()` lists them, and never
    cut one: `charCount()` is how many there are, `takeChars(n)` keeps the
    first `n` (all of them when there are fewer, `""` for `n` of 0 or
    less), `sliceChars(from, to)` keeps those from `from` up to `to`, each
    clamped to `0..s.charCount()` (`""` when `to` is not past `from`), and
    `lastChar()` gives the last one. `"héllo".length()` is 6 and
    `"héllo".charCount()` 5. A character here is a code point, not what a
    reader sees as one: an emoji with a skin tone is two, and
    `graphemes()` gives those. Each walks the str from its start, so it
    takes time linear in the str. `takeBytes(n)` is for a byte budget,
    as a field or a log line of at most `n` bytes: it keeps the longest
    start of at most `n` bytes that ends on a character's boundary, all of
    `s` when it fits, `""` for `n` of 0 or less, so
    `"héllo".takeBytes(2)` is `"h"`. `utf16Count()` counts UTF-16 code
    units, one for each character and two for one past U+FFFF, as
    JavaScript's `s.length` does, for code ported from JavaScript and for
    a browser's limits and offsets, such as an input's `maxlength`:
    `"héllo".utf16Count()` is 5 and `"a😀".utf16Count()` 3. It reads the
    str in place and makes nothing.
12. `s.repeat(n)` writes `s` `n` times, as in `"-".repeat(40)` for a rule.
    A result past 2147483647 bytes stops the program, as `a + b` past it
    does, with one line on stderr, "lsc: String.repeat: the result would
    be longer than 2147483647 bytes" (List's `repeat` says "elements"),
    and exit status 137; on node the limit is lower, V8's longest string,
    and the line is the node target's runtime error. Natively, `+`, an
    `f'...'`, `xs.join(sep)` and `xs.concat(ys)` past their limits stop
    the same way, each line naming its cause: "lsc: String +:", "lsc:
    Bytes +:", "lsc: String interpolation:", "lsc: List.join:" and "lsc:
    List.concat:", then "the result would be longer than 2147483647
    bytes" ("the list would be longer than 2147483647 elements" for
    `concat`).
13. The pieces of `split`, `lines`, `fields` and `graphemes` (not
    `chars`, whose characters are copies, as before)
    share the str they came from: on native, a piece is not a copy,
    except a piece whose place in its block is too far in to be held
    (past 2147483647 bytes, as only a text grown past 2 GB by appends can
    have), so splitting a large text costs a pass over it
    and a list, not a copy of it. A piece keeps the
    whole text in memory while it lives, and `mem.taken()` and a
    `--memory` budget count all of it: a program that keeps ten lines of a
    1 GB file holds the 1 GB. So does a `Bytes` from `bytes()` of a piece,
    wherever it starts: a `Bytes` carries its piece's offset, so it shares
    the block and copies nothing. A change of that
    `Bytes` copies the bytes first, unless it is the block's only holder.
    `trim`, `slice` and the other methods that give a piece of a text
    (`trimStart`, `trimEnd`, `stripPrefix`, `stripSuffix`, `cut`,
    `takeBytes`, `takeChars`, `sliceChars`, `lastChar`) share it too, on
    native, when the piece is at least a sixteenth of its buffer's
    capacity, so it keeps at most 16 times its size, and when the text
    itself is a piece that starts past its block's first byte and is under
    a sixteenth of its buffer's used bytes, as a short line of a long split text is: a kept trimmed line keeps its file, as the line would. Else
    they copy. An empty piece or result, of these or of `split` and the
    rest, is the empty text, which keeps no block. `s.compact()` gives `s`
    as a text alone in its block: a text that already is, all of its
    block's used bytes from its first byte in a block at most about twice its size, as
    every text the str methods other than these make is, costs nothing
    and is `s` itself; an empty `s` gives the empty text, which keeps no
    block; any other, a piece included, is copied into a block of its own,
    so `line.trim().compact()` keeps the line and lets the file go. Go's
    substrings share the same way (`strings.Clone`). On the node target,
    `compact()` is the text itself: JavaScript has no way to force a copy,
    and V8 may keep a sliced string's parent alive, as it
    chooses.

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  config = "name = lsc\r\nversion=2\n"
  for line in config.lines():
    if pair := line.cut("="):
      (key, value) = pair
      print(key.trim() + ": " + value.trim())
  print("--verbose".stripPrefix("--") ?: "no flag")
  print("a b\tc\n".fields())
  print("x=1=2".split("=", limit: 2))
  print("a,b,a".indexOf("a", from: 1) ?: -1)
  for c in "Ab1".codePoints():
    print(f'${c} ${c.isLetter()} ${c.isAsciiDigit()}')
  title = "Ünïcödé names"
  print(title.takeChars(7) + " (" + title.charCount().text() + ")")
  print("a😀bé".sliceChars(1, 3) + " " + ("a😀bé".lastChar() ?: ""))
  print("=".repeat(5))
```

```output
name: lsc
version: 2
verbose
["a", "b", "c"]
["x", "1=2"]
4
65 true false
98 true false
49 false true
Ünïcödé (13)
😀b é
=====
```

## Bytes

```lsc
// run: lsc run --dev main.lsc
fn sum(b: Bytes) -> int:
  let t = 0
  for x in b:
    now t = t.add(int(x), saturate)
  t

fn main[log]():
  b = "hi".bytes()
  print(b)
  print(b.get(0) ?: 0)
  print(sum(b))
  mut buf = Bytes.withCapacity(8)
  now buf.push(104)
  now buf.pushU32Be(1)
  print(buf.u32Be(1) ?: 0)
  print(Bytes.fromHex("6869")?.text() ?: "bad")
  head = "GET / HTTP/1.1\r\n\r\nbody".bytes()
  print(head.indexOf("\r\n\r\n".bytes()) ?: -1)
  print(head.startsWith("GET ".bytes()))
  print("a,b,,c".bytes().split(",".bytes()).length())
  mut out = Bytes(size: 2, fill: 0x2d)
  now out.pushUtf8("hé")
  print(out.base64())
  print(Bytes.fromBase64("LS1ow6k=") == out)
  print(Bytes.fromBase64("LS1ow6k"))
```

```output
Bytes(6869)
104
209
1
hi
14
true
4
LS1ow6k=
true
ParseError(message: "the length is not a multiple of 4", at: 7)
```

| Method | Returns |
| --- | --- |
| `b.length()` | `int` |
| `b[i]` (proven in bounds), `b.get(i)` | `uint8`, `uint8 \| null` |
| `b.slice(from, to)`, `b.slice(from)` | `Bytes \| null`; `slice(from)` runs to the end |
| `b.indexOf(needle)`, `b.lastIndexOf(needle)` | `int in 0..2147483647 \| null`: the byte offset of the first or last match |
| `b.indexOf(needle, from: n)` | `int in 0..2147483647 \| null`: the first match at byte `n` or after, as a string's, at any byte |
| `b.contains(needle)`, `b.startsWith(prefix)`, `b.endsWith(suffix)` | `bool` |
| `b.split(separator)` | `List<Bytes>`: copies of the pieces between the matches, empty ones included; an empty separator gives each byte alone |
| `b.text()` | `str \| Utf8Error` |
| `b.textLossy()` | `str`: U+FFFD in place of each bad sequence |
| `b.hex()` | `str` |
| `b.base64()`, `b.base64Url()` | `str`: base64 with `=` padding, base64url without; `pad: false` or `pad: true` says otherwise |
| `a.equalSecret(b)` | `bool`, in time that depends only on the lengths ("Random numbers and secrets") |
| `b.u32Be(i)` and the other codecs | `T \| null` |
| `Bytes()`, `Bytes([0x7f, 0x45])`, `Bytes(size: n)`, `Bytes(size: n, fill: x)` | `Bytes`: empty, a `List<uint8>`'s bytes, or `n` bytes, each 0 or `x` |
| `Bytes.withCapacity(n)`, `Bytes.fromU32Be(n)`, `Bytes.fromU64Be(n)` | `Bytes` |
| `Bytes.fromHex(s)`, `Bytes.tryWithCapacity(n)` | `Bytes \| null` |
| `Bytes.fromBase64(s)`, `Bytes.fromBase64Url(s)` | `Bytes \| ParseError`; with `pad:` or `lenient: true` |
| `now b.push(x)`, `now b.append(other)`, `now b.pushVarint(n)` | changes `b`; a proof of `b[i]` from before still holds, as after `now b.pushU16Le(x)` |
| `now b.pushUtf8(s)` | changes `b`; appends a str's UTF-8 bytes |
| `now b.set(i, x)` | `bool`; false when `i` is out of bounds |
| `now b.setBytes(at, src)`, `now b.setBytes(at, src, from, to)` | `bool`; copies `src` bytes `from..to` to `b` from `at`, false and no change when a range is out of bounds |
| `now b.truncate(n)` | `bool`; changes `b` |
| `now b.clear()` | changes `b` |
| `now b.wipe()` | `null \| InvalidError`; zeroes the storage `b` points at, for every holder of it (item 8) |

1. A codec is `u16`, `u32`, `u64`, `i16`, `i32`, `i64`, `f32` or `f64`,
   with `Be` or `Le`: `b.u64Be(i)`, `b.i64Be(i)`, `now b.pushU16Le(x)`,
   `now b.setF32Le(i, x)`. `b.varint(i)` reads the unsigned LEB128 that
   `now b.pushVarint(n)` writes, giving `(uint64, int) | null`: the value
   and the offset after it.
2. `a + b` joins Bytes. `b[i]` is a `uint8`: write `int(b[i])` to add it to
   an `int`.
3. `for x in b` visits each byte as a `uint8`, and `[for x in b: ...]`
   builds a List from them. There is no `for i, x in b`: count with
   `let i = 0` and `while i < b.length():`.
4. A needle or separator is `Bytes`, and offsets count bytes, as str's
   do: search for text with `b.indexOf(s.bytes())`. No search decodes
   UTF-8. An empty needle is found at 0, and by `lastIndexOf` at the end.
   `b.indexOf(needle, from: n)` finds the first match at byte `n` or
   after it, as `s.indexOf(t, from: n)` does: a negative `n` searches
   from 0, an `n` at the length finds only the empty needle, and one past
   the length finds none. A match may start at any byte, where a
   string's starts at a character.
5. Hex is `b.hex()` and `Bytes.fromHex(s)`. Base64 is RFC 4648's:
   `b.base64()` and `Bytes.fromBase64(s)` use the standard alphabet with
   `=` padding, and `b.base64Url()` and `Bytes.fromBase64Url(s)` the
   URL-safe one (`-` and `_`) without it, as JWTs write it. `pad: false`
   or `pad: true` gives the other padding, to write and to require. The
   decoders are strict: no white space, and no bits set past the data, so
   each value has one encoding. A refusal is a `ParseError` whose `at` is
   a byte offset in the text. `lenient: true` skips ASCII white space and
   takes the padding as optional, as MIME and PEM text need. lsc removed
   the `lsc/base64` package, whose functions were these calls: its
   import is an error that names each one, and `lsc fix` rewrites them
   (docs/upgrading/2026-11.md, "Next release").
6. `b.text()` is strict: bytes that are not UTF-8 give
   `Utf8Error(message: "invalid UTF-8", validUpTo: n)`, where `n` counts
   the bytes before the first bad sequence. Text read from I/O
   (`fs.readTextStrict`, a Reader's `readLine`) fails with an `InvalidDataError`
   instead, "invalid UTF-8 at byte n". `b.textLossy()` never fails:
   it puts one U+FFFD in place of each maximal subpart of a bad sequence,
   as the WHATWG Encoding Standard decodes, the same on every target.
   `Bytes.fromHex("61e282ff62")` gives `a\u{fffd}\u{fffd}b`: `e2 82` starts
   a character that `ff` cannot finish. Text that comes in pieces, as a
   Stream's reads give it, goes through `lsc/utf8`'s decoders
   (`lsc doc libraries`).
7. `Bytes(size: n)` needs `n` proven in `0..2147483647`, the longest
   Bytes: check a computed size first, both ends, as in
   `if n >= 0 and n <= 65536:`. To build Bytes a piece at a time, start
   from `mut b = Bytes()` (or `Bytes.withCapacity(n)` to reserve room) and
   `push`, `pushUtf8` or `append` to it.
8. `now b.wipe()` zeroes a secret where it lies. It is the one call that changes a
   `Bytes` value under its other holders, so it takes a `mut` binding (or
   a field of one), as each change does, and the name says what it does:
   1. It zeroes the storage `b` points at, all of its capacity (but see
      the piece case below), through volatile stores that no
      optimisation removes. Every holder of that
      storage reads zeros after: another binding it was assigned to, a
      struct's field, an argument, a `Channel` it was sent on. The length
      stays. Natively, a `str` that shares the storage, as `b.text()`
      and `s.bytes()` share it, reads NUL bytes after. For the `Bytes` of
      a piece that starts inside its text, `s.bytes()` of `s.slice(a, c)`,
      the wipe never reaches the bytes before the piece, and while `s` or
      another piece still holds the block it zeroes exactly the piece's
      own bytes, `s`'s bytes from `a` to `c`; only when the `Bytes` is the
      block's sole holder does it zero from the piece's start to the
      block's capacity. A piece at offset 0 zeroes all of the capacity.
   2. A slice, `b + c` and each other call that makes Bytes make storage
      of their own, which the wipe does not reach: wipe each, and wipe a
      slice's source yourself before you drop it, as lsc/tls's
      `hkdfExpand` does once it has sliced its output.
   3. Natively, a literal's bytes (`"key".bytes()`) and a constant's are
      static and may be read-only: the wipe writes nothing and gives
      `InvalidError("Bytes.wipe: these bytes are a literal's or a
      constant's, whose storage is static and holds no secret")`, never a
      crash. Every other value gives `null`; the empty value has nothing
      to zero. `_ = now b.wipe()` drops the error where no literal can
      reach. The `Bytes` of a piece of a literal, `"key".slice(1, 3).bytes()`,
      is static too, so its wipe gives that `InvalidError`.
   4. A task that reads the same storage while another wipes it may read
      zeros or the old bytes, as with any write it does not wait for.
   5. On `--target node` a literal's bytes (`"key".bytes()`, and a
      `truncate` or `clear` of them) are static too: every read of the
      literal gives the same bytes, which no edit changes, and the wipe
      writes nothing and gives the same `InvalidError`. Every other value's
      wipe zeroes its array and gives `null`, a piece of a literal's
      included. A `str` there is the engine's, which the wipe does not
      reach, and node makes no claim about copies its engine keeps.
   6. A task that `within` or `h.cancel()` stops runs none of its own
      code after its wait, so its wipes do not run: a caller that may
      stop it holds a second holder of each secret and wipes that after
      the stop, as lsc/https does with lsc/tls_client's `Keys`.

## Integers

```lsc
fn area(w: int in 0..10_000, h: int in 0..10_000) -> int:
  w * h

fn main[log]():
  log(area(3, 4))
  big: int = 9_223_372_036_854_775_807
  log(big.add(1, saturate))
  log(big.add(1, checked) ?: -1)
  h: int = 300
  log(h.to(uint8, wrap))
  log(uint32(h))
  u: uint32 = 7
  log(int(u))
  log(0xff.bitAnd(0x0f))
```

```output
12
9223372036854775807
-1
44
300
7
15
```

```lsc
// run: lsc run --dev main.lsc
fn cells(side: int in 0..1000) -> int:
  side.pow(2)

fn main[log]():
  print(int8.max)
  print(uint64.max)
  print(cells(30))
  x: int = 10
  print(x.pow(20, saturate))
  print(x.pow(20, checked) ?: -1)
  print((-7).remEuclid(3))
  print(-7 % 3)
  print(250.clamp(0, 100))
  b: uint8 = 0b0010_1100
  print(b.countOnes())
  print(b.leadingZeros())
  print(b.trailingZeros())
  m: int8 = -128
  print(m.abs(wrap))
  print(m.abs(saturate))
```

```output
127
18446744073709551615
900
9223372036854775807
-1
2
-1
100
3
2
2
-128
127
```

1. Types: `int` (= `int64`), `int8`, `int16`, `int32`, `int128`, `uint8`,
   `uint16`, `uint32`, `uint64` and `uint128`. A range type is
   `int in 0..100`, with both ends included.
2. The checker tracks the range of every integer. It must prove that
   `a + b`, `a - b`, `a * b`, `-a`, `abs()` and `pow(n)` do not overflow,
   and that a divisor is not 0. It proves from:
   1. Comparisons. `if n < 1000:` narrows `n`, and narrows a field path
      too, as `s.interval_ms` after `if s.interval_ms > 0:`, when its root
      is no `mut` binding and no field on it is `mut`; a write to the root
      ends that.
   2. Comparisons of two integer names, which hold until either changes:
      after `if b <= a:`, `a - b` of two unitless names is at least 0 (its
      top still needs a bound: `b` may be negative), and after
      `if lo <= hi:`, `random.int(lo, hi)` and `x.clamp(lo, hi)` are
      proven (item 10), `clamp` for units and money too. The checker
      keeps no other relation between values, and does not yet use a
      comparison between two names to prove a subtraction lower bound
      for units or money; bound each operand separately.
   3. Loops. A `while` loop bounds the counters its body raises or lowers
      by constant steps (`now n = n + 1`, `now n = n - 2`) when its
      condition, or an operand of its `and`, is `i < limit` or
      `i <= limit` and its body ends with `now i = i + 1`, or is
      `i > limit` or `i >= limit` and its body ends with `now i = i - 1`
      (`limit > i` and the other mirror images read the same), the body
      writes `i` nowhere else, and `limit` is a literal, a binding the
      body does not change, a field of a constant, or a `length()`
      (2147483647 at most and 0 at least when the body may change the
      receiver), or one of these plus or minus a literal. A `for` loop
      over a List, Map or Set runs once per element at most, so it bounds
      them too.
   4. The library's ranges: a search's offset is
      `int in 0..2147483647 | null` (`indexOf`, `lastIndexOf` and
      `findIndex` of a str, Bytes or List), and `clock.nowMs()` and
      `clock.monoMs()` are `int in 0..9223372036854`, so
      `clock.nowMs() - started` needs no mode. A `let` with no type
      written keeps a search's range, so to store another value in it
      later, as `now at = -1`, write its type:
      `let at: int | null = s.indexOf(x)` (`lsc fix` writes it: `lsc doc
      commands`, item 9.8). In an inferred List element, tuple part,
      `map` result or type argument, a union member whose range is
      exactly 0..2147483647 takes `int`, whether it is an offset, a
      length that may be null (`words.get(0)?.length()`) or a member
      written with that range: `mut xs = [s.indexOf(x)]` and
      `xs.map(x => s.indexOf(x))` are `List<int | null>`, and
      `Box(v: s.indexOf(x))` is a `Box<int | null>`, so each can later
      take -1. A member with any other range keeps it, as the
      `int in 0..255` of `int in 0..255 | ParseError` does, and so does a
      lone `int` in a `map` result or a generic function's type argument:
      `xs.map(t => s.indexOf(t) ?: -1)` is a
      `List<int in -1..2147483647>`. A type written in the context keeps
      a range or widens it:
      `ys: List<int in 0..2147483647 | null> = xs.map(x => s.indexOf(x))`,
      `pair: List<int in 0..2147483647 | null> = [lens.get(0), lens.get(1)]`
      and `mut ys: List<int> = xs.map(t => s.indexOf(t) ?: -1)`.
3. If it cannot prove it, do one of these:
   1. Give parameters and fields range types: `n: int in 0..1000`.
   2. Guard first: `if n < 1000: now n = n + 1`.
   3. Name the overflow: `a.add(b, saturate)`, `a.sub(b, wrap)`,
      `a.mul(b, checked)`. `checked` gives `T | null`. For a plain
      counter, `lsc fix` writes it: the step `now n = n + 1` of a `let`
      local `int` that starts at a literal (from -2^53 to 2^53) and that
      nothing else writes becomes `now n = n.add(1, saturate)`, with a
      `note:` (Commands, item 9.9). Such a counter takes 292 years at a
      billion steps a second to reach `int.max`. Every other overflow
      stays an error, except in a test program's own files (item 3.5):
      choose the mode yourself.
   4. Read the error's own line. Overflow errors for binary `+`, `-`,
      `*`, `abs`, `pow` and unary minus include repair guidance on the
      error line, as
      ``; write `count.add(1, saturate)` (or `wrap`, or `checked` ...)``.
      Concrete operands are shown when every operand is a name, a field
      path rooted in a name, or a unitless nonnegative integer literal no
      larger than `int.max`; constants may appear as substituted values.
      Other forms use placeholders for all operands. A literal receiver
      keeps its width, as `int8(1).sub(n, saturate)`. Operand-call and
      range-guard examples use code for unitless integers and str
      lengths, and prose for units, money and union members.
      Width-conversion help also emits `.to` examples for non-money
      integers with units, preserving the unit. For integers with units and for
      money, overflow guidance names add, sub, mul or abs; pow is
      unavailable on these types. It names the method with a mode, where
      money's are `checked` and `saturate` only, as money never wraps,
      or says to bound each operand with limits of its own type.
      Unary minus suggests checking a named operand, or binding another
      expression to a local first: as code, `> ` the type's minimum, for
      a unitless integer; as a sentence, a check that it is above the
      type's least value, for a unit or money. For "cannot prove that
      the value fits in `T`", the diagnostic reports when the source and
      target ranges have no value in common; otherwise it suggests a
      guard only when that guard proves membership in the full target
      range, as `if v >= 0 and v <= 255:` (`v.length()` for a str),
      and as a plain sentence for a unit, money or a member of a union.
      For a union value, first narrow to the relevant member type, then
      apply its range guard.
   5. In a test program's own files (`test_*.lsc`, `test-*.lsc`,
      `*.test.lsc`, not files it imports), an `int` `+`, `-` or `*` with
      no unit or money type that the checker can't prove is checked at
      run time instead, under `lsc check`, `lsc test` and any build or
      run with `--dev` or `--tests`, with one warning per file counting
      them. Other widths keep the error. On overflow the program writes
      a line naming the site and the mode that would prove it, runs its
      cleanups and stops by SIGKILL. `lsc build` and `lsc run` without
      `--dev` or `--tests`, on any target, keep the error, with a help
      line that says so.
4. Widths do not mix. The type name converts when the value is proven to
   fit: `int(u)`, `int32(n)`, `uint32(h)`. Otherwise name the behavior:
   `x.to(T, wrap)`, `saturate` or `checked`.
5. Bits: `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft(n, wrap)` or
   `shiftLeft(n, checked)` (no `saturate`), and `shiftRight(n)`. Also
   `abs()`, `min(x)` and `max(x)`, and the character classes of a code
   point ("Strings", item 9): `c.isLetter()`, `c.isDigit()`,
   `c.isUpper()`, `c.isLower()` and `c.isWhitespace()`, and the ASCII
   classes, which a byte has too, `b.isAscii()`, `b.isAsciiLetter()`,
   `b.isAsciiDigit()`, `b.isAsciiHexDigit()`, `b.isAsciiAlphanumeric()`,
   `b.isAsciiUpper()`, `b.isAsciiLower()`, `b.isAsciiWhitespace()` and
   `b.isAsciiPunctuation()`; and `c.codePointText()`, the character of
   the code point, a `str`, or `OutOfRange` ("Strings", item 8).
6. Limits: `T.min` and `T.max` are each integer type's bounds, as
   constants: `int8.min` is -128, `uint64.max` is 18446744073709551615 and
   `int.max` is `int64.max`. Like a literal, a limit takes the integer type
   its place expects when its value fits there (`n: int = uint8.max` is
   255), and is an error where it does not. There is no `int.MAX` or
   `Int.MaxValue`; a float limit is `float64.max` ("Floats").
7. `x.abs()` follows `-x`'s rule: a type's least value has no positive
   twin (`int8`'s -128, `int`'s -9223372036854775808), so the range must
   leave it out, as `x: int8 in -127..127` does. Otherwise name the
   overflow: `x.abs(wrap)` gives the least value back, `x.abs(saturate)`
   gives `T.max`, and `x.abs(checked)` gives `null`. An unsigned value is
   its own `abs()`.
8. `x.pow(n)` raises `x` to `n`, an integer of any type that the checker
   proves is 0 or more (an unsigned type, a range type, or a check
   first). `0.pow(0)` is 1. With no mode the range must prove the power
   fits, as for `a * b`; otherwise name the overflow: `x.pow(n, wrap)`
   keeps the low bits, `x.pow(n, saturate)` gives `T.max`, or `T.min` for
   a negative `x` to an odd `n`, and `x.pow(n, checked)` gives `T | null`.
   A negative power is a fraction: convert first, as in
   `math.pow(x.to(float64, nearest), -1.0)`.
9. `x.remEuclid(d)` is the remainder from 0 to `|d| - 1`, as Rust's
   `rem_euclid`; `x % d` takes the sign of `x`, so `-7 % 3` is -1 and
   `(-7).remEuclid(3)` is 2. `d` has `x`'s type and must be proven not 0,
   as for `%`; `int.min.remEuclid(-1)` is 0, with no overflow.
10. `x.clamp(lo, hi)` is `x`, or `lo` below it, or `hi` above it: the
    result is in `lo..hi`. The bounds have `x`'s type, and the checker
    proves `lo <= hi` from literals, range types that keep them apart,
    or the two names compared first, as in `if lo <= hi:`.
    `x.max(lo).min(hi)` needs no order.
11. Bit counts, each an `int` from 0 to the type's width, on the value's
    two's complement bits: `x.countOnes()`, `x.leadingZeros()` (the 0 bits
    above the highest 1) and `x.trailingZeros()` (below the lowest 1).
    For 0 both zero counts are the width: `uint8(0).leadingZeros()` is 8.
    An `int8` of -1 has 8 ones.
12. `pow`, `remEuclid`, `clamp`, `countOnes`, `leadingZeros` and
    `trailingZeros` came after programs could name their own functions
    so: where a program's own function of one of those names takes the
    receiver, `x.clamp(lo, hi)` is an error, and lsc-89a37e35's `lsc migrate`
    wrote the plain call `clamp(x, lo, hi)` in code written for an earlier lsc
    ("Names", "Methods and your own functions").
13. Text: `n.text()` is decimal. `n.text(radix: 16)` writes another radix,
   2 to 36, in lowercase. `width: w` pads on the left to `w` characters
   (code points) with `fill:`, one character in quotes, a space when left
   out; a `"0"` goes after a `-`, as in `-007`. Each label may be left out,
   and they come in any order: `n.text(radix: 2, width: 8, fill: "0")`.
   A shorter `width` changes nothing; a `width` past the longest str
   (2^31 - 1 bytes) stops the program, as `a + b` past it does. A negative
   value is a `-` and then its magnitude's digits in every radix:
   `(-255).text(radix: 16)` is `-ff`, not the two's complement that C's
   `%x` writes. For the bits, convert to the unsigned type of the same
   width first: `n.to(uint16, wrap).text(radix: 16)` is `ff01` for an
   `int16` of -255.
14. Parse: `T.parse(s)` and `T.parse(s, radix: r)` for each integer type
   give `T | ParseError`. A `+` or `-` may come first only for a signed
   type, then one or more digits of the radix (past `9`, `a` to `z` in
   either case), and nothing else: no spaces, `_` or `0x`. A value past
   `T` is "T out of range" at the digit that takes it past, read left to
   right; other text is "invalid T" at the first byte that does not fit
   (`int64` is written `int`).
15. A radix is 2 to 36, as a literal or a value the checker proves in
    `2..36`.

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  print(255.text(radix: 16))
  print(7.text(width: 3, fill: "0"))
  print((-42).text(width: 6))
  print(uint8.parse("ff", radix: 16))
  print(int8.parse("200"))
  print(int.parse("12x"))
```

```output
ff
007
   -42
255
ParseError(message: "int8 out of range", at: 2)
ParseError(message: "invalid int", at: 2)
```

A parser that walks an index: the `while` condition bounds the cursor,
which rises by a constant step at the body's end (item 2.3), and a guard
before each step bounds the value it builds. Setting the cursor to
another value in the body drops the bound; guard the new value, or give
the cursor a range type.

```lsc
// The number at the front of `s` and the offset after its digits.
fn number(s: str) -> (int, int):
  b = s.bytes()
  let at = 0
  let value = 0
  while at < b.length():
    c = b[at]
    if c < 48 or c > 57 or value > 99_999_999_999_999: break
    now value = value * 10 + int(c - 48)
    now at = at + 1
  (value, at)

fn main[log]():
  (v, end) = number("1234abc")
  log(f'${v} ${end}')
```

```output
1234 4
```

## Floats

```lsc
fn main[log]():
  f = 2.5
  log(f * 2.0)
  log(f.to(int, round, saturate))
  log(16.0.sqrt())
  log(10.0.rem(3.0))
  log(math.pow(2.0, 10.0))
  log(7.to(float64))
  v = float64.fromText("1.25")
  if v is float64: log(v)
```

```output
5.0
3
4.0
1.0
1024.0
7.0
1.25
```

1. Types: `float64` and `float32`. An `int` and a float never mix in
   arithmetic; convert with `.to(...)`.
2. Methods: `isNan`, `isFinite`, `isInfinite`, `abs`, `sqrt`, `floor`,
   `ceil`, `round`, `trunc`, `bits`, `rem`, `min`, `max`. `%` is not
   defined on floats: use `x.rem(y)`.
3. `math.sin`, `cos`, `tan`, `atan2`, `exp`, `exp2`, `log`, `log2`,
   `log10`, `pow`, `hypot`, and the constants `math.pi`, `math.e`, at the
   argument's width. Each gives the same bits on Linux, macOS and node,
   apart from the sign and payload of a NaN result, which only `bits()`
   shows. There is no `math.sqrt`: use `x.sqrt()`. There is no
   `math.atan`: `math.atan2(y, 1.0)` is `atan(y)` to the bit. `cbrt`,
   `log1p`, `expm1` and the inverse and hyperbolic functions have no port
   yet, so no target has them.
4. `==` and `<` follow IEEE 754: `NaN == NaN` is false. `compare` orders
   `-inf < ... < -0.0 < 0.0 < ... < inf < NaN`, every NaN equal to every
   other, so `sorted()` and `sortedBy` take floats, and sort them the same
   on every target. Floats are not map keys.
5. To an int: `f.to(int, round)` gives `int | NotFinite | OutOfRange`, and
   `f.to(int, round, saturate)` gives `int`. The modes are `truncate`,
   `round`, `floor` and `ceil`.
6. Limits: `float64.max`, the largest finite value; `float64.minPositive`,
   the least positive normal one; `float64.epsilon`, the gap from 1.0 to
   the next float; `float64.infinity`; and `float64.nan`. `float32` has
   each at its width. There is no `float64.min`: other languages mean
   three things by it, so write `-float64.max`, `float64.minPositive` or
   `-float64.infinity`.
7. Parse: `float64.fromText(s)` and `float32.fromText(s)` give the float or a
   `ParseError`. The text is an optional `+` or `-`, one or more ASCII
   digits, then an optional fraction (`.` and one or more digits) and an
   optional exponent (`e` or `E`, an optional `+` or `-`, one or more
   digits), and nothing else; or exactly `inf`, `+inf`, `-inf` or `NaN`.
   No spaces, `_`, `0x`, `.5` or `1.`. The value is the nearest float,
   ties to even, with the same bits on every target; a value past the
   largest finite float is "float out of range" at 0, and one too small
   rounds to 0 or a subnormal. Other text is "invalid float" at the first
   byte that does not fit, or at its length when it ends too soon.
   `float64.parse` and `float32.parse` are the old names, from when
   `"42"` and `"+1.5"` were a `ParseError`: each is a compile error,
   "`float64.parse` is now `float64.fromText`", and `lsc fix` rewrites it,
   with a note to test the text first where the code counted on that
   error.
8. Text: `f.text()` is the shortest text that reads back as `f`.
   `f.text(decimals: d)` writes exactly `d` digits after the point (0 to
   100; no point for 0), rounded half to even from the exact binary value,
   as C, Rust and Python do and JavaScript's `toFixed` does not:
   `0.125.text(decimals: 2)` is `0.12`, and `1.005` is stored as a little
   less than 1.005, so `1.005.text(decimals: 2)` is `1.00`. A negative
   value keeps its `-`, `-0.0` too. NaN and the infinities are written as
   `text()` writes them. `width:` and `fill:` pad as an integer's do
   (`lsc doc integers`), NaN and the infinities too: a `"0"` fill gives
   `-00inf` and `000NaN` for a width of 6, as Python does, where C pads
   them with spaces. `radix:` is for integers: a float's text is
   decimal, and `f.bits().text(radix: 16)` writes its bits.

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  print(float64.epsilon)
  print(float32.max)
  print(1.0 + float64.epsilon > 1.0)
  print(-float64.infinity)
  print(float64.fromText("42"))
  print(float64.fromText("+1.5e3"))
  print(float64.fromText("1."))
  print(math.atan2(1.0, 1.0))
```

```output
2.220446049250313e-16
3.4028235e38
true
-inf
42.0
1500.0
ParseError(message: "invalid float", at: 2)
0.7853981633974483
```

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  print(2.5.text(decimals: 0))
  print(0.125.text(decimals: 2))
  print((2.0 / 3.0).text(decimals: 4))
  print((-1.5).text(decimals: 2, width: 8, fill: "0"))
```

```output
2
0.12
0.6667
-0001.50
```

## Units

```lsc
unit chicken
unit MegabyteChicken = mb * chicken
unit MibPerSecond = mib / s

fn wait(d: int<ms>) -> str:
  f'waited ${d}'

fn main[log]():
  size = 3_mb
  log(f'${size + 4_mb} ${size * 4} ${(size * 4) / size}')
  log(f'${size * 4_chicken} ${120_mib / 4_MibPerSecond}')
  log(f'${2_s.to(ms)} ${1500_ms.to(s, truncate)} ${64_mb.to(mib, round)}')
  log(wait(1_s.to(ms)))
  log(f'${size / 1_mb} ${size > 2_mb}')
```

```output
7 mb 12 mb 4
12 MegabyteChicken 30 s
2000 ms 1 s 61 mib
waited 1000 ms
3 true
```

1. A literal takes a unit after `_` and a letter: `3_mb`, `250_ms`. A
   type takes one: `int<ms>`, `uint32<b>`, `int<ms> in 0..60_000`, whose
   range bounds are plain numbers. Units on floats are not built yet.
2. Built-in units: bytes `b`, `kb`, `mb`, `gb` (powers of 1000) and
   `kib`, `mib`, `gib` (powers of 1024); time `ns`, `us`, `ms`, `s`,
   `min`, `h`.
3. `unit chicken` at the top level declares a base unit, and
   `unit MibPerSecond = mib / s` a derived one, with `*`, `/` and
   parentheses, for the whole program. A unit is declared once, and a
   product has one name: `unit Sec = s` is an error.
4. `+`, `-`, `%` and the comparisons take one unit on both sides. A plain
   number never takes a unit from its context: write `d > 0_ms`.
5. `*` and `/` by a plain number scale; `12_mb / 3_mb` is the plain `4`.
   Any other product must be a unit, built in or declared: `3_mb *
   4_chicken` needs `unit MegabyteChicken = mb * chicken`.
6. `x.to(u)` converts within one dimension. To a finer unit it
   multiplies, proven or with `wrap`, `saturate` or `checked`. To a
   coarser one it divides and names `truncate`, `round`, `floor` or
   `ceil`. `.to(int32)` keeps the unit.
7. A unit goes on by multiplying, `n * 1_mb`, and comes off by dividing,
   `x / 1_mb`. A value with a unit has `to`, `abs`, `min`, `max`,
   `clamp`, `add`, `sub`, `mul`, `text`, `compare` and `equals`; call the
   others on the plain count.
8. Units are checked and erased: only text shows them, as `3 mb`.
   docs/m27-units.md has the details.

```lsc-error
// error: `*` of `int<mb>` and `int<chicken>` gives `mb * chicken`, which no unit names
// fix: declare `unit MbChicken = mb * chicken` at the top level
unit chicken

fn main[log]():
  log(f'${3_mb * 4_chicken}')
```

```lsc-error
// error: `+` needs one unit on both sides, and these are `int<mb>` and `int<ms>`
fn main[log]():
  log(f'${3_mb + 4_ms}')
```

## Money

```lsc
struct Line:
  item: str
  price: Money<usd>

// 8.25% sales tax, rounded half to even: any amount, as the ratio is
// below one.
fn tax(x: Money<usd>) -> Money<usd>:
  x.mulRatio(825, 10_000, halfEven)

fn total(lines: List<Line>) -> Money<usd> | null:
  let sum = 0.00_usd
  for line in lines:
    now sum = sum.add(line.price, checked) ?: return null
  sum

fn main[log]():
  lines = [Line(item: "tea", price: 3.50_usd), Line(item: "cake", price: 4.25_usd)]
  sum = total(lines) ?: 0.00_usd
  log(f'${sum} ${tax(sum)} ${sum.minor()} ${775 * 0.01_usd}')
  log(10.00_usd.split(3).map(part => part.text()).join(", "))
  log(f'${5_usd} ${500_jpy} ${1.250_kwd} ${-0.05_usd}')
  log(f'${0.05_usd.mulRatio(1, 2, halfEven)} ${0.05_usd.mulRatio(1, 2, halfUp)}')
```

```output
7.75 usd 0.64 usd 775 7.75 usd
3.34 usd, 3.33 usd, 3.33 usd
5.00 usd 500 jpy 1.250 kwd -0.05 usd
0.02 usd 0.03 usd
```

1. `Money<usd>` is an exact `int` count of a currency's minor unit,
   cents for `usd`. Each ISO 4217 code with a minor unit is a currency,
   written in lower case: `usd`, `eur`, `gbp`, `jpy` (none), `kwd`
   (three places). Money never uses floats.
2. A literal has the currency's decimal places, or none: `19.99_usd`,
   `5_usd` (five dollars), `500_jpy`, `1.250_kwd`. `1.5_usd` is an error
   that says `1.50_usd`, and `1.005_usd` an error.
3. `+`, `-`, unary `-` and the comparisons take one currency, with M2's
   overflow proofs: `a + b` is proven, or `a.add(b, checked)`. Money
   never wraps: `add`, `sub`, `mul` and `abs` take `checked` or
   `saturate`. A plain number takes no currency: write `x > 0.00_usd`.
4. `*` takes a plain count: `price * 3`. Money times money, `/` and `%`
   are errors, as each could leave a fraction of a minor unit unseen.
5. `x.mulRatio(n, d, mode)` is `x * n / d`, rounded by `halfEven` (a tie
   to even), `halfUp` (a tie away from zero), `down` (toward zero) or
   `up` (away from zero). `n` and `d` are `int`s; the checker proves `d`
   is at least 1, `|n| * d` at most 2^62, and the result fits.
6. `x.split(n)` gives `n` parts that add up to `x`, the first ones one
   minor unit more: `10.00_usd.split(3)` is `[3.34 usd, 3.33 usd, 3.33
   usd]`. The checker proves `n` is from 1 to 2147483647.
7. `x.minor()` is the plain count; `n * 0.01_usd` makes money of one.
   Money has `abs`, `min`, `max`, `clamp`, `add`, `sub`, `mul`,
   `compare`, `equals` and `text`; its text is `19.99 usd`.
8. Not built yet: `Money<usd, int128>`, converting between currencies,
   JSON (`json.encode<T>` refuses money), ranges on money (an `if`
   narrows it) and currencies in `unit` declarations.
   docs/m28-money.md has the details.

```lsc-error
// error: `/` on `Money<usd>` can leave a fraction of a minor unit, so money has no `/`
// fix: `x.mulRatio(1, 3, halfEven)`, or `x.split(3)` to share it out
fn main[log]():
  log(f'${10.00_usd / 3}')
```

## Tasks, channels and services

```lsc
fn fib(n: int in 0..40) -> int:
  if n < 2: return n
  fib(n - 1).add(fib(n - 2), saturate)

service Counter:
  let count: int in 0..1_000_000 = 0

  fn add(n: int in 0..10) -> int:
    if count <= 999_990: now count = count + n
    count

fn produce(ch: Channel<int in 0..9>):
  items: List<int in 0..9> = [1, 2, 3]
  for i in items: _ <= ch.send(i)
  now ch.close()

fn main[log, task]():
  h = task fib(20)
  x <= h
  log(x)
  [a, b] <= [task fib(10), task fib(15)]
  log(a.add(b, saturate))
  ch = Channel<int in 0..9>(capacity: 4)
  p = task produce(ch)
  let total = 0
  while v <:= ch.receive():
    now total = total.add(v, saturate)
  log(total)
  await p
  c = Counter()
  await c.add(3)
  n <= c.add(4)
  log(n)
```

```output
6765
665
6
7
```

1. `task f(x)` starts a task and needs the `task` capability. Wait for
   every task: `x <= h`, `await h`, `h.await`, or start it inside a
   `tasks.all:` or `tasks.settle:` block.
   1. A function or closure waits, as it returns, for each task it
      started that nobody waited for, unless its result type holds a
      task (`Task<T>`, or a List, Set or union that holds one).
      Then it leaves them to its caller, which waits
      for the ones it gets back, and whose scope waits for the rest at
      its end. So `got <= xs.map(x => task f(x))`, and a helper that
      returns `task f()`, start every task before the first ends. A
      task block the return leaves still waits for its own tasks, a
      stop still stops them, and a task's end waits for every task it
      started. A program that splits `mem` (`mem.split(n)` in a
      capability list) keeps the wait at the return everywhere.
2. `x <= call()` waits for a call that does I/O or waits, and binds its
   result. An `await call()` statement waits and drops the result, which
   must have no error member: write `await call()!` or `_ <= call()` for
   one that may fail ("Optional values, unions and errors", item 5). As
   a block's last line, `await call()` is the block's value, errors and
   all, as `return await call()` returns it, except where the block must
   give exactly `unit`: there it is a statement, as on any other line
   ("Functions and closures", item 4.1). Inside a line,
   `call().await` waits in place and gives the result:
   `log(size(p).await)`. A built-in call that waits
   (a file, a socket, a process, `clock.sleepMs`) must have one of them,
   and so must a call of a function of the program's own that waits
   (item 2.1) or holds `fs` or `signals` (rule S9). A plain call of one is
   the error "`f` waits for I/O; write `x <= f(...)`", and `lsc fix` adds
   the wait. One check reports every call that is missing its wait, each
   with its line rewritten to wait. A call of a function of the program's
   own that returns nothing is waited with `await f()`, and its error
   says so. A changing method call waits as `await now c.bump()`, or
   `(now c.bump()).await` inside a line.
   1. A function of the program's own waits when any path of its body may
      wait: a `<=`, an `await`, a `.await` or a `<:=`, in a loop, a branch
      or a closure too, or a call of a function that waits. A method call
      counts as a call of the method it reaches, once the check has typed
      its receiver: a `Map`'s `get` does not wait beside a waiting
      `Client.get`, and one check finds a function that waits only through
      a method call, with each plain call of it. A call of a closure value
      takes no wait, and neither does a `.then` call, as
      `(task one()).then.take(h)`: it runs in the task, and the `<=` on the
      task waits for it. A function that holds `proc`, `net`, `listen`,
      `gpu`, `camera`, `storage` or `log` and waits on no path may take
      `<=` or `await`, or be a plain call.
   2. `<=` or `await` on a function that waits on no path, as after a
      change made it pure, is the error "nothing to wait for"; `lsc fix`
      drops the wait, from a module's `m.f()` too. A head binding's wait
      becomes `:=`: `if x <= f():` and `if x <:= f():` become
      `if x := f():`, and `(x := f()) and ...` before `and`. An interface's method,
      or a generic bound's, waits as its declaration's capabilities say
      (`fs` waits, `clock` alone does not), whatever its implementations
      do, so `<=` on a `[clock]` interface method whose implementation
      sleeps is "nothing to wait for"; call it plainly.
   3. As a block's last line, whose value the block gives, `x <= y` with
      `x` in scope and no call on the right compares: `latest_ms <= at`
      as the last line of a `-> bool` function is `(latest_ms <= at)`.
3. `tasks.all:` and `tasks.settle:` wait for every task that
   the block starts, at the block's end, however it ends. They differ in
   what a failure does to the block's other tasks (item 9):
   `tasks.all:` asks them to stop, and `tasks.settle:` lets
   each end first. A loop goes inside the block: `tasks.all:`, then
   `for x in xs: task f(x)`. Both take `{ ... }` too. A block keeps
   each task it starts until its end, finished or not, unless the task
   was waited for. So a block that never ends, such as a server's accept
   loop, must not start a task per item: it starts a fixed pool of tasks
   once and hands them the items over a `Channel`, as
   a package server's serve.lsc and a mail server's serve.lsc do.
   1. A task group is a block call, with no keyword: `tasks.all:` or
      `tasks.settle:` and a block (any other, as `tasks.any:`, is "not a
      task group"). N40's first spelling, `with tasks.all:`, is an error
      that `lsc fix` rewrites, and `with` is not reserved. A CPU hint is one
      too: `cpu.noYield:` (item 14.6) and `cpu.cold:` ("Control flow",
      item 9).
   2. `await:`, `await for`, `await while` and M18's `tasks:` are errors
      that name both groups, and lsc-89a37e35's `lsc migrate` rewrote them in code
      written for an older lsc (Commands, item 10.5); `lsc fix` drops
      the `with` of N40's first spelling and moves a group's loop into
      its block (Commands, item 9.6).
4. `h.then.map(r => e)` maps a task's result without waiting.
5. `Channel<T>(capacity: n)`, with `n` an `int` from 1 to 1,000,000 that
   may be set at run time, as a ranged parameter's argument is proven:
   `x <= ch.send(v)` gives `null | ChannelClosed`. `ch.receive()` gives `T | null`, null once the channel
   is closed and empty. `now ch.close()` closes it.
   `ch.receive(timeout_ms: t)` gives `T | null | TimedOutError`, with
   `TimedOutError()` when nothing comes within `t` ms; it needs `clock`. A
   timed receive is not I/O, so its timeout is not an `IoError`, and a
   received `IoError` stays the value sent. `ok <= ch.trySend(v)` gives
   `bool | ChannelClosed`, false when the channel is full, and
   `v <= ch.tryReceive()` gives `T | null | ChannelClosed`, null when it
   is empty; neither waits. These three check the channel before they
   let other tasks run. On node no other task runs first, so right after
   `task ch.send(v)`, `ch.tryReceive()` gives null. Natively a task
   started earlier may already be running on another thread, so what
   they answer at once depends on scheduling there: a program must not
   rely on it. To get another task's value, wait for it: `receive()`, a
   positive deadline, or `x <= h`. The sends that wait for room, and the
   receives that wait for a value (a timed one included), go on in the
   order they came: a send hands its value to the receive that has waited
   longest, and a receive that frees a place fills it from the send that
   has waited longest, so no task that waits starves behind one that
   doesn't. A served receive keeps its value even if its deadline passes
   or its task is asked to stop before it runs again. Natively a `select`
   that waits on a channel arm takes its turn in the same order; on node a
   waiting `select` still races the waiting sends and receives.
6. A `service` holds state, and runs one call at a time. Its state is
   declared as a binding is: `let count = 0` (replaced, `now count = ...`),
   `mut entries = Map<str, int>()` (changed in place, `now entries[id]
   = v`) or `let mut` (both). `S()` makes one and needs no capability.
7. `r <= h.cancel()` asks the task to stop and waits until it has. It
   gives the task's result if the task ended first, else
   `CancelledError(message: "cancelled")`; it is the handle's one wait. A
   task's `cancel` is a built-in method, so it wins: beside
   `fn cancel(h: Task<int>)`, `h.cancel()` is an error, and
   lsc-89a37e35's `lsc migrate` wrote `cancel(h)` in code written for an earlier lsc,
   which calls yours ("Names", "Methods and your own functions"). A function of yours named `stop` keeps its method calls
   on a task, which has no `stop`. A task
   asked to stop stops at its next wait (a sleep, a channel, I/O, a
   child's wait) and returns through every frame as `!` does: its tasks
   are asked to stop too. The stopped task releases its files, sockets
   and pipes; native handles close when their last reference is
   released (node keeps them open until `close()`), and the children it started
   are killed (SIGKILL, or SIGTERM first for one started with
   `stop_grace_ms:`, Processes, item 1.10), with their process group when
   they lead one (`group: true`), and with everything they started when
   they were started with `contain: true`. A loop that never waits runs on. A generator whose
   code waits ends there, asking the tasks it started to stop and
   waiting for them, and its reader stops after it. A stop while a
   closure of `map`, `filter` or another list method waits ends the
   method: it calls the closure no more. A task stopped while it waits at
   a task block's end asks the block's tasks to stop, waits for them, and stops there: none of its code after the block runs, and it
   gives `CancelledError`, or `TimedOutError` for `within`. A task that waits for a
   stopped task's value (`x <= h`) stops too; for `main`, that writes
   what its Writers hold, then `CancelledError: cancelled`, and exits 1. A
   Reader's or a Writer's call, or a prompt, that the stop ends gives the
   Reader, the Writer or the prompts' turn back before its task stops, so
   the next call goes on ("Streams: reading and writing lines", item 10).
   A task asked to stop before it
   starts never runs; natively another core can start a task at once, so
   one asked just after `task f()` may have run up to its first wait, or
   to its end if it never waits, and then `h.cancel()` gives its value,
   not `CancelledError`. A value that a receive or an accept takes as the stop
   comes is dropped.
8. `r <= within(ms: n, f(x))` runs the call as a task for at most `n`
   milliseconds, and gives its result or, past them, once the call has
   stopped, `TimedOutError(message: "timed out")`. It needs `task` and `clock`.
   With `n` 0 or less the call never runs. An I/O call's own
   `timeout_ms:` gives a `TimedOutError` too, with its `path`.
9. In `tasks.all:`, one failure stops the others:
   1. In `[a, b] <= [f()!, g()!]`, once an element with `!` fails, the
      other tasks are asked to stop, and `!` returns the error. Outside
      any block, and in `tasks.settle:`, each element ends first.
   2. `task f(x)!` as a statement of the block: the block's end
      waits for its tasks, and once such a task has failed, it asks the
      others to stop and returns that error as `!` does. A task started
      without `!` gives its error to no one. The statement drops the
      handle (a branch of a statement `if` does too); a kept handle, as
      in `h = task f(x)!` or `h = if c: task f(x)! else: task g()`, is an
      error: start it without `!`, then `r <= h` and `r!`. In
      `tasks.settle:`, `task f(x)!` is an error.
   3. An exit through `!` from a `tasks.all:` block asks its tasks
      to stop before it waits for them; a plain `return` waits for them
      to end. So `x!` and `if x is IoError: return x` differ while such a
      task runs: the first stops it, the second waits for it. An exit
      through `!` from a `tasks.settle:` block waits for its tasks to
      end, and a `tasks.settle:` block inside a `tasks.all:` one
      keeps its own tasks running to their end. A generator's `!` does
      not stop them: it gives the error as its last item, and its end
      waits for its tasks, as a `return` does. lsc-89a37e35's `lsc migrate`
      `--wait-on-error` rewrote a `!` written for an older lsc that may
      stop a block's task into the waiting form (Commands, item 10.2).
10. `select:` waits on several things at once and runs exactly one arm:
    the first whose operation can go on. Each arm is a wait on a line of
    its own, then its body: `v <= ch.receive():`, `r <= ch.send(x):`,
    `r <= h:` for a task handle `h` (by its name), `await
    clock.sleepMs(n):`, `n <= t.next():` for a Ticker, `await
    s.acquire():` for a Semaphore, and natively `e <= w.next():` for a
    Watch, which gives its `WatchEvent`, and `sig <= signals.next():` (on
    node a Watch's or the signals' arm is a compile error, as node's
    `select` has no form for them yet). `else:`, last,
    runs when no arm can go on at once; a select with it never waits. The
    arms' operands run once, in order, before the select waits, and a
    sleep's `n` counts from then. Each value is taken by the arm that runs
    and no other, so a select loses none: a send that loses keeps its
    value, and a receive that loses takes nothing. Among the arms that can
    go on, each is as likely as another, so no ready channel starves. An
    arm's wait takes no `!` and no `timeout_ms:`: bind the result and
    write `r!` in the body, and add a sleep arm for a deadline. A select
    takes at most 32 arms. It is a stop point: a task asked to stop while
    it waits in one stops there and takes nothing; a value an arm has
    taken runs that arm, and the task stops at its next wait. Each arm's
    body starts from the state before the select, as an `if`'s branches
    do, so a task handle waited in one arm must be waited (or cancelled)
    in the others too; in a loop, leave it with `break` in the arm that
    waits for the task (`while true:` with `r <= h:` then `break`), since
    a flag the loop tests does not tell the checker that the loop ends.
    An arm cannot wait on an optional call (`ch?.receive()`): narrow the
    value first.
11. `t = clock.tickerMs(n)` makes a `Ticker` whose ticks are due each `n`
    ms (1 to 2147483647) from now. `n <= t.next()` waits for the next tick
    and gives the ticks due since the one taken last (at most
    1,000,000,000): 1 when the program keeps up, more after a late
    `next`. The ticks stay on the grid of the ticker's start, so work
    between them does not add up: a ticker does not drift.
12. `s = Semaphore(permits: n)` (1 to 1,000,000) lets `n` holders in at
    once. `await s.acquire()` waits for a permit, `r <= s.acquire(timeout_ms:
    t)` gives `null`, or `TimedOutError()` when none comes within `t` ms (it
    needs `clock`), and `s.tryAcquire()` takes one if one is free and
    gives `true`, else `false`, without waiting. The acquires that wait
    get permits in the order they came: a release hands its permit to the
    one that has waited longest, so none starves. A permit belongs to the
    function call that took it, and goes back by itself when that call
    returns, however it returns: a `return`, `!`, the end of its body, or
    a stop (`h.cancel()`, `within`, a sibling's `!`). Taken in the body of
    a `while` or `for` loop (a `select` arm included), it goes back when
    that pass of the loop ends, by its end, `continue` or `break`; taken
    before the loop or in its condition, it is the call's. So a helper
    that leaves early keeps no permit, however long its task runs.
    `s.release()` gives one back sooner: the newest of `s`'s that this
    call holds, giving `true`, or `false` when it holds none (after a
    timed acquire that timed out, or a second release). A release with
    no take of `s` before it in the function, in a scope still open, is a
    compile error, and so is a take or a release in a closure or a
    generator: no call gives back another's permit, so each task takes
    its own (bound a dispatcher's handlers with `parallelMap(f, limit:
    n)`). Only one arm of a `select`, or one branch of an `if` or a
    `|>`, runs at a time, so a take in one does not count for a release
    in another: that is a compile error too. So is a loop pass that
    takes a permit and starts a task that a `tasks.all:` or
    `tasks.settle:` block around the loop waits for (it runs on after the
    pass gives the permit back), and a take in a function that
    returns a task or in a service's field. A Ticker and a Semaphore are
    handles: a copy is the same ticker or semaphore. Neither is in a
    freestanding build.
13. `ys = xs.parallelMap(f, limit: n)` calls `f` on each element with at
    most `n` calls at once (`n` an `int` proven in 1 to 1,000,000), and
    `f` may wait, as a `map` closure may: `n` tasks take the elements in
    turn, and the results keep the list's order. It needs `task`. A stop
    of the caller stops the calls running and starts no more, and the
    caller stops after them. Plain `xs.parallelMap(f)` splits the list
    into up to 16 runs of neighbouring elements, one task each, on the
    cores the process may use (item 14), and its `f` may not wait. On
    node it starts no task: it calls `f` on each element in order, in the
    caller.

```lsc
// run: lsc run --dev main.lsc
fn slow[clock](ms: int in 0..100000) -> int:
  await clock.sleepMs(ms)
  ms

fn fails[clock](ms: int in 0..100000) -> int | IoError:
  await clock.sleepMs(ms)
  OtherIoError(message: "boom")

fn both[clock, task]() -> null | IoError:
  tasks.all:
    task slow(20000)
    task fails(5)!
  null

fn main[clock, task, log]():
  h = task slow(20000)
  r <= h.cancel()
  print(r)
  late <= within(ms: 50, slow(20000))
  print(late)
  quick <= within(ms: 5000, slow(1))
  print(quick)
  failed <= both()
  if failed is IoError: print(failed.message)
```

```output
CancelledError(message: "cancelled")
TimedOutError(message: "timed out", path: null)
1
boom
```

A trigger source as a supervisor runs one: it polls each `interval` ms,
backs off after an error, wakes early on a message, and stops when it is
cancelled, all in one `select`; `parallelMap(f, limit: 2)` keeps two
calls of `fetch` in flight at most, and a Semaphore bounds the calls of
`report` across tasks.

```lsc
// run: lsc run --dev main.lsc
fn poll(n: int) -> int | IoError:
  if n == 2: return OtherIoError(message: "busy")
  n

fn source[clock](wake: Channel<str>, polls: Channel<int>, interval: int in 1..1000):
  let delay: int in 1..1000 = interval
  let n = 0
  while n < 4:
    select:
      w <= wake.receive():
        print(f'woken by ${w ?: "a close"}')
      await clock.sleepMs(delay):
        pass
    r = poll(n)
    if r is IoError:
      now delay = (delay * 2).clamp(1, 1000)
    else:
      now delay = interval
      _ <= polls.send(r)
    now n = n + 1

fn fetch[clock](id: int in 0..9) -> int in 0..9:
  await clock.sleepMs(5)
  id

fn report[clock](id: int in 0..9, permits: Semaphore) -> int in 0..9:
  await permits.acquire()
  await clock.sleepMs(5)
  // A `return`, a `!` or a stop here would give the permit back too.
  permits.release()
  id

fn main[clock, task, log]():
  wake = Channel<str>(capacity: 1)
  polls = Channel<int>(capacity: 4)
  h = task source(wake, polls, 20)
  _ <= wake.send("a message")
  await h
  let got = 0
  while got < 3:
    p <= polls.receive()
    print(p ?: -1)
    now got = got + 1
  // `else:` runs when nothing is ready.
  select:
    p <= polls.receive():
      print("more")
    else:
      print("nothing more")
  t = clock.tickerMs(10)
  ticks <= t.next()
  print(ticks >= 1)
  ids: List<int in 0..9> = [1, 2, 3]
  fetched = ids.parallelMap(id => fetch(id).await, limit: 2)
  print(fetched)
  permits = Semaphore(permits: 2)
  [a, b, c] <= [task report(1, permits), task report(2, permits), task report(3, permits)]
  print(a + b + c)
```

```output
woken by a message
0
1
3
nothing more
true
[1, 2, 3]
6
```

14. A native program runs its tasks on CPU worker threads, plus up to four
    I/O threads. Each thread starts when work first needs it: the first
    worker for `main`, another when a task is ready and no worker is idle,
    and an I/O thread when a blocking call finds none free, the first of
    them also just before the second worker. A program that
    spawns no task runs on one worker. The most workers:
    1. By default, one worker for each CPU that the process may run on
       (`taskset`, a cpuset).
    2. On Linux, a cgroup v2 CPU quota caps the count. The cap is
       ceil(quota / period) of the tightest `cpu.max` of the process's
       cgroup and its ancestors. The cap is never below 2, unless there
       are fewer CPUs. cgroup v1 sets no cap.
       1. The cgroup2 mount comes from `/proc/self/mountinfo`, as Go finds
          it. In a container with its own cgroup namespace, the walk starts
          at the container's cgroup and stops at the container's mount.
       2. With no cgroup2 mount that holds the process's cgroup, there is
          no cap.
    3. `LSC_RESERVED_JOBS=<n>` (until the release that drops the host
       fallbacks, `PICK_JOBS` where it is unset), a host reservation's
       jobs, from 1 to 8192,
       caps the count too; another value is no cap. And the count is at
       most 64, whatever the CPUs. Neither cap goes below 2, unless there
       are fewer CPUs.
    4. `LSC_CPU_WORKERS=<n>`, from 1 to 8192, sets the count. An invalid
       value writes one line on stderr, with at most 64 bytes of the
       value, and the default holds. It overrides the caps above.
    5. `LSC_CPU_WORKERS_LOG=1` writes one line on stderr at start, such as
       `lsc: cpu workers=16 affinity=64 quota=1600000 period=100000
       cgroup=/sys/fs/cgroup/ci.slice override=none pick_jobs=none
       ceiling=64`.
       `LSC_SCHEDULER_LOG=1` writes one line on stderr as the scheduler
       stops: how often its supervisor thread woke, as
       `lsc: supervisor wakes=183` (tests/supervisor_wakes.rs).
       `LSC_MIGRATE_CHAOS=1`, for tests, sends every ready task to the
       shared queue, so started tasks change workers as often as the
       scheduler can make them; with `LSC_SCHEDULER_LOG=1` two more lines
       follow: `lsc: task migrations=<n>`, the times a task ran on another
       worker than its last, and `lsc: chaos shares=<s> locals=<l>`, the
       started tasks the switch sent to the shared queue and the local
       wakes among them. Migrations need another worker free to run the
       task, so a host with one free CPU makes none; the sends don't depend
       on that (tests/migrate_chaos.rs).
       `LSC_STACK_CACHE_LOG=1`, with OS-backed task stacks (the default),
       writes one line on stderr once the workers stopped, the task-stack
       cache's accounting:
       `lsc: stack cache cached=<bytes> shared=<bytes> reserved=<bytes>
       holds=<n> shared-keeps=<n> refused=<n> idle-drops=<n>
       exit-drops=<n> outside=<n> reserved-peak=<bytes> entries=<n>`
       (tests/stack_cache.rs). `entries` is the 4 KiB pages the stack page
       table marks: those of live stack mappings and, unless
       `LSC_STACK_KEEP_PAGES=off`, of kept ones. `LSC_STACK_CACHE_KIB=<n>`,
       a whole number from 64 to 16384, lowers the cache's 16 MiB cap to n
       KiB, rounded down to a multiple of 64; any other value leaves 16
       MiB. It is for tests, which reach the cap with a few tasks.
       `LSC_STACK_KEEP_PAGES=off` makes a kept task stack clear its
       page-table entries as it is kept and write them again as it is
       taken, as before; it is the kill switch for that change.
       `LSC_SHARE_STARTED=0` turns off the tick's hand-off of tasks that
       wait behind a busy worker (docs/m14-runtime.md); a child confined
       without `env` does not keep it.
       `LSC_WAKE_JOINS_WAKER=0` turns off the move of a task woken by a
       channel receive, a join or a watch onto its waker's worker while its
       own worker sleeps (docs/m14-runtime.md); a child confined without
       `env` does not keep it.
       On arm64 Linux, a scheduled program's atomic operations (reference
       counts, locks, channel and scheduler state) use LSE's
       one-instruction forms (`casal`, `ldaddal`, `swpal`) where the CPU
       has them (HWCAP_ATOMICS), and the `ldaxr`/`stlxr` pair where it
       doesn't, chosen once at start; a program that isn't scheduled keeps
       the pair. `LSC_LSE_ATOMICS=0` keeps the pair on any CPU. On a CPU
       with LSE, a value other than 0 or 1 writes one line on stderr and
       LSE's forms are kept; on one without, the variable is not read.
       macOS always uses LSE's forms, and x86_64 has no such choice.
    5. A task in a loop that never waits gives way to a task that waits
       for its worker after 10 to 20 ms, and goes to the back of that
       worker's queue (hosted preemption).
       Each loop of the program checks at its head on every pass: a
       `while`, a `for` over a list, bytes or a range, a generator's loop
       and a walk over a map (compiler/lsc/lower_tasks.lsc, `safePoint`).
       A small loop that makes no call runs two passes a trip, a counted
       one two or four, and checks once a trip (compiler/codegen/unroll.lsc,
       unroll_counted.lsc). tests/m7_tasks.rs shows a `while` and a `for`
       giving way on one worker
       (`a_loop_that_never_waits_gives_way_to_a_waiting_task_on_one_worker`,
       `a_for_loop_and_an_uncounted_while_give_way_on_one_worker`).
       Recursion with no loop does not give way, and neither does node. A
       task asked to stop still stops only at its next wait.
       While a worker sleeps or the pool may grow, the tasks that wait
       behind a task that ran a whole tick go to the shared queue
       instead, for an idle worker.
    6. `cpu.noYield:` takes the check out of the loops inside it, so
       its task keeps its worker until the block ends: for a hot loop that
       should not pay for the check, or one that must finish before other
       tasks run. It can delay the program's other tasks, so its function
       lists `cpu.noYield` (or `cpu`), and its callers need it too
       (Capabilities). Nothing inside the block may wait: `<=`, `await`,
       `.await`, a grouped wait, `select:` (with an `else:` too),
       `tasks.all:`, `tasks.settle:` and `yield` are errors there, in a
       closure made in the block too.
       A task may start in it and be waited for after it. The block is
       lexical: a function it calls keeps its own checks and its own
       waits, and so does `xs.parallelMap(f)`, which joins the tasks it
       starts inside the call. Node and lsc's native code have no checks, so there the
       block changes nothing at run time.

       ```lsc
       fn checksum[cpu.noYield](data: Bytes) -> int:
         let sum = 0
         cpu.noYield:
           for b in data:
             now sum = sum.mul(31, wrap).add(int(b), wrap)
         sum

       fn main[log, cpu]():
         log(checksum("abc".bytes()))
       ```

       ```output
       96354
       ```

15. `task(stack: n) f(x)` starts the task on an `n`-byte first stack
    segment, where a task starts on 8 KiB:
    1. `n` is an `int` that the checker proves is from 4096 (4 KiB) to
       1073741824 (1 GiB). It is read before the call's arguments.
    2. The stack still grows past `n` as frames need. The knob saves the
       growth steps of a task that is known to go deep, such as a
       recursive walk.
    3. The segment comes out of the stack budget, as every segment does:
       with `--stack 1_mib`, `task(stack: 2097152) f()` runs out of it and
       the program is killed, as a stack that grows past the budget is.
    4. In `task(stack: n) within(ms: t, f(x))`, the task that runs
       `f(x)` takes it.
    5. Node has no task stacks: there `n` is read and dropped.
    6. Without `--stack`, each start and end of a task maps and unmaps its
       first segment, so a size of many megabytes costs milliseconds per
       task: keep large sizes for long-lived tasks.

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

1. The test writes the lines after `// file: geometry/point.lsc` to that
   file, beside `main.lsc`, and runs the directory with `lsc run .`.
2. `import a/b` names the directory `a/b` beside the sources. All files in
   one directory share one namespace.
3. Another module sees `pub` names: a module of the same package, as
   `geometry/` is of `main.lsc`'s, as well as another package, a `--dep`
   or `lsc/...`; a module of the same package also sees `pub(package)`
   names (below). Use them as `geometry.dot`, or import them by name:
   `import geometry.{area}`. A use of a module's item that is not `pub`
   from another module of the same package is an error, `` `dot` in
   module `geometry` is not `pub`: another module can use only its `pub`
   items ``, whose help names `pub(package)` and `pub`, and `lsc fix`: its
   `pub-between-modules` rule writes `pub(package)` before the item's declaration
   (`pub` where a `pub` item names it in what it exports), and its
   `package-only` rule (`lsc fix --rule package-only`, never a plain fix, and an ordinary fix only: a mode that makes
   one rewrite, `--saturate` or `--errors-only` with it is refused) narrows a `pub` item that only the modules of its
   package use to `pub(package)` where the repo's `lightscript.package-uses`
   shows no other package names it. Another package's item
   that is not `pub` is the error `` … another package can use only its
   `pub` items ``, which `lsc fix` does not repair.
   The files of one module see all of its items. A struct's fields and
   methods and a type's cases follow the type.
   `pub(package)` before any declaration `pub` takes (`pub(package) fn`,
   `pub(package) struct`, `pub(package) const`) shares the item with the
   other modules of its own package and with no other package: `pub` is
   visible to every module, `pub(package)` to the modules of its package,
   and an item with no mark to its own module. Another package's use of a
   `pub(package)` item is the "another package can use only its `pub`
   items" error, whose help says the item is `pub(package)`. A `pub` item
   whose signature, fields or aliased type name a `pub(package)` type is an
   error at its declaration, since another package would hold a value of a
   type it cannot name: make the type `pub`, or the item `pub(package)`.
4. Run a program of several files with `lsc run dir/`.
5. A local may not take the name of an import of its file: beside
   `import lsc/path`, a parameter `path` is an error. Rename the local, or
   import the module under another name: `import lsc/path as paths`. An
   import may not take a capability's name either: `import lsc/log as
   logger`.
6. The sources a command names are the root module. A file that the
   program's imports already reach is its module's, not the root's, so
   `lsc check main.lsc geometry/*.lsc` checks the same program as
   `lsc check main.lsc`. A file named twice is an error. The program's
   root folder, where imports resolve and its `deps.lsc` is read, holds
   the named files that are left: `lsc check tests/test_view.lsc
   view/*.lsc`, where `tests/deps.lsc` makes `view/`'s package the
   dependency the test imports, checks the test from `tests/`, as `lsc
   check tests/test_view.lsc` does, and an error in any of the files, or
   in `tests/deps.lsc`, is the one that check alone gives. A named
   `deps.lsc`, as `tests/*.lsc` names it, is no source and is left out.

### Imports in a folder of files

```lsc
import geometry

fn main[log]():
  log(geometry.dot(east(), east()))
  log(width())
// file: shapes.lsc
import geometry

fn east() -> geometry.Point:
  geometry.Point(x: 1, y: 0)
// file: sizes.lsc
fn width() -> int:
  geometry = 7
  geometry
// file: geometry/point.lsc
pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

pub fn dot(a: Point, b: Point) -> int:
  a.x * b.x + a.y * b.y
```

```output
1
7
```

```lsc-error
fn main[log]():
  log(geometry.dot(east(), east()))
// error: not in this file: add `import geometry` at the top of this file
// fix: `import geometry` at the top of main.lsc; `lsc fix` adds it.
// file: shapes.lsc
import geometry

fn east() -> geometry.Point:
  geometry.Point(x: 1, y: 0)
// file: geometry/point.lsc
pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

pub fn dot(a: Point, b: Point) -> int:
  a.x * b.x + a.y * b.y
```

1. An import binds only in the file that writes it. A module's items, its
   `fn`s, structs and other declarations, are visible in all its files, as
   Go does it: above, `main.lsc` calls `east` from `shapes.lsc` without an
   import, and imports `geometry` itself.
2. A use of a name that only another file imports is an error that names
   that file and the line to add:
   `` `geometry` is imported in `shapes.lsc`, not in this file: add `import geometry` at the top of this file ``.
   One error lists each file and name; `lsc fix` adds the imports, at the
   top of each file, in its existing style. Where other files import the
   name from different modules, the error lists each file and its import,
   `` `geometry` is imported from different modules in `a.lsc` (`import flat/geometry`) and `shapes.lsc` (`import geometry`), not in this file: add the one this file means at its top ``,
   and `lsc fix` leaves the choice to you: it adds no import until each
   such file has the one it means.
3. Two files may each import the same module; the same import twice in
   one file is an error: `` `geometry` is already imported in this file: remove this import ``.
4. A local may take the name of another file's import, as `width` in
   `sizes.lsc` does above, but not of an import of its own file
   ("Modules", item 5).
5. Before the release after 2026-11, an import bound in every file of its
   folder (docs/upgrading/2026-11.md, "Next release").

## Names: built-in names and your own

```lsc
// run: lsc run --dev main.lsc
struct MyWatch:
  path: str

fn get(path: str) -> int:
  path.length()

fn label(uuid: str) -> str:
  "id " + uuid

fn main():
  w = MyWatch(path: "/tmp")
  xs = ["a", "b"]
  print(xs.get(0) ?: "none")
  print(get("x"))
  hash = 7
  print(label(w.path))
  print(hash)
```

```output
a
1
id /tmp
7
```

```lsc-error
service Watch:
  let path = "/tmp"

  fn where() -> str:
    path

fn main[task]():
  w = Watch()
  p <= w.where()
  print(p)
// error: `Watch` is a built-in name, so your `service Watch` cannot take it: rename yours
// fix: `lsc fix` renames it to `MyWatch`, and `Watch()` to `MyWatch()`.
```

1. The language defines names that every program uses without declaring
   them: its types, errors, interfaces and aliases, its free functions
   and its namespaces. A program's own top-level item may not take one:
   a struct, error struct, interface, type alias, function or service of
   a built-in's name, in any module, is an error that names the
   built-in, as `struct Watch` beside the built-in `Watch` that
   `fs.watch` gives. The built-in always means the same thing wherever a
   program writes it.
   Some built-in names are common domain words: `Order`, `Channel`,
   `Key`, `Set`, `Task`, `Text`, `Process`, `Port`, `Money`, `within`.
   Pick another name (`Purchase`, `Via`), or let `lsc fix` rename yours.
2. The built-in names (`lsc doc names` lists them; a test holds this
   list to the compiler's,
   `modules::builtin_names`): `AddressInUseError`, `bool`, `Budget`,
   `BufferTooLong`, `Bytes`, `callerLocation`, `Camera`, `CameraBudget`,
   `CameraError`, `CameraFormat`, `CameraFrame`, `CameraInfo`,
   `CancelledError`, `Channel`, `ChannelClosed`, `Cleanup`,
   `ClosedError`, `CrossDeviceError`, `crypto`, `debugText`, `DirEntry`,
   `DirHandle`, `DiskSpace`, `ed25519`, `Ed25519Error`, `Ed25519Key`, `End`, `Equal`,
   `ExistsError`, `FileHandle`, `FileInfo`, `FileLock`, `float32`,
   `float64`, `FsAclEntry`, `GpuBudget`, `GpuBuffer`, `GpuError`, `GpuFault`,
   `GpuFaultKind`, `hash`, `Hasher`, `hkdf`, `hmac`, `HostLimits`,
   `HostMemory`, `HostNotFoundError`, `int`, `int128`, `int16`, `int32`, `int64`,
   `int8`, `InvalidDataError`, `InvalidError`, `IoError`, `IsDirError`,
   `IsLinkError`, `Iterator`, `Key`, `List`, `Listener`, `LoadAverages`, `Map`, `math`,
   `Money`, `never`, `None`, `NotDirError`, `NotEmptyError`,
   `NotFinite`, `NotFoundError`, `null`, `Order`, `Ordering`,
   `OtherIoError`, `OutOfMemory`, `OutOfRange`, `ParseError`,
   `PermissionError`, `Port`, `print`, `Process`, `ProcessIds`, `ProcessOutput`, `ProcFile`, `ProcInfo`,
   `Reader`, `RefusedError`, `ResidentMemory`, `Rng`, `SandboxError`,
   `ScalarOutOfRange`, `Secret`, `Semaphore`, `Seq`, `Set`, `str`, `Stream`, `StreamPeer`, `str`, `Task`,
   `Text`, `Ticker`, `TimedOutError`, `TooLargeError`, `TreeError`,
   `uint128`, `uint16`, `uint32`, `uint64`, `uint8`, `UncertainError`,
   `unit`, `UnreachableError`, `UnsupportedError`, `Utf8Error`, `uuid`, `Watch`,
   `WatchEvent`, `within`, `WritePastEnd` and `Writer`. The keywords are
   reserved too, with their own errors. The capabilities (`fs`, `log`,
   `clock`, `random`, `task`, `proc`, `net`, `listen`, `args`, `env`,
   `stdio`, `signals`, `mem`, `gpu`, `camera`, `arch`, `keychain`, `dom`,
   `storage`) are not: a program's own function, struct or service may
   take one, as `fn fs()` ("Keywords and reserved names", item 5), and a
   local or parameter of that name hides the capability, apart from the
   `fs` calls that "Files: the `fs` capability", item 12, lists.
3. `lsc fix` renames a program's item that takes a built-in name, and
   every use of it, in every module: `Watch` becomes `MyWatch`, and a
   name that starts in lower case gets `my` and a capital, so `within`
   becomes `myWithin` and `uuid` `myUuid`. Where the item's own module
   already writes that name, it adds the first number from 2 that is free
   there (`MyWatch2`). Only that module's text decides the name, so a fix
   of a program that uses the item and a fix of the item's own package
   pick the same one. The new name of a function is never a method of
   its first parameter's type, which `x.f()` would then call:
   `fn within(p: q.P)` becomes `myWithin2` where `q.P` has a method
   `myWithin`. A module that imports the item by name
   (`import m.{Watch}`) and already writes its new name is an error that
   changes no file: rename that module's own item, or write `m.Watch`
   there, then run `lsc fix` again.
   It prints each rename with its count of uses, as
   ``main.lsc:1:1: lsc fix renamed your `service Watch` to `MyWatch`, with its 1 use: `Watch` is a built-in name``. The
   uses are the item's name where it means the item: in its module, in
   each module that imports it by name (`import m.{Watch}`), and as
   `m.Watch`, and a method call of a renamed function. A method call in
   the root module that never reached the root module's function, as
   `s.hash()` beside `fn hash(s: str)`, where every supported `lsc`
   called `str`'s `hash` ("Methods and your own functions", item 2),
   is left as it is. It writes a declared local dependency's files too
   (`--dep`, or the root's `deps.lsc`) unless `--root-only` is given; for
   an item of a package the manifest names it renames the uses in your
   files and says it would rename the item, so run `lsc fix` on that
   package too ("Commands", item 9). A use of a module's item by the
   built-in name it was renamed from, as `util.Watch` once util's own
   `lsc fix` renamed it `MyWatch`, or as `json.Writer()` for lsc/json's
   `jsonWriter()` and `path.within` for lsc/path's `isWithin`, which this
   release renamed, is an error whose help names the new name, and
   `lsc fix` writes the new name there:
   ``main.lsc:7:20: lsc fix wrote `Writer` as `jsonWriter`, its module's new name for it, at 1 use in this file: `Writer` is a built-in name``.
   So a project's programs and their dependencies may be fixed in any
   order, but one: where the dependency already had a `MyWatch` of its
   own and its fix ran first, `util.Watch` could mean `MyWatch` or
   `MyWatch2`, so the error names both and you write the one you mean.
   A renamed type prints under its new name: `debugText` of a value of
   a renamed `TimedOutError`, and the line an uncaught error of it prints,
   say `MyTimedOutError(...)`.
   So too for a folder that several programs join into their own module,
   as `lsc check lib tests/a.lsc`: once one program's `lsc fix` renamed
   the folder's `TimedOutError` to `MyTimedOutError` in the files it fixed, another
   program's bare `TimedOutError`, which meant the folder's before, may mean
   either, and where both check, as `debugText(30)` beside a renamed
   `fn debugText(ms: int)`, or `x is TimedOutError` through a type parameter,
   the program would do something else without a word. lsc keeps no
   record of a rename, so in a module of several files, a bare built-in
   name in another file than a module's item of a name `lsc fix` gives
   an item renamed from it (`MyTimedOutError`, or `MyTimedOutError2`) is an error,
   whether or not a fix named the item:
   ``tests/a.lsc:3:11: error: `TimedOutError` is a built-in name, and this module's `MyTimedOutError` in lib/run.lsc may be your item that `lsc fix` renamed from it: this file may mean either, so write `MyTimedOutError` where it means that item``.
   Where two items may each be the one, it names both. In the item's own
   file, `lsc fix` renamed every use with it, so a bare `TimedOutError`
   there, written since, is the built-in. Where another file means the
   built-in, rename the item. `lsc fix` of that program writes such a
   name as the item's only where the program fails to check with the
   built-in's meaning and checks with the item's, as `r is TimedOutError`
   where `r` is `int | MyTimedOutError`, weighing each name, and each
   function's uses of it, alone; elsewhere, as `debugText(30)` beside a
   `fn myDebugText(ms: int)`, it cannot tell which the file means, and it
   ends with the error, having written nothing. In the item's own file,
   a type test of the built-in that the value never passes where it may
   be the item, as `r is TimedOutError` where `r` is
   `int | MyTimedOutError`, is the never-true test's error, whose help names
   `MyTimedOutError`: every type test that can never be true is an error
   ("Optional values, unions and errors", item 6).
   An import that binds a built-in name, `import lsc/json as uuid` or
   `import util/hash`, is an error, and `lsc fix` renames it as it does
   an item: `as myUuid`, and `import util/hash as myHash`, with every use
   of the name in its module (`myUuid.quote(s)`).
   A `pub fn within` of a library built for node (`lsc build --target
   node` of a package) is exported to JavaScript by its name, so once
   `lsc fix` renames it, JavaScript that imports `within` must import
   `myWithin`.
4. A local, a parameter, a closure's parameter and a loop's binding may
   take a built-in's name: inside its scope the name means it, as `hash`
   and `uuid` do in the example. Outside, the name means the built-in
   again. Two closed lists keep RC2's rule: a local may not be named
   `print` or `debugText`, and a type parameter may not take the name of a
   built-in type that RC2 had (`fn first<TimedOutError>(...)`).
5. A method of a program's own struct, interface or service may take a
   built-in's name, as `fn hash(self) -> int` in a struct's methods or a
   service's `fn print()`: a method is reached through its value, never
   by its bare name.

### Methods and your own functions

```lsc-error
fn join(xs: List<str>, sep: str) -> str:
  "mine"

fn main():
  words = ["a", "b"]
  print(words.join(","))
// error: `words.join(...)` is `List<str>`'s built-in method `join`, not your function `join`, which takes this receiver too
// fix: call yours as `join(words, ",")`, which lsc-89a37e35's `lsc migrate` wrote in code written for an earlier lsc; or rename yours to call the built-in `join`.
```

1. A built-in method always wins: `x.m(args)`, where `x`'s type has a
   built-in method `m`, calls that method. `x.f(args)` calls your own
   function `f`, with `x` as its first argument, only where `x`'s type
   has no method `f`.
2. Where your own function `m` takes `x` as its first argument too, the
   call may once have called it, so lsc does not switch it to the
   built-in method without a word: the call is an error that names both.
   To call yours, write the plain call `m(x, args)`; to call the
   built-in method, rename yours. In code written for an earlier `lsc`
   that called yours, lsc-89a37e35's `lsc migrate` wrote the plain call (Commands,
   items 10.1 and 10.8), except beside str's `compact` (str, item
   10), a Map's and a List's `reserve` ("Maps", "Lists"), a Bytes' `wipe`, a Stream's `peer` and `closeWrite`, a DirHandle's `listRaw`, a FileLock's `readText` and `writeText`, a Process's `killTree` and `waitTree`, a Listener's `port`, a FileHandle's `info`, `flock` and `unflock`, a linked call (`m::f`) of a DirHandle's methods, a Process's `resizePty` and its
   `groupSize` ("Handles"), a Stream's `peerAddress` ("Handles"), an integer's
   `codePointText` ("Strings", item 8) and the range methods
   `a.until(b)`, `a.through(b)`, `n.times(...)` and `xs.indices()`, which lsc's last Rust
   release, whose migration this is, does not have: beside `compact`,
   `reserve`, `wipe`, `peer`, `closeWrite`, `listRaw`, `readText`, `writeText`, `killTree`, `waitTree`, `port`, `info`, `flock`, `unflock` and those linked calls the help says `` `lsc migrate` does not rewrite it``,
   and beside the others `lsc fix` writes it (below). Elsewhere `lsc fix`
   does not: on code written today the plain call would be a guess.
   Beside `groupSize`, `resizePty`, `peerAddress`, `codePointText` or a range method,
   all new in this release, every call written until now reached yours:
   `lsc fix` writes the plain call, as `indices(xs)` for `xs.indices()`
   (`own-group-size`, `own-resize-pty`, `own-peer-address`, `own-code-point-text`,
   `own-range-methods`), and the help says `` `lsc fix` writes it so``. Neither writes it where no earlier `lsc` called yours: in the
   root module, beside a method that every
   supported `lsc` refused there ("is both a method of ... and a
   function in scope; rename the function"), as `s.length()`,
   `xs.push(x)`, `m.has(k)` or `n.abs()`. Such a call's help says
   ``which no earlier lsc called here``. A changing call, as
   `now b.setBytes(0, s)` beside your `fn setBytes(mut b: Bytes, ...)`,
   becomes `setBytes(mut b, 0, s)`. lsc-89a37e35's `lsc migrate` left two shapes for
   you: a changing call on a field, as `now buf.b.setBytes(0, s)`,
   since `mut` takes a binding and not a field (copy the field to a
   `mut` binding, call `setBytes(mut b, 0, s)`, and store it back), and
   a call through `?.`, as `x?.trim()` for an `x` that may be `null`,
   which your function does not take (write
   `if x != null: trim(x) else: null`).
3. A function that does not take `x`, as `fn get(path: str)` beside
   `xs.get(0)` in the example above, leaves the call to the built-in
   method, with no error.
4. The methods that every supported `lsc` called beside such a function,
   with no error, keep their calls, also with no error: `str`'s `bytes`
   and `to`; `Bytes`'s `get`, `slice`, `text`, `u32Be` and `u64Be`;
   `List`'s `map`, `parallelMap` and `sortBy`; `read`, `write` and
   `close` of a `Stream`; `wait`, `kill` and `close` of a `Process`;
   `accept` and `close` of a `Listener`; `next` and `close` of a `Watch`
   and of a `Camera`; `close` of a `FileLock`; `readAt`, `writeAt`,
   `sync`, `truncate`, `size`, `linked`, `lock`, `unlock` and `close` of
   a `FileHandle`; `send`, `receive` and `close` of a `Channel`; `next`
   and `collect` of a `Seq`, `next` of an `Iterator`; `publicKey` and
   `sign` of an `Ed25519Key`; `download` and `upload` of a `GpuBuffer`;
   `add` of a `Hasher`; a derived `compare`, `equals` and `hash`; and an
   interface's method on a type parameter bounded by it. That holds in
   the root module; in another module such a call named the module's own
   function, so it is an error there as any other (but an `Ed25519Key`'s,
   which never did).
5. The methods of your own struct, and the functions of the module that
   declares the receiver's type, are not built-in methods: beside a
   function in scope that takes the receiver too, `p.area()` stays an
   error that asks you to rename one.

## Capabilities

```lsc
fn save[fs.write](dir: str, text: str) -> null | IoError:
  await fs.writeText(dir + "/note.txt", text)!
  null

fn main[fs, log, clock, random, env, args]() -> null | IoError:
  made <= fs.makeTempDir("ref-")
  root = made!
  r <= save[fs.under(root)](root, "hello")
  r!
  text <= fs.readTextStrict(root + "/note.txt")
  log(text!)
  names <= fs.list(root)
  for name in names!: log(name)
  info <= fs.info(root + "/note.txt")
  log(info!.size)
  drawn <= random.int(5, 5)!
  log(drawn)
  log(clock.nowMs() > 0)
  log(env.get("LSC_NO_SUCH_VAR")! ?: "unset")
  log(args.list().length())
  a <= fs.remove(root + "/note.txt")
  a!
  b <= fs.removeDir(root)
  b!
  null
```

```output
hello
note.txt
5
5
true
unset
0
```

1. A function lists the capabilities it uses: `fn save[fs.write](...)`.
   Its caller must hold them. `main` gets them from the OS, whole, unless
   whoever builds or runs the program grants less, native only: `lsc run
   --grant fs.read.under=./data --grant log prog.lsc` gives `main` `fs.read.under("./data")` and `log`, as a
   call's list would. With grants, each capability `main` lists must be
   granted, whole or narrowed, never wider (docs/m5-capabilities.md, item
   6), but an optional one (`fs?`, item 7) that no grant gives is absent;
   `--grant none` grants nothing, alone. `lsc check`
   warns of one that is listed and never used, and of one that a call's
   list passes and the callee does not need; `lsc fix` removes both
   (docs/m5-capabilities.md, "Unused capabilities"). Where a function
   calls one that needs a capability it does not hold, `lsc fix` lists it
   in that function's declaration and in each caller's in turn, `main`'s
   included, with a note for `main` ("lsc", item 9.15).
2. The names are `fs`, `fs.read`, `fs.write`, `log`, `log.stdout`,
   `log.stderr`, `clock`, `random`, `task`, `proc`, `proc.read`, `proc.inspect`, `proc.signal`, `net`, `listen`,
   `args`, `env`, `env.host`, `stdio`, `stdio.output`, `stdio.error`, `signals`, `mem`, `gpu`, `camera`, `keychain`,
   `cpu`, `cpu.noYield`, `dom` and `storage`. `fs` holds `fs.read` and `fs.write`;
   `proc` holds `proc.read`, which reads the process table ("Processes", item 9),
   and `proc.inspect`, which reads another process's arguments, working
   folder and open files (the same section, item 12), and neither holds
   the other; `proc` holds `proc.signal` too, which signals a process
   held by `proc.attach` (the same section, item 13), and neither
   `proc.read` nor `proc.inspect` holds it;
   `env` holds `env.host`, the host's facts ("Host facts", item 8);
   `log` holds `log.stdout` and `log.stderr`; `stdio` holds
   `stdio.output` and `stdio.error`, each one stream's writes: the
   stream only as the receiver of `write`, `writer()` or `writeSecret`,
   as in `stdio.output.write(b)`. Binding it, passing it or reading it,
   like `stdio.input`, prompts and `readSecret`, needs `stdio` whole; `dom` holds `dom.tree`,
   `dom.links`, `dom.title`, `dom.keys`, `dom.status`, `dom.notify` and
   `dom.html`; `storage` holds `storage.local` and `storage.session`;
   `cpu` holds `cpu.noYield`, which `cpu.noYield:` needs ("Tasks, channels and services", item
   14.6). `cpu` has no operations and no value at run time, and a local
   may still be named `cpu`.
3. A caller may pass less: `save[fs.under(root)](...)`. The narrowings are
   `fs.under(p)`, `fs.read.under(p)`, `fs.write.under(p)`,
   `proc.only(path)`, `proc.read.user(name)`, `proc.inspect.user(name)`, `proc.signal.user(name)`, `net.only(host, port)` (a `Port`, "Ports" below), `net.onlyPath(p)`,
   `listen.onlyPath(p)`, `mem.split(n)`, `gpu.budget(...)`,
   `camera.only(ids)`, `camera.budget(...)`, a page's `net.page()` and `storage.under(name)`.
   A call's list may also give `env.with(["NAME=value", ...])`, which is
   no narrowing: it passes a whole `env` that sees the snapshot with
   those entries changed, for code under test ("Changed entries:
   `env.with`" below). `log.into(out, err)` passes a `log` whose writes
   go to two `Channel<str>` instead of the descriptors (the
   `log.into` row below).
4. Write each call marked "waits" as `x <= op(...)` or `await op(...)`.

| Operation | Needs | Returns |
| --- | --- | --- |
| `fs.*` | fs.read or fs.write | files and directories: `lsc doc fs` |
| `log(x)` | log.stdout | the same as `log.info(x)`: a statement with no value and no wait; where the program's own `log` (a function, a local, a parameter or a service) is in scope, `log(x)` calls that instead, and `log.info(x)` still names the capability |
| `log.info(x)` | log.stdout | `log.out(x)`'s line, always plain: a statement with no value and no wait, whose failed write makes the exit status nonzero; `_ <= log.info(x)` has nothing to wait for |
| `log.warn(x)`, `log.error(x)` | log.stderr | `log.err(x)`'s line, always plain, as `log.info` |
| `log.out(x)`, `log.outBytes(b)` | log.stdout | `null \| IoError`, waits: the write's error, such as a broken pipe (EPIPE) or a full disk (ENOSPC); `_ <= log.out(x)` drops it on purpose |
| `log.err(x)`, `log.errBytes(b)` | log.stderr | `null \| IoError`, waits, as `log.out` |
| `log.debug(x)` | log.stderr | written plain, a statement as `log.info` is; written with its wait, `null \| IoError`, as `log.out`; any value that holds data, as `print` shows it, on stderr, in a prod build too |
| `log.outSecret(s)` | log.stdout | `null \| IoError`, waits, as `log.out`: a `Secret<str>`'s value and a line feed on stdout, on purpose ("Secrets", item 6) |
| `f[log.into(out, err)](...)` | log, whole | in a call's capability list, with `out` and `err` each a `Channel<str>`: each `log.out(x)`, `log.info(x)` and `log.outBytes(b)` of `f`, and of what `f` passes `log` to, its tasks included, sends its line (without the line feed) to `out`, and each `log.err`, `log.warn`, `log.error`, `log.errBytes` and `log.debug` to `err`, through `trySend`, so a write never waits and nothing reaches the descriptors; a full channel, a closed one, bytes that are not UTF-8 and a secret's write (`log.outSecret`, never captured) each give a waited write's `IoError` (`log.into: channel full`, `channel closed`, `bytes are not UTF-8`, `a secret's write is not captured`) and send nothing; a plain level's or `log.debug`'s line is lost, the call goes on, and after `main` an otherwise-zero exit status is 1, with one note on standard error that counts the lost lines by cause ("Program shape", item 6); an inner `log.into` wins for its own callee; lsc/testing's `logCapture()` reads the lines back; native and node, except that on node a service method holding `log` in a program that makes a `log.into` is not yet supported (the same gap `fs` has) |
| `clock.nowMs()` | clock | `int in 0..9223372036854`, milliseconds since 1970, so `clock.nowMs() - started` needs no overflow check; `lsc/time`'s `formatMs` writes it as RFC 3339 text; no error member: the read is a system call that answers 0 if it fails, which a supported OS does not do in practice; for the monotonic clock's reads and what a failed one does to waits, see `clock.monoNs()` and item 3 of the notes below this table |
| `clock.monoNs()` | clock | `int`, a monotonic clock in ns; no error member, as `clock.nowMs()` |
| `clock.monoMs()` | clock | `int`, the same clock in whole ms: for an elapsed time or a deadline in the ms that `sleepMs` and `timeout_ms:` take (`lsc doc time`); no error member, as `clock.nowMs()` |
| `clock.sleepMs(ms)` | clock | `null`, waits; no error member: the runtime's own timer wakes the task, so only a cancel ends it early, as it ends any wait, or a monotonic clock that cannot be read, when it ends at once and the process writes `lsc: the monotonic clock could not be read: clock.sleepMs ended early` on stderr, once in the process, at the first such sleep, a `select`'s `await clock.sleepMs(n)` arm that the select takes included, from a thread of its own, so a full stderr holds neither the sleep nor the program's end; the line is lost when the program ends before that thread writes it, or stderr stays full (native) |
| `random.int(lo, hi)` | random | `int \| IoError`, waits: an `int` from `lo` to `hi`, or the failed draw's error; the checker proves `lo <= hi` ("Random numbers and secrets") |
| `random.bytes(n)` | random | `Bytes \| IoError`, waits; `n` in 0..65536 |
| `random.token(bytes: n)`, `random.hex(bytes: n)` | random | `str \| IoError`, waits: `n` random bytes in base64url or hex |
| `proc.start(path, args: [...], ...)` | proc | `Process \| IoError`, waits; its labels: `lsc doc processes` |
| `proc.output(path, args: [...], timeout_ms: t, ...)` | proc | `ProcessOutput \| IoError`, waits; fields `status`, `stdout`, `stderr` |
| `failed <= proc.exec(path, args: [...])` | proc | `IoError`, only when the exec fails: on success this program is gone and `path` runs in its place, with its pid and descriptors 0 to 2 ("Processes", item 11); takes `env:`, `inherit:` and `unset:` as `proc.start` does, `default_signals:`, and `secret:` with `secret_fd:` (Bytes on one descriptor 3 to 9); needs `stdio` too; native only |
| `proc.selfPid()`, `proc.parentPid()`, `proc.umask(mask)` | proc | `int`; `proc.selfPid()` is this program's own process id, `proc.parentPid()` its parent's (getppid), `p.pid` a child's |
| `proc.selfIds()` | proc | `ProcessIds`, does not wait: this process's `uid`, `euid`, `gid` and `egid` (each `int in 0..4294967295`) and `groups`, a `List<int>` of its supplementary groups as getgroups(2) gives them, which may or may not hold `egid`; no error member: on a kernel with no outside seccomp filter, getuid(2) and its kin never fail, and getgroups(2) fails only when the groups change between its count and its fill, which it asks again for until the two agree, so `groups` is never short or empty for a process that has groups (only the process itself can change them, and this runtime never does); a seccomp filter from outside the program is the exception, call by call: an id whose call it refuses with error number E reads as 4294967296 minus E (4294967295 for EPERM, 4294967283 for EACCES), a refused getgroups(2) makes `groups` empty whatever the process has (a fill refused with EINVAL each time too, after 8 count-and-fill attempts, at most 16 getgroups(2) calls), and refusing only getuid(2) leaves the other ids and `groups` as they are; this runtime's own sandbox refuses none of them; a narrowed `proc` may ask, as for `proc.selfPid()`; native only; `env.userName()` is the user's name |
| `proc.alive(pid)` | proc | `bool`: whether a process has that id, by kill(2) with signal 0, which sends nothing; `lsc doc processes` |
| `proc.sessionOf(pid)` | proc | `int \| IoError`, does not wait: the id of the session process `pid` belongs to, by getsid(2); `notFound` for no such process; native only; `lsc doc processes` |
| `proc.disableCoreDumps()` | proc | `null \| IoError`, does not wait: no core of this process can be written, to a file or through a `core_pattern` pipe such as apport's (on Linux it is no longer dumpable, and its core file size limit, soft and hard, is 1 byte, which each child it starts afterwards inherits; 0 on macOS); native only; `lsc doc processes` |
| `proc.sendSignal(p, name)` | proc | `null \| IoError`, does not wait: sends `name` (a literal of `hup`, `int`, `quit`, `usr1`, `usr2`, `stop`, `cont`) to the child `p`, only while the runtime has not reaped it; `lsc doc processes` |
| `proc.grantsOf(names, best_effort: b)` | | `proc.Grants \| IoError`: the grants `proc.start(..., confine: g)` holds a child to at the OS level; `lsc doc processes`, item 1.5 |
| `proc.sandboxWarnings(grants)` | proc | `List<str>`: each rule of `grants` this system cannot hold, in `lsc run --os-sandbox`'s words |
| `proc.list()` | proc.read | `List<ProcInfo> \| IoError`, waits: every process, a snapshot of each; native only; `lsc doc processes`, item 9 |
| `proc.info(pid)` | proc.read | `ProcInfo \| IoError`, waits: process `pid`; `notFound` for no such process; native only |
| `proc.children(pid)` | proc.read | `List<ProcInfo> \| IoError`, waits: the processes whose parent is `pid`; native only |
| `proc.args(pid)` | proc.inspect | `List<str> \| IoError`, waits: process `pid`'s arguments, its program's name first; native only; `lsc doc processes`, item 12 |
| `proc.cwd(pid)` | proc.inspect | `str \| IoError`, waits: process `pid`'s working folder; native only |
| `proc.files(pid)` | proc.inspect | `List<ProcFile> \| IoError`, waits: process `pid`'s open file descriptors, each its `fd`, `kind` and `path`; native only |
| `proc.attach(pid, identity: i)` | proc.read | `proc.Handle \| IoError`, waits: holds process `pid` by its pidfd; `i` (`str \| null`) names the process meant; Linux only for now (macOS `UnsupportedError`; node a compile error); `lsc doc processes`, item 13 |
| `proc.attach(p)` | none | `proc.Handle \| IoError`, waits: holds this program's child `p`, under the reaper's lock; Linux only for now (macOS `UnsupportedError`; node a compile error) |
| `proc.sendSignal(h, name)` | proc.signal | `null \| IoError`: sends `name` (a literal of `hup`, `int`, `quit`, `term`, `kill`, `usr1`, `usr2`, `stop`, `cont`) through `h`'s pidfd; with `group: true`, to the process group `h`'s process leads; Linux only |
| `net.connect(host, port[, timeout_ms: t])` | net | `port` is a `Port` ("Ports" below); `Stream \| IoError`, waits; with `timeout_ms:`, `TimedOutError("timed out")` when no connection is made within `t` ms, the name lookup included; 0 or less gives it at once |
| `net.sendUdp(host, port, data)` | net | `port` is a `Port`, `data` the datagram's `Bytes`; `null \| IoError`, waits: one UDP datagram, sent and not answered; narrowed by `net.only(host, port)` as `net.connect` is; at most 65,507 bytes, never cut short; native only ("UDP datagrams" below) |
| `net.unix(path[, timeout_ms: t])` | net | `Stream \| IoError`, waits; with `timeout_ms:`, `TimedOutError("timed out")` when no connection is made within `t` ms: on Linux a listener whose queue is full is waited on for room, where `net.unix(path)` fails at once (EAGAIN); 0 or less gives it at once; a monotonic clock that can't be read gives `OtherIoError("the monotonic clock could not be read")`; docs/m8-processes-sockets.md, "Sockets" item 4.1 |
| `listen.tcp(port[, backlog: n])`, `listen.unix(path[, backlog: n])` | listen | `Listener \| IoError`, waits; `port` is a `Port`, on 127.0.0.1, and `Port(0)` asks the system for any free port, which `l.port()` then gives; `backlog:` is the most connections it holds that no accept has taken, 1 to 32767, and 4096 when left out (item 6) |
| `listen.inherited(name)` | listen and net, both whole | `Listener \| IoError`, waits: the listening socket that systemd's socket activation handed over under `name` (LISTEN_FDS, LISTEN_PID and LISTEN_FDNAMES); a TCP one may be bound beyond 127.0.0.1; native Linux only ("Inherited sockets" below) |
| `args.list()` | args | `List<str>`, the arguments after the program |
| `args.executable()` | args | `str \| null`: the running program's file, as the system names it, not the name it was started by; still its path once another file was renamed over it while it ran (and on Linux once it was removed), so a program that starts itself again starts what is at that path now |
| `args.executableIdentity()` | args | `FileInfo \| null`: the file the running program was loaded from, as the system holds it, not whatever file is at its path now: its `device` and `inode` stay the same after another file is renamed over the path (or, on Linux, once it is removed), so `id.device == st.device and id.inode == st.inode`, with `st` from `fs.info(path, follow: true)`, says whether the file at `path` is still the one running. `device` and `inode` name the file, not its bytes: a write into the same file leaves both equal (macOS lets `cp new prog` write in place over a running `prog`; Linux normally refuses that write with ETXTBSY). The other fields are the file's at the call, not at load: to catch a write in place, keep the identity taken at the start and compare its `changedNs` and `size` with a later call's, as file-handle.md, "Held identity", item 3, compares two `FileInfo`s of one file. A program that `proc.start(image:)` started on Linux runs from an in-memory file and has that file's identity, which no path names, while its `args.executable()` is the path its starter gave: comparing the identity with `fs.info(args.executable())` says "replaced" from the first call. `args` alone gives the program file's whole stat (owner, group, mode, size and times), with no `fs.read` grant and no narrowing. Native Linux (stat of /proc/self/exe, beneath a /proc that is a procfs) and macOS (the kernel's file of its own code's memory region); `null` where the system can't say, as on node, without /proc or where /proc is not a procfs, never a stat of the path |
| `args.script()` | args | `str \| null` |
| `env.get(name)` | env | `str \| null \| IoError`: the value, `null` where no entry has the name, or an `InvalidDataError`, "the value of NAME is not UTF-8", for a value that is not UTF-8, never U+FFFD. A name matches an entry's own bytes, so one that is not UTF-8 matches no name. `env` reads a snapshot of the environment taken when the program starts, under the `env` capability, so a native read does no I/O; on node on Linux, the first `env.getRaw` of a name that is not empty and holds no `=` or NUL, or the first `env.get` of a name the environment holds, reads /proc/self/environ once (item 5). On node off Linux, or on Linux where /proc/self/environ can't be read (as under node's permission model), a value that is not UTF-8 reads as node decoded it, U+FFFD and all, not as the error; a name that is not UTF-8 still matches no name, since node's `process.env` holds no entry for it (docs/m9-runtime.md). |
| `env.userName()` | env | `str \| null`; no error member: the account's name, not the environment's, so `env.with` does not change it |
| `env.getRaw(name)` | env | `Bytes \| null`: the value's exact bytes, where `env.get` fails on bytes that are not UTF-8; a name matches an entry's own bytes, so one that is not UTF-8 matches no name; on node off Linux, or on Linux where /proc/self/environ can't be read (as under node's permission model), the UTF-8 of node's decoded value, U+FFFD and all; a name that is not UTF-8 still matches no name (docs/m9-runtime.md) |
| `env.list()` | env | `List<str>` of `NAME=value`, from the same snapshot |
| `env.cwd()`, `env.homeDir()`, `env.configDir()` | env | `str \| IoError`; "Host facts" below |
| `env.hostname()` | env.host | `str \| IoError`; "Host facts" below |
| `env.tempDir()` | env | `str`, `$TMPDIR` or `/tmp` |
| `f[env.with(["NAME=value", ...])](...)` | env, whole | in a call's capability list: `f`'s `env.get`, `getRaw`, `list`, `homeDir()`, `configDir()` and `tempDir()`, and its children's `inherit:` and `proc.exec`'s `inherit:`, see those entries set; native only ("Changed entries: `env.with`" below) |
| `env.cpuCount()` | env.host | `int in 1..2147483647`: the CPUs this process may run on; "Host facts" below |
| `env.memory()` | env.host | `HostMemory \| IoError`, waits: the host's memory in bytes, `m.totalBytes`, `m.availableBytes`, `m.swapTotalBytes` and `m.swapUsedBytes`, and `m.pressure`, macOS's `"normal"`, `"warn"` or `"critical"` (null on Linux); native only; "Host facts" below |
| `env.load()` | env.host | `LoadAverages \| IoError`, waits: the load averages `l.oneMinute`, `l.fiveMinutes` and `l.fifteenMinutes`, each a `float64`; native only; "Host facts" below |
| `env.bootMs()` | env.host | `int \| IoError`, waits: when the host booted, in ms since 1970; native only; "Host facts" below |
| `env.limits()` | env.host | `HostLimits \| IoError`, waits: this process's cgroup v2 limits, `memoryMaxBytes`, `memoryCurrentBytes`, `cpuQuotaUs`, `cpuPeriodUs` and `pidsMax`, each an `int \| null`, where null is unknown, never unlimited; native only; "Host facts" below |
| `env.platform`, `env.machine` | none | `str` constants, with no `()`: `"darwin"` or `"linux"`, and `"arm64"` or `"x86_64"` |
| `signals.next([timeout_ms: t])` | signals | `str \| null` (`"hup"`, `"int"` or `"term"`, and `"quit"` once `signals.capture("quit")` has run), waits; with `timeout_ms:`, also `TimedOutError("timed out")` when no signal comes within `t` ms; a signal the program started with ignored, as `nohup` starts it with SIGHUP, stays ignored and gives no event (native only). While a `terminal:` child lives, SIGINT gives no event, as system(3) ignores it: the terminal's Ctrl-C is the child's alone. Once `signals.capture("int")` has run, on native Linux a SIGINT a process sends (`kill <pid>`) is still `"int"` meanwhile, so a wrapper can pass it on with `proc.sendSignal(p, "int")`, and a `kill` of the whole process group reaches the child too, so passing that one on may give the child a second SIGINT; one sent and still pending at the reap stays an event. On macOS, which can't tell the two apart, and on node, SIGINT gives no event until the child's reap either way, so send the wrapper SIGTERM or SIGHUP there (docs/m8-processes-sockets.md, "A child on this program's terminal", item 5.4) |
| `signals.stop()` | signals | `null` |
| `signals.capture("quit")` | signals | `null`, does not wait: from this call on, SIGQUIT is the event `"quit"` rather than an end with a core, so a program can stop its children before it exits; until it runs, and after `signals.stop()`, SIGQUIT keeps its default action, except that while a `terminal:` child lives it is ignored until the last such child's reap; inherited ignores or blocks and a secret read's protection still hold. SIGHUP, SIGINT and SIGTERM are events from `main`'s start and are not asked for, except that `signals.capture("int")` asks for a SIGINT a process sends while a `terminal:` child lives (`signals.next`; a no-op on node, and nothing changes on macOS): the name is a str literal, and only `"quit"` and `"int"` compile. While a `terminal:` child lives, a terminal-generated SIGQUIT (`Ctrl-\`) gives no event; a captured SIGQUIT a process sends (`kill`) gives `"quit"` on native Linux and is ignored on macOS and node (whose listener passes it by), as for SIGINT once `signals.capture("int")` has run (`signals.next`). Full capture resumes at the last reap unless `signals.stop()` has run. A process started with SIGQUIT ignored (a background job of a shell without job control) or blocked keeps it so and takes no event (native only). A secret read keeps its protection: the capture takes over SIGQUIT during a read, and `signals.stop()` gives the read its protection back. Native Linux and macOS, and node (a `process.on("SIGQUIT")` listener) |
| `mem.budget()`, `mem.stackBudget()` | mem | `int`, the heap and the stack budget in bytes, 0 for no cap; on node, V8's heap limit and 0 (see "Memory budgets") |
| `mem.taken()` | mem | `int`, the heap bytes taken so far, from the budget or from the operating system; on node, V8's used heap |
| `mem.kept()` | mem | `int`, the bytes of freed blocks of 1 MiB or more that the heap keeps for reuse rather than give back (at most 128 MiB), which `mem.taken()` counts: with the default heap and no `mem.split`, `mem.taken() - mem.kept()` is what the program's own blocks hold; under `--memory`, `mem.taken()` still counts unmapped large blocks, so the difference is higher; under `mem.split(n)` this is the whole heap's, not the split's; 0 on node |
| `mem.resident()` | mem | `ResidentMemory \| IoError`: this process's resident bytes (`r.bytes`) and peak resident bytes (`r.peakBytes`), as the operating system counts them, the whole process's even under `mem.split(n)` (see "Memory budgets") |
| `mem.freshStart()` | mem | `null`: the heap gives back the whole pages of its freed blocks where it can, then forgets every freed block on the heap's lists (each thread's small cache of freed blocks is kept and still reused), so the blocks made next come from new memory, laid side by side as a fresh process's are, and apart from those cached blocks, only blocks freed from then on are taken again. For a long-lived process that drops one large structure and builds another (a build server between builds). Live blocks are never touched; it holds the heap's lock, so other tasks' blocks are safe. It leaks by design: every freed block not given back as a whole page is never reused, and its pages stay resident and its bytes stay in `mem.taken()` for the life of the process, so it suits only a process that recycles itself (the build server), and a program that calls it in a loop grows without bound. It does nothing under `--memory`, in a checked build, on a target with no `madvise` (macOS) and on node. `LSC_HEAP_TRIM=0` stops the heap's own trims, not this call's: a program that calls it asks for those pages back, and the heap's trims stay off after it |
| `mem.request(n)` | mem | `Budget \| OutOfMemory`: room for `n` more bytes now, `n` proven 0 or more; under `mem.split(m)`, at most `m` in all (see "Memory budgets") |
| `stdio.input` | stdio | `Stream` for fd 0 |
| `stdio.output`, `stdio.error` | stdio.output, stdio.error | `Stream` for fd 1 and fd 2: each a piece of `stdio`, which holds both, as `fs` holds `fs.read`. Under the piece alone the stream is only the receiver of `write`, `writer()` or `writeSecret`; binding it, passing it or reading it needs `stdio`, as do stdin, prompts and `readSecret` |
| `stdio.output.writeSecret(s)` | stdio.output | `null \| IoError`, waits, as `stdio.output.write`: a `Secret<Bytes>`'s bytes on stdout, on purpose ("Secrets", item 6); `stdio.error` has none |
| `stdio.prompt(question)` | stdio | `str \| End \| IoError`, waits; the question on stderr, then one line of stdin: "Prompts" in `lsc doc streams` |
| `stdio.readSecret(prompt)` | stdio | `str \| IoError`, waits; a line from the terminal with echo off; see "Terminals" below |
| `gpu.upload(xs)`, `gpu.zeros(n)`, `gpu.run(kernel, n, ...)` | gpu | waits; `lsc check` only: every target refuses it until the GPU milestone |
| `camera.list()`, `camera.open(id, format)` | camera | waits; `lsc check` only: every target refuses it until the camera milestone |
| `dom.writeText(text)` | dom.tree | `null`; replaces what the page's root holds with one text node. Only a page's code has `dom`: a `.dom.lsc` file, or a build with `--target dom`, whose `main` may hold `dom`, `task`, `log`, `clock`, `random`, `net`, `storage` and `cpu` ("The `dom` target" in docs/j1-js-backend.md). A view's loop is `lsc/page`'s, over `lsc/ui`'s trees ("The app loop" there). A server's page may load several page modules, each from its own script with its own root: an island whose root is, holds or is inside another island's, or whose script shares `data-lsc-title`, `data-lsc-html` or `data-lsc-history` with another island's, does not start (its script marked `data-lsc-host="failed"`, one console line), and history is the island's whose script has `data-lsc-history` (compiler/lsc/carried/jsgen-runtime-dom.js, header item 5). An island stops whole when its `main` fails, or when the page dispatches `lsc-unmount` on its script (`script.dispatchEvent(new Event("lsc-unmount"))`): its tasks are asked to stop, its open layers close and give focus back, and its listeners go; a failed root keeps its last view, marked `failed`, and an unmounted one gets back the server's paint and its own values of the style properties the membrane set on it, marked `unmounted` (header item 6). An island whose script carries `data-lsc-unmount` when its `main` would start, which a page sets to end an island that may not have loaded yet, never starts: its root keeps the server's paint, marked `unmounted` (its script is marked when `main` holds no `dom` or names no root that shows text, or one that is, holds or sits inside another island's root, whose mark stays). `lsc build --target dom --callable x.dom.lsc -o x` builds a `.dom.lsc` file with no `main` as a callable instead: `x.callable.js`, one function expression for CDP's `Runtime.callFunctionOn`, and `x.callable.sha256`, its digest; it may list `clock`, `dom.read` and `dom.status` (its reads) only, and the flag is refused with any other target ("A callable for CDP (`--callable`)" in docs/j1-js-backend.md) |
| `dom.links.push(path)`, `dom.links.replace(path)` | dom.links | `null \| IoError`; moves the page's URL to `path`, one of the paths its script's `data-lsc-links` declares, through `history`; any other path, or a call once a full load has started (`dom.links.load`), is a `sandbox` error; on a page with several islands, a call from one whose script lacks `data-lsc-history` (no value; the page grants it to one island) is a `sandbox` error too |
| `dom.links.path()`, `dom.links.query(name)` | dom.links | `str`, the URL's path and query; `str \| null`, one query parameter |
| `dom.links.next()` | dom.links | `str \| null`, waits: the declared path that Back or Forward moved to, oldest first; on a page with several islands, only the one whose script has `data-lsc-history` hears Back and Forward, and on another island it waits for nothing |
| `dom.links.load(path)` | dom.links | `null \| IoError`: leaves the page with a full load of `path`, a same-origin path its script's `data-lsc-loads` names whole (no `*`, a query included); any other path, or a page without the grant, is a `sandbox` error that names the rule, not the path, and nothing loads; once a load starts, each later `load`, `leave`, `push` and `replace` is a `sandbox` error ("the page is already leaving") until a back/forward-cache restore or a dropped load |
| `dom.links.leave(url)` | dom.links | `null \| IoError`: leaves the page with a full load of `url`, an `https:` URL with a plain host that its script's `data-lsc-leave-to` names, and that a reply to a `net.post` of one of its `data-lsc-leave-from` paths held whole (the newest 64); any other URL, or a page without both grants, is a `sandbox` error that names the rule, not the URL, and nothing loads; after a load starts, as for `load` |
| `dom.title.get()`, `dom.title.set(text)` | dom.title | `str`, the page's title; `null \| IoError`, sets it, if the page's script grants `data-lsc-title` (else a `sandbox` error), clipped at 1,024 UTF-16 units with an ellipsis; only to `""`, a JSON string a reply from a `data-lsc-text-from` path, or a `net.post` reply from a `data-lsc-text-from-posts` path (each one `data-lsc-posts` names), held whole, or a `data-lsc-title` template (`(#) Note`, `#` for 1 to 9 digits, templates between `\|`), else a `sandbox` error |
| `dom.status.visible()`, `dom.status.online()`, `dom.status.focused()` | dom.status | `bool`: whether the page is shown, whether the browser says it is online, and whether its document has the focus (`document.hasFocus()`; true in a browser without it); a callable has the three reads too, from its own runtime (no page tail) |
| `dom.status.next()` | dom.status | `str \| null`, waits: each change, `"visible"`, `"hidden"`, `"online"`, `"offline"`, `"focused"` or `"unfocused"` (the window's own focus and blur, never an element's), oldest first, 16 waiting at most |
| `dom.read.all(selector)`, `dom.read.text(n)`, `dom.read.attr(n, name)`, `dom.read.value(n)`, `dom.read.matches(n, selector)`, `dom.read.closest(n, selector)`, `dom.read.has(n, selector)`, `dom.read.inView(n)` | dom.read | a callable's read-only view of the page's document (a page that lists `dom.read` does not build): `dom.Found` (`nodes`, at most 512, and `dropped`), `dom.Text` (`text`, at most 65,536 UTF-16 code units, and `clipped`), `str \| null`, `dom.Text \| null` (`value`: the live `.value` of an input, textarea or select, which is what a user typed or a script set, not the attribute, clipped exactly as `text` is, and `null` for any other node; it reads only), `bool`, `dom.Node \| null` (an opaque node that cannot cross an export), `bool`, `bool`; each selector is a string constant ("A callable for CDP" in docs/j1-js-backend.md). A control's state other than its value is a `matches` read, with no operation of its own: `dom.read.matches(n, ":checked")`, `":disabled"`, `":read-only"`. Two caveats: `:read-only` matches every element that cannot be edited (a `div` too), so pair it with a selector that names the control, as `"input:read-only"` or `"textarea:read-only"`; and `:disabled` also holds for a control inside a disabled `fieldset`, which `attr(n, "disabled")` does not see |
| `dom.read.watch()`, `n = dom.read.unwatch()` | dom.read | `null`; installs one `MutationObserver` on the document and the window's focus and blur, the document's visibility change and `pagehide`, once. `unwatch` removes them all and gives (`int`) how many are still installed, 0 normally; nothing listens while unwatched |
| `dom.read.after(ms, tag)`, `dom.read.cancel(tag)` | dom.read | `null`; a timer of `ms` (`int in 1..300000`) that reaches `event` as a "timer" item with `tag`; at most 64 live (a tag set again replaces its timer), cleared by `cancel` or an ending |
| `pub fn event(mut s: State, e: dom.read.Event) -> null` (a callable's) | dom.read | called synchronously, in order, for each mutation batch, focus and blur of the window, visibility change, `pagehide`, timer and the instance's one ending, never while a call runs (it waits, 64 at most). `e.kind` is "mutation", "focused", "unfocused", "visible", "hidden", "pagehide", "timer" or "ended"; `e.at_ms` the floor of `performance.now()` at receipt; `e.tag` a timer's tag, else ""; `e.reason` "idle" or "failed" for "ended", else ""; `e.left` an ending's count of listeners, observers and timers still installed after its cleanup, else 0; `e.trusted` the event's `isTrusted` (false for a page script's synthetic focus, blur, visibility change or `pagehide`; true for the browser's, a mutation batch, a timer and an ending). 300,000 ms after the last call, and on an `event` throw, an op's failure or a full queue, the instance ends itself: cleanup, then one "ended" item |
| `pub fn <op>(mut s: State, node: dom.Node, a: Args) -> Receipt` (a callable's) | dom.read | an op that reads one bound node: the browser driver resolves the control with `DOM.resolveNode` into the callable's own world and passes the `objectId` as the third `Runtime.callFunctionOn` argument (the file is `function (op, args, node)`). The runtime checks it is an Element, `isConnected` and of this world's document, else the call answers `{"error":"bad_node"}` (also for a node given to an op that declares none and none given to one that does), after `busy`, `unknown_op` and `ended` and before `bad_args`, running no op and ending nothing. The node may only be the first argument of `dom.read.text`, `attr`, `value`, `matches`, `closest`, `has` or `inView`: no assignment, store, comparison, return or helper call; no `State` field whose type reaches a `dom.Node` or `dom.Found`; none on `event`; at most one, second after the State ("A callable for CDP", item 10, in docs/j1-js-backend.md) |
| `dom.notify.permission()` | dom.notify | `str`: `"granted"`, `"denied"`, `"default"` or `"unsupported"`; `"denied"` when the page's script grants no `data-lsc-notify` |
| `dom.notify.ask()` | dom.notify | `str \| IoError`, waits: the browser's prompt, then its answer when that is `"granted"` or `"denied"`, else the permission; only within 5 s of a click the loop took, once a click, else a `sandbox` error and no prompt. A browser may answer the prompt before it updates the permission that `dom.notify.permission()` and `dom.notify.show` read, so in the same update an ask can give `"granted"` while `show` still gives a `permission` error: show from a later update |
| `dom.notify.show(title, body, tag)` | dom.notify | `null \| IoError`: a desktop notification of text only; a `sandbox` error on a page without `data-lsc-notify`, `permission` without the user's leave, `tooLarge` past 10 in 60 s, `invalid` for a tag that is not `""` or 1 to 128 of `A-Z a-z 0-9 _ . : -`, `unsupported` in a browser without notifications; the title is clipped at 1,024 UTF-16 units and the body at 4,096; the title and body each as `dom.title.set` takes them, with `data-lsc-notify`'s templates, else a `sandbox` error |
| `dom.notify.next()` | dom.notify | `str \| null`, waits: the tag of each notification the user clicked, which focuses the page; the app opens a path with `dom.links.push` |
| `dom.html.set(name, value)`, `dom.html.remove(name)` | dom.html | `null \| IoError`: sets or removes an attribute of `<html>`, one the page's script's `data-lsc-html` names with its values (`data-lsc-html="data-theme=light,dark"`); any other name or value is a `sandbox` error |
| `ui.onCopy(text, msg)` | none (`lsc/ui`) | `ui.Attr<M>`: a Copy button; only on a button, text of at most 65,536 UTF-16 units. The user's click writes `text` to the clipboard inside the click, and `update` then gets `msg` with `value` `"copied"`, `"refused"`, `"unsupported"` or `"sandbox"`: nothing written, since the page's script grants no `data-lsc-clipboard` or the text is not `""`, a JSON string a reply from a `data-lsc-text-from` path, or a `net.post` reply from a `data-lsc-text-from-posts` path (each one `data-lsc-posts` names), held whole, or a `data-lsc-clipboard` template (as `dom.title.set`'s) |
| `ui.download()` | none (`lsc/ui`) | `ui.Attr<M>`: `download` with no value, only on a link whose `href` is a same-origin path the page's script names in `data-lsc-saves` as well as `data-lsc-links`: its click saves the reply under the name the server gives, else the path's last segment. The membrane checks `href` and `download` together, in either order: any other `href` is taken off, and `update` gets a `ui.Broken`. The saved file's URL, a pattern's `*` word included, lands in the browser's download list and, on macOS, in the file's "Where from", so a page whose `*` word could hold typed text names its save paths whole |
| `ui.newTab()` | none (`lsc/ui`) | `ui.Attr<M>`: `target="_blank"`, only on a link, and never to an `#id`: its click opens the link's `href`, held to the same grants, in a new tab with `rel="noopener"`. A save or new-tab link's click is the browser's: the membrane neither cancels it nor gives a `click` record to the link or to an element around it, and `ui.onClick` on such a link or inside it is refused |
| `net.get(path)`, `net.post(path, body)` | net | `str \| IoError`, waits; a page's only `net`: a same-origin request to a path its script's `data-lsc-reads` (get) or `data-lsc-posts` (post) declares, which follows no redirect; the reply's body as UTF-8, at most 16 MiB; `net.page()` narrows to it. For a request whose status, form body or headers matter, or a `PATCH` (`data-lsc-patches`) or `DELETE` (`data-lsc-deletes`): `lsc/page`'s `r <= page.send(page.Request(...))`, `page.Reply \| IoError`; for server-sent events, `s <= page.stream(page.Request(...))`, then `page.events(s)` and `e <= now events.next()` ("The app loop" in docs/j1-js-backend.md) |
| `storage.get(key)` | storage | `str \| null \| IoError`, waits; a page's own key, kept in IndexedDB (`lsc-storage`), under its script's `data-lsc-storage` prefix |
| `storage.set(key, value)`, `storage.remove(key)` | storage | `null \| IoError`, waits; keys of 1 to 128 of `A-Z a-z 0-9 _ . : -`, values of at most 4,194,304 UTF-16 units, at most 4,096 keys and 67,108,864 units in all; `storage.under(name)` narrows to the keys under `name:` |
| `storage.local.get(key)`, `storage.session.get(key)` | storage.local, storage.session | `str \| null \| IoError`, waits; a key of `localStorage` or `sessionStorage` by its own name, outside the page's prefix, that the page's script's `data-lsc-storage-keys` names (`local:rg.theme`, `session:lsc-outbox`, or a prefix as `local:rg.you.*`); any other key is a `sandbox` error, and so is any call through a `storage.under` narrowing |
| `storage.local.set(key, value)`, `storage.local.remove(key)`, and `storage.session`'s | storage.local, storage.session | `null \| IoError`, waits; values of at most 1,048,576 UTF-16 units, and under a granted prefix at most 256 keys and 1,048,576 units in all |
| `keychain.get(service, account)` | keychain | `Bytes \| null \| IoError`, waits; the secret, or null when there is none; native macOS only: `lsc doc keychain` |
| `keychain.set(service, account, secret)` | keychain | `null \| IoError`, waits; adds the item, or replaces its secret; `secret` is a `str` or `Bytes` |
| `keychain.remove(service, account)` | keychain | `bool \| IoError`, waits; false when there was none |

1. `proc.start`'s labels and their defaults, `proc.output`, `p.wait(timeout_ms:)`
   and `proc.only(path)` as a sandbox for tests: `lsc doc processes`.
2. There is no `args.get`, `clock.now` or `env.set`. Use
   `args.list().get(i)` and `clock.nowMs()`; the environment is read-only,
   and `proc.start(..., env: [...])` gives a child its own. For files,
   `fs.exists(path)` and `fs.info(path)`: `lsc doc fs`. For flags such as
   `--verbose`, parse `args.list()` with the `lsc/flags` package: `lsc doc
   flags`.
3. These waits take a deadline, `timeout_ms: t`: `s.read`, `s.write`,
   `p.wait`, `proc.output` (where it is required), `ch.receive`,
   `net.connect`, `l.accept`, `w.next`, `signals.next`, `fs.lock`
   (required) and a Reader's reads (`lsc doc streams`). An I/O wait that
   runs out gives `TimedOutError("timed out")`, as `ch.receive`, which
   is not I/O, does. The deadline covers
   the whole call, and 0 or less checks once without waiting (a Reader
   refuses one below 0, and `proc.output` one below 1); a connect, which
   needs a round trip, gives "timed out" at once. A deadline over 0
   whose monotonic clock cannot be read, as it is set or checked, is
   never guessed: the wait ends at once with `OtherIoError("the
   monotonic clock could not be read")`, after taking what is ready
   when it starts; `ch.receive` and `s.acquire`, whose one error is
   `TimedOutError`, give that (native). `fs.writeText` to a FIFO
   that waits for a reader gives the same `OtherIoError` as the I/O
   waits. A name lookup with no deadline, an
   untimed `net.connect(host, port)` or `net.sendUdp`, resolves as
   before, counting such a read as time 0. Nothing the call started stays open after it, no socket,
   descriptor or timer, with two exceptions.
   1. A host name's lookup that `net.connect` gave up on runs until the
      system resolver answers. On macOS native it keeps its thread, and
      any descriptor the resolver opened, until then; at most 32 lookup
      threads run at once, and past that a timed connect to a host name
      waits for one to end, within its own deadline. On node it holds a
      thread of libuv's pool until it ends, and node runs at most 2
      lookups at once by default (half of `UV_THREADPOOL_SIZE`), so 2
      given-up lookups make a later timed connect to a host name time
      out. It does not keep the process alive, which ends when `main`
      does; under `node --permission`, which refuses the `/bin/sh` that
      this needs, the process waits for the lookup. Linux native stops
      its lookup at the deadline.
   2. On node, a timed `s.read` of standard input that runs out leaves
      its read running, and while the input stays open (a pipe that no
      one closes) the process does not end when `main` does, as before
      S1-12. Native's ends.

   Each of these waits takes its deadline with the label only:
   `ch.receive(5)` is an error, and so are `p.wait(5000)`,
   `s.read(16, 5000)` and `s.write(b, 5000)`, which compiled up to the
   2026-11 release; `lsc fix` adds the label to each of those three
   (docs/upgrading/2026-11.md, "Next release"). A method of the
   program's own named `read`, `write` or `wait` keeps its arguments. The
   label names a builtin wait's deadline only: a method of the program's
   own named `receive`, `accept`, `next`, `connect` or `lock` refuses
   `timeout_ms:`, as does a local named `net` or `fs`. These still wait
   with no bound: `ch.send` on a full channel, a task join (`x <= h`), a
   service call, `net.unix`, `listen.tcp`, `listen.unix`, the other `fs`
   calls (`fs.copyFile`, `fs.listInfo` and `fs.walk` among them), the
   `keychain` calls, `stdio.readSecret`, `stdio.prompt` and a Writer's
   calls (`within` or a cancel ends either: "Writers", item 9, and
   "Prompts", item 7). `p.tryWait()`, `ch.trySend(v)` and
   `ch.tryReceive()` never wait, and answer from what the channel holds
   when they are called (`lsc doc tasks`); `fs.tryLock(path)` does not
   wait for the lock, though like the other `fs` calls it is written with
   `<=`.
4. A log write and a random draw are I/O that can fail (L3.2), so each
   waits and gives `IoError` with the real failure: `_ <= log.out(x)`
   drops the write's error on purpose, `await log.out(x)!` passes it up,
   and `x <= random.int(1, 6)!` passes a failed draw up. Before L3.2 a
   write that failed lost its line and a failed draw stopped the
   program; lsc-89a37e35's `lsc migrate` wrote the new forms (`log-random-waits`).
   The levels, `log.info`, `log.warn` and `log.error`, and a plain
   `log.debug`, are statements that give no value and take no wait; a
   failed one makes the exit status nonzero. Code that must react to a
   failed write writes through `stdio.output.write(b)` or
   `stdio.error.write(b)`, which give the write's `IoError`.
5. The clock reads give no `IoError`. Nor do `env.getRaw`, `env.list`,
   `env.userName`, `env.tempDir` and `env.cpuCount`; `env.get` gives one
   only for a value that is not UTF-8 (an `InvalidDataError`), and the
   other `env` reads that can fail say so in their rows (`env.cwd()`,
   `env.homeDir()`, `env.configDir()`, `env.hostname()`, `env.memory()`,
   `env.load()`, `env.bootMs()` and `env.limits()`). A clock read is a system
   call that answers 0 if it fails, which a supported OS does not do in
   practice, and `clock.sleepMs` waits on the runtime's own timer. A
   timed wait whose monotonic clock can't be read still ends at once, as
   item 3 above says: most with `OtherIoError("the monotonic
   clock could not be read")`, `ch.receive` and `s.acquire` with their
   `TimedOutError`, and a sleep with a line on standard error. `env` reads a snapshot of the environment
   that the runtime copies once, when the program starts, for a program
   that holds the `env` capability: a read finds a name in that copy, so
   every read sees the environment as it was at start. A native read does
   no I/O. On node on Linux, the first `env.getRaw` of a name that is not
   empty and holds no `=` or NUL, or the first `env.get` of a name the
   environment holds, reads /proc/self/environ once, for the entries'
   exact bytes (the `env.getRaw` row); where it can't be read, both read
   node's decoded copy (tests/raw_names.rs).
6. A listener's backlog is the most connections its queue holds that no
   `l.accept()` has taken yet. The system refuses a connect past it: a
   Unix one at once, with EAGAIN ("I/O failed"), and a TCP one by
   dropping its SYN, so the connect waits until its deadline.
   1. `listen.unix(path, backlog: n)` and `listen.tcp(port, backlog: n)`
      set one listener's, with `n` an `int` the checker proves in
      1..32767, as `n: int in 1..32767` or a literal: macOS keeps a
      backlog in 16 bits. The label is required: `listen.unix(path, 64)`
      is an error that says to write `backlog: 64`.
   2. Without the label it is 4096, Linux's SOMAXCONN. It was 128 until
      Nov 12 2026, which a burst of clients could fill: a Go client, as
      Caddy's `reverse_proxy` is, dials a Unix socket without blocking,
      so a full queue failed its dial at once, and Caddy answered 502
      (docs/upgrading/next/a-listeners-default-backlog-is-4096.md).
   3. The system holds at most its own limit, whatever the backlog asks:
      `net.core.somaxconn` on Linux (4096 by default since Linux 5.4)
      and `kern.ipc.somaxconn` on macOS (128 by default). Linux's queue
      holds one more connection than the backlog.
   4. On node, node's own listen takes the backlog, but node accepts each
      connection into a descriptor as it comes, so the runtime holds at
      most 128 that no `l.accept()` has taken, or the backlog when it is
      smaller, and resets the rest as they come: a flood cannot use up
      the process's descriptors. A connect to a node listener past that
      bound connects, then reads a reset.
7. An item written with `?` is optional: `fn main[fs?, log]()`, `fn
   cache[fs.write?](...)`. The function runs whether or not its caller
   holds it, and holds it only where it checked it (on node and dom too, where a service method may
   list only items with no runtime value, as `log?`).
   1. `if fs != null:` and `if fs is null: return ...` check it, with
      `not`, `and` and `or`, as a local's `!= null` narrows; after an
      early `return`, `break` or `continue` the rest holds it. `if fs:` is
      an error: write `if fs != null:`. `task?` is checked the same way,
      though `task` is a word of its own: `if task != null:`, `task is
      null` and `null != task` name the capability, and `task f(x)` spawns
      where the check holds it.
   2. `fs?.op(...)` does the operation where `fs` is there and gives
      `null` where it is not, so its type gains `| null`; it waits as the
      operation does: `text <= fs?.readTextStrict(path)`.
   3. Anywhere else the capability is not held: `fs.writeText(...)`, or
      a call of a function that needs `fs`, outside a check is an error
      that names the check. A check of a capability listed as required is
      an error too, since it is always true. `fs` is still no value.
   4. Kinds are checked as the list names them: in `[fs.read?,
      fs.write?]`, `fs.read != null` and `fs.write != null`, and kinds may
      differ, as `[fs.read, fs.write?]`. A list names a capability once:
      `[fs?, fs.read]` is an error.
   5. A call with no list passes what the caller has: the capability,
      whole or narrowed, where it holds or checked it; its own optional
      one, present or not, where it has not checked it; and none where it
      lists none, which is no error. A call's own list must still name
      each required capability; an optional one it leaves out is passed
      as none, so `cache[log](...)` runs `cache`'s absent path. `f[fs?](...)`
      forwards the caller's unchecked `fs?`, and `f[fs.under(dir)](...)`
      passes a narrowing where `fs?` is expected.
   6. `main` gets each optional capability it lists, as a required one,
      unless `--grant` is given: then one no grant gives is
      absent, in `main` and everywhere it passes, and gets no OS rule
      under `--os-sandbox`; one a grant gives is present, whole
      or narrowed. `--grant none` turns grants on with nothing
      granted, for a `main` with no required capability; it takes no
      other grant. A required one no grant gives is still an error.
   7. An interface's `[fs?]` is fitted by a method that lists `[fs?]` or
      no `fs`; one that lists `fs` required does not fit.
   8. `lsc check` warns of an optional capability that is never checked,
      used or forwarded, and `lsc fix` removes it, as a required one.
   9. A package.lsc may declare one: `capabilities: [net, fs?]`. Its
      importer may then grant `fs`, `fs?` or neither; `fs.read` alone is
      an error. Where any importer's grant leaves `fs` out, or gives it
      from an importer that never holds it, the package never holds it,
      nor do the packages it grants it to: its `fs != null` is false,
      its `fs is null` true and its `fs?.op(...)` null, its arguments
      unevaluated, on every call, through an interface or a bound too.
      A call from outside it of its function that lists `fs` is an error,
      unless the caller's own package never holds `fs` either: then its
      call sits under a check of `fs` that reads absent, or in a function
      that lists `fs` and is never called with it, since a caller that
      holds `fs` may not call it, so it is never taken. Such a method fits no interface, whoever calls it. So a
      package that declares `proc?` may grant it to one that requires
      `proc`, as lib/jobs's package.lsc does lib/svc's, each a path
      dependency (a carried `lsc/<pkg>` has no manifest and takes no
      grant: item 10): its call compiles inside a check that covers every capability the
      function needs, and where its importer grants nothing the call is
      never made. A grant that gives `fs` where another
      importer's leaves it out is a warning. A grant of `fs` needs `fs`
      declared, and `fs?` needs `fs` or `fs?`.
   10. A carried package, one lsc carries from its lib/ and a program
      imports as `lsc/<pkg>` with no `Dep`, has no manifest in a build:
      lsc reads only its .lsc files, so the `capabilities:` in its
      lib/<pkg>/package.lsc does nothing and no importer grants it
      anything (compiler/lsc/modules.lsc, `libFiles`; the carried
      library joins a build as one package with no manifest,
      compiler/lsc/pkg_sources.lsc, `pkgSeeingCarried`). Each of its
      functions holds only what its caller passes, as capabilities item 1
      says (compiler/lsc/typer_waits.lsc, `requireCapabilitiesWalking`), and
      the importer holds only what it holds itself: in a package.lsc
      build, what its package.lsc declares (docs/p1-manifests.md,
      "Declared capabilities", items 1 and 3; compiler/lsc/packages.lsc,
      `checkDeclared`), and in a script with no package.lsc, what `main`
      lists, or what `--grant` gives it (capabilities item 1), so a
      carried package reaches nothing its importer does not hold. An optional capability
      in carried code (`fs?`, `net?`) is held where its caller passes it
      and absent where it does not: with no manifest, nothing withholds
      it, as item 9 and docs/p1-manifests.md's "Declared capabilities",
      item 1, withhold one from a package that has one (packages.lsc,
      `undeclaredOptional` and `withheldFrom`, read only the build's
      manifests). So lsc/store's `LogWriter.run` writes where its caller
      holds `fs` and `clock`, and lsc/svc's `start` runs where its caller
      holds `proc` and `clock`. tests/packages.rs pins both rules. Two
      exceptions, neither of which widens that: the hidden modules lsc
      builds in (compiler/lsc/carried/) may use `clock` and `task` in
      `proc.output`'s stream readers and `log` in `writeSecret` without
      the caller holding them, capabilities with no value at run time
      (typer_waits.lsc); and lsc/page may call operations other code may
      not, each of which still needs `dom.tree` or `net` from its caller
      (compiler/lsc/typer_operations.lsc, `pagePrefix`). For example,
      `http.send(s, req)` needs no capability: the function that dials
      with `net.connect(host, port)` lists `[net]`, and the program's
      package.lsc declares `net`, or, in a script, `main` lists it. A path dependency on a copy of the same
      package (`Dep(name: "http", path: ...)`) is item 7.9's case instead,
      with its manifest and its grant.

### Memory budgets

```lsc
// run: lsc run --dev main.lsc
fn main[mem, log]():
  print(mem.budget())
  print(mem.stackBudget())
  before = mem.taken()
  // 128 MiB, more than the heap has free, so the heap grows.
  block = Bytes.withCapacity(134217728)
  print(mem.taken() > before)
  print(block.length())
```

```output
0
0
true
0
```

1. `mem.budget()` is the heap budget in bytes that `--memory` set. It is
   0 by default: the heap grows on demand, with no cap.
   `mem.stackBudget()` is the budget for all task stacks that `--stack`
   set, and 0 by default, where each hosted task stack grows on demand.
2. `mem.taken()` counts the heap bytes taken so far. With a `--memory`
   budget, they are the bytes taken from it, block headers included. With
   the growable default, they are the bytes the heap has taken from what
   it mapped from the operating system: small blocks come from chunks
   that a thread takes whole, so the count moves in steps, and a block
   of 1 MiB or more is a mapping of its own. The operating system
   supplies a mapped page only when the program first touches it, so the
   count can be above the memory the process holds. It is not the bytes
   in use now: a freed block stays in the heap for reuse, and a reused
   block adds nothing. With the growable default, unmapping a large
   block lowers the count. Returning an unused thread-chunk tail to the
   heap's bump region also lowers it; placing that tail on a free list
   does not. Under `--memory`, the unchecked count never falls; checked
   builds subtract quarantined bytes, so their count can fall.
   The count depends on the allocator, so it can differ between
   compilers and releases. Compare it with itself, not with a fixed
   number. `mem.used()` is its old name, from when the count moved in
   steps of 1 MiB: a compile error, "`mem.used` is now `mem.taken`", that
   `lsc fix` rewrites.
3. Use them to size work to the budget. `Bytes.tryWithCapacity(n)` and
   `now xs.tryPush(x)` give `null` when the heap cannot hold more: when a
   `--memory` budget refuses it, or, with the growable default, when the
   operating system does (for example under `ulimit -v` on Linux). The
   I/O calls that read into a new buffer give an `IoError` then.
4. The heap holds back an emergency reserve: 4 MiB with the growable
   default, and a sixteenth of a `--memory` budget, up to 4 MiB (none
   below 64 KiB). Where the budget or the operating system refuses an
   allocation that cannot fail, such as `xs.push(x)` or
   `Bytes.withCapacity(n)`, one that fits in the reserve spends it and
   the program goes on. Until the program frees enough memory for a new
   reserve, every try form above gives `null` (and those I/O calls their
   error), so the program hears of the shortage where it already handles
   one. Only an allocation that cannot fail and that the spent reserve
   cannot hold stops the program, with one line on standard error and
   SIGKILL. A growable heap's reserve is address space that nothing
   touches until it is spent. A capped heap's first reserve sits beside
   its budget, and `mem.taken()` does not count it, so a process can hold
   the budget plus the reserve. A reserve taken back after a spend is held
   from the heap's free memory, so under a cap it comes out of the budget
   and `mem.taken()` can count it.
5. `mem.request(n)` asks for room for `n` more bytes now, and gives
   `Budget(bytes: n)`, a receipt that most code drops with `!`:
   `mem.request(size.mul(2, saturate))!`. Under `--memory`, it maps `n`
   more bytes and raises the budget by `n`, so `mem.budget()` reads the
   new budget; the room counts block headers, as `mem.taken()` does.
   Under a budget of 16 MiB or more, a bumped block of 8 KiB or more
   whose class is under 1 MiB counts at its size class (up to an eighth
   more) where the room holds the class, a new chunk included, and at
   its own size where only that fits the room or the heap's current
   chunk; a block cut from freed space is cut at its own size and adds
   nothing to `mem.taken()`, and a class block bumped from new space
   leaves less room for later blocks. Such a block's buffer takes the
   class's room as capacity. With
   the growable default, `mem.request(n)` maps the room now (at least 64
   MiB), unless
   the heap already has it. Where the operating system refuses the
   mapping, as under `ulimit -v` on Linux or for more than the address
   space, it gives an `OutOfMemory` whose message is "out of memory: the
   system refused the request"; while the heap's reserve is spent and
   the heap cannot take a new one (item 4), "out of memory: the heap's
   reserve is spent". Either way nothing changes, and the program goes
   on. `n` must be proven 0 or more, as for a
   ranged parameter (`if n >= 0:`). `Budget` and `OutOfMemory` are
   built-in names ("Names"), which no top-level item of a program may
   take; `lsc fix` renames such an item, as `struct Budget` to
   `MyBudget`.
6. On node, `mem` reads V8's heap: `mem.budget()` is
   `v8.getHeapStatistics().heap_size_limit`, the limit past which node
   stops the process; `mem.taken()` is `used_heap_size`, which falls after
   a collection, unlike native's; and `mem.stackBudget()` is 0.
   `mem.request(n)` gives `OutOfMemory` when V8 has less than `n` bytes
   left (`total_available_size`), and `Budget(bytes: n)` otherwise: V8
   cannot reserve memory, so it is a check, not a reservation. Node
   still refuses `--memory` and `--stack`.
7. `mem.split(n)` narrows `mem` for a call, as `fs.under(dir)` narrows
   `fs`: `handle[mem.split(16777216)](conn)` lets `handle` and what it
   calls request at most 16 MiB in all. Inside, `mem.budget()` reads n,
   `mem.taken()` the bytes its requests took, and `mem.request(k)` gives
   an `OutOfMemory` whose message is "out of memory: a mem.split has less
   than the request left" once less than k is left. A split inside a split is
   checked at every level, so a callee given a wider split is still held
   to its caller's. Tasks and closures that hold a split share its count.
   In a program that splits `mem` anywhere, a closure made in a function
   or block that holds `mem`, split or not, whose body passes any
   capability on or checks an optional one (`fs != null`,
   `fs?.op(...)`), goes directly to a call, a method call or an invoke
   whose result and other operands cannot hold a closure. lsc refuses
   one bound to a local, returned or stored, with
   "lsc has no closure that carries `mem` in a program that splits `mem`
   and may outlive its frame yet: give it directly to a call that takes and
   gives no closure".
   Ordinary allocations are not counted: a split limits only what the
   code asks for, at no cost to any allocation.
   `n` must be proven 0 or more.
8. The line on standard error before item 4's `SIGKILL` names the place:

   ```text
   lsc: out of memory: the heap budget (64 MiB) ran out in fill (grow.lsc:8); build with a larger --memory
   ```

   The place is the allocation's function and line, its file named from
   the program's folder as an error trace names it ("Error traces", item 1). For an allocation inside the runtime
   it is the calling function and the line of its `fn`, or nothing when
   the runtime cannot be sure. Node has no heap budget.
   [M4](m4-strings-lists.md), "The memory budget", item 6, has the rules.
9. `r <= mem.resident()` asks the operating system how much memory the
   whole process holds: `r.bytes` is its resident set, the pages in RAM
   now, and `r.peakBytes` the most it has held since it started, never
   below `r.bytes`. Both count everything the process maps, the code, the
   stacks and the heap's touched pages, so unlike `mem.taken()` they
   compare with a machine's or a container's memory. They are a
   `ResidentMemory`, a built-in name ("Names"), `| IoError`, and the call
   waits. On Linux they are /proc/self/status's `VmRSS` and `VmHWM`, in
   whole KiB; a file that cannot be read fails with its error, and a line
   missing or not in the form `VmRSS:   1234 kB` fails with an
   `InvalidDataError` that names the file and the line. On macOS they are
   Mach's `task_info` with `MACH_TASK_BASIC_INFO`, `resident_size` and
   `resident_size_max`; a failed call is an `IoError`,
   "task_info(MACH_TASK_BASIC_INFO) failed". On node they are
   `process.memoryUsage().rss` and `process.resourceUsage().maxRSS`; an
   error node throws, as EMFILE when the process has no descriptor left,
   is the call's `IoError`. A function that holds `mem.split(n)` may
   call it, and gets the whole process's numbers, not the split's: a
   split counts only its requests (item 7), and the process's memory
   belongs to no split.

   ```lsc
   // run: lsc run --dev main.lsc
   fn main[mem, log]():
     r <= mem.resident()
     if r is IoError:
       log(f'cannot tell: ${r.message}')
       return
     print(r.peakBytes >= r.bytes)
   ```

   ```output
   true
   ```

10. On x86_64 and arm64 Linux, a heap with no `--memory` budget gives the
    operating system back the pages of the blocks under 1 MiB that the
    program freed: once the program has freed 64 MiB since the last time,
    and has spent 10 seconds since then using less than half a core, or
    60 seconds whatever it used, and then frees 1 MiB more, the heap
    merges the freed blocks that lie side by side and gives back the
    whole pages of each run. A large pool goes back in parts, a second
    apart in a program that idles and 10 seconds apart in one that stays
    busy. So `mem.resident()`'s `r.bytes` falls after a burst is freed,
    while `mem.taken()` does not change. A program that frees nothing
    more after the burst keeps its freed blocks until it does. A block of
    1 MiB or more is a mapping of its own, given back as before.
    `LSC_HEAP_TRIM=0` in the program's environment turns this off; a
    `--memory` build, a `--checked-heap` build, and macOS, bare metal and
    wasm32 builds never do it (compiler/lsc/heap.lsc, `trimOps`).

### Handles

| Method | Returns |
| --- | --- |
| `s.read(max: n[, timeout_ms: t])` on a Stream | `Bytes \| IoError \| null`, waits; null at the end |
| `s.write(bytes[, timeout_ms: t])` on a Stream | `null \| IoError`, waits |
| `s.isTerminal()` on a Stream | `bool`: whether it is a terminal; false for a pipe, a file, a socket or a closed Stream |
| `s.peer()` on a Stream | `StreamPeer \| IoError`, does not wait: the `pid`, `uid` and `gid` of the process at the other end of a Unix stream, from `net.unix(path)` or a `listen.unix(path)` listener's `accept`, the ids as they were when the connection was made, and on Linux the pid then too (on macOS the pid is the last process to use the peer's socket); `UnsupportedError` for any other stream, a TCP one included, never zeros; needs no capability: the stream is the authority; native only ("Unix stream peers" below) |
| `s.peerAddress()` on a Stream | `TcpPeer \| IoError`, does not wait: the remote numeric `ip: str` (IPv4 or IPv6) and `port: Port` for a connected TCP stream, including one returned by `l.accept()`; `UnsupportedError` for Unix sockets and non-sockets, `ClosedError` after local close (or native transfer to a child); native and node |
| `s.reader()` on a Stream | a `Reader`, which reads lines, pieces up to a delimiter, or everything to the end: `lsc doc streams` |
| `s.writer([buffer_bytes: n])` on a Stream | a `Writer`, which holds what is written to it until it fills, is flushed or the program ends: `lsc doc streams` |
| `now s.close()` on a Stream, Process, Listener, Watch or FileLock | `null` |
| `now s.closeWrite()` on a Stream | `null \| IoError`, does not wait: half-closes a socket's writes (shutdown(2) with `SHUT_WR`; node's `socket.end()`), so its peer reads the end while this side still reads the reply, as a client of a request-then-reply protocol needs; later writes give `ClosedError`, reads go on until the peer closes; a second call does nothing; `ClosedError` for a closed stream, for one given to a child, and for one with no write half to close (a pipe, a file, a terminal, a standard stream), which `stdio.input.closeWrite()` and its kin refuse at compile time (so a program whose standard output is a socket, as under inetd, can't half-close it this way yet); native and node |
| `p.stdin`, `p.stdout`, `p.stderr` on a `Process` | `Stream` |
| `p.pty` on a `Process` | `Stream`: the master of the terminal a `pty:` child has as its standard input, output and error ("Processes", item 1.11); what is written to it the child reads as typed, and what the child writes is read from it, until the end once the child and everything holding its terminal have ended; without `pty:` it reads the end at once |
| `p.pid` on a Process | `int in 1..2147483647`, the child's process id |
| `p.wait([timeout_ms: t])` on a `Process` | `int \| IoError`, waits; the exit status, or `TimedOutError("timed out")` with the child still running |
| `p.tryWait()` on a `Process` | `int \| null \| IoError`, waits for nothing: the exit status once the child has been reaped, null while it runs |
| `now p.kill([force: true])`, `now p.killGroup()` on a `Process` | `null` |
| `now p.killTree([force: true])` on a `Process` | `null \| IoError`: kills everything a `contain: true` child started ("Processes", item 1.6); its error cannot be dropped |
| `p.waitTree(timeout_ms: t)` on a `Process` | `null \| IoError`, waits: `null` once nothing a `contain: true` child started runs, or `TimedOutError("timed out")` |
| `now p.resizePty(rows: r, cols: c)` on a `Process` | `null \| IoError`: sets the size of a `pty:` child's terminal, whose foreground group gets SIGWINCH ("Processes", item 1.11); `InvalidError` for `r` or `c` outside 1..65535, `UnsupportedError` for a child started without `pty:`, `ClosedError` once `p.pty` is closed or given to another child; its error cannot be dropped; beside your own function `resizePty` that takes a `Process`, `p.resizePty(...)` is an error that says to write `resizePty(p, ...)`, which `lsc fix` writes (`own-resize-pty`); native only |
| `p.groupSize()` on a `Process` | `int \| IoError`, waits: how many processes of the group a `group:`, `session:` or `pty:` child leads have not ended, zombies (its exited leader's included) not counted but a process whose leader thread alone has exited counted, so 0 once the group is empty; best-effort: a member that forks and exits during the scan can be missed, so 0 (given only after three scans in a row read 0) means "no member seen", not proof, and a stop still sends `killGroup(force: true)` after it; read from `/proc` on Linux and sysctl `KERN_PROC_PGRP` on macOS; needs no capability: the Process is the authority; `UnsupportedError` for a child that leads no group the program holds (started without `group:`, `session:` or `pty:`, or with `detach: true`), for a `/proc` mounted with `hidepid=` other than `0` or `off` (unless the mode is `1`, `2`, `noaccess` or `invisible`, gid_map is the full identity map `0 0 4294967295`, or there is none (a kernel without user namespaces), and the program holds the mount's `gid=` group, 0 when none is named, as its filesystem group or a supplementary one), for a `/proc` of another PID namespace, for a `/proc/self/status` with no `NSpid:` line (a Linux before 4.1, or one built without PID namespaces), and for a mountinfo that shows no single `/proc` mount on top, never a short count; beside your own function `groupSize` that takes a `Process`, `p.groupSize()` is an error that says to write `groupSize(p)`, which `lsc fix` writes (`own-group-size`); native only |
| `p.stopOnExit()` on a `Process` | `Cleanup`: stops the child when the program ends ("Cleanups" below); native on Linux and macOS, and `--target node` |
| `now c.cancel()` on a Cleanup | `null`; the cleanup never runs, and a second cancel, or one after it ran, does nothing |
| `l.accept([timeout_ms: t])` on a Listener | `Stream \| IoError`, waits; `TimedOutError("timed out")` when no connection comes within `t` ms, and the listener stays open; call `s.peerAddress()` on the accepted TCP Stream for its caller's IP and port |
| `l.port()` on a Listener | `Port`, does not wait: the port it listens on, the one the system chose for `listen.tcp(Port(0))`; `Port(0)` for a Unix listener and a closed one, not an error: `Port(0)` can never be a bound TCP port, so it reads as "no port", and it saves every caller an error branch for a case that's almost always a bug elsewhere; native and `--target node` |
| `w.next([timeout_ms: t])` on a Watch | `WatchEvent \| null`, waits: the next change, with `kind` (`"created"`, `"modified"`, `"removed"`, `"renamed"` or `"overflow"`), `path` and, for `"renamed"`, `from`; null once closed or ended; with `timeout_ms:`, also `TimedOutError("timed out")`; a stop (`h.cancel()`, `within`) ends the wait at once, and `next()` itself drops no event: one handed to the task as the stop came goes back to the watch, and a `next()` that gave its event lets the task run to its next wait, which drops it, as natively does the return from any function that can wait (a helper that called `next()`, or the task's call); to lose none, pass each event on without waiting (`trySend`) in the function that called `next()`, before it returns or waits; docs/m11-files.md, "Watching a path" |
| `readAt`, `writeAt`, `sync(full: b)`, `truncate`, `size`, `linked`, `info`, `close` on a FileHandle | native on Linux and Apple Silicon macOS, and `--target node`; `f.info()` is `FileInfo \| IoError`, fstat of the held descriptor; `now f.close()` as a statement drops the close's result, and waited, as `closed <= now f.close()`, gives it, `null \| IoError` (docs/file-handle.md, "Closing"); on Linux a `readAt` of 64 KiB or less of cached data, a `writeAt` of 64 KiB or less, `size`, `linked`, `info`, `lock`, `unlock`, `flock` and `unflock` run on the task's worker; `LSC_IO_DIRECT_WRITE=off` keeps the writes on the I/O threads, `LSC_IO_DIRECT=off` all of them, and `LSC_IO_DIRECT_LOG=1` prints the writes over 1 ms at exit (docs/file-handle.md, "Native") |
| `open(name, write: b, create: b, exclusive: b, mode: m, owner: u, group: g)` or `open(name, write: b, create: true, exclusive: b, createMode: m)` (the mode openat asks for, which the umask and a default ACL narrow, as for `fs.appendText`), `openDir(name, search: s)`, `makeDir(name, mode: m)`, `info()`, `infoAt(name)`, `sync()`, `close` on a DirHandle | native on Linux and Apple Silicon macOS; one name each, never followed; docs/file-handle.md, "Directory handles" |
| `readLink(name)` on a DirHandle | `str \| IoError`, waits: readlinkat(2) of one name in the held directory, the link's text as stored, never resolved, so a directory renamed on the path after the open is never reached; a name that is no link is `not a link` (`InvalidError`), a missing one `not found`, a text that is not UTF-8 `InvalidDataError`; native on Linux and Apple Silicon macOS, a compile error on `--target node`; docs/file-handle.md, "Directory handles" |
| `openBeneath(path)`, `openDirBeneath(path)` on a DirHandle | `FileHandle \| IoError` (reading) and `DirHandle \| IoError` (writing where the held one does), each waits; `path` is single names joined by `/`: an absolute path or a `..` is `InvalidError`. Linux only: one openat2 with RESOLVE_BENEATH, RESOLVE_NO_SYMLINKS and RESOLVE_NO_XDEV, so a symbolic link at any name is `IsLinkError`, and a mount point (bind mounts too) or a directory renamed out of the tree before the walk ends `SandboxError`; Linux before 5.6, a seccomp filter that refuses openat2 with EPERM, and macOS, which has no such call, give `UnsupportedError`; docs/file-handle.md, "Opening beneath a held directory" |
| `rename(from, to)`, `remove(name)`, `list()`, `listRaw()` on a DirHandle | `null \| IoError`, `null \| IoError`, `List<str> \| IoError`, each on single names in the held directory: `rename` is renameat(2), replacing an existing `to` in one step; `remove` takes a file or a link, never what it names, and refuses a directory (`IsDirError`); `list` gives the names sorted, never `.` or `..`, as `fs.list` does, and `listRaw` each name's bytes, sorted, as `fs.listRaw` does (`List<Bytes> \| IoError`), so a name that is not UTF-8 is listed; `rename` and `remove` need `write: true`, and an EIO or EINTR from the call itself is an `UncertainError`, never retried; native on Linux and Apple Silicon macOS; docs/file-handle.md, "Names in a held directory" |
| `lock(start, length, shared: b)`, `unlock(start, length)` on a FileHandle | native on Linux and Apple Silicon macOS; a compile error on `--target node`, which has no byte-range lock |
| `flock(shared: b)`, `unflock()` on a FileHandle | `bool \| IoError` and `null \| IoError`: flock(2)'s whole-file lock, never waiting (false while another holder has one that conflicts), as `flock(1)` takes it; it belongs to the handle, not the process; native on Linux and Apple Silicon macOS; a compile error on `--target node`, which has no flock; docs/file-handle.md, "Whole-file locks" |
| `now lock.close()` on a FileLock | `null`; it releases the lock for every copy (when a running `readText` or `writeText` ends, where one runs), and a second close does nothing |
| `lock.readText()` on a FileLock | `str \| IoError`, waits: the lock file's text, read on the held descriptor, `InvalidDataError` for bytes that are not UTF-8, `ClosedError` after `close`; native only; docs/file-lock.md |
| `lock.writeText(text)` on a FileLock | `null \| IoError`, waits: the lock file holds `text` alone, cut and then written in place on the held descriptor, `ClosedError` after `close`; native only; docs/file-lock.md |

A socket or stream call that the operating system refuses names the
error, as "I/O failed: " the error's text, then its name.
It holds for `net.connect`, `net.unix`, `listen.tcp`, `listen.unix`,
`l.accept()`, and a Stream's `read` and `write`. A sandbox that blocks
sockets gives EPERM or EACCES. docs/m8-processes-sockets.md, "Sockets"
item 6, lists the names. On node, `l.accept()` gives no IoError: node
drops a server's accept errors, and the call keeps waiting.

A `net.unix` or `listen.unix` path longer than the system's `sun_path`
takes (103 bytes on macOS, 107 on Linux) fails before a socket opens, with
"unix socket path is N bytes; the limit is 103" (107 on Linux) and kind
`"invalid"`, on native and node alike.

TCP peer addresses. Use `s.peerAddress()` for a TCP caller's IP and port;
use `s.peer()` for Unix peer process credentials. `TcpPeer` has fields
`ip: str` and `port: Port`; `p.port.number` reads the numeric port.
The IP is numeric, not reverse DNS. IPv6 uses lowercase compressed text;
IPv4-mapped addresses stay IPv6 (`::ffff:127.0.0.1`); IPv4-compatible
addresses use `::a.b.c.d`, except `::` and `::1`. A nonzero scope is retained
as `%<decimal ID>` only for link-local unicast fe80::/10. Node normalizes an
interface-name suffix to the local numeric ID using local interface metadata;
if that interface has disappeared, it returns `IoError`. Scope IDs are
host-local, not portable identities. This is the transport peer, not an
HTTP forwarded header or an authenticated identity. The held stream is
the authority, so the getter needs no extra capability and never waits.
A failed OS query returns its `IoError`, never an empty address or port 0
in place of an error. `lsc/tls`'s `TlsStream.peerAddress()` forwards to its
underlying Stream, so TLS changes neither IP nor port. After local close,
querying a Stream returns `ClosedError`; a peer's half-close does not by
itself close the local Stream. Unix sockets and pipes return `UnsupportedError`.
Native streams transferred to a child return `ClosedError`; Node continues to
reject Stream stdin transfer at compile time.

Unix stream peers. `p = s.peer()` gives the
other end of a Unix stream, a `StreamPeer` with `pid` (`int in
0..2147483647`), `uid` and `gid` (each `int in 0..4294967295`), or an
`IoError`:

1. The ids are the peer's effective uid and gid, as the kernel
   recorded them when the connection was made, and its pid, recorded
   then on Linux (on macOS, below, the last process to use the peer's
   socket): for a stream from
   `l.accept()`, the client's at its connect; for a stream from
   `net.unix(path)`, the server's at its listen. A peer that changes its
   ids, or execs, later is not seen, and a pid may since belong to
   another process: check the uid, not a `ps` line. On Linux they are
   SO_PEERCRED's; on macOS LOCAL_PEERCRED's uid and first group, which is
   the effective gid, and LOCAL_PEERPID's pid, which is the process that
   last used the peer's socket: the connecting process, unless it shares
   the socket with another that used it since. Use the pid for a log
   line, the uid for a decision. On Linux the pid is 0 for a peer in a
   pid namespace this process cannot see, and a peer whose uid or gid
   has no mapping in this process's user namespace reads as the
   overflow id (65534 unless /proc/sys/kernel/overflowuid or
   overflowgid says otherwise), which a real user can also hold.
2. A stream that is no Unix socket, a TCP connection, a pipe, a file or
   a child's stream, gives `UnsupportedError` with the message
   "`s.peer()` needs a Unix socket stream, from `net.unix` or a
   `listen.unix` listener's `accept`", never zeros; a closed stream
   `ClosedError`, and a stream given to a child through `stdin:`,
   `stdout:` or `stderr:` (Processes, item 1.8) `ClosedError("the stream
   was given to a child process")`; any other failure, such as a credential the
   kernel did not give whole, the system's error or `InvalidError`. No
   failure ever gives a `StreamPeer`, so no uid is ever a default 0,
   root's. On macOS a peer that has already closed its end can give an
   error where Linux still answers. A standard stream that is a Unix
   stream socket, as a socket that launchd or a parent passed, answers
   too, with the ids of the process at its other end. On Linux, one end
   of a socket pair answers with the process that made the pair; on
   macOS it may give an error instead. A Unix datagram or seqpacket
   socket, connected or not, is no stream and gives `UnsupportedError`,
   and so does a TCP socket with no peer yet, unconnected or listening:
   its family is read from its own address, which it has before a
   connect. A Unix stream socket with no peer, unconnected or listening,
   gives the system's error (ENOTCONN).
3. It does not wait and needs no capability: whoever holds the stream
   may ask. A server that serves only its own user checks
   `p.uid == proc.selfIds().euid`. On Linux, a server that runs as the
   overflow id, or is itself unmapped in a user namespace, cannot tell
   such a peer from its own user that way (item 1).
4. It is native only: `--target node` refuses it at compile time.

```lsc-check
fn sameUser[proc](conn: Stream) -> bool | IoError:
  p = conn.peer()!
  p.uid == proc.selfIds().euid

fn main[listen, proc, log]() -> null | IoError:
  server <= listen.unix("/tmp/lsc-peer-example.sock")!
  conn <= server.accept()!
  ok = sameUser(conn)!
  log(if ok: "same user" else: "another user")
  null
```

```lsc
// exit: 1
fn main[net, log]() -> int in 0..255:
  s <= net.unix("/nonexistent-dir/x.sock")
  if s is IoError:
    log(s.message)
    return 1
  0
```

```output
I/O failed: no such file or directory (ENOENT)
```

UDP datagrams: `net.sendUdp(host, port, data)` sends `data` as one UDP
datagram, as a DogStatsD or syslog client does, and reads no reply. The
test checks this example, but does not run it:

```lsc-check
fn count[net](name: str) -> null | IoError:
  sent <= net.sendUdp("127.0.0.1", Port(8125), f'${name}:1|c'.bytes())
  sent

fn main[net, log]():
  counted <= count[net]("jobs.done")
  if counted is IoError: log.error(counted.message)
```

1. It looks the host up as `net.connect` does, IPv4 and IPv6, and sends
   to the first address that takes the datagram. `null` says the system
   sent it, not that anything received it: with no socket on the port,
   the datagram is dropped and the call still gives `null`. So a name
   with both an IPv6 and an IPv4 address, such as `localhost`, can send
   to `::1` while the listener is on 127.0.0.1 only, and nothing says so:
   for a local agent, write the address, `"127.0.0.1"`.
2. Under `net.only(host, port)` it sends only to that host and port, as
   `net.connect` does; any other gives `SandboxError("permission
   denied")`, and nothing is sent. Under `lsc run
   --os-sandbox`, a `net` grant lets it through. With
   `--grant net.only=host:port`, only the language's own check
   holds it to that host and port: no kernel rule holds a `net.only`
   grant, for TCP or UDP, since the OS rules come from `net` alone.
3. A datagram holds at most 65,507 bytes. A longer payload written as a
   literal, `"...".bytes()`, does not compile; a longer one at run time
   gives `InvalidError("UDP datagram is N bytes; the limit is 65507")`
   and sends nothing, never part of it. macOS sends at most
   `net.inet.udp.maxdgram` bytes (9,216 by default): when no address
   takes the datagram and the system, or the route to any address,
   refused its length (EMSGSIZE), it gives `InvalidError("UDP datagram is
   N bytes, too long for this system or its route (EMSGSIZE)")`, whatever
   the other addresses said. DogStatsD reads up to 8 KiB.
4. No datagram goes to port 0: `Port(0)` written in the call does not
   compile, and a computed 0 gives `InvalidError("the UDP port must be
   between 1 and 65535")`.
5. It is native only for now: `--target node` refuses it at compile time.

A child process and a Unix-socket server. The test checks this example,
but does not run it:

```lsc-check
fn echo[proc, log](message: str) -> null | IoError:
  p <= proc.start("/bin/cat", args: [])
  child = p!
  await child.stdin.write(message.bytes())!
  now child.stdin.close()
  let out = "".bytes()
  while chunk <:= child.stdout.read(max: 4096):
    if chunk:
      | is IoError: return chunk
      | else: now out = out + chunk
  code <= child.wait()
  log(code!)
  null

fn serve[listen, net](path: str) -> null | IoError:
  l <= listen.unix(path)
  server = l!
  c <= server.accept()
  conn = c!
  data <= conn.read(max: 4096)
  await conn.write(data! ?: "".bytes())!
  now conn.close()
  now server.close()
  null

fn main[proc, listen, net, log, task]():
  r <= echo("hi")
  h = task serve("/tmp/ref.sock")
  b <= h
```

### Ports

```lsc
// run: lsc run --dev main.lsc
fn main():
  web = Port(8080)
  print(web)
  print(web.number + 1)
  given = int.parse("443")
  if given is int and given >= 1 and given <= 65535:
    print(Port(given) == Port(443))
```

```output
Port(number: 8080)
8081
true
```

1. A TCP port is a `Port`, not an `int`: `net.connect(host,
   Port(443))`, `listen.tcp(Port(8080))` and `net.only(host, Port(80))`.
   Adding or multiplying two ports makes no sense, so a `Port` has no
   arithmetic.
2. `Port(n)` builds one where the checker proves `n` is in 0..65535: a
   literal, a value of a range type such as `n: int in 1..65535`, or one
   an `if` has narrowed, as above. `Port(number: n)` is refused: `Port(n)`
   is the one way to write it.
3. `p.number` is the port as an `int in 0..65535`. A `Port` prints as
   `Port(number: 8080)` and has no `text()`: write `p.number.text()`. It
   compares with `==` and `!=`, as any struct of ints does; it is not a
   map key and has no `<`, so key or order by `p.number`. Its JSON form
   (`lsc doc json`) is the number alone, `8080`.
4. Port 0 is a `Port`, as a URL allows it. `listen.tcp(Port(0))`, or a
   computed 0, listens on any free port the system picks, and `l.port()`
   says which, so a test needs no random port that may be taken:

   ```lsc
   fn main[listen, net, log]():
     l <= listen.tcp(Port(0))
     if l is IoError:
       log(l.message)
       return
     port = l.port()
     s <= net.connect("127.0.0.1", port)
     log(port.number > 0 and s is Stream)
   ```

   ```output
   true
   ```

   `net.sendUdp` still refuses port 0 ("UDP datagrams" above): a datagram
   cannot go to "any port".
5. An `int` where a `Port` goes is an error, "expected `Port`, found
   `int`". `lsc fix` writes `Port(...)` around an integer literal, or a
   name the checker proves is in 0..65535, there:
   `listen.tcp(8080)` becomes `listen.tcp(Port(8080))`, and
   `u.port == 443` becomes `u.port == Port(443)`.

### Inherited sockets

```lsc-check
// Started by a systemd .socket unit with FileDescriptorName=web.
fn main[listen, net, log]():
  got <= listen.inherited("web")
  if got is IoError:
    log.error(got.message)
    return
  c <= got.accept()
  if c is Stream:
    _ <= c.write("hello\n".bytes())
    now c.close()
```

`listen.inherited(name)` takes a listening socket that a supervisor
opened and handed over, as systemd's socket activation does
(sd_listen_fds(3)): the program starts with the sockets at fds 3 onward,
LISTEN_FDS their count, LISTEN_FDNAMES their names, colon-separated (a
.socket unit's `FileDescriptorName=`, or `systemd-socket-activate
--fdname=`), and LISTEN_PID the pid they are for.

1. It needs `listen` and `net`, both whole. An inherited TCP socket may
   be bound to any address, beyond the 127.0.0.1 that `listen.tcp` binds,
   so `listen` alone does not cover it. Under any narrowing of either,
   `listen.onlyPath` or `net.only` or a launch grant that narrows them,
   it is a `SandboxError` ("permission denied") until a review gives a
   narrowing a meaning here.
2. It fails closed, and never takes fd 3 by default. Each of these is an
   `IoError` whose message starts `listen.inherited:` and names the
   problem: no LISTEN_FDS (`NotFoundError`); a LISTEN_FDS that is not a
   decimal count from 0 to 1024 (`InvalidError`); no LISTEN_PID, or one
   that is not this process's pid, as when a parent's variables reach a
   child (`InvalidError`); no LISTEN_FDNAMES (`NotFoundError`), or not
   one name for each socket (`InvalidError`); no socket of that name
   (`NotFoundError`), or more than one (`InvalidError`: an IPv4 and an
   IPv6 socket under one name are refused rather than one picked); a
   name that is empty or longer than 255 bytes (`InvalidError`); and an
   fd that is not a listening stream socket of AF_UNIX, AF_INET or
   AF_INET6, checked with SO_ACCEPTCONN, SO_TYPE and SO_DOMAIN, such as a
   connected socket, a UDP socket, a Unix SOCK_SEQPACKET listener, a
   file or a closed fd (`InvalidError`). Where one of those three reads
   fails otherwise, as with EACCES or EPERM from a security module or a
   seccomp filter, the call fails with that error, never as "not a
   listening stream socket".
3. A socket taken is close-on-exec and non-blocking, as every
   descriptor of the runtime is (`proc.start` closes every descriptor
   above 2 in a child anyway). One not taken is left as it came. Each socket is taken once: a second
   `listen.inherited` of the same name, even after the first listener
   was closed, is an `InvalidError`, never a handle on whatever that fd
   is by then. Closing the listener closes the fd; a Unix socket's path
   stays, since the supervisor owns it.
4. It reads the environment the process started with, not `env`'s
   snapshot or an `env.with` view, and needs no `env`. It leaves the
   variables set: a child started with `inherit:` gets them, and its own
   `listen.inherited` refuses them, since LISTEN_PID is not its pid.
5. It trusts the supervisor to have handed over each fd LISTEN_FDS
   counts, as sd_listen_fds does. One that sets the count without the
   fds leaves those numbers free, and the program may have opened one of
   its own there since; only a listening socket passes item 2's check,
   but a listener of the program's own, as from `listen.unix`, would.
   Take inherited sockets before opening others.
6. On macOS it is an `UnsupportedError`: launchd hands a socket over by
   a named check-in (`launch_activate_socket`), not by these variables,
   and that route waits until it is proved on a Mac that launchd answers
   only the job's own process. On `--target node` it is a compile error: node can serve
   on a descriptor, but cannot check that it is a listening socket.

### Cleanups

`fs.removeOnExit(path)` and `p.stopOnExit()` each register a cleanup,
which the runtime runs when the program ends: a socket's or a lock's
path that should not outlive the program, or a helper process it
started. Each gives a `Cleanup`, which `now c.cancel()` takes back.

```lsc-check
fn main[fs, proc, listen, log]() -> null | IoError:
  path = "/tmp/ref-cleanups.sock"
  server <= listen.unix(path)!
  removal = fs.removeOnExit(path)!
  p <= proc.start("/bin/sleep", args: ["60"])!
  stop = p.stopOnExit()
  conn <= server.accept()!
  now conn.close()
  // This one keeps running after the program.
  now stop.cancel()
  null
```

1. When. The list runs once, in one of three places:
   1. when `main` has returned and every task has ended, after the
      Writers' flush and `main`'s error line;
   2. on an abort (the heap budget, the stack budget or a deadlock),
      after the abort's line and before its SIGKILL;
   3. on SIGHUP, SIGINT or SIGTERM, when `main` does not hold `signals`:
      the runtime catches the signal, runs the list, puts back the
      signal's default action and sends the signal again, so the program
      still ends by it and its parent sees that. A program that holds
      `signals` handles them itself, and its list runs when `main`
      returns.
   Nothing runs after a SIGKILL from outside, which no program can
   catch.
2. Order. Newest first, the reverse of registration, and each cleanup at
   most once. No code of the program runs, and the run allocates
   nothing.
3. `fs.removeOnExit(path)` needs `fs.write`, and waits for nothing (under
   a narrowing it only resolves the path's parent), so it takes no wait
   mark. At the end it removes whatever is at `path` then
   (a file, a link or a socket, but not a directory), as `fs.remove(path)`
   would at that moment under the capability the call had: under
   `fs.under(dir)`, the removal is checked again with links resolved, and
   nothing outside `dir` is removed. A path already gone is no failure.
   The call gives the error `fs.remove` gives for a path with a NUL byte,
   and, under a narrowing, refuses at once (a `SandboxError`) a path
   that, made absolute with its parent's links resolved, its last name
   as written, and with `.` and `..` taken out, lies outside it: a link
   in the path's middle that leads outside is refused here, and a link at
   its last name is the link itself (docs/m11-files.md, "Narrowing",
   item 7). An empty path is `NotFoundError("the path is empty")`.
4. `p.stopOnExit()` sends SIGTERM to the child, or to the group it leads
   (`group:`, `detach:`, `session:` or `pty:`), only while the runtime
   has not reaped it, so a pid the system gave to another process never gets the
   signal. It waits up to 1,000 ms for the child to end, then sends
   SIGKILL by the same rule.
5. A failed cleanup writes one line on stderr,
   `lsc: cleanup failed: remove <path>: <message>` or
   `lsc: cleanup failed: stop <pid>: <message>`, through scrub-on-write's
   scan, so a registered value in the path shows as `(secret)`. In a
   native program, after an abort or a signal a remove's line names no
   path, `lsc: cleanup failed: remove: <message>`: that exit takes no lock,
   so the registered set can't scan it; on node
   an abort's line names it, scanned. When `main` returned, a
   status of 0 becomes 1, and any other stays. After an abort or a
   signal, the program ends as it would have, and a line that stderr
   can't take at once (a full pipe, or a stopped terminal) is lost rather
   than waited for. So is a line for a stderr on a device other than a
   pseudo-terminal, where writing could wait. On macOS, where the runtime
   cannot open a second, nonblocking file onto the same pipe or terminal,
   a pipe, a FIFO, a socket, a terminal (pseudo or not) or any other
   device takes that line only when stderr's open file is already
   nonblocking (O_NONBLOCK), and may then take part of a long line; it
   loses the line otherwise, since no check beforehand can promise that a
   blocking write there does not wait. A file or a block device takes it
   as on Linux. The line of a cleanup that fails when `main` returns is
   written whole on both.
6. `now c.cancel()`: the cleanup never runs. A second cancel, or one
   after it ran, does nothing. Dropping a `Cleanup` value does not
   cancel it.
7. Targets. Native on Linux and arm64 macOS, and `--target node`. On
   macOS, item 5's line after an abort or a signal differs as it says;
   a SIGHUP, SIGINT or SIGTERM that comes during start-up, even one
   already pending when the program starts, runs the cleanups and ends
   the program on both. Node has two gaps. SIGHUP, SIGINT and SIGTERM end a
   node program at once, as before, and its cleanups do not run: node
   runs a signal's listener only between turns of its event loop, so a
   listener would keep a busy program from ending at all. And a stop
   sends SIGTERM and nothing more, since node cannot wait for a child as
   it exits.
8. A native program that registers a cleanup and does not hold `signals`
   blocks SIGHUP, SIGINT and SIGTERM in every thread but one of the
   runtime's, from its start, as one that holds `signals` does; during
   that start, until the runtime's thread exists, the main thread keeps
   them unblocked, and one that comes then, or was already pending, is
   handed to that thread. A child
   starts with them unblocked and at their default actions, as before,
   except one this program started with ignored, which stays ignored in
   the child too (native only; `proc.start`, item 1). A
   signal the program inherited ignored, as `nohup`'s SIGHUP or a
   background job's SIGINT, stays ignored, and no cleanup runs on it.
   One that comes as `main` returns still ends the program by that
   signal, not with `main`'s status: the exit leaves the cleanups to
   the runtime's thread once the signal's handler has run, or, on Linux,
   while the signal is pending at it; for one only seen pending, the exit
   waits for that thread to take it until 5 s have passed on the
   monotonic clock, so one sent to the main thread alone, which that
   thread never takes, delays the end by those 5 s, then the exit runs
   the cleanups and ends with `main`'s status. Known limits: a signal whose handler has not yet begun (a few
   instructions), and on macOS one still pending on that thread, can
   still lose to the exit.

### Terminals

`stdio.input.isTerminal()` tells a terminal from a pipe or a file, as C's
`isatty` does. `line <= stdio.prompt(question)` reads a line that echoes
("Prompts" in `lsc doc streams`). `x <= stdio.readSecret(prompt)` writes `prompt` to stderr,
reads one line from stdin with echo off, and gives it without its line
end:

1. Echo, line editing and the signal keys are off while it reads. The
   terminal's settings are back as they were before it returns, however the
   line ends, and a newline follows the prompt on stderr. Where they can't
   be put back (an error other than EINTR, such as EIO from a terminal that
   has hung up), the read gives `OtherIoError("I/O failed")`, with no line
   and no newline, and sends no SIGINT or SIGQUIT for a ^C or ^\ that ended
   it; the next `stdio.readSecret` restores the settings this one saved, and
   so does a `proc.exec` before the new program starts (it goes ahead where
   that fails again). These restoration-failure guarantees apply to native
   targets. Node currently does not report restoration failure. The
   settings are also back if the program ends while it reads:
   a runtime error in another task, or a SIGHUP, SIGINT, SIGQUIT or SIGTERM
   from outside. Another signal that ends it, such as SIGKILL, which no
   program can catch, leaves echo off; `stty sane` puts it back.
2. Return or a line feed ends the line, and so does ^D, which on an empty
   line gives `OtherIoError("end of input")`. Delete and ^H erase a character,
   ^U the line and ^W a word; ^V takes the next key as it is.
3. ^C and ^\ put the settings back, then send SIGINT or SIGQUIT to the
   program's process group, as the terminal would. A program lives on,
   and the read gives `OtherIoError("interrupted")`, when the signal
   does not end it: ^C while it holds `signals` and has not called
   `signals.stop()`, ^\ while its `signals.capture("quit")` is in force
   (called, and no `signals.stop()` since), or while a `terminal:`
   child lives. Natively only, it also lives on for either one it
   started with ignored, for ^\ it started with blocked, and for ^C it
   started with blocked when it holds no `signals` and registers no
   cleanup anywhere (a program that calls `fs.removeOnExit` or
   `p.stopOnExit` catches SIGINT from its start: Cleanups, item 8).
   Otherwise the signal ends it, as before.
4. Stdin that is not a terminal gives `UnsupportedError("standard input
   is not a terminal")`, with no prompt and nothing read: ask
   `isTerminal()` first to read a pipe instead. A line over 16384 bytes
   is an `OtherIoError`, as are "end of input" and "interrupted"; a line
   that is not UTF-8 is an `InvalidDataError`, and no room for the line
   in the memory budget a `TooLargeError`.
5. One secret read runs at a time. A second one that starts while
   another waits, in another task, gives `InvalidError("another secret
   read is in progress")` at once, with no prompt and
   nothing read: it does not wait its turn. Read secrets one after
   another.
6. Native and node both run it. On node, ^S and ^Q are bytes of the line,
   since node's raw mode also turns flow control off.

```lsc-check
fn main[log, stdio]() -> int in 0..255:
  if not stdio.input.isTerminal():
    log.error("run this on a terminal")
    return 1
  secret <= stdio.readSecret("Password: ")
  if secret is IoError:
    log.error(secret.message)
    return 1
  log(f'read ${secret.length()} characters')
  0
```

### Host facts

None of items 1 to 7 waits; item 8's four reads each wait. A variable counts only when it is not empty and
under 4096 bytes. Each path loses its trailing slashes (`/` stays `/`),
and none is checked to exist.

1. `env.cwd()`: the working directory, links resolved, as getcwd(3) gives
   it. One removed, or of PATH_MAX bytes or more (1024 on macOS, 4096 on
   Linux), is an `IoError`.
2. `env.homeDir()`: `$HOME`, else the account's home (`/etc/passwd` on
   Linux), else a `NotFoundError`. On macOS an account that only Directory
   Services keeps has no `/etc/passwd` line, and a program calls nothing in
   libSystem to ask for it, so its home is `/Users/<login name>` for the
   session's login name, or, with no session of its own (a launchd job, a
   sandboxed process, a shell a root process started), the one folder
   under `/Users` the user owns that holds a `Library` folder the user
   owns, neither a symlink; with none or several, it is the
   `NotFoundError`. A home outside `/Users` needs `HOME`. `lsc run --os-sandbox` finds the account's own
   folder the same way.
3. `env.configDir()`: an absolute `$XDG_CONFIG_HOME`, else the home's
   `.config`, on macOS too (XDG, not `~/Library/Application Support`);
   with neither, a `NotFoundError`.
4. `env.tempDir()`: `$TMPDIR`, else `/tmp`; never an error.
5. `env.hostname()`: the host's name, as gethostname(3) gives it.
6. `env.cpuCount()`: how many CPUs this process may use, at least 1.
   1. On Linux it is the smaller of sched_getaffinity(2), which `taskset`
      and a cgroup's CPU set lower, and the cgroup CPU quota, which a
      container's `--cpus` or systemd's `CPUQuota=` sets.
   2. The quota is read as Rust's `std::thread::available_parallelism`
      reads it. `/proc/self/cgroup` names the group: a cgroup v1 `cpu`
      line wins over the v2 `0::` line. At the group and at each parent up
      to the mount root, `cpu.max` (v2) or `cpu.cfs_quota_us` over
      `cpu.cfs_period_us` (v1) gives the whole CPUs, rounded down, and the
      smallest counts. `max` or -1 is no quota.
   3. A quota under one CPU still counts 1. A file that cannot be read
      counts as no quota.
   4. On macOS it is the online CPUs.
   5. Node gives the smaller of `os.availableParallelism()` and the same
      quota, read with the same rule. Under node's `--permission` without
      read access to `/proc` and `/sys`, node gives libuv's count alone.
   6. The task scheduler's own worker count still follows the affinity
      alone.
7. `env.platform` and `env.machine` need no capability and take no `()`.
   Comparing one with another word is an error that names the right one.
   Node on another OS or CPU gives node's own name, such as `"win32"`;
   `--target aarch64-none` refuses both.
8. `env.host` is the leaf of `env` that reads
   the host and none of the environment's entries: `env.hostname()`,
   `env.cpuCount()` and the four reads below need it, and whole `env`
   holds it, so a function that lists `env` keeps them all. A watcher
   that lists `[env.host]` sees the host's memory and load but no
   variable, token or home. `lsc run --grant env.host` grants
   `main` that alone, and under `--os-sandbox` it may read
   /proc/meminfo, /proc/loadavg, /proc/stat and the cgroup2 mount it
   sees (`proc.grantsOf(["env.host"], ...)` gives `env_host`). Each of the four waits, returns its error as
   an `IoError`, and is native only: on node it is a compile error that
   names it. A read that does not parse is an `InvalidDataError` that
   names the file and the field, never a zero. Each call reads once and
   gives a copy.
   1. `env.memory()` gives a `HostMemory`, in bytes. On Linux
      /proc/meminfo's `MemTotal`, `MemAvailable` (a kernel before 3.14
      has none, which is an error), `SwapTotal` and `SwapTotal` less
      `SwapFree`, with `pressure` null. On macOS `hw.memsize`; the free,
      purgeable and file-backed pages (`vm.page_free_count`,
      `vm.page_purgeable_count`, `vm.page_pageable_external_count`) times
      the page size, about what Activity Monitor leaves out of "Memory
      Used"; `vm.swapusage`'s total and used; and
      `kern.memorystatus_vm_pressure_level` as `"normal"`, `"warn"` or
      `"critical"`, null where the kernel has none.
   2. `env.load()` gives a `LoadAverages`: the 1, 5 and 15-minute load
      averages, /proc/loadavg's first three fields on Linux and
      `vm.loadavg` on macOS.
   3. `env.bootMs()` gives when the host booted, in ms since 1970:
      /proc/stat's `btime`, in whole seconds, on Linux, and
      `kern.boottime` on macOS.
   4. `env.limits()` gives a `HostLimits`, this process's cgroup v2
      limits on Linux. `/proc/self/cgroup`'s `0::` line names the group
      and `/proc/self/mountinfo` the cgroup2 mount that holds it, as the
      task scheduler's worker count finds them; at the group and each
      parent up to that mount's root (a container's own group, under a
      cgroup namespace or a mount of part of the tree),
      `memoryMaxBytes` is the least `memory.max`, `cpuQuotaUs` and
      `cpuPeriodUs` the `cpu.max` that gives the fewest CPUs, and
      `pidsMax` the least `pids.max`; `memoryCurrentBytes` is the
      group's own `memory.current`. A limit of `max` is `int.max`, so
      `min` and comparisons need no special case. A field is null where
      it is unknown: on macOS, under cgroup v1 alone or with no cgroup2
      mount that holds the group, or where no level has the file, as
      where its controller is not enabled. Null never means unlimited:
      test `is int` before you use one. A file that fails to read for any
      other reason, a path too long to open, or a group the process left
      while the files were read, is the call's `IoError`, never a
      dropped level: the whole walk is one read under one membership. So
      is a `/proc/self/cgroup` that fills 4,096 bytes before its `0::`
      line ends, or with none in them (a host with many cgroup v1
      hierarchies): the line may lie past them, so it is not "none".


```lsc
// run: lsc run --dev main.lsc
fn configFile[env](app: str) -> str | IoError:
  dir = env.configDir()
  if dir is IoError: return dir
  dir + "/" + app + "/config.json"

fn main[env, log]():
  print(configFile("myapp") is str)
  print(env.platform == "darwin" or env.platform == "linux")
  workers = env.cpuCount()
  print(1000 / workers > 0)
```

```output
true
true
true
```

```lsc-error
fn main[log]():
  if env.platform == "macos":
    print("mac")
// error: `env.platform` is never "macos"
// fix: `env.platform == "darwin"`; `env.machine` is "arm64" or "x86_64".
```

Item 8's reads, with null kept apart from a number:

```lsc
// run: lsc run --dev main.lsc
fn main[env.host, log]():
  m <= env.memory()
  if m is HostMemory: print(m.availableBytes <= m.totalBytes)
  l <= env.limits()
  if l is HostLimits:
    cap = l.memoryMaxBytes
    if cap is int:
      // A number, or `int.max` for `max`, no limit.
      print(cap > 0)
    else:
      // Null is unknown (macOS, cgroup v1): not "no limit". Don't treat
      // it as one; ask another way, or say it is unknown.
      print(true)
```

```output
true
true
```

### Changed entries: `env.with`

The environment is a snapshot with no setter. To run code under test with `HOME` or `TMPDIR` changed, pass
it an `env` that sees the snapshot with those entries set:

```lsc
fn where[env]() -> str | IoError:
  home = env.homeDir()!
  f'${env.get("APP_MODE")! ?: "prod"} ${home} ${env.tempDir()}'

fn main[env, log]() -> null | IoError:
  shown = where[env.with(["APP_MODE=test", "HOME=/tmp/app-home", "TMPDIR=/tmp/app-tmp/"])]()
  log(shown!)
  null
```

```output
test /tmp/app-home /tmp/app-tmp
```

1. `env.with(entries)` goes only in a call's capability list, and only
   on a whole `env`: the caller must hold `env`, and a function that does
   not is told so. It substitutes values rather than passing less, so it
   is not a narrowing and gives no new authority: a holder of `env` and
   `proc` could already give a child any environment with `env:`.
2. Each entry is `"NAME=value"`, or an f-string whose text before its
   first `${` holds `NAME=`, as `f'TMPDIR=${dir}'`: the list is written
   out in the call, so each name is checked when the program compiles. A
   name is one or more bytes before the first `=`, with no NUL; a value
   may be empty (`"NAME="`) and may hold `=`. An entry with no `=`, an
   empty name, a NUL in its written text, a name set twice, or a list
   given as a variable, a spread or a `for` is a compile error. A value
   computed at run time that holds a NUL reads back as it is; a child
   that would inherit it fails to start with an `IoError`, as an `env:`
   entry with a NUL does.
3. It sets entries and removes none: there is no unsetting a name. Set it
   to empty, or give the code under test an `env` from a caller that runs
   under a real environment without it.
4. Under it, `env.get(name)` and `env.getRaw(name)` give the value of the
   entry that sets `name`, else the snapshot's; `env.list()` gives the
   snapshot's entries that no `with` sets, in their order, then the
   entries each `with` sets, as `proc.start` puts `env:`'s entries after
   the inherited ones. `env.homeDir()`, `env.configDir()` and
   `env.tempDir()` read `HOME`, `XDG_CONFIG_HOME` and `TMPDIR` the same
   way, by "Host facts" above. `env.cwd()`, `env.hostname()`,
   `env.userName()` (the account's name, from `/etc/passwd`) and
   `env.cpuCount()` are not the environment's, and no `with` changes
   them.
5. A `with` of a `with` sees both: `inner[env.with(["A=2"])]()` inside a
   function that got `env.with(["A=1", "B=1"])` sees `A=2` and `B=1`.
   A task started with it, as `task f[env.with([...])]()`, sees it too.
6. A child that `proc.start` or `proc.output` starts with `inherit:`,
   and the program `proc.exec` runs in this process's place with
   `inherit:`, while the caller holds a changed `env` gets the changed
   entries, never the real ones: `inherit: true` starts from the
   environment `env.list()` gives, then applies `unset:` and `env:`, and
   an `inherit:` list passes the names it lists from that environment.
   So a test that changes `HOME` or `TMPDIR` cannot have its children
   write to the real ones.
7. `fs.makeTempDir` needs no `env`, so it uses this process's own
   `$TMPDIR` (or `/tmp`), never a `with`'s: to make one under a changed
   `TMPDIR`, call `fs.makeTempDir(prefix, dir: env.tempDir())`.
8. Native only: `--target node` refuses it at compile time, with a help
   line. `--grant` takes no `env.with`.
9. A program that makes an `env.with` anywhere passes `env` as a value
   at run time, as a program that narrows passes its narrowings, so the
   places where lsc carries no narrowed capability yet refuse it there
   too: a type's own `text`, `equals`, `compare` or `hash` that holds
   `env` gives "lsc has no narrowed capability in a method that an
   operator, a map key or a text piece calls yet". A closure carries its
   own copy of the changed `env`, in a program that splits `mem` too. A
   program with no `env.with` builds as before.

## Keychain: the `keychain` capability (macOS)

`keychain.get`, `keychain.set` and `keychain.remove` keep secrets in the
login keychain of macOS, each a generic password found by a service and
an account (Keychain Access shows them as "Where" and "Account"). Only a
native macOS build runs them: there, a program that names `keychain`
links Apple's Security framework, a temporary exception to no foreign
code until the keychain is reached over Mach messages. The test
checks this example, but does not run it:

```lsc-check
fn token[keychain](account: str) -> str | null | IoError:
  secret <= keychain.get("myapp", account)
  if secret is Bytes: return secret.textLossy()
  secret

fn main[keychain, log]() -> null | IoError:
  await keychain.set("myapp", "ada", "s3cret")!
  t <= token("ada")
  secret = t!
  if secret is str: log(secret)
  gone <= keychain.remove("myapp", "ada")
  removed = gone!
  log(f'removed: ${removed}')
  null
```

1. `get` gives the secret's bytes, or null when no item has that service
   and account. `set` adds the item, or replaces the secret of the one
   there; it takes a `str`, stored as its UTF-8, or `Bytes`. `remove`
   gives true, or false when there was no item. The service may not be
   empty, and neither the service nor the account may hold a NUL byte
   (`"\u{0}"`): each is an `InvalidError`, since the
   keychain would cut the name at the NUL and reach another item. The
   account may be empty. When another program replaces or removes the
   item during a `get` or a `set`, the call tries again, up to three
   times in all.
2. Each call waits, with no deadline: `x <= keychain.get(...)`. So does a
   call of a function that holds `keychain`. A program's keychain calls
   run one at a time, in the order they came, on a thread of their own:
   Security.framework deadlocks when one thread removes an item while
   another reads or replaces it. A slow call delays the program's other
   keychain calls, never its files, processes or sockets. Each waiting
   call holds a copy of its names, and a waiting `set` one of its secret,
   outside the `--memory` budget until it runs or its task leaves.
3. `within` and `h.cancel()` end a task's wait at once, as they end a
   channel's, whether its call still waits its turn or runs. A call that
   still waits its turn then never runs. A running call cannot be cut
   short: the keychain's thread finishes it, so a `set` or a `remove`
   whose task stopped may still take effect, and a `get`'s secret is
   dropped. A call that the keychain never answers holds that thread, so
   every later keychain call of the program waits behind it until it
   ends, and only a new process gets past it. A long-running program puts
   each call under `within`, as `r <= within(ms: 2000, token("ada"))`.
4. No call ever asks the user. Where macOS would show a dialog, the call
   gives a `PermissionError` instead.
5. The keychain knows a program by its code signature. lsc signs an
   Apple Silicon build ad hoc, as Apple's linker does, under its file's
   name (`-o build/app` gives `Identifier=app` in `codesign -dvvv`), so
   each build that changes the binary is a new program to the keychain,
   and may not use the items an earlier build made: `get`
   and `set` give errSecAuthFailed and `remove` errSecInvalidOwnerEdit,
   each a `PermissionError`, and the item stays as it was. A
   byte-identical rebuild keeps access; the same program built under
   another file name is not byte-identical, and neither is one `lsc run`
   keeps, which it builds as `program`. To keep it across builds, sign the
   program with one identity and identifier each time, as
   `codesign -f -s "<identity>" -i com.example.myapp prog`. Items made by
   `/usr/bin/security` are its own: remove one with
   `security delete-generic-password -s <service> -a <account>`, then
   `keychain.set` it from the program.
6. A native build on Linux, `--target node`, `--target js`, `--target
   dom` and `--target aarch64-none` refuse a program that names
   `keychain` (C7): no target fakes a keychain. A native `lsc check`
   checks it on any host; `lsc check --target node` and `lsc check
   --target dom` refuse it, as their builds do. This holds even for a call
   behind `if env.platform == "darwin":`, so a program that must also
   build for Linux keeps its keychain code in a macOS-only program.
7. `keychain` has no narrowings yet: `f[keychain.only("myapp")](x)` is an
   error; pass `keychain`.
8. A lookup in a running program is far faster than running `security
   find-generic-password`, which starts a process each time: a miss over
   100 times as fast, and a hit 15 to 20 times. The times grow with the
   machine's load. For example, on an M5 Pro Mac at a load average of 6
   to 8, a miss took 0.07 ms, a hit 0.6 ms and a `set` 3.8 ms, against 9
   ms for a miss by `security` and 11 ms for a hit.

An error's message names the status as Security.framework's `SecBase.h`
does, with its number:

```
keychain: this program is not on the item's access list; to the keychain, each build of a program is a new program (errSecAuthFailed, -25293)
```

| Status | `kind` |
| --- | --- |
| errSecAuthFailed, errSecInteractionNotAllowed (a locked keychain), errSecInvalidOwnerEdit, errSecUserCanceled, errSecMissingEntitlement | `"permission"` |
| errSecDuplicateItem | `"exists"` |
| errSecParam, an empty service, and a NUL byte in the service or the account | `"invalid"` |
| errSecInvalidRecord (another program changed the item during each of three tries), errSecNoDefaultKeychain, errSecNoSuchKeychain, errSecNotAvailable, errSecAllocate, any other | `"other"`, with Apple's text for a status it does not name |

```lsc-error
fn main[keychain]():
  secret = keychain.get("myapp", "ada")
// error: `keychain.get` waits for the keychain; write `secret <= keychain.get("myapp", account)`
```

```lsc-error
fn token[keychain](account: str) -> Bytes | null | IoError:
  secret <= keychain.get("myapp", account)
  secret

fn main[keychain]():
  t <= token[keychain.only("myapp")]("ada")
// error: `keychain` has no narrowings yet, so `keychain.only` is not one: pass `keychain`
```

## Streams: reading and writing lines

`r = s.reader()` makes a buffered `Reader` of any Stream that reads:
`stdio.input`, a socket from `net.connect`, `net.unix` or `l.accept()`,
or a child's `p.stdout` or `p.stderr`. It does not wait, and needs no
capability: whoever holds the Stream may read it.

| Method | Returns |
| --- | --- |
| `line <= r.readLine()` | `str \| End \| IoError`: the next line, without its `\n` or `\r\n`; a last line with no line end too, then `End` |
| `piece <= r.readUntil(d)` | `Bytes \| End \| IoError`: the bytes before the next delimiter `d`, a byte (`uint8`, as `0`) or `Bytes` (as `"\r\n\r\n".bytes()`); the delimiter is read and dropped; `End` at the Stream's end. Bytes that the end cut off before a delimiter are no piece: they give a `ClosedError` and stay for `readAll`, so a frame that a peer cut short never reads as a whole one |
| `data <= r.readAll()` | `Bytes \| IoError`: every byte to the Stream's end; empty after the end |
| `text <= r.readText()` | `str \| IoError`: `readAll`, then strict UTF-8, as `fs.readTextStrict` |
| `line <= r.readLineLossy()`, `text <= r.readTextLossy()` | `readLine` and `readText` with U+FFFD in place of each sequence that is not UTF-8, as `b.textLossy()`; never an `InvalidDataError` |
| `for line in r.lines():` | each line, as `readLine` gives it, as `str \| IoError`; `End` ends the loop, and an error is the last item |

```lsc
// run: lsc run --dev main.lsc
fn main[proc, log]() -> null | IoError:
  started <= proc.start("/bin/sh", args: ["-c", "printf 'one\\r\\ntwo\\nthree'"])
  child = started!
  r = child.stdout.reader()
  first <= r.readLine()
  print(first)
  for line in r.lines(max_bytes: 4096, timeout_ms: 10000):
    print(line!)
  last <= r.readLine()
  print(last)
  code <= child.wait()
  print(code!)
  null
```

```output
one
two
three
End
0
```

Line by line from standard input: `readLine` gives
`str | End | IoError`. This `main` returns only an exit status,
`-> int in 0..255`, so it returns 1 for an `IoError`; with
`-> int in 0..255 | IoError` it could pass the error up with `!` instead.

```lsc
fn main[stdio, log]() -> int in 0..255:
  r = stdio.input.reader()
  let count = 0
  while true:
    line <= r.readLine()
    if line is End: break
    if line is IoError: return 1
    if line != "": now count = count.add(1, saturate)
  log(count)
  0
```

```output
0
```

1. Each method takes the labels `max_bytes:` and `timeout_ms:`, each
   optional, after any delimiter, in either order:
   `line <= r.readLine(timeout_ms: 5000, max_bytes: 4096)`. Their values
   are computed in the order written.
2. `max_bytes:` caps a line or piece, 1048576 (1 MiB) by default, or a
   whole `readAll` or `readText`, 16777216 (16 MiB) by default. A longer
   one gives a `TooLargeError`, as in "a line is over 4096
   bytes". While it reads one, the Reader holds no more than the cap and
   one read of the Stream (64 KiB), so a peer that never sends a newline
   cannot fill memory. The over-long line or piece is dropped through its
   delimiter, as it comes: the next call reads the one after it. For
   `readAll` and `readText`, the rest of the Stream is the over-long
   piece: the next call drops every byte to the end, so `readAll` then
   gives empty Bytes and `readLine` gives `End`.
3. `timeout_ms:` is a deadline for the whole call, however many reads of
   the Stream it takes: a line that trickles in a byte at a time cannot
   hold it longer. A call that misses it gives a `TimedOutError`, and the
   bytes it read stay for the next call: no byte is
   lost. `timeout_ms: 0` takes a line that has already come, and waits
   for none. `r.lines(timeout_ms: t)` gives the whole loop one deadline,
   from its first line.
4. The other errors are the Stream's, as `s.read` gives them, and
   an `InvalidError` for a cap or deadline below 0 or an empty
   delimiter, which reads nothing. A line that is not UTF-8 gives an
   `InvalidDataError`, "invalid UTF-8 at byte n" with `n`
   counted from the line's start, and the next call reads the next line.
   A character that
   two reads split is whole in the line: a Reader decodes a line or a
   whole read at once.
5. A Reader is a handle, as a Stream is: a copy, a function's argument or
   a task's, reads the same bytes, and two tasks that read at once take
   turns. A call's deadline counts from the call, but while another task
   reads the same Reader, the call waits for that read to end, however
   long it takes; then it has what is left of its deadline, and with none
   left it takes what is already read, or gives a `TimedOutError`. Once a
   Reader has read a Stream, read the Stream only through it: the Reader
   holds bytes that it read ahead. It has no fields.
6. `while line <:= r.readLine():` does not compile: `<:=` waits for a
   `null`, and a Reader ends with `End`. Loop with `for line in r.lines():`.
7. A Reader has no `readExact(n)` yet, so a body framed by its length
   (`Content-Length:`, as LSP, MCP and HTTP send) cannot be read through
   one: read such a protocol from the Stream itself, with `s.read`.
8. A call looks for its delimiter only in the bytes not yet given, from
   where the last search for it stopped, so a program that mixes
   delimiters, as `readUntil(61)` then `readLine()` for `key=value`
   lines, reads each byte about once.
9. Native and node both run it.
10. A call in a task that `h.cancel()`, `within` or a failing sibling
    stops ends its read as any wait does, gives the Reader back, and the
    task stops after the call. The bytes the call had read, and those a
    read gave as the stop came, stay for the next call: no byte is lost.
    A call still waiting for its turn (item 5) gives up that wait, and
    the call that has the turn goes on. A line that a call has already
    given when the stop comes is dropped with the task's other values,
    as a received value is ("Tasks, channels and services", item 7).

### Writers

`w = s.writer()` makes a buffered `Writer` of any Stream that writes:
`stdio.output`, `stdio.error`, a socket, or a child's `p.stdin`. It holds
what is written to it, and writes it to the Stream in one write when it
fills. It does not wait, and needs no capability.

| Method | Returns |
| --- | --- |
| `await w.write(bytes)!` | `null \| IoError`, waits: the bytes, after those it holds |
| `await w.writeText(text)!` | `null \| IoError`, waits: the text's UTF-8 bytes |
| `await w.writeLine(text)!` | `null \| IoError`, waits: the text's UTF-8 bytes and `\n` |
| `r <= w.flush()` | `null \| IoError`, waits: every byte it holds, to the Stream |

```lsc
fn main[stdio]() -> null | IoError:
  w = stdio.output.writer()
  let i = 0
  while i < 3:
    await w.writeLine(f'line ${i}')!
    now i = i + 1
  r <= w.flush()
  r!
  await w.writeLine("written at exit")!
  null
```

```output
line 0
line 1
line 2
written at exit
```

1. `s.writer()` holds up to 65536 bytes (64 KiB), and
   `s.writer(buffer_bytes: n)` up to `n`, from 0 to 16777216 (16 MiB).
   `buffer_bytes: 0` writes each call's bytes at once. The label was
   `size:` until the naming rulings of Nov 5; `lsc fix` renames it. The buffer grows to its size as bytes come: a Writer
   that holds one short line holds a short buffer. A write costs the same
   at any size.
2. A call whose bytes do not fit beside those held writes the held ones
   first; bytes longer than the whole buffer then go straight to the
   Stream. A call's bytes are never split by another task's: two tasks
   that write one Writer take turns.
3. A failed write of the Stream drops the bytes held, and the Writer is
   done: every later call gives the same `IoError`, as Go's
   `bufio.Writer` does.
4. When `main` returns, before its error, if any, is written, each Writer
   that holds bytes writes them, in the order the Writers first held
   bytes after their last flush. A `main` that stopped at a wait, as it
   does when it waits for a task that was cancelled, writes them too,
   before `CancelledError: cancelled` ("Tasks, channels and services", item
   7). A failure there makes the exit status nonzero. A failed write of
   `stdio.output` or `stdio.error` there counts as any other failed write
   of them (item 5). Any other Stream's failure, a broken pipe of a
   socket or of a child's `p.stdin` among them, gives 1, after two lines
   on stderr: `a Writer's held bytes at exit: `, the member's name, `: `
   and its message, and a `help:` line. A nonzero status that `main`
   gives stays. A program that a runtime error or a signal ends writes
   nothing it holds: flush first.
5. A failed write of standard output or standard error, while the
   program runs or at exit, by any route (`print`, `log.out`, `log.err`,
   a Stream's write, a Writer's call or its write at exit), makes the
   exit status nonzero when `main` gives none of its own ("Program
   shape", item 6). The first one decides: 141 for a broken pipe (EPIPE),
   as `program | head -1` gives once `head` has gone, the status a shell
   shows for a program that SIGPIPE ended, with nothing written; 1 for
   any other failure, after one line on stderr, `a write to standard
   output failed: IoError: ` and its message. The call still gets its
   `IoError` (`await w.writeLine(s)!` and `await log.out(x)!` pass it up),
   a Writer that failed holds nothing at exit, `print` loses the line, and
   the program runs on: handling the error does not clear the status.
6. A Writer that holds bytes keeps its Stream open, and its buffer, until
   a flush empties it or the program ends: the program keeps a list of
   them for the writes at exit. So a socket or a `p.stdin` written
   through a Writer and dropped without a flush stays open: its peer sees
   no byte and no end until the program ends, and a server that forgets
   to flush each connection's Writer keeps each connection. Flush before
   you drop or close the Stream: `r <= w.flush()`, then `now s.close()`.
7. A Writer is a handle, as a Stream is: a copy writes to the same
   buffer. It has no fields and no `close`: flush it, then close the
   Stream. A write of the Stream itself, `print` or `log.out` for
   `stdio.output`, or `log.err` for `stdio.error`, goes ahead of what a
   Writer holds: write each Stream one way.
8. Native and node both run it.
9. A call in a task that `h.cancel()`, `within` or a failing sibling
   stops gives the Writer back, and the task stops after the call; the
   Writer's next call, and its write at exit, go on. A call that the stop
   reaches before it has its turn writes nothing. A write of the Stream
   that the stop ends is no failure (item 3), and keeps the bytes it did
   not write, all of them for a full pipe: the earlier calls said those
   bytes were written, so the Writer holds them, after any that went, and
   the next call, a flush or the write at exit writes them. With
   scrubbing enabled, progress counts source bytes accepted by the scrub,
   including held or owed bytes. The Writer retains unaccepted bytes;
   accepted bytes may leave during a later release after timeout. So with
   `program | (sleep 3; wc -l)`, every line whose `writeLine` returned
   `null` arrives, whole and in order. A call's own bytes that go
   straight to the Stream (item 2) are kept the same way once some of
   them went, so the peer gets all of them; a call that the stop reaches
   before any went writes none. On node, a socket or a child's `p.stdin`
   takes all of a write's bytes at once and sends them before any later
   write, as after a timed-out `s.write`, so the Writer keeps none of
   them; closing that Stream drops those not yet sent.

### Prompts

`line <= stdio.prompt(question)` writes `question` on stderr, then reads
one line of stdin. It needs `stdio`.

```lsc-check
fn main[stdio, log]() -> null | IoError:
  while true:
    name <= stdio.prompt("Name? ")
    if name is End: return null
    log("hello, " + name!)
  null
```

1. It gives the line without its `\n` or `\r\n`, a last line with no
   line end too, then `End`, as a Reader's `readLine` does. The line is
   strict UTF-8: other bytes give an `InvalidDataError`. An empty
   question writes nothing.
2. A line over 16384 bytes gives a `TooLargeError`, and the next
   prompt reads the line after it. For a longer line, a deadline or many
   lines, read `stdio.input` through a Reader.
3. It reads a byte at a time, so it takes no byte after the line: a later
   prompt, `stdio.input.read` or Reader reads on from the next line. The
   other way round does not hold: a Reader of `stdio.input` reads ahead,
   so a prompt after one skips the lines that the Reader holds. Once a
   program makes a Reader of `stdio.input`, read every line through it.
4. The line echoes as it is typed: for a password, use
   `stdio.readSecret` ("Terminals" in `lsc doc capabilities`).
5. Two tasks' prompts take turns.
6. Native and node both run it.
7. A prompt has no deadline of its own. Under `within`, or in a task
   that `h.cancel()` or a failing sibling stops, it ends at the stop and
   gives the prompts' turn back. The part of the line it read stays: the
   next prompt writes its question and reads on from there, so `ab`, a
   stop, then `c` and a line end give the next prompt `abc`.

## Files: the `fs` capability (`lsc doc fs`)

```lsc
// run: lsc run --dev main.lsc
fn main[fs, log]() -> null | IoError | TreeError:
  made <= fs.makeTempDir("ref-files-")
  root = made!
  await fs.makeDirs(root + "/conf/app")!
  await fs.writeAtomic(root + "/conf/app/key", "secret", mode: 0o600)!
  key <= fs.info(root + "/conf/app/key")
  print((key!.mode == 0o600).text())
  await fs.writeText(root + "/a.txt", "hello")!
  await fs.symlink(root + "/gone", root + "/dangling")!
  for name in ["a.txt", "missing", "a.txt/inner", "dangling"]:
    found <= fs.exists(root + "/" + name)
    print(name + ": " + found!.text())
  info <= fs.info(root + "/a.txt")
  file = info!
  print(file.kind + " " + file.size.text() + " " + file.mine.text())
  link <= fs.info(root + "/dangling")
  print(link!.kind)
  gone <= fs.info(root + "/missing")
  if gone is IoError: print(gone.message)
  await fs.copyFile(root + "/a.txt", root + "/b.txt")!
  again <= fs.copyFile(root + "/a.txt", root + "/b.txt")
  if again is IoError: print(again.message)
  for entry in fs.walk(root):
    if entry is DirEntry: print((entry.path.slice(root.length(), entry.path.length()) ?: "") + " " + entry.info.kind)
  await fs.removeTree(root)!
  null
```

```output
true
a.txt: true
missing: false
a.txt/inner: false
dangling: true
file 5 true
link
not found
already exists
/a.txt file
/b.txt file
/conf dir
/conf/app dir
/conf/app/key file
/dangling link
```

1. `fs.exists(path)` is `bool | IoError`. It is `false` only when nothing
   is at `path` (`not found`: ENOENT, or ENOTDIR for a path under a file).
   Every other failure stays an `IoError`: `permission denied` for a
   directory the program cannot search, or a path outside `fs.under`. Do
   not treat any `IoError` from `fs.info` as "missing".
2. `fs.info(path)` is `FileInfo | IoError`. `kind` is `"file"`, `"dir"`,
   `"link"`, `"socket"` or `"other"`; `mode` is the permission bits, in
   `0..0o7777`; `mine` is whether this user owns it, and `rootOwned`
   whether root does; `size` is in bytes; `modified` is seconds since
   1970, `modifiedMs` milliseconds, the unit of `clock.nowMs()`, and
   `modifiedNs` nanoseconds, each rounded down; `device` and `inode`
   identify the file; `uid` and `gid` are its owner's and group's ids,
   `links` its count of names, and `changedNs` its status change time
   (st_ctim) in nanoseconds. `f.info()` on a FileHandle, and `d.info()`
   and `d.infoAt(name)` on a DirHandle, give the same from a held
   descriptor (docs/file-handle.md, "Held identity"). A missing path is an
   `IoError` whose message is `not found`. A read of a missing file is a
   `NotFoundError` too, but native `fs.readTextStrict` gives it the
   message `file I/O failed`: to say "missing", test
   `e is NotFoundError`, not its `message`. `modifiedMs` is in
   -9223372036855..9223372036854 (the `int` nanoseconds' span in
   milliseconds), which holds `clock.nowMs()`'s 0..9223372036854, so
   `clock.nowMs() - info.modifiedMs > 10000` needs no overflow check. A
   `FileInfo` literal, such as a test's fake, gives every field but
   `modifiedMs`, which it derives from `modifiedNs`, rounded down.
3. Neither follows a link at `path` itself (lstat): a link is `kind`
   `"link"`, and a dangling link exists. Links in the parent are
   followed. To ask whether a link's target exists, write
   `real <= fs.realPath(path)`, which follows every link; for the
   target's `FileInfo`, write `fs.info(path, follow: true)`. On Linux
   that crosses /proc's links whose text is no path, as stat(2) does:
   `fs.info("/proc/self/ns/net", follow: true)` is the namespace itself,
   whose `inode` every process in it shares, where the link's text is
   `net:[4026531992]`. A link's own
   `mode` is the operating system's: always `0o777` on Linux, and on
   macOS the bits the umask left when the link was made (`0o755` with the
   usual `022`). So `fs.walk` and `fs.listInfo` give a link's `mode`
   differently on the two, the same on native and node.
4. Under `fs.under(p)`, a path missing inside `p` is `false`, even when a
   directory on the way to it is missing too; a path that leads out of
   `p` is a `SandboxError`, "permission denied", whether or not anything
   is there.
5. Checking then acting races with other processes. To create a file only
   if nothing is there, write `fs.writeText(path, text, createNew: true)`.
6. `f.sync()` on a FileHandle is `fsync`; `f.sync(full: true)` is
   `F_FULLFSYNC` on macOS, which also flushes the drive's cache, and the
   same as `f.sync()` on Linux. `fs.syncDir(path)` is always the full one
   on macOS, since making a rename last is all it is for. A native build on
   Intel macOS refuses `fs.open`, `fs.syncDir` and FileHandle methods: build
   with `--target node` there. docs/file-handle.md, "Durability".
   `f.lock` and `f.unlock` are a compile error on `--target node`, which
   has no byte-range lock: a lock that locked nothing would let two
   writers in at once. So are `f.flock` and `f.unflock`, flock(2)'s
   whole-file lock, which a shell's `flock -w 60` on the same file
   excludes; on a local Linux file system a flock and an fcntl `lock`
   never exclude each other, while on NFS or SMB (flock(2)) and on macOS
   they can, so use one kind per lock file.
   A DirHandle renames, removes and lists the names in the directory it
   holds: `d.rename(from, to)` is renameat(2), which replaces an existing
   `to` in one step; `d.remove(name)` removes a file, or a link itself,
   and refuses a directory (`IsDirError`); `d.list()` gives the names,
   sorted, as `fs.list` does, through an open file description of its
   own, so the held one never moves. When the rename or unlink call
   itself fails with EIO or EINTR, the name may or may not have changed:
   the error is an `UncertainError`, and the call is never retried. Every
   other failure is definite, with its usual member. `remove`'s check and
   its unlink are two calls, so share a directory under your own lock
   (`f.flock`). docs/file-handle.md, "Names in a held directory".
7. `fs.makeDirs(path)` makes the directory and each missing parent, as
   `mkdir -p` does, and is `null` when it is already there (a link to a
   directory counts). Something else at `path` is an `ExistsError`,
   "already exists"; something else at a parent is a `NotDirError`, "not
   a directory". Each directory it makes is 0777 less the umask, or
   exactly `m` with `fs.makeDirs(path, mode: m)`; one already there keeps
   its mode. Unlike `mkdir -p`, it does not add the owner's `wx` to the
   parents it makes, so under a umask that removes them (such as `0o277`)
   it fails at the second new directory, `permission denied`: write
   `mode: 0o700` there. Calls at once that make one tree all succeed, under
   `fs.under` too. `fs.makeDir(path, mode: m)` makes one directory, whose
   parent must exist.
8. `fs.writeAtomic(path, data)`, with `data` a `str` or `Bytes`,
   replaces the file whole: it writes a new file in the same directory,
   syncs it, renames it over `path` and syncs the directory, so a reader,
   a crash or a power cut sees the old file or the new one, never a part.
   Both syncs are `F_FULLFSYNC` on macOS. The new file is 0666 less the
   umask, or exactly `m` with `fs.writeAtomic(path, data, mode: m)`; the
   old file's mode, owner and other links are not kept, and a link at
   `path` is replaced, not followed. A failure removes the new file and
   leaves the old one, but for a failed sync of the directory, which
   comes after the rename. A crash or power cut before the rename can
   leave the new file behind as `.<name>.tmp-` and 16 letters, which
   later calls neither use nor remove. Under node's `--permission`, which
   disables `fsync`, it fails with `sync is disabled under node
   --permission`.
9. Text is strict UTF-8, as `b.text()` is, but reading it fails with an
   `IoError`, as every read does: `fs.readTextStrict` gives an
   `InvalidDataError`, "invalid UTF-8 at byte n" with the
   path, for a file that is not UTF-8, a FIFO or `/dev/stdin` included,
   where `n` counts the bytes before the first bad sequence.
   `fs.readTextLossy` gives the text with U+FFFD in place of each bad
   sequence instead, as `b.textLossy()` does. `fs.readBytes` gives the
   bytes as they are, and `b.text()` of them a `Utf8Error`. `fs.readText`
   is the strict read's old name, from before RC2, when it gave the raw
   bytes: a compile error, "`fs.readText` is now `fs.readTextStrict`",
   that `lsc fix` rewrites, with a note to call `fs.readTextLossy` or
   `fs.readBytes` where bad bytes should not fail.
10. `fs.copyFile` follows a link at `from`, never one at `to`, and even
    with `overwrite: true` refuses a link, a directory or `from` itself at
    `to`. The copy gets no set-user-ID or sticky bit, times or flags.
11. `fs.walk` lists a directory when it reaches it and follows no link
    unless `follow: true`; an entry that fails is an `IoError` in the
    sequence, and the walk goes on.
12. These `fs` calls, most of which take options (`open`, `makeDirs`,
    `writeAtomic`, `copyFile`, `walk`, `info`, `listInfo`, `glob`,
    `diskSpace`, `acl`, `makeTempDir`, `makeTempFile` and `makeFifo`), are
    read as the capability's even where a local named `fs` hides it, so a method of that local with one of those
    names cannot be called: `fs.walk(root)` on a parameter `fs: Store` is
    the error "`fs.walk(...)` is the `fs` capability's call, but `fs`
    here is a local `Store`". Rename the local, as `files`. Where the
    local's method took another number of operands, as `fs.info(a, b)`,
    the error is the capability's count ("`fs.info` takes 1 argument,
    found 2"), with the same advice in its help.
13. `fs.setModifiedMs(path, ms)` sets the modified time of what is at
    `path`, in milliseconds since 1970 as `clock.nowMs()` gives them, so
    `fs.info(path)`'s `modifiedMs` reads `ms` back; the access time stays.
    A time outside 0 to 8589934591999 (2^33 seconds, the year 2242) is an
    `InvalidError`. `fs.touch(path)` makes an empty file,
    0666 less the umask, where nothing is, and sets the access and
    modified times of what is there to now, a directory too. Neither
    follows a link at `path`: each sets the link's own times, and
    touching a dangling link makes no file. On node, which passes a time
    to the system as a float of seconds, `modifiedMs` reads back exactly
    but `modifiedNs` may be up to a microsecond past it, and the access
    time, a pre-1970 one too, is kept to the microsecond.
    1. Both set the times as numbers, never as the system's "now"
       (`UTIME_NOW`), so both need the program's user to own what is at
       `path` (or root), where touch(1) needs only write access to it:
       `fs.touch("/dev/null")` is `permission denied`.
    2. A `path` that ends in `/` names a directory: a directory must be
       there, by lstat, else the call is `not found` (nothing there, and
       `fs.touch` makes no file named without the slash) or `not a
       directory` (a file, or a link even to a directory), of kind
       `"notDir"`.
14. `fs.makeFifo(path)` makes a FIFO, a named pipe, 0666 less the umask,
    or exactly `m` with `fs.makeFifo(path, mode: m)`; something at `path`
    is `already exists`. A writer's open waits for a reader, and a
    reader's for a writer, so a FIFO gates one process on another. It is
    native only: node has no mkfifo, so `--target node` refuses it at
    compile time; run `proc.output("/usr/bin/mkfifo", ...)` there.
15. `fs.swap(a, b)` swaps two names in one step (`renameat2` with
    `RENAME_EXCHANGE` on Linux, `renameatx_np` with `RENAME_SWAP` on
    macOS): a tool can stage a new file beside the old, swap them, and
    check that the file swapped out still holds what it read, so a save
    that lands before that check is not lost (`lsc refactor rename`
    writes so). A write after the check through a handle opened earlier
    still is, as with any replace by rename; a swap back can fail; and
    the swaps of several files are not one transaction. Atomic, not
    durable, as `fs.rename` is. Both must exist. A file system that
    cannot swap, and `--target node`, which has no such call, give
    `unsupported` and move nothing.
16. On Linux, with `fs.read` and no `fs.under` narrowing,
    `fs.readBytes("/proc/self/exe")`, and the text reads of that exact
    path, read the file the program runs: the link is opened as it is,
    not resolved by its text, so the read holds even once another file
    was renamed over the program's path or it was removed. Every other
    link is resolved, and every other call (`fs.open`, `fs.copyFile`)
    resolves this one too.
17. `fs.glob(dir, pattern)` gives the paths under `dir` that `pattern`
    matches, relative to `dir` and sorted by bytes, as `fs.list` sorts
    names: `fs.glob(dir, "**/*.log")`. A pattern is `/`-separated
    segments, each matched against one directory's names: `*` any run of
    characters, `?` one, `[abc]`, `[a-z]` and `[!a-z]` (or `[^a-z]`) one
    of a set, `\` before a character that character itself, and a
    segment `**` alone any number of directories, none included; `**` as
    the last segment matches every entry below. A run of `**` is one, and
    the glob goes through each path below `dir` at most once for each
    segment, so many `**` segments, even apart, never multiply the work:
    it is at most the paths below `dir` times the segments (with
    `follow: true`, a directory reached through several links is one
    path per link). A segment with none of
    these is a name, looked up rather than listed. Hidden names follow the
    shell's rule: a wildcard matches a name that starts with `.` only
    where its segment starts with `.` too (`.*`, `.git`), and `**` never
    enters or matches one. A pattern that is empty, starts or ends with
    `/`, or has an empty, `.` or `..` segment, `**` inside a segment or a
    `[` with no `]` is an `InvalidError`.
    1. Like `fs.walk`, it follows no link unless `follow: true`: a link
       matches as a name, but the glob never goes through one. With
       `follow: true` it enters a link to a directory, and `**` does not
       enter again a directory it is already inside through a link.
    2. Under `fs.under` (or `fs.read.under`), each match is resolved
       again as it is at the end, and one that leads out of the
       narrowing makes the whole result a `SandboxError`, never a silent
       skip. So does any
       matched link that leads nowhere or round a loop, its missing
       target inside the narrowing too: what it leads to can't be shown
       to be inside, so a `*` or `**` over a tree with one broken link
       fails under a narrowing, where `fs.walk` gives the link. With
       `follow: true` the same holds for every link the glob would go
       through. The paths are a snapshot, as `fs.list`'s names are: each
       later call checks its path under the narrowing again.
    3. `dir` that is missing or no directory, or a directory below it
       that fails to list (permission denied), makes the result that
       `IoError`. An entry, or a directory below `dir`, removed after its
       directory was listed and before the glob checks or lists it is
       left out; one removed after that is still given. Without a
       narrowing, a link that leads nowhere or round a loop matches, with
       or without `follow: true`, as the match of a segment that is not
       `**`. With `follow: true`, a link the glob would go through (a
       segment after it, or a `**`, which goes into every directory below
       it, the last segment included) that leads nowhere is not entered,
       and one whose resolving fails any other way, a loop of links among
       them (the runtime gives a loop and an I/O failure alike), fails the
       glob with that error, never a silent skip of a subtree: so
       `fs.glob(dir, "**", follow: true)` over a tree holding a loop of
       links fails, while `"*"` and `"loop"` match it. It is written in
       LightScript over `fs.listInfo` and `fs.info`, so native and node
       give the same paths.
18. `fs.diskSpace(path)` gives the sizes of the file system that holds
    `path`, from statfs(2), as `df -B1` shows them: a `DiskSpace` with
    `totalBytes`, `freeBytes`, `availableBytes` (what an unprivileged
    user may still write: `freeBytes` less what the file system keeps
    for root) and `inodes` and `freeInodes`, both null where the file
    system counts none (btrfs, some FUSE file systems). Every link in
    `path` is followed; under `fs.under` the resolved path is checked
    again, so a link out of the narrowing is a `SandboxError`, and the
    sizes are read from a descriptor of what the check saw (fstatfs), so
    a link swapped in after it, last or in the middle of the path, is one
    too. The caller's own locks on the file outlive the call. Natively on
    Linux the call needs no permission on `path` itself; natively on
    macOS a directory is opened with O_SEARCH, which needs search, not
    read, permission, so a directory with no `x` bit is a
    `PermissionError` there, while a file needs none (its directory is
    read). Node without a narrowing reads `path` by name (statfs), which
    needs no permission on it on either system. Native on Linux and macOS, and on
    node (its `fs.statfs`, which gives a block size where Linux's statfs
    has a fragment size; the two are the same on the usual file systems).
    Node has no fstatfs: under a narrowing it reads /proc/self/fd of an
    O_PATH descriptor on Linux, which, as native's, needs no read
    permission on `path` and breaks no other process's lease, and
    elsewhere is `unsupported`.
19. `fs.acl(path)` gives the ACL of what is at `path` itself on macOS,
    as `List<FsAclEntry> | IoError`: one `FsAclEntry` for each entry, in the
    order the kernel stores and checks them. A link at `path` is
    never followed, so a link's own ACL is read, never its target's.
    1. An `FsAclEntry`'s fields: `guid`, the GUID the entry applies to, in
       upper case as `dscl` prints a `GeneratedUID`
       (`"ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C"` is the group
       `everyone`), with no name looked up: `dscl . -search /Users
       GeneratedUID <guid>` (or `/Groups`) names it; `kind`, `"allow"` or
       `"deny"` (`"audit"` and `"alarm"` are kinds the kernel's ACL check
       skips); `rights`, the names of the rights, lowest bit first:
       `read`, `write`, `execute`, `delete`, `append`, `delete_child`,
       `readattr`, `writeattr`, `readextattr`, `writeextattr`,
       `readsecurity`, `writesecurity`, `chown`, `synchronize` and the
       generic `generic_all`, `generic_execute`, `generic_write` and
       `generic_read`; and `flags`: `inherited`, `file_inherit`,
       `directory_inherit`, `limit_inherit`, `only_inherit`, and
       `success` and `failure` of an audit entry. A bit with no name is
       `bit<n>`, as `bit14`, so no bit the kernel set is left out. The
       names follow chmod(1)'s spellings for a file where chmod has one
       (on a directory chmod calls `read` `list`, `write` `add_file`,
       `execute` `search` and `append` `add_subdirectory`: the same
       bits); `synchronize`, the `generic_` names, `success`, `failure`
       and `bit<n>` are labels for stored bits, not chmod input. The
       kernel expands the generic rights when it authorizes a request;
       `rights` gives the stored bits without expanding them, so a
       consumer weighing `write` weighs `generic_write` and `generic_all`
       too.
    2. The list is empty only where the file's volume keeps ACLs and the
       file has none. Every failure to read one is an `IoError`, never an
       empty list: what the system call gives (`NotFoundError`,
       `PermissionError` for a folder on the way that may not be
       searched, and the rest by their errno, as "I/O failed:
       input/output error (EIO)"); an `UnsupportedError`, "not supported
       by the file system", for a volume that keeps no ACLs, as devfs
       (`/dev/null`), whose answer would otherwise look like no ACL; and
       an `InvalidDataError`, "getattrlist gave a malformed ACL", for an
       answer the runtime cannot read (one cut short, out of bounds,
       without the filesec's magic, of more than 128 entries, whose
       length is not exactly what its entry count makes, or with an entry
       of a kind it does not know). So it never shows a failed read as no
       ACL, as `ls -le` does, nor part of an ACL as the whole.
    3. It reads with getattrlistat(2), `ATTR_CMN_EXTENDED_SECURITY` and
       `FSOPT_NOFOLLOW`, on the folder that holds the last name, opened
       as `fs.readLink` opens it: no link on the way is followed after
       the path is checked, and under `fs.under` a folder on the way
       replaced by a link after the check is a `SandboxError`. The kernel
       asks the `readsecurity` right of the file for the read.
    4. Native on Apple Silicon macOS only. Elsewhere it is an
       `UnsupportedError`, "fs.acl reads an ACL on macOS only", and on
       node, which has no getattrlist, an `UnsupportedError` on every
       system, so a program that reads an ACL on Linux fails, never sees
       an empty list.
20. docs/m11-files.md has the details of each operation, `fs.glob` and
    `fs.diskSpace` among them, except `fs.acl`, which item 19 describes.

| Operation | Needs | Returns |
| --- | --- | --- |
| `fs.readTextStrict(path)` | fs.read | `str \| IoError`, waits; an `InvalidDataError` for a file that is not UTF-8 |
| `fs.readTextLossy(path)` | fs.read | `str \| IoError`, waits; U+FFFD in place of each bad sequence, as `b.textLossy()` |
| `fs.readBytes(path)` | fs.read | `Bytes \| IoError`, waits; natively, a `TooLargeError`, "the file is larger than 2147483647 bytes, the largest Bytes", for a file past 2147483647 bytes |
| `fs.info(path[, follow: b])` | fs.read | `FileInfo \| IoError`, waits; fields `kind`, `mode`, `mine`, `size`, `modified`, `device`, `inode`, `rootOwned`, `modifiedNs`, `modifiedMs`, `uid`, `gid`, `links`, `changedNs`; `follow: true` is the file a link leads to |
| `fs.exists(path)` | fs.read | `bool \| IoError`, waits; `false` only for a `NotFoundError` or a `NotDirError` |
| `fs.list(dir)` | fs.read | `List<str> \| IoError`, waits; a name that is not UTF-8 fails it with an `InvalidDataError`, "a name is not UTF-8", naming `dir` |
| `fs.listRaw(dir)` | fs.read | `List<Bytes> \| IoError`, waits; `fs.list` with each name's exact bytes, so a name that is not UTF-8 lists too |
| `fs.listInfo(dir)` | fs.read | `List<DirEntry> \| IoError`, waits; fields `name`, `path`, `info` |
| `fs.walk(dir[, follow: b])` | fs.read | `Seq<DirEntry \| IoError>` for a `for` loop; every entry under `dir`, depth first |
| `fs.glob(dir, pattern[, follow: b])` | fs.read | `List<str> \| IoError`, waits; the paths under `dir` that the pattern (`*`, `?`, `[...]`, `**`) matches, relative to `dir`, sorted by bytes; item 17 |
| `fs.diskSpace(path)` | fs.read | `DiskSpace \| IoError`, waits; fields `totalBytes`, `freeBytes`, `availableBytes`, `inodes` and `freeInodes` (the last two `int \| null`); item 18 |
| `fs.acl(path)` | fs.read | `List<FsAclEntry> \| IoError`, waits; fields `guid`, `kind`, `rights` and `flags`; a link's own ACL, never its target's; empty only where there is none; `unsupported` off macOS and on node; item 19 |
| `fs.realPath(path)`, `fs.readLink(path)` | fs.read | `str \| IoError`, waits |
| `fs.writeText(path, text[, createNew: b, mode: m])` | fs.write | `null \| IoError`, waits |
| `fs.writeAtomic(path, data)`, `fs.writeAtomic(path, data, mode: m)` | fs.write | `null \| IoError`, waits; `data` is a `str` or `Bytes`; a new file synced and renamed over `path`, then the directory synced; 0666 less the umask without `mode:` |
| `fs.writeBytes(path, bytes[, createNew: b, mode: m])` | fs.write | `null \| IoError`, waits |
| `fs.appendText(path, text[, mode: m])`, `fs.appendBytes(path, bytes[, mode: m])` | fs.write | `null \| IoError`, waits |
| `fs.rename(from, to[, noReplace: b])` | fs.write | `null \| IoError`, waits; where the file system has no no-replace rename (NFS, AWS EFS), `noReplace: true` links then unlinks a file, and a directory is `not supported by the file system`; docs/m11-files.md |
| `fs.swap(a, b)` | fs.write | `null \| IoError`, waits; the two names swapped in one step; `unsupported` where the file system cannot swap, and on node |
| `fs.copyFile(from, to[, overwrite: b])` | fs.read, fs.write | `null \| IoError`, waits; the bytes and mode bits; `already exists` without `overwrite: true`; on Linux a source or destination under another process's conflicting lease is `I/O failed: another process holds a lease (EWOULDBLOCK)` at once (docs/file-handle.md, "Opening", item 4.3) |
| `fs.clone(from, to)` | fs.read, fs.write | `null \| IoError`, waits; a new file at `to` that shares every block of `from` (a clone: APFS's on macOS, FICLONE on Linux, a reflink on btrfs or xfs), writing none of its bytes, with `from`'s mode bits; checked as `fs.copyFile` checks its paths; anything at `to` is `already exists`; where the file system or the pair can't share blocks (ext4, two file systems), and on macOS for a source with set-user-ID, set-group-ID or sticky bits or a file flag other than UF_COMPRESSED, or a `to` that is a narrowing's own root, it is `unsupported` and leaves nothing at `to`: it never copies the bytes, which is `fs.copyFile`'s; `unsupported` on node |
| `fs.chmod(path, mode: m)` | fs.write | `null \| IoError`, waits; `m` in 0..0o7777, the set-user-ID, set-group-ID and sticky bits too; never follows a link |
| `fs.chown(path, owner: u, group: g)` | fs.write | `null \| IoError`, waits; either label or both, each an id (`int`, 0..4294967294) or a name (`str`) that /etc/passwd or /etc/group gives the id; never follows a link; native on Linux and Apple Silicon macOS, a compile error on `--target node`; docs/m11-files.md, "Owner and group" |
| `fs.setModifiedMs(path, ms)` | fs.write | `null \| IoError`, waits; a link's own time, never its target's; kind `"invalid"` outside 0..8589934591999 |
| `fs.touch(path)` | fs.write | `null \| IoError`, waits; an empty file where nothing is, else its times set to now |
| `fs.makeFifo(path[, mode: m])` | fs.write | `null \| IoError`, waits; native only, a compile error on `--target node` |
| `fs.makeDir(path, mode: 0o755)` | fs.write | `null \| IoError`, waits; `mode:` is required |
| `fs.makeDirs(path)`, `fs.makeDirs(path, mode: m)` | fs.write | `null \| IoError`, waits; `mkdir -p`: `null` when the directory is there; each directory it makes is 0777 less the umask without `mode:` |
| `fs.makeTempDir(prefix[, dir: d])`, `fs.makeTempFile(prefix[, dir: d])` | fs.write | `str \| IoError`, waits; the new path, in `$TMPDIR` or `d` |
| `fs.remove(path)`, `fs.removeDir(path)` | fs.write | `null \| IoError`, waits |
| `fs.removeOnExit(path)` | fs.write | `Cleanup \| IoError`, no wait: removes what is at `path` when the program ends ("Cleanups" under "Capabilities"); native on Linux and macOS, and `--target node` |
| `fs.removeTree(path[, device: d, inode: i][, writable: b])` | fs.write | `null \| TreeError`, waits; with `device:` and `inode:`, as `fs.info` gives them, only while `path` is that file, else `not the expected file: its device or inode differs`, and what is at `path` stays, but for two one-step windows (docs/m11-files.md); with `writable: true`, each folder of the caller's own that lacks any of 0o700 gets them first, changed on Linux from a checked descriptor, on macOS by name without following a link, and a folder on another device than `path`'s stops the walk, `on another file system` (node on macOS refuses a folder that needs the change) |
| `fs.symlink(target, link)` | fs.write | `null \| IoError`, waits; `target` is written as given, unchecked, but may not be empty |
| `fs.link(existing, new)` | fs.write | `null \| IoError`, waits; `new` becomes a second name (a hard link) of the file at `existing`, which is not followed, so a link there gets the name itself; both paths are checked against `fs.write`, as `fs.rename`'s are; anything at `new` is `already exists`, and another file system is the system's own error (EXDEV); `unsupported` on node, which can't hold the link to a narrowing's checks |
| `fs.open(path, write: b, create: b, noFollow: b)` | fs.read, and fs.write to write | `FileHandle \| IoError`, waits; only a regular file opens, and the open is always non-blocking (O_NONBLOCK), so a FIFO is `not a regular file` at once, never a wait for its writer, and on Linux a file under another process's conflicting lease is `I/O failed: another process holds a lease (EWOULDBLOCK)` at once, never a wait for its holder; native on Linux and Apple Silicon macOS, and `--target node`; docs/file-handle.md, "Opening" |
| `fs.syncDir(path)` | fs.write | `null \| IoError`, waits; native on Linux and Apple Silicon macOS, and `--target node`; `F_FULLFSYNC` on macOS |
| `fs.openDir(path, write: b, search: s)` | fs.read, and fs.write to write | `DirHandle \| IoError`, waits; the directory held, its last name never followed; `search: true` holds it for search only (O_PATH on Linux, O_SEARCH on macOS), so a directory of mode 0o111 is held and its known names reached, though `list` needs read permission; native on Linux and Apple Silicon macOS, a compile error on `--target node`, which has no openat; docs/file-handle.md, "Directory handles" |
| `fs.tryLock(path)` | fs.write | `FileLock \| null \| IoError`, waits; `null` when another open holds the lock; native on Linux and macOS (arm64), a compile error on `--target node`; on Linux a lock file under another process's conflicting lease is `I/O failed: another process holds a lease (EWOULDBLOCK)` at once; docs/file-lock.md |
| `fs.lockHeld(path)` | fs.read | `bool \| IoError`, waits; whether an open, this process's included, holds `fs.tryLock`'s lock on `path`, told without taking it; `false` for a path that names nothing; on Linux it can't see a lock held from outside its pid namespace (`false`), and on macOS another process's fcntl range lock also reads `true`; native on Linux and macOS (arm64), a compile error on `--target node`; docs/file-lock.md, "Whether a lock is held" |
| `fs.lock(path, timeout_ms: t)` | fs.write | `FileLock \| IoError`, waits at most `t` ms for the lock, then `TimedOutError("timed out")`; native on Linux and macOS (arm64), a compile error on `--target node`; on Linux a lock file under another process's conflicting lease is `I/O failed: another process holds a lease (EWOULDBLOCK)` at once; docs/file-lock.md |
| `fs.watch(path[, recursive: b])` | fs.read | `Watch \| IoError`, waits; a file, a directory's names, or with `recursive: true` every directory under it too; at most 4,096 events wait, then one `"overflow"`; on macOS a descriptor for each directory and file, within half the soft descriptor limit, past which it gives `"overflow"`; native on Linux and macOS (arm64), and `--target node`, where on macOS a file held open gives its writes' `"modified"` only at its close; docs/m11-files.md, "Watching a path" |

## Processes

```lsc
fn lookup[proc, log]():
  r <= proc.output("/usr/bin/security", args: ["find-generic-password"], timeout_ms: 5000)
  if r is IoError: log("security: " + r.message)

fn main[proc, log]() -> null | IoError:
  out <= proc.output("/bin/sh", args: ["-c", "echo hi; echo oops >&2; exit 3"], timeout_ms: 10000)
  o = out!
  log(f'${o.status} ${o.stdout.length()} ${o.stderr.length()}')
  fed <= proc.output("/bin/cat", args: [], input: "abc".bytes(), timeout_ms: 10000)
  log(fed!.stdout.length())
  await lookup[proc.only("/bin/cat"), log]()
  null
```

```output
3 3 5
3
security: permission denied
```

1. `proc.start(path, args: [...])` takes the path first, then labels in
   any order. `args:` is required (`args: []` for none); each label left
   out takes its default. The child gets nothing of this program's own
   that a label does not give it: each signal takes its default action
   in the child, except one this program started with ignored, as
   `nohup` starts it with SIGHUP, which stays ignored (native only).
   SIGPIPE and SIGCHLD always take their defaults. The
   values are computed in the order written, as a struct literal's
   fields are. Each label needs `proc`;
   the last column names what else it needs whenever its value is not
   the default written out:

   | Label | Default | Meaning of the default | Also needs |
   | --- | --- | --- | --- |
   | `args:` | required | the program's arguments, after its name | |
   | `env:` | `[]` | the child's whole environment: no `HOME`, `PATH` or `USER` unless listed | |
   | `detach:` | `false` | the child can be waited and killed | |
   | `inherit:` | `false` | `true` starts from this program's environment, then applies `unset:` and `env:`; a `List<str>` passes only the names listed | `env` |
   | `unset:` | `[]` | names to drop; only with `inherit: true` | |
   | `cwd:` | `null` | this program's working directory | |
   | `stdin:` | `null` | a pipe: `p.stdin`; a path is a file to read, and a Stream, such as another child's `p.stdout`, is handed over (item 8) | `fs.read` for a path, unless it is `"/dev/null"`; nothing for a Stream |
   | `stdout:`, `stderr:` | `null` | a pipe: `p.stdout`, `p.stderr`. Standard error is piped too, never this program's terminal. A path is a file to write, and a Stream, such as `stdio.output` or another child's `p.stdin`, is the child's own (item 8) | `fs.write` for a path, unless it is `"/dev/null"`; nothing for a Stream |
   | `append:` | `false` | a redirect file is truncated | |
   | `group:` | `false` | the child stays in this program's process group | |
   | `terminal:` | `false` | pipes, not this program's descriptors | `stdio` |
   | `session:` | `false` | the child stays in this program's session | |
   | `confine:` | none | the child gets all of this user's authority at the OS level; a `proc.Grants` holds it to those grants (item 5) | |
   | `contain:` | `false` | the child shares this program's cgroup; `true` gives it and everything it starts one of their own, for `p.killTree` and `p.waitTree` (item 6) | |
   | `nice:` | `null` | the child keeps this program's nice value; an `int` from -20 to 19 sets the child's (item 7) | |
   | `tied:` | `false` | the child may outlive this program; `true` has the kernel end it when this program ends (item 9) | |
   | `stop_grace_ms:` | `0` | a stop of the task that started the child sends it SIGKILL at once; `n` from 1 to 600000 sends SIGTERM first and SIGKILL `n` ms later if it still runs (item 10) | |
   | `pty:` | `null` | pipes; a `proc.Pty(rows: r, cols: c)` gives the child a new terminal of its own, read and written through `p.pty` (item 11) | |
   | `secret:`, `secret_fd:` | none | the child gets no descriptor above 2; `secret: key, secret_fd: 9` gives it the Bytes `key` on descriptor 9 (3 to 9), then end of file (item 12) | |

   1. `inherit:` needs `env` unless it is the literal `false`.
      `inherit: ["HOME", "PATH"]` gives the child this program's value of
      each name listed that is set; a name that is not set is skipped.
      `env:`'s entries come after and replace one of the same name, so
      `inherit: ["PATH"], env: ["LANG=C"]` builds a child environment from
      an allowlist plus overrides. A list takes names, not `NAME=value`
      entries, and refuses `unset:`. A name in either list that is
      empty or holds `=` or NUL gives an `InvalidError` that names it, ``unset: "A=B" is not a variable name``, and starts
      nothing. `inherit:` takes exactly a `bool` or a `List<str>`: a
      `bool | List<str>` is a compile error, so narrow it first and
      make the call in each branch.
      With no `inherit:` and no `PATH` in `env:`, the child's
      environment has no `PATH`, so a bare name such as `"true"` is not
      found, and `proc.start "true"` fails with the message "proc.start
      "true": not found: the child's environment has no PATH; give an
      absolute path, or env: ["PATH=/usr/bin:/bin"]". A
      failed start names the path and the cause, never an argument or an
      `env:` value; docs/m8-processes-sockets.md, "Processes" item 7,
      lists the messages.
   2. `p.pid` is the child's process id, an `int in 1..2147483647`, set
      while the Process is open and after it ends. Once `p.wait()` has
      returned, the system may give that pid to another process, so a
      later `kill -0` probe of it can find a stranger. `proc.selfPid()`
      is this program's own. Before S1-11 it was `proc.pid()`, now a
      compile error that `lsc fix` rewrites.
   3. A pipe that nobody reads holds the child once it fills (about 64
      KiB): read `p.stdout` and `p.stderr`, or redirect them. On
      `--target node`, `stdin:`, `stdout:`, `stderr:`, `append:`,
      `group:` and `session:` are a compile error that names them; the
      other labels, the `inherit:` list and `p.pid` run there too.
   4. `session: true` starts the child in a new session (setsid), as
      `detach:` does, but keeps its pipes and its `p.wait()`. The child
      leads its session's process group, so `p.killGroup()` signals it
      and its descendants. Native only; it refuses `terminal:`, as a new
      session has no controlling terminal. It runs on
      Linux and macOS: on macOS the forked child calls setsid(2) by its
      raw system call before it executes, and a setsid that fails fails
      the start with its error, as on Linux; nothing falls back to the
      caller's session (tests/proc_session).
   5. `confine: grants` starts the child under Linux's OS rules for
      `grants`, a `proc.Grants`, as `lsc run --os-sandbox`
      starts a program under the rules for its `main`'s list (Landlock
      and seccomp).
      The child, and every program it starts, can then do no more than
      those grants, whatever its own code does. It only narrows, so it
      needs nothing beyond `proc`.
      1. `proc.grantsOf(names, best_effort: b)` gives `proc.Grants |
         IoError` for capability names, as `main` lists them: `fs` is
         `fs.read` and `fs.write`, and `net`, `listen`, `proc`, `env` and
         `env.host` each hold their own; a capability the OS has no rule
         for, such as `log`, adds nothing. A name that is no capability
         gives an `InvalidError`. Its fields are `fs_read`, `fs_write`,
         `net`, `listen`, `proc`, `env`, `best_effort`,
         `keep_out_starter` and `env_host` (default `false`): `env` or
         `env_host` lets the child read /proc/meminfo, /proc/loadavg,
         /proc/stat and the cgroup2 mount it sees, for `env.memory()` and
         the rest of item 8 of "Host facts", and `env_host` alone no
         variable. `fs.under=<path>`, `fs.read.under=<path>` and
         `fs.write.under=<path>` grant `fs`, `fs.read` or `fs.write`
         beneath that path only, into the fields `fs_read_under` and
         `fs_write_under` (default empty, which reads or writes anywhere,
         as before; a whole grant of the same capability beside one
         wins). The path must be absolute (`fs.realPath` gives one), or
         `grantsOf` gives an `InvalidError`; the start refuses, of kind
         `invalid`, one with a `.`, `..` or empty part or a symlink on
         the way, and more than 64 paths. The child keeps what the
         runtime itself needs: its own file, /dev/null, its /proc/self,
         the scheduler's cgroup files, and with `proc` the system's
         program and library folders and /etc. A path missing at the
         start gets no rule. `fs_write` with paths still leaves out the
         folders item 2 names, beneath a path too.
      2. `fs_write` never covers lsc's own folder,
         `${XDG_CACHE_HOME:-$HOME/.cache}/lsc` (an absolute
         `XDG_CACHE_HOME`, else an absolute `HOME`), so a confined
         program cannot change a program `lsc run` keeps (unless a file
         of it is the child's own stdin, stdout or stderr, item 6), nor
         any symlink, or folder a `..` leaves, on the way to it. Nor can
         the child make, remove or rename an entry of a folder on the
         way to it, such as `$HOME` or `~/.cache`; it writes everywhere
         else, as before. Where the kernel has Landlock, the start first
         removes each file in lsc's folder that has a second name, a
         hard link elsewhere through which the child could write it;
         the child cannot make a new one. The account's own lsc folder,
         `<home>/.cache/lsc` with `<home>` from /etc/passwd for the
         process's uid (or `<folder>/lsc` where root's
         /etc/lsc/account-cache names `<folder>` for an account with no
         home, Q1c), is left out the same way at every such start,
         whatever `XDG_CACHE_HOME` or `HOME` say (once where the two are
         one path); `lsc run --os-sandbox` keeps its state there. So is
         `/var/tmp/lsc-<uid>` for the process's uid, where `lsc run
         --os-sandbox` builds when it can't use the account's folder (a
         read-only home): each such start first makes it, mode 0700,
         where it is missing, and leaves it out where it is a folder of
         this uid's with mode 0700 (one another account made first is
         skipped, and `lsc run --os-sandbox` refuses to build there,
         naming its owner). So a confined child can't make, remove or
         rename an entry directly in /var/tmp, a folder on the way to
         it, but writes the existing ones and beneath them; /tmp is as
         before. With `keep_out_starter`,
         which `grantsOf` leaves `false` and `lsc run --os-sandbox` sets,
         the folder of the program that starts the child is left out
         too, and an account /etc/passwd has no line for with an
         absolute home (one only a name service knows), and that
         /etc/lsc/account-cache names no folder for, fails the start;
         any other confined start goes on without that folder. `lsc run
         --os-sandbox` refuses to run for such an account, saying why:
         add a passwd line for the account, a line `<uid> <folder>` to the
         root-owned /etc/lsc/account-cache (the file and every folder on
         the way to it and to `<folder>` root's alone, `<folder>` the
         account's, 0700), or run without the flag.
         Under cargo (`CARGO_PKG_NAME=lsc`, lsc's own tests) `lsc run
         --os-sandbox` keeps its state where `XDG_CACHE_HOME` names, as
         before, which is not protected this way. Each folder the
         starting program's own `LSC_CONFINE_KEEP_OUT` names is left out
         too: a deny-list of absolute paths
         separated by `:`, read at each confined start whose grants
         give `fs_write`, where the kernel has Landlock (empty parts are
         skipped). A part that is not absolute, a part of 4,096 bytes or
         more, more than 16 folders, or routes needing more room than
         there is fail the start, of kind `invalid`, naming the
         variable. Each is left out as lsc's folder is, with the
         symlinks and folders on the way to it: the child can't make,
         remove or rename anything in it, nor make it if it doesn't
         exist yet, and can't write in it but for what follows, the
         files behind its own stdin, stdout and stderr (item 6) among
         them. The rules are the child's, so a program it
         starts with the variable unset, or that changes its own
         environment, stays kept out. What a kept folder still allows,
         as lsc's folder does: a file in it behind the child's own
         stdin, stdout or stderr (item 6); an existing hard link from
         where the child may write still reaches the file (unlike lsc's
         folder, second names are not removed, since the folders are the
         program's own data; the kernel refuses a new one); on kernels
         before Landlock ABI 3 (Linux 6.2), `truncate` by path empties
         a file in it; on any kernel, metadata calls (chmod, chown,
         utimes, xattrs) still change its files; and a bind mount of it
         at a writable path reaches it, one made before the start
         included, so a child that may not mount still writes through
         an existing one. Without `proc`, /sys/fs/cgroup is left out
         the same way, so a child can't write `cgroup.kill` or
         `cgroup.freeze` in the cgroups systemd delegates to the user
         and end or freeze the user's services; reads stay as `fs_read`
         gives them. With `proc` it is not: such a child already
         signals any process of the user, and its own
         `proc.start(contain: true)` makes and writes cgroups. A
         cgroup2 mount elsewhere is not left out. The starting
         program's own `LSC_CONFINE_CGROUP_WRITE=1` is the kill switch:
         with it, a child without `proc` writes there as before (any
         other value leaves it out). Because /sys/fs/cgroup is now
         always left out without `proc`, a start with `fs_write` and no
         cache folder (`HOME` and `XDG_CACHE_HOME` unset) no longer
         gets writes everywhere: entries directly in `/`, `/sys` and
         `/sys/fs` are refused, which only a child run as root could
         make.
      3. Without `env`, the child keeps only the runtime's own
         variables (`LSC_CPU_WORKERS`, `LSC_CPU_WORKERS_LOG`,
         `LSC_RUN_SCRIPT`, `TMPDIR`) of the environment the start builds,
         and an `env:` entry outside them fails the start. Without
         `proc`, the child may `exec` only its own file, so a dynamically
         linked program or a `#!` script needs `proc` to start.
      4. With `best_effort: false`, a system that cannot hold the rules,
         a kernel without Landlock or seccomp, node, or macOS without
         Seatbelt on (`lsc doc sandbox`, item 6), fails the start with
         what it lacks, of kind `unsupported`, and starts nothing. With
         `true`, the child starts with the layers there are.
         `proc.sandboxWarnings(grants)`, which needs `proc`, gives a line
         for each rule this system cannot hold, in `lsc run
         --os-sandbox`'s words, and none where it holds them all. On
         macOS with Seatbelt on it gives one line with `best_effort`
         (inside another sandbox, or without sandbox-exec, the child runs
         unconfined) and none without it, since such a start is refused.
      5. A step of the rules that fails in the child fails the start,
         and no program runs.
      6. A confined child keeps path access to the files behind its own
         stdin, stdout and stderr (a path given to `stdin:`, `stdout:`
         or `stderr:`, this program's own with `terminal: true`, or the
         new terminal `pty:` gives it, item 1.11),
         reading for a file opened to read and writing for one opened to
         write, so it can open `/dev/stdout` or `/proc/self/fd/1` again.
         That holds for a regular file, a character device such as a
         terminal and a named pipe, by any path that reaches the file,
         even inside a folder kept out of `fs_write` or one the grants
         give no access to, and for every program the child starts.
         Where the grants
         give no other access to the file, a reopen can't truncate a
         regular file on Landlock ABI 3 and later (Linux 6.2), so with
         stdout a file a shell's `> /dev/stdout` fails where
         `>> /dev/stdout` works (the kernel truncates no terminal or
         named pipe), nor make a device's ioctls through the new
         descriptor on Landlock ABI 5 and later (Linux 6.10); the
         descriptors it was given keep their rights. Don't use such a
         file as a channel the child must not write, such as a log it
         must not change. A pipe or a socket (the default
         `null`, or a Stream given to `stdin:`) gets no such rule and
         gives the child no path to any file, so it is the safe channel.
   6. `contain: true` starts the
      child in a cgroup v2 of its own, `lsc-<pid>-<n>` under this
      program's, on Linux. Everything the child ever starts stays in it,
      by any route: a nested `group:` or `session:`, `setsid`, a double
      fork, or a crash or SIGKILL of a middle process. Only a process of
      this user that moves itself out of the cgroup on purpose leaves.
      It only narrows the child, so it needs nothing beyond `proc`, and
      it is independent of `group:`, `session:` and `killGroup`.
      1. `now p.killTree(force: true)!` SIGKILLs every process in the
         containment at once, forks included (`cgroup.kill`), then again
         by pidfd each member still listed, which a kernel that sends
         `cgroup.kill`'s signal to an exited first thread alone would
         miss, and again until a pass finds no member it had not
         signalled (16 passes at most), for what such a member forks
         meanwhile. `now p.killTree()!` sends SIGTERM to each member, by
         pidfd, of the containment and of each one below it: a fork or a
         move during that walk can miss one, so follow it with
         `force: true`. Both walks go 32 levels of cgroups below the
         containment's own at most, which only a member's own `mkdir`
         passes; `cgroup.kill` reaches every level. Neither waits. Each
         gives `null | IoError`, and the error cannot be dropped; once
         `cgroup.kill` has taken the write, `force: true` gives no error
         from the walk.
      2. `r <= p.waitTree(timeout_ms: t)` gives `null` once no live
         process is in the containment (zombies don't count), woken by
         the kernel's `cgroup.events`, or `TimedOutError("timed out")`
         past `t` milliseconds; the containment runs on. `timeout_ms:` is
         required. `p.wait()` still gives the child's own status. A
         member stuck in the kernel (uninterruptible sleep) after
         `killTree(force: true)` shows as that timeout: report it as a
         failure, never as settled.
      3. On a child started without `contain: true`, each gives an
         `UnsupportedError` whose message says so: "the child was started
         without `contain: true`, so it has no tree".
      4. The forced timeout: `now p.kill()`, which lets the child's own
         cleanup run; `p.wait(timeout_ms: grace)`; `now
         p.killTree(force: true)!`; then `p.waitTree(timeout_ms: t)!`.
         Only the last says the tree has settled.
      5. A contained child that starts its own `contain: true` child
         makes a containment inside its own, which the outer
         `killTree` reaches too.
      6. When `p` is released and nothing runs in the containment, its
         folders go. One still running keeps them, and what runs there
         runs on, as releasing a `Process` never stops a child. Such a
         leftover's folders go once nothing runs there, at a later
         contained start or release: each looks at the 64 oldest
         leftovers. So a long-lived program that lets running
         containments go keeps their folders while their trees run, and
         for one more start or release, per 64 leftovers, after. A
         program's end removes its containments that nothing runs in,
         and a contained start removes the empty `lsc-<pid>-<n>`
         folders, in this program's cgroup, of a process that no longer
         lives and holds no lock on its folder.
      7. Where the system can't hold the tree, the start gives
         `UnsupportedError` and starts nothing, naming the cause and the
         fix: no cgroup v2 at /sys/fs/cgroup; a cgroup outside this
         program's cgroup namespace (/proc/self/cgroup names it with
         `/..`); a cgroup folder, or its `cgroup.procs`, that this user
         can't write, named, with "run under a unit or scope with
         `Delegate=yes`, such as `systemd-run --user --scope -p
         Delegate=yes ...`"; Linux before 5.14 (no `cgroup.kill`) or
         5.7 (no CLONE_INTO_CGROUP), or a seccomp filter that refuses
         clone3; or macOS, which gives a program no cgroups. A caller
         that wants a weaker path writes it, such as `group: true` and
         `killGroup`. On `--target node`, `contain:` other than the
         literal `false`, `killTree` and `waitTree` are compile errors,
         as is `proc.output`'s `contain:`.
      8. A task asked to stop kills the tree of each child it started
         with `contain: true`, but a detached one, as it kills a group
         leader's group: a child that has ended too, while its `Process`
         is held, so a grandchild that holds its pipes dies. It does not
         wait for the tree to settle.
   7. `nice: n` starts the
      child with nice value `n`, -20 (scheduled first) to 19 (last), set
      in the child before it executes (setpriority), so the program runs
      at that priority from its first instruction and everything it
      starts inherits it. `nice:` takes an `int | null`; `null`, its
      default, keeps this program's value. It needs nothing beyond
      `proc`, and `proc.only(path)` allows it.
      1. A value at or above this program's own needs no privilege. One
         below it, which would raise the child's priority, needs root
         (or, on Linux, enough of `RLIMIT_NICE`): without it the start
         gives a `PermissionError`, "nice: a value below this process's
         nice value needs privilege (setpriority: permission denied)",
         and no program runs. It is never ignored.
      2. A value outside -20..19, which Linux would clamp, gives an
         `InvalidError`, "nice: the nice value must be in -20..19", and
         starts nothing.
      3. Native Linux and macOS. On `--target node` `nice:` other than
         the literal `null` is a compile error that names it: node's
         child_process cannot set it before the child runs.
   8. `stdin: s`, `stdout: s` or `stderr: s`, for a Stream `s`, makes `s` the child's standard input, output or
      error itself, as a shell's `a | b` does:
      `b <= proc.start("/usr/bin/wc", args: ["-l"], stdin: a.stdout)`
      joins the two children by `a`'s pipe, and no byte passes through
      this program. Each label takes exactly a `str` (a path) or a
      `Stream`; narrow a `str | Stream` first. A Stream needs nothing
      beyond `proc`.
      1. The start takes the Stream as one step, under the runtime's
         lock, and the child keeps it once it starts: from the take on,
         each read or write of `s` here, one waiting then too, and
         `s.peer()`, gives `ClosedError("the stream was given to a child
         process")` at once, and a second start, from another task too,
         fails (item 8.3); once the child has started this program's `s`
         stays given (a start that fails gives it back: item 8.3). The
         child gets it blocking, as a pipe it starts with is. One Stream
         may be given as both `stdout:` and `stderr:`, as a shell's
         `2>&1` does.
      2. This program's own standard streams, `stdio.input`,
         `stdio.output` and `stdio.error`, are shared, not given: the
         child gets this program's descriptor 0, 1 or 2, the same open
         file, as `terminal: true` gives all three, and this program
         keeps its own. So `stdin: stdio.input, stdout: stdio.output,
         stderr: stdio.error` gives a child this program's streams
         without `terminal:`, which needs `stdio` and ignores SIGINT and
         SIGQUIT while the child lives (`stdout: stdio.error` sends the
         child's output to this program's standard error). Each needs
         `stdio` whole: a piece, `stdio.output` or `stdio.error`, holds
         its stream only as the receiver of a write. A standard stream turns
         nonblocking, as the readiness thread needs, at this program's
         first read or write of it, or of another standard stream that
         shares its open file (descriptors 0 to 2 often do: one terminal,
         or `2>&1`), not when `stdio.output` is named: until then the
         child gets it in the mode this program started with, which is
         blocking unless whoever started this program set `O_NONBLOCK`;
         after, it shares the nonblocking mode, as a `terminal:` child
         does. So a program that writes `stdio.error` as a Stream on a
         terminal and then shares `stdio.output` gives the child a
         nonblocking stdout; write standard error with `log.err`, which
         changes no mode, to keep it blocking.
      3. A Stream already closed or given away fails the start with a
         `ClosedError`, "stdin: the stream is closed, or given to another
         child already" (or `stdout:`, `stderr:`), and nothing runs. A
         start that fails before its child runs (a missing program, a
         refused label) gives `s` back, readable here; a read or write
         that was waiting when the start took it has failed already. A
         `s.close()` while the start held it wins: `s` stays closed, as
         it does in the unlikely case that its descriptor can't be made
         nonblocking again. A start whose child ran but that then failed
         (its own pipes could not be made nonblocking, which kills the
         child) has given `s` away.
      4. A child's `stdin`, `stdout` or `stderr` pipe, a socket from
         `net.connect` or `l.accept()`, or `stdio`'s (item 8.2) works. A
         child's stream that has no descriptor here, as its `p.stdout`
         when `stdout:` sent it to a file or its `p.stdin` when `stdin:`
         gave it one, is refused as closed (item 8.3's `ClosedError`). On
         `--target node`, `stdin:`, `stdout:` and `stderr:` stay a
         compile error.
   9. `tied: true` ties the child to this program's life: when this
      program ends, however it ends, a SIGKILL or a crash included, the
      kernel sends the child SIGKILL. The child sets it before it
      executes (Linux's `PR_SET_PDEATHSIG`), and a child whose parent
      ended before then runs nothing. It reaches the child alone, not
      what the child starts: give those `tied: true` in turn, or start
      the child with `contain: true` and stop its tree. On a return from
      `main`, the exit cleanups run before the tie fires, so an armed
      `p.stopOnExit()` on a tied child sends its SIGTERM first
      ("Cleanups"); a SIGKILL from outside can prevent or cut short
      those cleanups. A
      set-user-ID or set-group-ID program, or one with file capabilities,
      loses the tie when it executes; the kernel also clears it when the
      child changes its effective user ID, effective group ID,
      filesystem user ID or filesystem group ID, and the child can clear
      or replace it with prctl itself. It needs nothing beyond `proc`.
      1. Native Linux only. On macOS, which has no such call, the start
         gives an `UnsupportedError`, "tied: macOS has no way for the
         kernel to end a child when this program ends; leave `tied:` out
         there", and starts nothing: it is never ignored. On `--target
         node` `tied:` other than the literal `false` is a compile error
         that names it.
      2. `proc.output` has no `tied:`: it waits for its child, and its
         deadline (`timeout_ms:`) ends it.
   10. `stop_grace_ms: n` gives the child time
       to end cleanly when the task that started it stops while it runs
       (Tasks, item 7): the child, or the group it leads (`group:`,
       `session:`, `pty:`), gets SIGTERM, then SIGKILL once `n` milliseconds have
       passed, unless the runtime has reaped it by then. When
       cancellation releases the last reference to a pipe's Stream, this
       program's end closes; another task can keep it open by holding
       either the Process or that Stream (Tasks, item 7). A child that
       writes to a pipe whose end has closed gets SIGPIPE or EPIPE during
       its grace; give it `stdout:` or `stderr:` paths for its last words.
       The readiness thread polls with a 10 ms timeout; scheduling, lock
       contention, and pass work can delay escalation. A child that
       leads no group and ends within the grace is never signalled
       again, so a pid the system gave to another process never gets
       the SIGKILL; with `group:`, `session:` or `pty:`, a leader that has
       exited stays a zombie until the grace's end (at the program's
       end, until the program ends: item 2), and the group's SIGKILL
       then reaches what is left of its group, as a stop's kill does
       without a grace. `n` is an `int` from 0 to 600000; `0`, the
       default, is the SIGKILL at once. The stop does not wait for the
       grace: `h.cancel()` returns once the task has stopped. The grace
       counts from this program's first SIGTERM to the child: a stop's,
       `p.kill()`'s on a child that leads no group, or
       `p.killGroup()`'s, timed by a clock read made after it is sent.
       Cancellation sends no additional SIGTERM, and once a stop has
       begun its grace, from its own SIGTERM or from an earlier
       `p.kill()` or `p.killGroup()` it counts from, a `p.kill()` or
       `p.killGroup()` without `force: true` sends nothing more (the
       stop's deadline and SIGKILL stand; `force: true` still sends
       SIGKILL at once). It
       uses the first TERM's deadline while the clock remains
       available; an unknown
       TERM timestamp or a later failed clock read causes prompt
       escalation. It needs nothing beyond `proc`.
       1. A literal outside 0..600000 does not compile; a value outside
          it gives an `InvalidError`, "stop_grace_ms: the grace must be
          in 0..600000 milliseconds", and starts nothing. A positive
          grace beside `detach: true`, whose child no stop reaches,
          gives an `InvalidError` too, "stop_grace_ms: a detached child
          is never stopped with its task; leave `stop_grace_ms:` out",
          and starts nothing. A positive grace with `contain: true` returns
          `UnsupportedError` and starts nothing; zero remains supported
          with both.
       2. When `main` returns during a grace, the program's end waits
          it out: it ends once each child still in its grace has ended,
          or sends that child, or what is left of its group, the
          SIGKILL when the grace runs out, so the end waits at most the
          rest of the longest grace still running. A child that leads
          no group has ended at its reap. With `group:`, `session:` or
          `pty:`, the group has ended once its leader has exited and no
          live member of it is seen: on Linux, three scans in a row see
          none (as `p.groupSize()` counts them); on macOS, a signal 0
          sent to the group reaches no one. The group then gets its
          SIGKILL anyway, which reaches a member that was missed, and
          the leader stays a zombie until the program ends, so that
          SIGKILL reaches only its group. Where Linux can't count the
          group (as `p.groupSize()`'s `UnsupportedError` cases), the
          wait runs to the grace's end.
          A stop asked of a task just before the end, which no pass had
          made by then, is made first: the SIGKILL where the grace is 0
          or left out, or the SIGTERM that starts the grace. A signal
          that ends the program during that wait, or a clock that can't
          be read (the SIGKILL goes at once), cuts it short. In a
          program that holds `signals`, SIGHUP, SIGINT and SIGTERM stay
          the program's to handle during that wait ("Cleanups", item
          1.3) and do not cut it short; a signal that still ends the
          program by its default action does, such as SIGKILL, a SIGQUIT
          the program has not captured, or a SIGHUP, SIGINT or SIGTERM
          whose default action `signals.stop()` has restored.
       3. `proc.output` takes `stop_grace_ms:` too (item 3.7).
       4. Native Linux and macOS. On `--target node` `stop_grace_ms:`
          other than the literal `0` is a compile error that names it.
   11. `pty: proc.Pty(rows: 24, cols: 80)` starts the child on a new
       pseudo-terminal of that size: its standard input, output and error are the new
       terminal, in a session of its own that it leads, with the terminal
       as the session's controlling terminal. So a program that asks
       whether it runs on a terminal (`isatty`) sees one, and the
       terminal does what a terminal does: what this program writes to
       `p.pty` the child reads as typed, and what the child writes is
       read from `p.pty`. With the default terminal settings, writing
       `0x03` (Ctrl-C) generates SIGINT for the terminal's foreground
       process group, which ends a child that does not catch it. The
       child can change those settings; in raw mode the byte can arrive
       as input without generating a signal. `rows:` and `cols:` are
       each `int in 1..65535`: a value that may be outside that range is
       a compile error, so clamp it, as in `n.max(1).min(65535)`. It
       needs nothing beyond `proc`.
       1. `p.stdin`, `p.stdout` and `p.stderr` have no descriptor: a
          write fails and a read gives the end at once, as for a
          redirect. `p.pty` gives the end once the child and everything
          that holds its terminal have ended (Linux's EIO there is that
          end). `now p.resizePty(rows: r, cols: c)!` sets a new size,
          and the child's foreground group gets SIGWINCH. Closing
          `p.pty`, `now p.close()`, or releasing the Process and every
          `p.pty` Stream taken from it hangs up the terminal: the
          child's session gets SIGHUP, which ends a child that does not
          catch it.
       2. The child leads its session, and so its process group, which
          the Process holds as `group: true`'s: `p.killGroup()` reaches
          it.
       3. `pty:` cannot also take `terminal:`, `stdin:`, `stdout:`,
          `stderr:`, `append:`, `session:`, `group:` or `detach:`: each
          is a compile error that names it. `nice:`, `tied:`, `cwd:`,
          `env:`, `confine:` and `contain:` go with it.
       4. The OS sandbox gets no pty grant from this. On Linux the
          terminal is opened through its master (TIOCGPTPEER), never by
          a /dev/pts path, and the sandbox's Landlock rules check that
          open as one of /dev/pts/<n>; macOS opens it by the name
          TIOCPTYGNAME gives. So where this program itself runs under
          the sandbox (`lsc run --os-sandbox`, or started by
          another program with `confine:`) and its rules refuse
          /dev/ptmx's open for writing or that open of the terminal, the
          start gives a `SandboxError`, "proc.start "<path>": pty: the
          new terminal was refused (the OS sandbox grants no terminal;
          else a policy of this host)", and starts nothing; grants of
          the whole filesystem allow it. Granting /dev/ptmx alone does
          not grant its terminal, and granting /dev/pts broadly would
          expose the terminals that already exist, so the sandbox grants
          neither. Outside the sandbox, a host policy (SELinux,
          AppArmor, a device cgroup) that refuses /dev/ptmx gives the
          same error. A `pty:` child's own `confine:` never refuses its
          terminal: this program opens it before the child exists. The
          confined child may open that terminal again by its path (item
          1.5.6), and another terminal only as its grants reach files:
          `fs.read` reads any of them and `fs.write` writes them, so
          with neither it opens none.
       5. Native Linux and macOS. On `--target node`, `pty:` other than
          a written `null`, `p.pty` and `p.resizePty` are compile errors
          that name them: node has no pseudo-terminal without a native
          module.
   12. `secret: key, secret_fd: 9` gives the child the Bytes `key` on
       its descriptor 9, for a program that reads a key from a
       descriptor, as `sh -c 'run --key-file /dev/fd/9'` or a script's
       `read -r KEY <&9` does, so the key is never in its arguments, its
       environment or a file. The runtime makes a pipe, writes the bytes
       into it whole and closes its write end before the child starts;
       the child holds its read end as `secret_fd:`, so it reads the
       bytes, then end of file. Every other descriptor above 2 still
       closes (a planned change would give a child more); with `confine:` the child
       keeps this one too, as it is the start's own gift, not a file a
       rule would hold, placed once the Landlock rules are in. It needs
       nothing beyond `proc`.
       1. The two labels go together: either alone is a compile error
          that names the other. `secret:` is `Bytes` (`s.bytes()` for a
          str), as `keychain.get` gives a key. A `Secret<Bytes>`
          ("Secrets", item 1) goes in as `secret: key.reveal()`, written
          in the call itself, so the value is never bound and a search
          for `reveal` finds the call. At most 4096 bytes, which every pipe holds whole, so no
          write waits on a reader. `secret_fd:` is an `int` from 3 to 9,
          which a shell's `<&9` can name; 0 to 2 are the standard
          streams. A literal outside 3..9 is a compile error, and a
          value known only at run time outside it, or more than 4096
          bytes, an `InvalidError` ("proc.start "<path>": secret_fd: the
          descriptor must be 3 to 9; ...", "...: secret: more than 4096
          bytes, ..."), and nothing starts. No message, log or debug
          output holds the bytes.
       2. `proc.exec` takes both labels too, the same way (item 11).
       3. Native Linux and macOS. On `--target node`, `proc.start` with
          `secret:` is a compile error that names it.
2. `p.wait(timeout_ms: t)` gives `TimedOutError("timed out")` when the child has
   not ended within `t` milliseconds. The child runs on: kill it, or wait
   again.
3. `proc.output(path, args: [...], timeout_ms: t)` runs a program to its
   end and gives `ProcessOutput(status:, stdout:, stderr:)`: the status as
   `p.wait()` gives it, and each stream's bytes. It takes `args:` and any
   of `env:`, `inherit:`, `unset:`, `cwd:` (as `proc.start` does, with the
   same defaults and the `inherit:` list), `input:`, `timeout_ms:`,
   `max_bytes:`, `group:` (item 4), `contain:` (item 5), `nice:` (item
   6) and `stop_grace_ms:` (item 7), in any order; their values run in
   the order written.
   1. `input: Bytes` is the child's whole standard input; without it the
      child reads end of file at once.
   2. `timeout_ms:` is required and bounds normal collection, not each
      read; a positive stop grace (item 7) extends cleanup before return.
      `max_bytes:` (default 16 MiB) caps each of standard output and
      standard error. Both are read at once, so a chatty standard error
      never blocks the child. Each must be at least 1: a literal below 1
      does not compile, and a value below 1 gives an `IoError` and starts
      nothing.
   3. Past the deadline it yields `TimedOutError("timed out")`, past
      `max_bytes` `TooLargeError("output too large")`. Either way the child is killed,
      waited and closed first. A start that fails gives `proc.start`'s
      error.
   4. Only the child is killed. A grandchild that the child starts in the
      background, as `sh -c "server &"` does, keeps the pipes open: the
      call waits for their end, times out, loses the child's output, and
      the grandchild runs on. Redirect a background command's output
      (`server >/dev/null 2>&1 &`), or, natively, give `group: true`: the
      child then leads a process group of its own, and a timeout, too
      much output or a cancel kills the whole group, grandchild included.
      Node has no `group:` yet, and refuses it.
   5. `contain: true` (Linux; item 1.6) starts the child contained, so a
      grandchild that leaves the group, as `setsid` does, is reached too:
      each kill is `killTree(force: true)`, and before the call returns,
      however it ends but a stop of its task, whatever the child started
      that still runs is killed and waited for, a daemon it left running
      too. A tree that has not ended 5 s after its kill, such as a member
      stuck in the kernel, makes the call fail with a `TimedOutError` that
      says so. A stop of its task kills the tree without waiting. Where
      the system can't hold it, the call gives `proc.start`'s
      `UnsupportedError` and starts nothing; node refuses `contain:`.
   6. `nice: n` runs the child with that nice value, as `proc.start`'s
      `nice:` does (item 1.7): a value below this program's without
      privilege, or outside -20..19, gives `proc.start`'s error and
      starts nothing; node refuses it.
   7. `stop_grace_ms: n` (item 1.10) makes each of the call's kills, at
      its deadline, past `max_bytes` or on a failed read, SIGTERM first,
      to the child or, with `group:`, to its group, then SIGKILL once `n`
      milliseconds have passed while the child runs. The grace controls
      signal escalation; return also waits for collector completion and
      child termination. Once the grace counted from the SIGTERM has run
      out, the call stops reading and writing, so without `group:` a
      grandchild that holds a pipe or the child's standard input holds
      the call for the grace at most. After any stop it makes (a
      timeout, too much output or a failed read), a graced group call
      waits out the whole grace before returning, since the group's
      SIGKILL waits it out (nothing says when every member has ended).
      The kill is made once, however many of the call's reads and writes
      fail. Draining continues until EOF or the grace deadline unless a
      read or clock error ends it earlier; what the child writes then is
      not returned, since a call that kills gives its error, not its
      output: the failure that made the stop, which a deadline another
      read or write meets later, during the grace, does not replace.
      A stop of the call's task gives the child the same
      grace, but the call's pipes close at the stop, so what the child
      writes then is lost. Cancellation sends no additional SIGTERM. It
      uses the first TERM's deadline while the clock remains available;
      an unknown TERM timestamp or a later failed clock read causes
      prompt escalation. A positive grace with
      `contain: true` returns `UnsupportedError` (`proc.start`'s); zero
      remains supported. Node refuses a grace other than the literal
      `0`.
4. `proc.only(path)` is checked at run time: a narrowed `proc` refuses
   any other program with `SandboxError("permission denied")`, not a
   compile error; an empty path gives
   `NotFoundError("the path is empty")`, under a narrowing
   too. So a test sandboxes code that runs programs by passing a
   narrowing: `lookup[proc.only(fake)](...)` can run only `fake`, and a
   call to the real `/usr/bin/security` fails. A bare name is found on
   the child's `PATH` first, then checked.
5. `proc.alive(pid)` is whether a process has the id `pid`: kill(2) with
   signal 0, which checks and sends nothing. A process of another user
   is alive too (EPERM); a pid outside 1..2147483647, which kill would
   read as a process group, is `false`. A child of this program's that
   has ended reads alive until it is reaped, as a zombie does: natively
   the runtime reaps it within about 10 ms; on node the first
   `proc.alive` call that finds it lets node reap it at the program's next
   wait, so a loop that sleeps between checks ends on both targets, but
   one check right after the exit may read `true` on node where native
   reads `false`. Once `p.wait()` has returned, its pid may be another
   process's, so to watch a child, wait for it. A child started with
   `group:`, `session:` or `pty:`, and not `detach:`, is the exception: it stays
   a zombie, and reads alive, from its exit until its `Process` is
   released, so that `p.killGroup()` never signals a group whose id
   another process took (docs/m8-processes-sockets.md, "Process
   groups"). It answers under any
   narrowing of `proc`, as `proc.selfPid()` does, and does not wait:
   `if proc.alive(pid):` checks a pid file's process.
6. `proc.sessionOf(pid)` is the id of the session that process `pid`
   belongs to, by getsid(2), as an `int`, or an `IoError`. A process with
   no such pid, or a pid outside 1..2147483647, gives
   `NotFoundError("not found")`. A session keeps its members through a
   new process group, exec and the death of their parent, and only
   `setsid` leaves it, so a program that started a child with
   `session: true` finds what is left of that child's work by the
   child's pid: a process is in that session when its
   `proc.sessionOf(pid)` is the child's pid. On Linux, 0 means the
   session's leader is outside this process's pid namespace, so no
   session it started. macOS's ps prints
   every session as 0; this asks the kernel. It answers under any
   narrowing of `proc`, as `proc.alive` does, signals nothing and does
   not wait. It is native only: node has no getsid, so `--target node`
   refuses it at compile time.
7. `proc.disableCoreDumps()` stops the system writing a core of the
   program, so no core can hold a secret it had in memory, wherever
   `/proc/sys/kernel/core_pattern` sends cores: to a file, or through a
   pipe to a helper such as apport or systemd-coredump, which gets the
   whole memory and ignores a core file size limit of 0.
   1. On Linux it marks the process not dumpable (prctl(2),
      `PR_SET_DUMPABLE` to 0): the kernel then dumps nothing of it,
      neither to a file nor to a pipe. It also sets the core file size
      limit (RLIMIT_CORE), soft and hard, to 1 byte: a core file needs at
      least a page, and the kernel aborts a piped core when the limit is
      exactly 1. Where the hard limit already is 0, the limit stays 0. On
      macOS, which has no pipe pattern, it sets the limit, soft and hard,
      to 0.
   2. A child it starts afterwards inherits the limit, so the kernel
      writes no core of it either, as long as the child leaves the
      limit at 1. A new program is dumpable again (execve(2) resets the
      mark), so a child that lowers its own limit to 0, as `ulimit -c 0`
      or Python's `resource.setrlimit(RLIMIT_CORE, (0, 0))` does, can be
      dumped through a pipe pattern again. It can never raise the limit
      above 1. Where the program started with a hard limit of 0 (as
      `ulimit -H -c 0` or systemd's `LimitCORE=0` set), the limit cannot
      go up to 1 without privilege, so it stays 0: the program itself is
      still covered, by step 1, but on a host whose core_pattern pipes, a
      child's crash still reaches the helper. Start such a program with
      a hard limit of at least 1 (`LimitCORE=1`, `prlimit --core=1:1`)
      where its children see a secret.
   3. What else not being dumpable changes, on Linux: another process of
      the same user can no longer attach to the program (gdb, strace and
      perf with `-p`, `process_vm_readv`) or read its private /proc files
      (`/proc/<pid>/environ`, `mem`, `maps`, `fd` and the like), which
      the kernel now shows as root's; only root, or a process with
      `CAP_SYS_PTRACE`, still can. The program itself still lists
      `/proc/self/fd` and reads `/proc/self/maps`, `status`, `limits`,
      `cgroup` and `mountinfo`, but no longer `/proc/self/environ` or
      `/proc/self/auxv` (permission denied), nor its other files that
      only their owner may read, such as `mem` and `mountstats`.
   4. On macOS, ReportCrash still writes a crash report of a crash, as
      it does for every program: the stack backtrace, the crashed
      thread's registers and the loaded images, not the program's
      memory, though a register may hold a few bytes of a secret.
   5. Each step is read back. The limit's read-back cannot be faked by a
      seccomp policy that answers getrlimit with success without making
      the call; the mark's can: a policy that answers both prctl calls
      with 0 reads as "not dumpable". `lsc run --os-sandbox`'s
      filter allows prctl, so only an outer policy could do that, and
      then only the limit guards.
   A process cannot raise its hard limit again, and the runtime never
   makes the process dumpable again (LightScript code has no prctl), so
   the call is for good until the program runs a new one. It sets no
   other limit, and never raises the hard one; a soft limit of 0 under
   a hard one above 0 goes up to 1, which writes no core either.
   It gives `null`, or an `IoError`: under a narrowing of `proc` it
   changes nothing and gives `SandboxError("permission denied")`, as
   `proc.umask` changes nothing there, and a failed call gives the
   system's error. It does not wait. Call it at the top of `main`, before
   the program starts a child or reads a secret, and stop on its error:
   `if proc.disableCoreDumps() is IoError: return 1`. It is native only:
   node has no setrlimit, so `--target node` refuses it at compile time.
8. `proc.sendSignal(p, "hup")` sends SIGHUP to the child `p`, and
   `proc.sendSignal(p, "int")` SIGINT; "quit", "usr1", "usr2", "stop"
   and "cont" send SIGQUIT, SIGUSR1, SIGUSR2, SIGSTOP and SIGCONT, so
   `proc.sendSignal(p, "stop")` pauses the child and
   `proc.sendSignal(p, "cont")` lets it go on. While the child
   is stopped, `now p.kill(force: true)` ends it at once, and so do
   `now p.kill()` (SIGTERM) and "hup", "int", "usr1" and "usr2" when the
   child neither catches, ignores nor blocks them; a signal it catches,
   and "quit", wait until "cont". A child being traced by a debugger
   still ends at once on `now p.kill(force: true)`; the others wait until
   its debugger, not "cont", resumes it. SIGTERM and SIGKILL are
   `now p.kill()` and `now p.kill(force: true)`. The name is a str
   literal, so a wrong one, or one only known at run time, does not
   compile. It checks that the runtime has not reaped the child and
   sends in one step, under the lock the reaper takes, so the signal
   never reaches a process that took the child's pid after its reap, as
   a `/bin/kill <pid>` after `p.tryWait()` can. It gives `null`
   once sent, and does not wait: sent before the reap, that is, so an
   exited child not yet reaped takes it too. It gives
   `NotFoundError("not found")`, sending nothing, when the child has
   been reaped (after `p.wait()` has returned, say);
   `SandboxError("permission denied")`, sending nothing, under a
   narrowing of `proc`; and kill(2)'s own error where that fails. A
   child that leads a group and has exited counts as ended too. Node
   behaves the same: it checks and sends on the thread that reaps, and
   runs no task while it delivers a batch of reaped children.
9. The process table. `all <= proc.list()`
   gives every process as a `List<ProcInfo>`, `p <= proc.info(pid)` one
   `ProcInfo`, and `kids <= proc.children(pid)` the processes whose
   parent is `pid` (none where there is no such process). Each waits and
   gives `| IoError`, and each `ProcInfo` is a snapshot: reading it again
   reads nothing. They need `proc.read`, which `proc` holds; a function
   that only watches lists `proc.read` and can start nothing.
   1. A `ProcInfo`'s fields: `pid`, `parent`, `group` (its process
      group), `session` (`int | null`), `uid` (the effective user ID),
      `user` (`str | null`, the name /etc/passwd gives that ID, or
      this account's own as `env.userName()` finds it), `name` (the
      kernel's name for it: at most 15 bytes on Linux, 16 on macOS, with
      one U+FFFD for each maximal part of a sequence that is not UTF-8,
      as `b.textLossy()` gives, since the kernel can cut a character), `state` ("running", "sleeping", "waiting" for disk,
      "stopped", "traced", "zombie", "idle", "dead", "starting" on
      macOS, or "other"), `startNs` (when it started, in ns since 1970),
      `cpuNs` (`int | null`, user and system CPU time in ns),
      `residentBytes` (`int | null`, its resident memory) and `cgroup`
      (`str | null`, its cgroup v2 path, Linux only). It has no
      argv, working folder or environment: those need more authority
      than a watcher should hold.
   2. What each OS gives. Linux reads /proc's `stat`, `status` and
      `cgroup` files; its times count in 10 ms ticks, and `startNs`
      counts from the boot time /proc/stat gives in whole seconds, as
      `ps` does, so one process's `startNs` is the same in every read
      until the system clock is stepped (`date -s`, an NTP step), which
      moves the boot time and so every process's `startNs`. macOS reads
      sysctl kern.proc, with proc_info for `cpuNs` and `residentBytes`,
      which macOS gives only for this user's processes unless the
      program runs as root (null otherwise); `cgroup` is null there.
      On Linux a kernel thread's `residentBytes` is null. A process that
      ends while the table is read is left out of a list, and
      `proc.info` of it is `NotFoundError("not found")`; so is a pid
      that names no process. A file or record not in the form expected
      is an `InvalidDataError` that names the file and the field, never
      a zero.
   3. `look[proc.read.user("builder")]()` passes a `proc.read` that sees
      only that user's processes: a list leaves the others out, and
      `proc.info` of another user's pid is
      `SandboxError("permission denied")`. A process whose user has no
      name is nobody's, and so is one whose user's name is not UTF-8 or
      holds U+FFFD (`user` shows each bad sequence as U+FFFD, so two
      accounts could show as one name). On Linux, a process showing the
      overflow user ID (/proc/sys/kernel/overflowuid, 65534 by default,
      which a user namespace shows for every user it does not map) is
      nobody's too, whatever /etc/passwd calls that ID, so
      `.user("nobody")`, where /etc/passwd gives `nobody` that ID, lists
      no process at all, a real `nobody`'s included, and in a namespace
      never passes root's; a narrowed call fails when that setting cannot
      be read, with an error that names /proc/sys/kernel/overflowuid
      (`PermissionError` where the open is refused, else `OtherIoError`).
      On macOS, which
      keeps ordinary accounts in Directory Services, a `.user(name)` this
      program cannot place (not in /etc/passwd, and not its own session's
      user) makes each call an `UnsupportedError` that says so, never a
      silent empty list. `proc.only(path)` holds no `proc.read`: passing
      it where a function needs `proc.read` does not compile, and a
      `proc.only` value that reaches one of these calls through a
      function that takes `proc` gets `SandboxError`. `proc.alive(pid)`
      answers under every narrowing, as before.
   4. `--grant proc.read` and `--grant
      proc.read.user=NAME` narrow `main` the same way. Under
      `lsc run --os-sandbox` on Linux, with no file system grant
      permitting /proc's reads (`fs.read` can), the three calls fail
      closed for now, with `PermissionError`: a Landlock rule that
      opened /proc's stat files would open every process's command line
      too, so no rule of `proc.read`'s gives /proc yet.
   5. Native only for now: `--target node` refuses the three calls at
      compile time.

   ```lsc
   fn watch[proc.read, log]() -> null | IoError:
     all <= proc.list()
     for p in all!:
       if (p.residentBytes ?: 0) > 1000000000000: log(f'${p.pid} ${p.name}')
     null

   fn main[proc, log]() -> null | IoError:
     me <= proc.info(proc.selfPid())
     log(me!.parent > 0)
     await watch[proc.read, log]()!
     null
   ```

   ```output
   true
   ```
10. `proc.parentPid()` is the process id of this program's parent, by
    getppid(2), as an `int`; it cannot fail. It reads the parent when
    called, not at start: once the parent has ended, it is the process
    the program was given to, init (1) or a subreaper, never the old
    pid. On Linux, 0 means the parent is outside this process's pid
    namespace, as for a container's first process. It answers under any
    narrowing of `proc`, as `proc.selfPid()` does, and does not wait.
    Native Linux and macOS ask the kernel; node reads `process.ppid`.
11. `failed <= proc.exec(path, args: [...])` runs `path` in this
    program's own place, by execve(2): the program that called it is
    gone, and `path` keeps its process id, parent, process group and
    session, children, limits, umask and working directory, and its
    standard input, output and error (descriptors 0 to 2; every other
    descriptor closes but `secret_fd:`'s, below). It takes `proc.start`'s `env:`, `inherit:` and
    `unset:`, with their defaults and rules (item 1.1): with no
    `inherit:`, the new program's environment is `env:` alone. It takes
    no `cwd:`: the working directory is the whole process's, and changing
    it before the exec would move every other task's relative paths too,
    so change it in the new program (`sh -c 'cd dir && exec ...'`). The
    path is found and checked as `proc.start` finds and checks it, so a
    narrowed `proc` (`proc.only`) refuses another program with a
    `SandboxError`. It needs `proc` and `stdio` (the new program gets
    this program's standard streams, as `terminal: true` gives them), and
    `env` for `inherit:`; a served operation may not call it. The new
    program starts as a child of `proc.start` would: every signal at its
    default action but one this program started with ignored, unless
    `default_signals:` names it, with SIGPIPE and SIGCHLD at their
    defaults always; none blocked (so no capture of `signals` is left
    behind); and the standard descriptors back in the modes they had when
    this program started. It gives an `IoError` only when the exec fails,
    named `proc.exec "<path>": ...` as a failed start is (a bare name's
    say "not found on its PATH" and "its environment has no PATH"), and
    then this program goes on as it was before the call: its signal mask,
    the signal actions the exec changed for the new program and its
    standard descriptors' modes are put back. Two things stay: each
    descriptor above 2 stays close-on-exec, as after any start, and
    terminal settings the exec put back for a failed `stdio.readSecret`
    stay back (below). A cleanup (`fs.removeOnExit`, `p.stopOnExit`) armed
    or running would never finish, since the process does not exit: the
    exec refuses while one is, with an `InvalidError`, so cancel it first.
    A `stdio.readSecret` under way has the terminal with echo, line
    editing and its signal keys off until it puts them back, which the new
    program would never see: the exec refuses while one is, with an
    `InvalidError`, and a secret read that starts in the instant the exec
    runs is the error a second read is. After a `stdio.readSecret` whose
    settings could not be put back ("Terminals", item 1), the exec first
    tries again to put them back, and goes ahead even where that fails
    again. Where it put them back and the exec then fails, they stay back,
    and that read's handlers for SIGHUP, SIGINT, SIGQUIT and SIGTERM are
    gone, as after a read that put its settings back itself.
    `default_signals: ["int", "quit"]` gives the new program those signals
    at their default action even where this program started with them
    ignored, as a shell's background job starts with SIGINT and SIGQUIT (a
    shell's `trap - INT QUIT` before `exec`); it takes a list literal of
    "hup", "int", "quit" and "term", and any other name, or a list known
    only at run time, is a compile error. A Writer's held bytes are not
    written: flush it first. Once any write to standard output has been
    refused, even one whose error the program handled, every later
    `proc.exec` in the run fails with that refusal's error and does not
    replace the program. In the instant before the exec, a SIGPIPE
    another task causes ends the process, as with Rust's `Command::exec`.
    Native Linux and macOS only: node's `process.execve` aborts the
    process on a failed exec rather than giving an error back, so
    `--target node` refuses `proc.exec` at compile time. `secret: key, secret_fd: 9`
    gives the new program the Bytes `key` on descriptor 9 (3 to 9),
    then end of file, with `proc.start`'s rules (item 1.12), as in
    `failed <= proc.exec("/bin/sh", args: ["run.sh"], secret: key,
    secret_fd: 9)`; every other descriptor above 2 still closes. The
    pipe takes descriptor 9 as the very last step before the exec, and
    only where this program holds nothing at 9: one it holds there
    (a file, a socket, a descriptor foreign code opened) is never
    closed or replaced, and the exec refuses with an `InvalidError`
    ("proc.exec "<path>": secret_fd: this program holds that
    descriptor open already; ..."), so give one it does not hold. A
    start under way in another task holds its own pipes and process
    descriptor for that moment, and one may sit on 9: the exec refuses
    it the same way, and trying again once that start is done works.
    The runtime's own descriptors that live as long as the program (the
    readiness set, its wake, signal and cleanup pipes, the saved copies
    of 0 to 2 and /dev/null) move to 10 or above when that duplication
    succeeds. If it fails (for example, the descriptor limit leaves no
    free number there), they keep a number above 2 and can still be in
    the way. No start's child can take
    the pipe in that instant: a start's close-on-exec pass, clone and
    fork wait for the exec's last steps. After the pipe is placed and
    the execve fails, descriptor 9 is closed again; a refusal because 9
    is in use leaves the descriptor there open, as it was.

12. Another process's arguments, working folder and open files. `argv <= proc.args(pid)` gives process
    `pid`'s arguments as a `List<str>`, its program's name first, as
    the process last left them; `dir <= proc.cwd(pid)` its working
    folder; and `open <= proc.files(pid)` its open file descriptors as a
    `List<ProcFile>`, in the kernel's order (by number). Each waits and
    gives `| IoError`, and each is a snapshot. They need `proc.inspect`,
    which `proc` holds and `proc.read` does not: arguments can hold
    secrets, so a watcher that holds `proc.read` never sees them.
    1. A `ProcFile`'s fields: `fd`, `kind` ("path" for a file, folder or
       device, "socket", "pipe", or "other", such as Linux's eventfd and
       memfd and macOS's kqueue) and `path` (`str | null`, a "path"'s path, null
       for the other kinds and, on macOS, for a file whose path cannot be
       confirmed: item 2).
    2. What each OS gives. Linux reads /proc/<pid>'s `cmdline`, `cwd` and
       `fd` links, through one held /proc/<pid> descriptor with its
       `status` file, so the user checked is the process read. It shows
       any process's arguments, as `ps` does, but another user's working
       folder and files only to root or a process allowed to trace it:
       those are `PermissionError`. A kernel thread's or a zombie's
       arguments are an empty list, and a folder or file removed since
       it was opened keeps the kernel's " (deleted)" at the end of its
       path. macOS reads sysctl kern.procargs2 and proc_info, and gives
       another user's arguments, folder and files only to root: each is
       `PermissionError`, never an empty list. A pid that names no
       process, a thread that leads none, or, on macOS, a process that
       ended or gave its pid to another while it was read, or the
       arguments of this user's zombie, is `NotFoundError("not found")`;
       on macOS an argument record larger than KERN_ARGMAX is a
       `TooLargeError`. macOS can hand back a path that no longer names
       the file (cut short past 1,024 bytes, or rebuilt from a stale name
       after a file was removed, renamed or moved), so each path it gives
       is checked to name the same file (device and inode) before it is
       used: where it cannot be confirmed (it names another file or none,
       or this program cannot stat it), a working folder is an
       `InvalidDataError` and an open file's `path` is `null`. An argument or a path that is not
       UTF-8 is an `InvalidDataError` that names it, never U+FFFD, and
       fails the whole call.
    3. `look[proc.inspect.user("builder")]()` passes a `proc.inspect` that
       inspects only that user's processes: another user's process is
       `SandboxError("permission denied")`, whatever the kernel would
       answer about the folder, files or arguments themselves. Every
       user ID of the process (real, effective, saved and, on Linux, file
       system) must be that user's, both before and after the answer is
       read. That is the whole bound: no OS call freezes another
       process's credentials. A process whose IDs are all one user's
       takes another user's ID only by running a set-user-ID program (or
       one given the capability to change IDs), and such a program can
       act as its other user between the two checks and drop back. The
       kernel itself checks the folder and the files (not the
       arguments) against the reader's own rights to trace that
       program: a reader without them is refused there; for a reader
       that has them (root, `CAP_SYS_PTRACE`, or on macOS root), the
       narrowing is the only guard, and the arguments, folder and files
       read in that window are given. A process that
       /proc itself hides or refuses (hidepid) is `NotFoundError` or
       `PermissionError` first, since its user cannot be read. On Linux,
       a user ID that the reader's user namespace does not map, which
       /proc shows as the overflow ID (/proc/sys/kernel/overflowuid,
       65534 by default, often `nobody`), names no account, so such a
       process is never the named user's, and so
       `proc.inspect.user("nobody")`, where /etc/passwd gives `nobody`
       that ID, inspects no process at all; a narrowed call fails when
       that setting cannot be read, with an error that names
       /proc/sys/kernel/overflowuid (`PermissionError` where the open is
       refused, else `OtherIoError`, never `NotFoundError`). Names are matched exactly: an
       account whose name is not UTF-8 or holds U+FFFD is no narrowing's
       and places none, so two accounts that show as one name never
       pass as each other. On macOS,
       ordinary accounts live in Directory Services, not /etc/passwd, and
       a program reaches only its own session's user name there, so a
       narrowing to a name it cannot place is an `UnsupportedError` that
       says so, never a refusal of that user's processes as another's.
       `proc.only(path)` holds no `proc.inspect`, as it holds no
       `proc.read`.
    4. `--grant proc.inspect` and `--grant
       proc.inspect.user=NAME` narrow `main` the same way. Under
       `lsc run --os-sandbox` on Linux, with no file system
       grant permitting /proc's reads (`fs.read` can), the three calls
       fail closed for now, with `PermissionError` (`NotFoundError` where
       /proc is mounted with hidepid, which hides every process the
       sandboxed program may not trace): no Landlock rule of
       `proc.inspect`'s gives /proc, since one that did would open every
       process's files there.
    5. Native only for now: `--target node` refuses the three calls at
       compile time.

    ```lsc
    fn main[proc, log]() -> null | IoError:
      me = proc.selfPid()
      argv <= proc.args(me)
      log(argv!.length() > 0)
      dir <= proc.cwd(me)
      log(dir!.startsWith("/"))
      open <= proc.files(me)
      log(open!.length() > 0)
      null
    ```

    ```output
    true
    true
    true
    ```
13. A process held by its identity.
    `h <= proc.attach(pid, identity: i)` holds process `pid` through a
    pidfd and gives a `proc.Handle`: `h.pid`, and `h.identity`, on Linux
    `linux:<boot id>:<pidfs inode>`, a name for that one process for as
    long as the machine runs, which a later process at the same PID never
    has. It needs `proc.read`.
    1. `identity: null` holds whatever runs at `pid` now. A string holds
       only the process it names: once that one ended and another took its
       PID, the attach is `NotFoundError("not found: pid N is another
       process now")`. A pid outside 1 to 2147483647, or an identity not
       of that form, is an `InvalidError`; a pid that names no process is
       `NotFoundError`.
    2. `proc.attach(p)` holds this program's own child `p`, under the
       reaper's lock, so it is that child and no later one; it needs no
       capability, and once `p.wait()` reaped the child it is
       `NotFoundError` ("the child has been reaped").
    3. `proc.info(h)`, `proc.args(h)`, `proc.cwd(h)` and `proc.files(h)`
       read the held process as item 9 and item 12 read a pid, then check
       that it has not been reaped: one that has been is
       `NotFoundError`, never another process's facts; one that ended
       but is not reaped yet reads as a zombie. A handle whose `pid` or
       `identity` was changed is `InvalidError`.
    4. `proc.sendSignal(h, name)` sends `hup`, `int`, `quit`, `term`,
       `kill`, `usr1`, `usr2`, `stop` or `cont`, written as a string
       literal, through the pidfd (pidfd_send_signal), so it never
       reaches a process that took the PID later. `stop` pauses the
       process and `cont` lets it go on. While it is stopped, `kill`
       ends it at once, and so do `hup`, `int`, `term`, `usr1` and `usr2`
       when it neither catches, ignores nor blocks them; a signal it
       catches, and `quit`, wait until `cont`. A process being traced by
       a debugger still ends at once on `kill`; the others wait until its
       debugger, not `cont`, resumes it.
       `proc.sendSignal(h, name, group: true)` sends
       `name` to the whole process group that `h`'s process leads, in one
       pidfd_send_signal with PIDFD_SIGNAL_PROCESS_GROUP. The kernel names
       the group by the pid the pidfd pins, so the send never reaches a
       group that took the same number later, and it still reaches the
       group's members after the leader has been reaped; once no member is
       left it is `NotFoundError`. A handle whose process is alive and
       does not lead its group is `InvalidError`, and nothing is sent.
       `group:` is a literal `true` or `false` with its label, and only on
       a `proc.Handle` (a child `Process` has `p.killGroup()`). It needs
       the unnarrowed `proc.signal`: a group may hold another user's
       processes, so under `proc.signal.user(name)` it is `SandboxError`.
       Linux only; node refuses it with every handle op. It needs
       `proc.signal`, which `proc` holds and `proc.read` does not: a
       reaper holds `proc.read` and `proc.signal` and can start nothing.
       `proc.signal.user(name)` signals only that user's processes
       (`SandboxError` for another's), as item 12's narrowing bounds
       `proc.inspect`; `proc.only(path)` holds no `proc.signal`; and
       `--grant proc.signal.user=NAME` narrows `main`.
    5. `h.wait(timeout_ms: t)` gives `null` once the process has ended and
       `TimedOutError` past `t` milliseconds; it reaps nothing, so a
       child's `p.wait()` still gives its status. `now h.close()` lets the
       hold go.
    6. Where this program's /proc belongs to another PID namespace than
       its own, attach is `UnsupportedError`, naming the cause. Under
       `lsc run --os-sandbox` on Linux, with Landlock active and
       no file system grant permitting the /proc reads attach needs,
       attach fails closed with `PermissionError`, as item 12's calls do;
       `fs.read` can permit attachment (a process outside the sandbox that a /proc mounted with hidepid hides from it is still `NotFoundError`, as for `proc.info`). Without `proc`, Landlock ABI 6 or
       later keeps the signal scope even when `proc.signal` is granted. A
       /proc file of the program's own that is missing (/proc mounted with
       `subset=pid` hides /proc/sys) is an `OtherIoError` that says so,
       never `NotFoundError`. On macOS, `proc.attach(pid, identity: i)`,
       `proc.attach(p)`, and `proc.sendSignal(h, "term")` return
       `UnsupportedError` for now. `--target node` refuses each at compile time: node has no
       pidfd.
    7. The pid-reuse and PID namespace cases (a later process at a reaped
       pid, by pid and by child, one in the same clock tick, a pid file
       read across namespaces, another namespace's /proc, and a user ID
       past 2^31) are tested only with `LSC_REQUIRE_USERNS=1`, on a host
       with user namespaces. Without that switch they skip on any host,
       printing `needs user namespaces; PR hosts refuse them`; the PR
       hosts refuse user namespaces and never set it. They ran green on
       main at fb009a5c, on a disposable host with user namespaces, on
       Nov 26, 2026: 32 of 32 passed, none skipped. The mutants that show they catch a reused pid (mutants 5 and 15) are still owed, until a PR host has a
       user-namespace lane. A program that signals by pid can rely on
       `proc.attach` by identity meanwhile: a wrong accept of a reused
       pid would be the same wrong kill that kill(1) by pid risks every
       time, so attaching is never worse than signalling by pid
       (the language team, Nov 26). lsc's resident build server
       (`serverKill`) and the nightly bench's served arm do.

    The example below is checked, not run: it needs Linux 6.9 or later,
    whose pidfds are on pidfs, where it prints `true` twice; on macOS, and
    on an older kernel, `proc.attach(p)` is `UnsupportedError`.

    ```lsc-check
    fn main[proc, log]() -> null | IoError:
      started <= proc.start("/bin/sleep", args: ["60"])
      p = started!
      attached <= proc.attach(p)
      let mut h = attached!
      log(h.identity.startsWith("linux:"))
      sent = proc.sendSignal(h, "term")
      if sent is IoError: return sent
      ended <= h.wait(timeout_ms: 5000)
      if ended is IoError: return ended
      status <= p.wait()
      now h.close()
      log(status is int)
      null
    ```
14. docs/m8-processes-sockets.md has the full rules.

## Sandbox: `lsc run --os-sandbox` (`lsc doc sandbox`)

`lsc run --os-sandbox prog.lsc -- args` starts a native program on Linux,
or on macOS under Seatbelt (item 6),
under OS rules for the capabilities its `main` lists, so the program, and
every program it starts, can do no more than those, whatever its own code
does. The flag
goes before the first source; after it, `--os-sandbox` is the program's
own word. `#!/usr/bin/env -S lsc run --os-sandbox` runs a script so. A
child started with `proc.start(..., confine: grants)` gets the same rules
(`lsc doc processes`, `confine:`).

1. What it holds, per capability the program was not granted (Landlock
   and seccomp, `PR_SET_NO_NEW_PRIVS`; runtime/sandbox.lsc's module
   comment lists each rule):
   1. Without `fs.read` or `fs.write`, it opens no file but its own,
      /dev/null, the files its stdio was opened on, its /proc/self and
      the few system files a granted capability needs (`lsc doc
      processes`, `confine:` item 1). `fs.read` adds reads anywhere;
      with a path, `--grant fs.read.under=<dir>`, reads beneath `<dir>`
      only, and `fs.under=<dir>` and `fs.write.under=<dir>` hold reads
      and writes, or writes, the same way. The path is resolved once, as the run
      starts (links resolved, made absolute), as the program's own
      narrowing pins it. A path that does not exist when the run starts
      gets no rule, so the program cannot make it there. `fs.write`
      without a path adds writes anywhere but lsc's cache folder, the account's own lsc
      folder (`<home>/.cache/lsc`, `<home>` from
      /etc/passwd, or `<folder>/lsc` where root's /etc/lsc/account-cache
      names `<folder>` for an account with no home, where the run keeps its builds and kept programs
      whatever `XDG_CACHE_HOME` or `HOME` say), `/var/tmp/lsc-<uid>`
      (where the run builds when it can't write the account's folder; where
`/var/tmp/lsc-<uid>` is missing and can't be made, a fresh private folder
in `TMPDIR` instead), made 0700 at each start where missing and left
      out where it is this uid's with mode 0700, and the folder holding
      lsc. An account /etc/passwd has no line for (on macOS, nor a
      `/Users/<login name>` it owns), and that /etc/lsc/account-cache
      names no folder for, is refused, saying why (add a passwd line, a
      line `<uid> <folder>` to the root-owned /etc/lsc/account-cache, or
      run without the flag); under cargo (`CARGO_PKG_NAME=lsc`, lsc's own tests) the run
      keeps them where `XDG_CACHE_HOME` names, as before, unprotected
      this way. Without `fs.write`, changing a file's mode,
      owner, times or extended attributes is refused.
   2. Without `proc`, it may `exec` only its own file (so a dynamically
      linked program needs `proc` to start), and it signals only its own
      process: on Linux 6.12 and later by Landlock's scope, before it by
      the seccomp filter, which refuses `kill`, `tkill`, `tgkill` and the
      queued signals to any other pid, process group or every process
      (signal 0, which sends nothing, goes through, so `proc.alive`
      answers as before), `pidfd_send_signal`, and naming another
      process or group as a descriptor's SIGIO owner (`F_SETOWN`,
      `F_SETOWN_EX`, `FIOSETOWN`, `SIOCSPGRP`). Before Linux 6.12 it
      also starts no new process: `fork`, `vfork` and `clone` without
      `CLONE_THREAD` are refused and `clone3` answers ENOSYS (glibc's
      `pthread_create` then uses `clone`), so threads still start; a
      forked child would keep the filter's checks, which name its
      parent.
      On every kernel it changes only its own limits, priority and
      scheduling: `prlimit64`, `setpriority`, `ioprio_set` and the
      `sched_set*` calls on another pid are refused. And System V IPC
      (`shmget`, `shmat`, `shmctl`, `shmdt`, `semget`, `semop`,
      `semctl`, `semtimedop`, `msgget`, `msgsnd`, `msgrcv`, `msgctl`) and
      POSIX message queues (the `mq_*` calls), which reach other
      processes' objects by key, id or name, answer ENOSYS, as on a
      kernel built without them.
   3. Without `net` or `listen`, `socket` is refused; without `net`,
      `connect`; without `listen`, `listen`, and from Linux 6.7 binding a
      TCP port.
   4. Without `env`, it starts with only the runtime's own variables.
   5. Always, whatever the grants: io_uring, and the TIOCSTI and
      TIOCLINUX terminal ioctls, are refused, the kernel keyrings
      (`keyctl`, `add_key`, `request_key`), whose session and user
      keyrings hold other processes' secrets, answer ENOSYS, as on a
      kernel without keyrings, and descriptors above stderr close at
      `exec`. A native program that hits one of these, or any rule
      above, gets EPERM, EACCES or ENOSYS and prints its own words, such
      as "Operation not permitted" or "Function not implemented"; this
      list is where to look.
   A refused call is an `IoError` the program sees (EACCES, EPERM or
   EXDEV; ENOSYS for the keyrings and, without `proc`, for System V IPC
   and POSIX message queues and, before Linux 6.12, for `clone3`), never
   a kill.
2. Where it refuses. The program never starts, and lsc exits with status
   1, saying why and that running without `--os-sandbox` relies on the
   language's checks alone:
   1. on a host that is not Linux, before it builds; on macOS, unless
      Seatbelt is on (item 6);
   2. on a kernel without Landlock (before 5.13, or without `landlock`
      in its LSMs);
   3. on a kernel without seccomp.
3. What it does not hold, on every kernel. These are the rules' limits,
   not refusals:
   1. Narrowings inside a capability (`net.only=`, `proc.only=`,
      `--grant` items other than an `fs` path) are the language's
      checks; the OS rules are per whole capability. A `--grant` that
      narrows `fs`, `fs.read` or `fs.write` to a path is held by the OS
      too (item 1.1); a path a call narrows to inside the program
      (`fs.under(dir)`) is the language's check alone.
   2. With `net` but not `listen`, a datagram socket can bind a UDP port,
      or an abstract unix datagram address, and receive on it.
   3. With `fs.write`, mode, owner, times and extended-attribute changes
      reach lsc's own folders too; Landlock holds no metadata change.
   4. Files, sockets and pipes already open at the start, which is only
      stdio, since every descriptor above it closes at `exec`.
   5. Capabilities with no OS rule of their own: `proc.read`,
      `proc.inspect`, `env.host`, `gpu`, `mem`, `clock`, `random`,
      `signals`, `stdio`, `args` and `task` are the language's checks.
      `proc.signal` without `proc` is refused by the OS for other
      processes (rule 1.2 above), so under the flag it needs `proc` too. A file system grant reaches what they read through files:
      with `fs.read`, the process table and host facts under /proc, and
      device files under /dev.
   6. Before Nov 24, 2026, on kernels before Linux 6.12, a
      native child that forked without `exec` kept its parent's filter,
      so it could signal its parent and not itself, and once the parent
      had ended any process of the user that took the parent's pid. A
      program without `proc` now starts no new process there (rule 1.2
      above).
   7. With `fs.write`, other processes' writable files under
      /proc/<pid> (`oom_score_adj`, `comm`). /sys/fs/cgroup, where
      systemd delegates the user's cgroups (`cgroup.kill`,
      `cgroup.freeze`), is left out of `fs.write` without `proc`
      (`proc.start` item 5.2) unless the starter sets
      `LSC_CONFINE_CGROUP_WRITE=1`; with `proc` it is writable, as
      signals already reach the user's processes.
   8. With `proc`, System V IPC (`shmget`, `msgget`, `semget` and the
      rest) and POSIX message queues (`mq_open`), which reach other
      processes of the same user (without `proc` they answer ENOSYS:
      item 1.2).
   9. Without `fs.read`, a file's metadata (`stat`, `access`,
      `readlink`, extended attributes, inotify watches): the program
      opens no file it may not, but can learn which exist.
   10. With `net`, a socket file it can connect to by path, or an
       abstract unix socket, reaches the local service behind it, which
       acts unconfined (the D-Bus session bus, an ssh agent, a container
       daemon, X11).
   11. With `listen` but not `fs.write`, or with `fs.write` narrowed to
       a path, a socket file can be made in any folder.
   12. With `fs.write`, a file that something else runs later (a
       shell's rc file, a systemd user unit, `~/.ssh/authorized_keys`, a
       git hook) runs code unconfined: what writing the user's files
       means.
   13. With `fs.read` narrowed to a path beside a whole `fs.write`, the
       program still lists folders anywhere: `fs.write`'s rule on /
       carries READ_DIR, as it does for `fs.write` alone. It reads no
       file outside the path.
4. Gaps on older kernels, each touching only what the program was
   granted (the run goes on):
   1. before Linux 6.10 (Landlock ABI 5), ioctls on device files the
      program may open;
   2. before 6.7 (ABI 4), with `net` but not `listen`, binding a TCP port
      (it can't accept: `listen` is refused);
   3. before 6.2 (ABI 3), with `fs.write`, truncating a file in lsc's own
      folders by its path;
   4. before 5.19 (ABI 2), with `fs.write`, a move into another folder
      fails (EXDEV); lsc prints `note: --os-sandbox: ...` once the
      program started, since the program will hit it.
5. The way back: run without `--os-sandbox`; the language's capability
   checks hold either way.
6. macOS. With Seatbelt on (switch row
   `lightscript/os-sandbox-macos`, on by default; the starter's
   `LSC_CONFINE_MACOS=refuse` turns it off, `LSC_CONFINE_MACOS=on` on), `--os-sandbox` and `proc.start(confine:)` start the program
   through `/usr/bin/sandbox-exec` with a deny-by-default profile built
   from its grants, and this program's own file runs first inside the
   sandbox to report that the profile applied. A grant with a path
   (`fs.read.under=<dir>`, `fs.write.under=<dir>` and their kin) reads or
   writes beneath its paths only; a path with a symlink on the way (on
   macOS, /tmp, /var and /etc lead into /private: `fs.realPath` gives the
   path to grant) is refused, of kind `invalid`, as on Linux, and a path
   missing at the start gets no rule. The grants, as Seatbelt rules:
   - always: reading the system's own files (`/System`, `/usr/lib`,
     dyld's cache, time zones) and what Apple's own `dyld-support.sb`
     allows dyld (the cryptexes the shared cache lives in), the program's file, `/dev/null` and the
     files behind its stdin, stdout and stderr; file metadata; the
     sysctl names the runtime reads (CPU count, page size, total memory,
     uname's names); a few Mach services libSystem's start uses;
     signalling and reading its own process; and a start of `/bin/sh`
     may also read `/private/var/select/sh` and read and execute
     `/bin/bash`, `/bin/dash` and `/bin/zsh`, which it runs in its place;
   - `fs.read`: reading every file, and other processes' facts
     (`proc.list`, `proc.info`, `proc.args`, `proc.cwd`, `proc.files`);
     with a path (`fs.read.under=<dir>`), reading beneath it only, and no
     other process's facts;
   - `fs.write` with a path (`fs.write.under=<dir>`): writing beneath it
     only, less the folders below, and no folder listing elsewhere;
   - `fs.write`: writing every file and listing every folder, but in
     lsc's folder, the account's own lsc folder (`<home>/.cache/lsc`,
     `<home>` from /etc/passwd or else `/Users/<login name>`, or else
     `<folder>/lsc` for the folder root's /etc/lsc/account-cache names),
     `/var/tmp/lsc-<uid>` (made 0700 at each start where missing),
     `LSC_CONFINE_KEEP_OUT`'s folders and, with `keep_out_starter`, the
     starter's folder, nor each folder on the way to one of those; files
     with a second name in the two lsc folders and `/var/tmp/lsc-<uid>`
     are removed first;
   - `net`: outbound connections, and /etc/hosts and resolv.conf;
   - `listen`: binding and accepting, and making socket files (anywhere
     without `fs.write` or with `fs.write`'s paths);
   - `proc`: starting programs, reading the system's program folders,
     signalling any process, System V and POSIX IPC;
   - `env`: reading /etc/passwd, which `env.userName()` reads first;
   - `env` or `env.host`: the host facts' sysctl names (memory, load,
     boot time) and every `hw.` sysctl name.

   Where macOS differs: metadata changes (chmod, utimes) fall under
   `fs.write`; there is no ioctl rule, so TIOCSTI is not refused; there is
   no rule for another process's priority or resource limits, so without
   `proc` a program can still change them; without `proc`,
   IPC fails with EPERM, not ENOSYS; without `fs.read`, `proc.info` and
   `proc.args` of the program itself are refused, since the profile can't
   scope those sysctls to one pid. Inside another sandbox (every run on
   our Mac CI hosts, an App Store app), or where sandbox-exec is missing, the profile
   can't apply: the start is refused naming the cause, or with
   `best_effort` runs with the language's checks alone, as
   `proc.sandboxWarnings` says.

## Random numbers and secrets

```lsc
// run: lsc run --dev main.lsc
fn pick[random](xs: List<str>) -> str | IoError:
  n = xs.length()
  if n > 0:
    i <= random.int(0, n - 1)!
    return xs.get(i) ?: ""
  ""

fn main[random, log]() -> null | IoError:
  key <= random.bytes(32)!
  print(key.length())
  token <= random.token(bytes: 32)!
  print(token.length())
  hex <= random.hex(bytes: 16)!
  print(hex.length())
  side <= pick(["heads", "heads"])!
  print(side)
  print(key.equalSecret(key))
  other <= random.bytes(32)!
  print(key.equalSecret(other))
  null
```

```output
32
43
32
heads
true
false
```

| Call | Needs | Returns |
| --- | --- | --- |
| `x <= random.int(lo, hi)` | random | `int` from `lo` to `hi`, both included, or `IoError` |
| `x <= random.bytes(n)` | random | `Bytes \| IoError`: `n` random bytes |
| `x <= random.token(bytes: n)` | random | `str \| IoError`: `n` random bytes in base64url, `(4n + 2) / 3` characters: 43 for 32 bytes |
| `x <= random.hex(bytes: n)` | random | `str \| IoError`: `n` random bytes in lowercase hex, `2n` digits |
| `a.equalSecret(b)` | nothing | `bool`: whether two Bytes hold the same bytes, in time that depends only on their lengths |
| `random.seeded(seed)`, `random.seeded(seed, stream)` | nothing | `Rng`: a generator whose numbers follow from two `int`s, the same on every target |
| `now rng.int(lo, hi)` | nothing | `int` from `lo` to `hi`, both included |
| `now rng.float()` | nothing | `float64` from 0.0 up to, not including, 1.0 |
| `now rng.bytes(n)` | nothing | `Bytes`: `n` bytes |
| `now rng.shuffle(mut xs)` | nothing | puts the list `xs` in a random order, in place |

1. Each draw comes from the operating system's secure generator. On
   Linux, every call draws from getrandom(2). On macOS, `random.int` draws
   from arc4random(3); `random.bytes`, `random.token` and `random.hex`
   draw from getentropy(2) on arm64 and from arc4random(3) on x86_64. On
   `--target node`, every call draws from node's `crypto.randomFillSync`.
   They suit keys, session tokens, nonces and salts. A draw is I/O that
   can fail, so it takes the wait mark, `x <= random.int(1, 6)`, and gives
   an `IoError` with the system's error when the source fails; it never
   gives weaker bytes. `!` passes that error up: `x <= random.bytes(32)!`,
   or `random.bytes(32).await!` inside an expression. (Before L3.2 a
   failed source stopped the program.) The runtime's own draws, such as a
   Map's hash seed, still stop the program with "lsc: the random source
   failed": they have no caller to give an error to.
2. `random.int(lo, hi)` takes any two ints, once the checker proves
   `lo <= hi`: integer literals, or values with range types, or values a
   check bounds, as in `random.int(0, n - 1)` inside `if n > 0:`, or two
   names compared first, as in `random.int(lo, hi)` inside `if lo <= hi:`
   ("Integers", item 2). The result's range runs from the least `lo` to
   the greatest `hi`. Every value is equally likely: a draw that would
   favour some values (modulo bias) is drawn again.
3. `n` is in 0..65536, a literal or a value the checker proves in range.
   For more, call `random.bytes` in a loop and join the parts with
   `now b.append(part)`. `random.token` and `random.hex` require the
   `bytes:` label, so the count never reads as one of characters;
   `random.bytes(n)` takes the count without one.
4. A token is base64url (RFC 4648, section 5) with no padding: `A`-`Z`,
   `a`-`z`, `0`-`9`, `-` and `_`, safe in a URL, a file name or a cookie.
   32 bytes, 256 bits, is a good default for a secret token.
5. `a.equalSecret(b)` reads every byte of both when their lengths match,
   and answers false at once when they do not: the time tells the lengths,
   never where the bytes differ. `a == b` stops at the first difference,
   so use `equalSecret` for a token, a MAC or a password hash. To hide a
   length too, compare fixed-size values, such as the SHA-256 of each. For
   Strings, write `a.bytes().equalSecret(b.bytes())`. Native builds keep
   the running difference in a volatile byte, so LLVM cannot add an early
   exit; node runs the same loop, but its JIT makes no promise about time.

```lsc
// run: lsc run --dev main.lsc
fn main[log]():
  mut rng = random.seeded(42)
  print(now rng.int(1, 6))
  print(now rng.int(1, 6))
  print(now rng.float())
  print((now rng.bytes(4)).hex())
  mut deck = ["a", "b", "c", "d", "e"]
  now rng.shuffle(mut deck)
  print(deck.join(""))
  mut again = random.seeded(42)
  print(now again.int(1, 6))
```

```output
3
5
0.10740772453548153
44d018d1
bdeac
3
```

6. `random.seeded(seed)` makes an `Rng`, for simulations, tests and
   procedural content that must repeat: the same seed gives the same
   numbers on Linux, macOS and node, in this release and every later
   one. It needs no capability, and it is not for secrets: its numbers
   follow from the seed, so use `random.bytes` for keys and tokens. An
   `Rng` changes with each draw: hold it in a `mut` binding, call its
   methods with `now`, and pass it to a function as `mut rng: Rng`. It
   has no fields and no literal.
7. `rng.int(lo, hi)` takes its bounds as `random.int` does, and its
   result has the same range. `rng.bytes(n)` takes `n` in 0..65536, as
   `random.bytes` does. `random.seeded(seed, stream)` gives one of 2^64
   distinct sequences for each seed (distinct, not proven independent);
   `random.seeded(seed)` is stream 0.
8. The algorithm is frozen. It is PCG64, the PCG family's XSL RR 128/64
   generator with a stream (pcg-c 0.94's `pcg64`, and NumPy's and Rust
   rand_pcg's `Pcg64`), so `random.seeded(42, 54)` gives the published
   first draws 0x86b1da1d72062b68, 0x1304aa46c9853d39, and so on. Only
   pcg-c's `pcg64_srandom_r` and rand_pcg's `Lcg128Xsl64::new(seed,
   stream)` seed it the same way: NumPy's `PCG64(42)` seeds through its
   `SeedSequence`, and rand_pcg's `seed_from_u64` through its own mixing,
   so neither gives `random.seeded(42)`'s numbers:
   1. Seeding is pcg-c's `pcg64_srandom_r(rng, seed, stream)`, each
      `int` read as its 64 bits, unsigned: the increment is
      `stream * 2 + 1`, and the 128-bit state is 0, stepped, plus the
      seed, stepped again.
   2. A step is `state = state * M + increment`, modulo 2^128, where M is
      0x2360ed051fc65da44385df649fccf645.
   3. A draw steps, then gives the XOR of the state's two 64-bit halves,
      rotated right by the state's top 6 bits.
   4. `int(lo, hi)` is `lo` plus pcg-c's `pcg64_boundedrand_r` of
      `hi - lo + 1`: a draw below `2^64 mod (hi - lo + 1)` is drawn again,
      and the remainder of the first one at or above it is taken. A span
      of all 2^64 values takes one draw as it is.
   5. `float()` is a draw's top 53 bits times 2^-53.
   6. `bytes(n)` takes the 8 bytes of each draw in turn, least
      significant first, and drops what is left of the last one.
   7. `shuffle(mut xs)` is Fisher-Yates from the end: for each `i` from
      the last index down to 1, it swaps `xs[i]` with `xs[int(0, i)]`.

```lsc-error
// error: cannot prove that `random.int`'s lower bound is at most its upper bound
// fix: check the bound first: `if n > 0:` before `random.int(0, n - 1)`.
fn roll[random](n: int) -> int | IoError: random.int(1, n).await
fn main(): pass
```

## Secrets: values that never show (`lsc doc secrets`)

```lsc
// run: lsc run --dev main.lsc
struct Login:
  user: str
  password: Secret<str>

fn main[log]():
  login = Login(user: "ada", password: Secret("hunter2"))
  print(login)
  log(f'password: ${login.password}')
  typed: Secret<str> = Secret("hunter2")
  log(login.password.reveal().bytes().equalSecret(typed.reveal().bytes()))
```

```output
Login(user: "ada", password: (secret))
password: (secret)
true
```

| Form | Gives |
| --- | --- |
| `Secret(x)` | `Secret<T>` for an `x` of type `T` |
| `s.reveal()` | the `T`: with `log.outSecret(s)` and `stdio.output.writeSecret(s)`, which write it (item 6), and `json.encode` of a struct that says `@wire(secrets: send)` (item 4), the only way to the value |
| `s.text()`, `f'${s}'` | `"(secret)"` |

1. A `Secret<T>` holds a `T` that no text form shows: `print`,
   `log.debug`, `debugText`, `${s}`, `s.text()`, the report of an error
   `main` returns, and a failed test write `(secret)` in its place, at any
   depth, on native and node. Only `s.reveal()` reads the value, and only
   `log.outSecret(s)` and `stdio.output.writeSecret(s)` write it (item
   6), so a search for the names `reveal`, `outSecret` and `writeSecret`
   finds every place a program takes a secret's value out of its
   `Secret`, apart from `json.encode` of a struct that says
   `@wire(secrets: send)` (item 4). Search for the names, not for
   `outSecret(`: a call with a capability list, such as
   `log.outSecret[log.stdout](s)`, has no `outSecret(` in it.
   What `reveal()` gives is a plain value from there on, which the search
   does not follow: a binding of it, or a value made from it, prints as
   any other.
2. Secrecy is in the type, so it moves with the value: `p =
   login.password` is still a `Secret<str>`. A secret has no fields,
   literal or destructuring (`s.value`, `Secret(value: x)` and
   `{value} := s` are errors), and it fits no interface with fields.
3. A secret has no `==`, and neither has a value that holds one, since
   `==` stops at the first byte that differs and its time would tell how
   much of a guess was right. Compare in constant time:
   `a.reveal().bytes().equalSecret(b.reveal().bytes())`. A secret is no
   map key or set element: key by an id, or by an HMAC under a key of
   your own, `hmac.sha256(key, s.reveal().bytes()).hex()`.
4. `json.decode<T>` reads a `Secret<T>` field as a `T` and wraps it, and
   the first problem in it is told at the secret's path and offset, by
   the JSON kind: never the value, its length, or a key, index or offset
   inside it. `json.encode<T>` leaves out each field that holds a
   secret, unless the struct says `@wire(secrets: send)` (`lsc doc json`).
5. `Secret` is a built-in name ("Names"), which no item of a program's
   own takes: `lsc fix` renames a `struct Secret` of its own `MySecret`.
   A secret is in memory as any value is: nothing zeroes it when it is
   freed.
6. A secret revealed straight into a write to standard output or
   standard error is a compile error: `x.reveal()` as the argument of
   `log.out`, `log.err`, `log.debug`, `log.outBytes`, `log.errBytes`,
   `print`, `stdio.output.write` or `stdio.error.write`, or `${x.reveal()}`
   in an f-string passed to one. Drop the reveal, so the line shows
   `(secret)`, or write the secret to standard output on purpose:
   `log.outSecret(x)` writes a `Secret<str>`'s value and a line feed,
   and needs `log.stdout`; `stdio.output.writeSecret(x)` writes a
   `Secret<Bytes>`'s bytes, and needs `stdio.output` (which `stdio`
   holds). Each waits, as the write
   in it does, and gives `null | IoError`: `_ <= log.outSecret(x)`. A
   search for the names `outSecret` and `writeSecret`, which also match a
   call with a capability list (`log.outSecret[log.stdout](x)`), finds
   each place a program writes a secret on purpose, not each place one is
   printed: a value
   revealed into a binding first, or changed on the way
   (`x.reveal() + "\n"`, `x.reveal().bytes()`), is not refused here and
   still prints through `log.out` and the other writes. Nor is a
   revealed value passed to `stdio.prompt` or `stdio.readSecret`, whose
   prompt goes to standard error, to a Writer on `stdio.output` or
   `stdio.error`, or to `lsc/log`'s Logger. A line that holds a secret
   is one `Secret`: `log.outSecret(Secret(f'password=${token.reveal()}'))`.
   For a `Secret<str>` `x`, `lsc fix` writes `log.out(x.reveal())` as
   `log.outSecret(x)`.
7. At run time, scrub-on-write, natively and on
   node: the runtime scans this process's LightScript writes to standard
   output and standard error, subject to the permit and documented
   fatal-path exceptions. A value
   `stdio.readSecret` reads at a terminal, if it passes the strength
   floor, is registered. On standard output a write that holds a
   registered value writes nothing of its line and fails with
   `SecretInOutputError` (`a secret reached standard output: refused`).
   A released unit containing a registered value is refused; bytes
   released earlier from the same write or line cannot be withdrawn. A
   refusal at a release without a returning call (`main`'s end, a read
   of standard input, a child's start) is recorded for normal exit,
   which sets the status 1 after `a write to standard output failed:
   SecretInOutputError: the line held a registered secret`; on the
   signal exit path, the signal still terminates the process. A write the
   scan could not make (fail closed) is "I/O failed".
   `log.outSecret` and `writeSecret` write one on purpose. On standard
   error each registered value becomes `(secret)`, and each token or key
   shape `(secret: <kind>)`, on every path to it alike (`log.err`,
   `log.errBytes`, `stdio.error.write`). A card number's digits run
   together inside a hex word of 32 characters or more (a git sha, a
   sha256, an md5; 40 when the word is glued after a letter or `_`) are a
   digest, not a card, and are written as they are; a card glued to a
   shorter hex word, or set apart by a space or punctuation, is still
   `(secret: card)`. Standard error, and standard output once a
   value is registered, are buffered by line, and on standard error a
   token or key shape not yet decided holds its lines, up to 8 KiB. Its
   switch is one constant in the runtime, never an environment variable.
   At native main return or exit, a nonblocking descriptor (made so by a
   Stream on it or inherited so) that takes no byte for 2 s loses its
   held unwritten tail; the stall itself records no failed write. On a
   blocking descriptor the exit write waits as in the switch-off build.
   Natively, a child's start releases each descriptor's held line first,
   but never waits for a descriptor's print mutex another task holds: a
   `log.out` or print that blocks, such as one to a full pipe nobody
   reads, does not hold up a `proc.start` in another task. A Stream write
   that waits for room leaves the mutex free, and a start can still wait
   to pay what the scrub owes for it.

```lsc-error
// error: `log.out` is given `key.reveal()`, which writes the secret where logs and terminals keep it
// fix: write it on purpose: `_ <= log.outSecret(key)`.
fn main[log]():
  key = Secret("made-up")
  _ <= log.out(key.reveal())
```

```lsc-error
// error: cannot compare values of type `Secret<str>`
// fix: compare in constant time: `a.reveal().bytes().equalSecret(b.reveal().bytes())`.
fn same(a: Secret<str>, b: Secret<str>) -> bool: a == b
fn main(): pass
```

## Crypto: hashes, MACs, keys, IDs and encryption (`lsc doc crypto`)

```lsc
// run: lsc run --dev main.lsc
fn main[random, clock, log]() -> null | IoError:
  print(hash.sha256("abc".bytes()).finish().hex())
  mut h = hash.sha512()
  now h.update("ab".bytes())
  now h.update("c".bytes())
  print(h.finish() == hash.sha512("abc".bytes()).finish())
  print(hash.sha384("abc".bytes()).finish().hex().slice(0, 16) ?: "")
  key <= random.bytes(32)!
  tag = hmac.sha256(key, "message".bytes())
  print(tag.length())
  print(hmac.verify(key, "message".bytes(), tag))
  print(hmac.verify(key, "massage".bytes(), tag))
  print(hkdf.sha256(key, "salt".bytes(), "session key".bytes(), 32).length())
  id <= uuid.v7()!
  print(id.length())
  print(id.slice(14, 15) ?: "")
  read = uuid.parse("6BA7B810-9DAD-11D1-80B4-00C04FD430C8")
  if read is Bytes: print(uuid.format(read))
  print(uuid.parse("6ba7b810"))
  signer <= ed25519.generate()!
  message = "hello".bytes()
  print(ed25519.verify(signer.publicKey(), message, signer.sign(message)))
  null
```

```output
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
true
cb00753f45a35e8b
32
true
false
32
36
7
6ba7b810-9dad-11d1-80b4-00c04fd430c8
ParseError(message: "invalid UUID", at: 8)
true
```

`crypto` agrees on a key with X25519 and encrypts with ChaCha20-Poly1305
or AES-128-GCM:

```lsc
// run: lsc run --dev main.lsc
fn main[random, log]() -> null | crypto.CryptoError | IoError:
  mine <= random.bytes(32)!
  theirs <= random.bytes(32)!
  shared = crypto.x25519(mine, crypto.x25519PublicKey(theirs)!)!
  print(shared == crypto.x25519(theirs, crypto.x25519PublicKey(mine)!)!)
  nonce <= random.bytes(12)!
  header = "v1".bytes()
  sealed = crypto.chacha20Poly1305Seal(shared, nonce, header, "hello".bytes())!
  print(sealed.length())
  print(crypto.chacha20Poly1305Open(shared, nonce, header, sealed)! == "hello".bytes())
  print(crypto.chacha20Poly1305Open(shared, nonce, "v2".bytes(), sealed))
  print(crypto.x25519(mine, Bytes.withCapacity(0)))
  key <= random.bytes(16)!
  boxed = crypto.aes128GcmSeal(key, nonce, header, "hello".bytes())!
  print(crypto.aes128GcmOpen(key, nonce, header, boxed)! == "hello".bytes())
  print(crypto.aes128GcmOpen(shared, nonce, header, boxed))
```

```output
true
21
true
CryptoError(message: "crypto.chacha20Poly1305Open: the tag does not match")
CryptoError(message: "crypto.x25519: the public key is 0 bytes, not 32")
true
CryptoError(message: "crypto.aes128GcmOpen: the key is 32 bytes, not 16")
```

`crypto` signs with ECDSA on P-256 and SHA-256 (ES256), as JOSE,
WebCrypto and Web Push's VAPID use it, and verifies:

```lsc
// run: lsc run --dev main.lsc
fn main[random, log]() -> null | crypto.CryptoError | IoError:
  jwk = raw'{"kty":"EC","crv":"P-256","x":"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU","y":"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0","d":"jpsQnnGQmL-YBIffH1136cspYG6-0iY7X1fCE9-E9LI"}'
  key = crypto.p256PrivateKeyFromJwk(jwk)!
  public_key = crypto.p256PublicKey(key)!
  print(public_key == crypto.p256PublicKeyFromJwk(jwk)!)
  message = "hello".bytes()
  signature = crypto.p256Sign(key, message)!
  print(signature.length())
  print(signature == crypto.p256Sign(key, message)!)
  print(crypto.p256Verify(public_key, message, signature))
  print(crypto.p256Verify(public_key, "hellp".bytes(), signature))
  print(crypto.p256VerifyDer(public_key, message, crypto.p256SignDer(key, message)!))
  fresh <= crypto.p256GeneratePrivateKey()!
  print(crypto.p256Verify(crypto.p256PublicKey(fresh)!, message, crypto.p256Sign(fresh, message)!))
  print(crypto.p256Sign(Bytes.withCapacity(0), message))
  print(crypto.p256PrivateKeyFromJwk(raw'{"kty":"EC","crv":"P-256"}'))
```

```output
true
64
true
true
false
true
true
CryptoError(message: "crypto.p256Sign: the private key is 0 bytes, not 32")
CryptoError(message: "crypto.p256PrivateKeyFromJwk: the JWK has no x")
```

`crypto` signs with RSA, RSASSA-PKCS1-v1_5 and SHA-256 (RS256), as JOSE
and Google's service-account tokens use it, and verifies. Here, RFC 7515
appendix A.2's JWS, from its key as a PEM "PRIVATE KEY":

```lsc
// run: lsc run --dev main.lsc
fn main[log]() -> null | crypto.CryptoError:
  pem = [
    "-----BEGIN PRIVATE KEY-----"
    "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCh+BYK4uPJtGXO"
    "jS1lYmM2K5J9vinh8CR3/BYlzJChNuOL2TSXxbbqY913EeZ8dCn5VrD7io8ImtxL"
    "aYk8wTM/U+3QGbh3hCUv7JFP5IV3aVlL6kKA0ywPVb9ilE8TA5a8bpvfbr3SvaNn"
    "juygxmj3AbONv/s4yDQs4v5tJ/reSlpIdJed1LnPmt7Ex1sFhSwsD174pcF1A5L5"
    "ROjtZMEQxrZHYJqkeDrrnGya11UxMFBji4NmXG9veoKjlnAqH2QbgtPr8jkiGUkf"
    "toaHLFcW9Qr4NY2ai50Xw0Byj3+H2JoY2PyrZ62EWQwuz3WTOTY8BwNNb2BvniHg"
    "VFbK5emhAgMBAAECggEAEq5xpGnNCivDflJsRQBXHx1hdR1k6Ulwe2JZD50LpXyW"
    "PEAeP88vLNO97IjlA7/GQ5sLKMgvfTeXZx9SE+7YwVol2NXOoAJe46sui395IW/G"
    "O+pWJ1O0BkTGoVEn2bKVRUCgu+GjBVaYLU6f3l9kJfFNS3E0QbVdxzubSu3Mkqzj"
    "kn439X0M/V51gfpRLI9JYanrC4D4qAdGcopV/0ZHHzQlBjudU2QvXt4ehNYTCBr6"
    "XCLQUShb1juUO1ZdiYoFaFQT5Tw8bGUl/x/jTj3ccPDVZFD9pIuhLhBOneufuBiB"
    "4cS98l2SR/RQyGWSeWjnczT0QU91p1DhOVRuOopznQKBgQDgHMQQ60imZV1URk0K"
    "pLttoLhyt3SmqdEf/kgHePDdtzEafpAu+cS191R2JiuoF2yzWXnwFDcqGigp5BNr"
    "0AHQfD8/Lk8l1Mk09jxxCfui5nYooNyac8YFjm3vItzVCVDnEd3BbVWG8qf6deqE"
    "lMGAg+C2V0L4oNXnP7LZcPAZRwKBgQC5A8R+CZW2MvRTLLHzwZkUXV866cff7tx6"
    "kqa0finGG0KgeqlaZPxgCZnFp7AeAcCMtiynVlJ7vMVgePsLq6XtON4tB5kP9jAP"
    "rq3rbAOal78eUH5OcED6eNuCV8ixEu1eWcPNCS/l1OW1EnXUEoEHKl54Xrrz2uNw"
    "kgMTP1FZ1wKBgAcCn1dwJKufzBWQxWQp1vsM5fggqPN1qGb5y0MAk3g7/Ls5bkUp"
    "5u9SN0Ai3Ya6hNnvWJMb7sXQX6U/zyO2M/hTip7tUeh7CXgwo59dkpN75gJLVds2"
    "9+DAncu3KXU4f2Fa+7bLNrur53k8KwPOq2bbuTG69QtV7Jr5MR0AHWKNAoGBAIf/"
    "evpitUf+4JYbLpvNXWcY052Mpz22aR84mY3nh3F2LF2mjMJDpTg7FmuyPcVw6EcG"
    "yoAe9fa65iNqCq+jdw6PVNGo2hxfjSiZ8IIzHdsPXI89//pMjZcQK9r+CCoRjaZj"
    "OYiIDktVWZzmevJuv6WywUqd57LE3Zar3dLSIkx1AoGAIYd7DHOhrWvxkwPQsRM2"
    "tOgrjbcrfvtQJipd+DlcxyVuuM9sQLdgjVk2oy26F0EmpScGLq2MowX7fhd/QJQ3"
    "ydy5cY7YIBi87w93IKLEdfnbJtoOPLUW0ITrJReOgo1cq9SbsxYawBgfp/gh6A56"
    "03k2+ZQwVK0JKSHuLFkuQ3U="
    "-----END PRIVATE KEY-----"
  ].join("\n")
  key = crypto.rsaPrivateKeyFromPem(pem)!
  public_key = crypto.rsaPublicKey(key)!
  header = raw'{"alg":"RS256"}'.bytes().base64Url()
  print(header)
  payload = "eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ"
  input = header + "." + payload
  signature = crypto.rs256Sign(key, input.bytes())!
  print(signature.length())
  jwt = input + "." + signature.base64Url()
  print(jwt.slice(jwt.length() - 22, jwt.length()) ?: "")
  print(crypto.rs256Verify(public_key, input.bytes(), signature))
  print(crypto.rs256Verify(public_key, "eyJhbGciOiJSUzI1NiJ9.e30".bytes(), signature))
  print(crypto.rsaPublicKeyFromSpki(Bytes.withCapacity(0)))
  null
```

```output
eyJhbGciOiJSUzI1NiJ9
256
p0igcN_IoypGlUPQGe77Rw
true
false
CryptoError(message: "crypto.rsaPublicKeyFromSpki: the DER has no SubjectPublicKeyInfo SEQUENCE where one belongs")
```

| Call | Needs | Returns |
| --- | --- | --- |
| `hash.sha256()`, `hash.sha256(data)`, `hash.sha384()`, `hash.sha384(data)`, `hash.sha512()`, `hash.sha512(data)` | nothing | a SHA-2 state, `hash.Sha256`, `hash.Sha384` or `hash.Sha512`, that has taken `data`, one `Bytes`, if given |
| `now h.update(data)` | nothing | changes `h`: it takes `data`, a `Bytes`, after what it took before |
| `h.finish()` | nothing | `Bytes`: the digest, 32 bytes for SHA-256, 48 for SHA-384 and 64 for SHA-512; `h` is left as it was |
| `hmac.sha256(key, message)`, `hmac.sha384(key, message)`, `hmac.sha512(key, message)` | nothing | `Bytes`: the HMAC tag (RFC 2104), 32, 48 or 64 bytes |
| `hmac.verify(key, message, tag)` | nothing | `bool`: whether `tag` is `message`'s HMAC-SHA-256 under `key`, compared in time that depends only on the lengths; an HMAC-SHA-384 or HMAC-SHA-512 tag gives `false` (item 5) |
| `hkdf.sha256(secret, salt, info, length)` | nothing | `Bytes`: `length` bytes, 1 to 8160, of HKDF-SHA-256 (RFC 5869) |
| `x <= uuid.v7()` | random, clock | `str \| IoError`: a UUID that sorts by time (RFC 9562, version 7) |
| `x <= uuid.v4()` | random | `str \| IoError`: a random UUID (version 4); the error of a failed draw |
| `uuid.parse(text)` | nothing | `Bytes \| ParseError`: a UUID's 16 bytes |
| `uuid.format(id)` | nothing | `str \| ParseError`: 16 bytes in the text form |
| `x <= ed25519.generate()` | random | `Ed25519Key \| IoError`: a new key from 32 random bytes, or the failed draw's error |
| `crypto.x25519(scalar, publicKey)` | nothing | `Bytes \| crypto.CryptoError`: the 32-byte X25519 shared secret (RFC 7748) of our 32-byte private key and the peer's 32-byte public key; an error for another length, or a result of all zero (item 13) |
| `crypto.x25519PublicKey(scalar)` | nothing | `Bytes \| crypto.CryptoError`: the 32-byte public key of a 32-byte private key |
| `crypto.chacha20Poly1305Seal(key, nonce, aad, plaintext)` | nothing | `Bytes \| crypto.CryptoError`: the ciphertext, then the 16-byte tag over `aad` and the ciphertext (RFC 8439); the key is 32 bytes and the nonce 12 |
| `crypto.chacha20Poly1305Open(key, nonce, aad, sealed)` | nothing | `Bytes \| crypto.CryptoError`: the plaintext of what the seal gave; an error, and no plaintext, when the tag does not match |
| `crypto.aes128GcmSeal(key, nonce, aad, plaintext)` | nothing | `Bytes \| crypto.CryptoError`: the ciphertext, then the 16-byte tag over `aad` and the ciphertext (AES-128-GCM, NIST SP 800-38D); the key is 16 bytes and the nonce 12 (item 16) |
| `crypto.aes128GcmOpen(key, nonce, aad, sealed)` | nothing | `Bytes \| crypto.CryptoError`: the plaintext of what the seal gave; an error, and no plaintext, when the tag does not match |
| `crypto.aes128CbcEncrypt(key, iv, plaintext)`, `crypto.aes256CbcEncrypt(key, iv, plaintext)` | nothing | `Bytes \| crypto.CryptoError`: the AES-CBC ciphertext (NIST SP 800-38A) of `plaintext` and its PKCS #7 padding; the key is 16 or 32 bytes and the IV 16 (item 22) |
| `crypto.aes128CbcDecrypt(key, iv, ciphertext)`, `crypto.aes256CbcDecrypt(key, iv, ciphertext)` | nothing | `Bytes \| crypto.CryptoError`: the plaintext, its padding taken off; one error, and no plaintext, for a length that is not whole blocks or padding that is not PKCS #7's |
| `crypto.fernetEncrypt(key, iv, time, plaintext)` | nothing | `str \| crypto.CryptoError`: a Fernet token of `plaintext` under the 44-character key, made at `time` (seconds since 1970) with the 16-byte IV (item 23) |
| `crypto.fernetDecrypt(key, token)` | nothing | `Bytes \| crypto.CryptoError`: the plaintext of a Fernet token, its tag checked before it decrypts; one error, "the token is not valid", for every failure (item 24) |
| `crypto.fernetDecryptWithin(key, token, ttl, time)` | nothing | `Bytes \| crypto.CryptoError`: the same, refusing too a token made more than `ttl` seconds before `time`, or more than 60 seconds after it |
| `crypto.p256GeneratePrivateKey()` | random | `Bytes \| crypto.CryptoError \| IoError`, waits: a new P-256 private key, 32 bytes (item 17); a failed draw is the `IoError` |
| `crypto.p256PublicKey(privateKey)` | nothing | `Bytes \| crypto.CryptoError`: the 65-byte public key, 04 then x and y, of a 32-byte private key; an error for another length or a key outside [1, n - 1] |
| `crypto.p256Ecdh(privateKey, publicKey)` | nothing | `Bytes \| crypto.CryptoError`: the 32-byte ECDH shared secret, the x-coordinate of d * Q, of a 32-byte private key and a peer's 65-byte public key, 04 then x and y, checked in full first (below p, on the curve); an error for a key that fails a check, natively in constant time in the private key |
| `crypto.p256Sign(privateKey, message)` | nothing | `Bytes \| crypto.CryptoError`: the ECDSA signature of `message` with SHA-256 (ES256), r then s, 64 bytes, with RFC 6979's nonce (item 18) |
| `crypto.p256SignDer(privateKey, message)` | nothing | `Bytes \| crypto.CryptoError`: the same signature in DER, as X.509, TLS and `openssl dgst -sign` write it |
| `crypto.p256Verify(publicKey, message, signature)` | nothing | `bool`: whether the 64 bytes r then s are a signature of `message` by the 65-byte public key; `false` for a key or a signature of the wrong form (item 19) |
| `crypto.p256VerifyDer(publicKey, message, signature)` | nothing | `bool`: the same for a signature in strict DER |
| `crypto.p256PrivateKeyFromJwk(jwk)`, `crypto.p256PublicKeyFromJwk(jwk)` | nothing | `Bytes \| crypto.CryptoError`: the private key, or the public key, of a JWK's text (item 20) |
| `crypto.p256PrivateKeyFromPkcs8(der)`, `crypto.p256PrivateKeyFromSec1(der)` | nothing | `Bytes \| crypto.CryptoError`: the private key of a PKCS#8 "PRIVATE KEY" or a SEC 1 "EC PRIVATE KEY", in DER |
| `crypto.p256PublicKeyFromSpki(der)` | nothing | `Bytes \| crypto.CryptoError`: the public key of a SubjectPublicKeyInfo, a "PUBLIC KEY", in DER |
| `crypto.rsaPrivateKeyFromPem(pem)` | nothing | `Bytes \| crypto.CryptoError`: the RSA private key, its PKCS #1 RSAPrivateKey DER, of PEM text: a "PRIVATE KEY" (PKCS #8, as Google's service-account JSON holds it) or an "RSA PRIVATE KEY" (item 25) |
| `crypto.rsaPrivateKeyFromPkcs8(der)`, `crypto.rsaPrivateKeyFromPkcs1(der)` | nothing | `Bytes \| crypto.CryptoError`: the same, of a PKCS #8 PrivateKeyInfo or a PKCS #1 RSAPrivateKey in DER |
| `crypto.rsaPublicKeyFromPem(pem)`, `crypto.rsaPublicKeyFromSpki(der)`, `crypto.rsaPublicKeyFromPkcs1(der)` | nothing | `Bytes \| crypto.CryptoError`: the RSA public key, its PKCS #1 RSAPublicKey DER, of a "PUBLIC KEY" or an "RSA PUBLIC KEY", in PEM or DER |
| `crypto.rsaPublicKey(privateKey)` | nothing | `Bytes \| crypto.CryptoError`: the public key of a private key, as an RSAPublicKey in DER; it signs once with the key first, as a loader does (item 25), so a key whose parts do not agree is refused |
| `crypto.rs256Sign(privateKey, message)` | nothing | `Bytes \| crypto.CryptoError`: the RS256 signature of `message` (RSASSA-PKCS1-v1_5 with SHA-256), as many bytes as the modulus: 256, 384 or 512 (item 26) |
| `crypto.rs256Verify(publicKey, message, signature)` | nothing | `bool`: whether `signature` is an RS256 signature of `message` by the public key; `false` for a key or a signature of the wrong form |

1. The namespaces need no import. Each is a module of LightScript that
   `lsc` carries, written once for both targets (hash.lsc, hmac.lsc,
   hkdf.lsc, uuid.lsc and crypto.lsc in compiler/lsc/carried/). It links only into a
   program where a name reaches it, as `hash.sha256` does: a program whose
   only `uuid` is a local or a parameter links nothing, so it builds as
   it did for every target, `--target aarch64-none` included.
   tests/programs/crypto-*.lsc check them against FIPS 180-4's SHA
   examples, RFC 6234's SHA-384 tests, RFC 4231's seven HMAC cases and
   RFC 5869's HKDF cases 1 to 3, on native and on node.
2. `hash`, `hmac`, `hkdf`, `uuid` and `crypto` are built-in names
   ("Names"): a program's own top-level item may not take one, and `lsc
   fix` renames such an item, as `fn uuid` to `myUuid`. A parameter or a
   local of one of these names hides the namespace where it is in scope.
   To reach the namespace in a function with a local `hash`, rename the
   local; the error says so.
3. A SHA-2 state, `hash.Sha256`, `hash.Sha384` or `hash.Sha512`, is a
   handle: it has no fields, no literal, no `==` and no printed form, only
   `update` and `finish`. It is a value, so `copy = h` goes on from where
   `h` is, and `finish` does not end it: `h` takes more bytes after it,
   and finishes again. Compare digests, with `a.equalSecret(b)` where one is a secret.
   It is not the `Hasher` that a custom `Key`'s
   `hash(self, mut into: Hasher)` feeds for a map, which no program
   makes.
4. `hash.sha256` takes one `Bytes` or none, and so do `hash.sha384` and
   `hash.sha512`. Two pieces are refused, because hashing them as one
   hides two mistakes: `hash.sha256(key, message)` reads as a MAC but is
   SHA-256(key ++ message), which a length-extension attack forges (use
   `hmac.sha256(key, message)`), and pieces hashed as one run lose where
   each ends, so `("ab", "c")` and `("a", "bc")` collide. To hash fields,
   give each a length or a separator, then `now h.update(field)`.
5. `hmac.verify` checks HMAC-SHA-256 tags only: a 48-byte HMAC-SHA-384
   or 64-byte HMAC-SHA-512 tag gives `false`. For one, write
   `hmac.sha512(key, message).equalSecret(tag)`. It computes the tag and
   compares it with `equalSecret` ("Random numbers and secrets", item 5),
   which tests/crypto_more.rs holds it to. Use it, not `==`, to check a
   tag. The hashes branch and index on lengths and counters only, never
   on a byte of a key or a message, and so does OpenSSL's code, which
   node runs for them (item 10). LightScript makes no other promise
   about time: node's JIT makes none, as for `equalSecret`, and no
   ctgrind or dudect run has measured the native code yet.
6. `hkdf.sha256` extracts with `salt`, then expands with `info`, in one
   call. An empty salt is SHA-256's 32 zero bytes, as the RFC says.
   `length` is at most 255 blocks of 32 bytes: a literal, or a value the
   checker proves in `1..8160`. There is no separate Extract or Expand
   yet, so a protocol that expands a key it already has, as TLS 1.3's key
   schedule does, cannot use it.
7. Use `uuid.v7()` unless the ID must not tell when it was made. Its first
   48 bits are the Unix time in milliseconds, so IDs made later sort later,
   which keeps a database index in order; 74 bits are random. Two IDs made
   in the same millisecond sort in random order. `uuid.v4()` has 122
   random bits and no time.
8. An ID is written in lowercase: 8, 4, 4, 4 and 12 hex digits with
   hyphens between. `uuid.parse` reads that form in either case, and only
   that form: no braces, no `urn:uuid:`, no spaces. Other text gives
   `ParseError(message: "invalid UUID", at: n)`, where `n` is the byte
   offset of the first character that does not fit. `uuid.format` of
   another length than 16 gives "a UUID is 16 bytes, not N".
9. `ed25519.generate()` draws its seed with `random.bytes(32)` and keeps it
   only in the key. To keep a key across runs, draw and store the seed
   yourself: `seed <= random.bytes(32)!`, then `ed25519.key(seed)`. Like
   the draw, `ed25519.generate()`, `uuid.v4()` and `uuid.v7()` wait and
   give `IoError` when the random source fails.
10. Natively, SHA-256 hashes its whole 64-byte blocks with the CPU's
    SHA-256 instructions where the CPU has them: SHA-NI on x86_64 Linux
    (Intel since Ice Lake and Goldmont, every AMD Zen) and the SHA2
    extension on arm64 Linux and on every arm64 Mac. On an AMD EPYC host (Nov 24 2026) it hashed 100 MB at about 1.76 GB/s, 8.3 times the
    LightScript's 213 MB/s. Elsewhere, and for the last partial block and
    the padding, the hashes are LightScript, not the platform's, so they
    are slow: on an idle Mac (Nov 4 2026, 4 MiB of input), SHA-256 ran at
    about 28 MB/s before the instructions, and SHA-512 at about 44 MB/s;
    SHA-384 is SHA-512 with other initial values and a shorter digest, so
    it runs at SHA-512's speed. `LSC_SHA256_SCALAR=1` in a
    program's environment, read once as it first hashes a block, turns the
    instructions off and runs the LightScript, with the same bytes and
    the same constant-time rules (item 5): the instructions' time does not
    depend on the data. On `--target node`, `hash` and `hmac` hand their work, SHA-384
    included, to node's `node:crypto`, which runs OpenSSL, and give the
    same bytes. On a build host (Nov 5 2026, node 22.23,
    load 5), SHA-256 ran at about 1.8 GB/s on 1 MiB inputs and SHA-512
    at about 800 MB/s, a 1 KiB SHA-256 took about 2.6 µs and an
    HMAC-SHA-256 of 64 bytes about 2.1 µs: 40 to 1,100 times faster than
    the LightScript. `hkdf` runs on that HMAC. A hasher copied, or
    finished, many times costs one copy of node's state for each use
    after its second, as a native one costs a copy of its own. Where a
    native hasher copies what it takes into a buffer of one block, a
    node one keeps up to 16 of the Bytes values it took, 16 KiB in all,
    alive, with any larger buffer one of them shares, until it hands
    them to node; a hasher made from it before then hands them again. A
    library build takes `node:crypto` from `process.getBuiltinModule` as
    it loads; on a host without it, as in a browser, it runs the LightScript,
    which gives the same bytes at about 13 MB/s for SHA-256 and 1.8 MB/s
    for SHA-512, whose 64-bit integers node keeps as BigInts, on the Mac
    above. There SHA-384, SHA-512 and their HMACs make no constant-time
    claim: a BigInt operation's time can follow its value (docs/l8-tls.md "On node"; a planned change would run them on 32-bit
    halves). Those SHA-256 figures predate the next release's built-in
    (docs/upgrading/2026-11.md, N28), which on a build host hashes 4 MiB 1.27
    times as fast natively, and 2.8 times as fast without `node:crypto`.
11. `import lsc/sha256` gives the same SHA-256 and HMAC-SHA-256 bytes,
    since its functions call these: `sha256.sha256(b)` is
    `hash.sha256(b).finish()`, the digest itself, as Bytes, and
    `sha256.hmacSha256(key, message)` is `hmac.sha256(key, message)`. New
    code should prefer `hash` and `hmac`, which need no import and add
    SHA-384, SHA-512, HKDF and a constant-time `hmac.verify`.
12. `crypto` runs X25519, ChaCha20-Poly1305, AES-128-GCM, AES-CBC,
    Fernet, P-256 and RS256 in the
    `crypto` runtime unit on native (runtime/crypto.lsc and the
    runtime/crypto-*.lsc files beside it: crypto-x25519.lsc and
    crypto-chacha20.lsc port Monocypher 4.0.3's X25519 and Poly1305, and
    crypto-aes.lsc BearSSL 0.6's bitsliced AES and GHASH) and in
    `node:crypto`, which is OpenSSL, on node. Both give the same bytes and
    the same errors: tests/l8_crypto.rs runs RFC 7748's, RFC 8439's, the
    GCM spec's and Wycheproof's vectors on each. The native code takes no
    branch and no memory index from a scalar, a key or a plaintext, which
    tests/compiler_lsc_secrets.rs checks under Valgrind (ctgrind) on
    x86_64, in the code lsc makes, with a negative control for each
    entry; and each call zeroes the stack it used, which the same test's
    stack probe checks. (The checks of clang's code went with the Rust
    lsc; no timing test has measured the code yet.) A shared secret or a
    plaintext is an ordinary `Bytes`, except that native zeroes its bytes
    when the last reference to it goes; a copy, as a `slice`, is not
    zeroed, and neither is what an edit moves or leaves out of reach: an
    `append` or `push` that grows the value copies it into a new buffer
    that is not zeroed, and a `truncate` then an `append` or `push`
    leaves the bytes past the new length unzeroed in the old one
    (docs/l8-tls.md, Risks). node makes no constant-time claim for its
    own JS. `--target aarch64-none` refuses the namespace's
    calls: the unit is for hosted targets.
13. `crypto.x25519` clamps the scalar and ignores the top bit of the
    public key, as RFC 7748 says, and takes a public key of p or more
    modulo p. A result of all zero is a `CryptoError`: the peer's public
    key had small order, and RFC 8446 (section 7.4.2) has a TLS client
    refuse it. Draw a private key with `random.bytes(32)`.
14. A nonce must never seal twice under one key: a second message under
    the same pair gives away both plaintexts' XOR and lets a forger make
    tags; with AES-128-GCM it also gives away GHASH's key, which lets a
    forger make a valid tag for any message under a nonce it saw used,
    and for each nonce after it sees one tag under it. TLS makes each
    record's nonce from a counter. A random 12-byte nonce is safe for up
    to about 2^32 messages under one key. One seal takes at most 2^31 - 17
    bytes of plaintext, so that its result, 16 bytes longer, fits a
    `Bytes`; past it, a `CryptoError`, on both targets. The algorithms'
    own limits, 2^38 - 64 bytes for ChaCha20-Poly1305 (RFC 8439) and
    2^36 - 32 for AES-128-GCM (SP 800-38D), are higher than any `Bytes`.
15. `crypto.chacha20Poly1305Open` and `crypto.aes128GcmOpen` check the
    whole tag before any byte of the plaintext comes out, and give the
    same error for a wrong key, a wrong nonce, a wrong AAD and a changed
    ciphertext.
16. AES-128-GCM is as TLS 1.3 uses it (TLS_AES_128_GCM_SHA256): a 16-byte
    key, a 12-byte nonce and a 16-byte tag. Another key length, so AES-192
    and AES-256, another nonce length and a shorter tag are not offered;
    a key or a nonce of another length is a `CryptoError`. The native AES
    is bitsliced, with no table that a key or a plaintext could index, and
    the CPU's AES instructions are not used yet, so it is slower than
    ChaCha20-Poly1305 there. A program that seals 16 KiB records gets
    about 43 MB/s with AES-128-GCM against about 190 MB/s with
    ChaCha20-Poly1305 on an AMD EPYC 7402P under Linux, and about 100
    against 300 on an Apple M5 Pro; the unit alone is faster, and the
    rest is the call into the unit (docs/l8-tls.md, part 3b, has the
    figures). Prefer ChaCha20-Poly1305 when you choose. On node both are
    OpenSSL's, with its AES instructions.
17. A P-256 key is `Bytes`, as an X25519 key is. A private key is the
    32-byte big-endian scalar d, with 1 <= d < n, P-256's order: a JWK's
    `d`, and the VAPID private key that web-push libraries keep. A
    public key is the 65-byte uncompressed point, 04 then x and y: Web
    Push's `p256dh` and VAPID's `k`. `crypto.p256GeneratePrivateKey()`
    draws `random.bytes(32)` until the bytes are below n and not 0, which
    takes a second draw about once in 2^32. A failed draw is its `IoError`,
    so it takes the wait mark, as `ed25519.generate()` does: `key <=
    crypto.p256GeneratePrivateKey()!`.
18. Signing hashes `message` with SHA-256 and takes its nonce from RFC
    6979 (section 3.2), so one key and one message always give the same
    bytes, on both targets, and signing needs no `random`. `p256Sign`
    gives r then s, 32 bytes each (IEEE P1363), as JOSE's ES256,
    WebCrypto and VAPID take it; `p256SignDer` gives the DER
    Ecdsa-Sig-Value (RFC 3279), 8 to 72 bytes. A signature fails only for
    a private key outside [1, n - 1], or when RFC 6979's first four
    nonces are all out of range, about once in 2^128 messages: then the
    call gives a `CryptoError`, never another signature. s is left as it
    comes, high or low.
19. `p256Verify` takes exactly 64 bytes, and `p256VerifyDer` strict DER:
    short-form lengths, each INTEGER minimal and positive, and nothing
    after (lib/tls's rules, docs/l8-tls.md, part 6b). Both give `false`
    for a public key that is not 65 bytes, 04 and a point of the curve,
    and for r or s outside [1, n - 1]. A high s verifies, as FIPS 186-5
    has it. tests/l8_crypto.rs runs RFC 6979's P-256 vectors, Wycheproof's
    ecdsa_secp256r1_sha256 vectors in both encodings, RFC 7515's JWS and
    signatures that OpenSSL made, on each target.
20. The importers are strict, and check what they give, so a key they
    give always works. A JWK (RFC 7518, section 6.2) needs `kty` "EC",
    `crv` "P-256", `x` and `y`, and `d` for a private key, each 32 bytes
    of unpadded base64url; `alg`, if it is there, must be "ES256". Other
    members are skipped, a member given twice is an error, and `d`'s
    public key must be `x` and `y`. PKCS#8 is the DER that `openssl
    genpkey`, WebCrypto's `exportKey("pkcs8")`, Java and Apple's .p8
    files hold; SEC 1, the DER of `openssl ecparam -genkey`; and SPKI, the
    91 bytes of `openssl ec -pubout` and WebCrypto's `exportKey("spki")`.
    None reads PEM: a PEM file's DER is
    `Bytes.fromBase64(body, lenient: true)` of the lines between its
    `-----BEGIN` and `-----END` lines. An encrypted key, a compressed
    point and another curve are refused, each with a `CryptoError` that
    says so.
21. Native runs P-256 in the `crypto` unit (runtime/crypto-p256.lsc), in
    Montgomery form with Renes, Costello and Batina's complete formulas
    and a fixed 4-bit window. It takes no branch and no memory index from
    a private key, a nonce, their inverses or ECDH's shared point, which
    tests/compiler_lsc_secrets.rs checks as item 12 says (its P-256
    controls are in `montMul` and, for ECDH alone, `p256Ecdh`); a JWK's
    `d` is decoded there too, with no
    branch on a character. A private key that an importer or
    `p256GeneratePrivateKey` gives is zeroed natively when its last
    reference goes, as item 12 says of a shared secret; one made with
    `Bytes.fromHex` is not. Nor are the copies made on the way to it: the
    32 random bytes `p256GeneratePrivateKey` draws, the bytes a DER
    importer slices out, and a JWK's text, which its reader copies (a
    second copy of `d`'s characters), are freed unzeroed, as is what the caller passed in, a JWK `str` or a
    DER `Bytes`. On node, OpenSSL computes the SHA-256, RFC
    6979's HMACs, k·G, each verification and ECDH's d·Q, after the
    peer's point is checked; the check that a private key is in
    [1, n - 1], for every call that takes one, and the last step of a
    signature, s = k^-1 (e + r d) mod n, run in V8's BigInts, whose time
    depends on their values, the signature's behind a fresh random blind
    that keeps the inverse from seeing k. node makes no constant-time
    claim for those steps, and the BigInt of d they make is one more
    copy of the key that node cannot zero.
22. AES-CBC is the cipher of item 16, bitsliced, with its inverse for
    decryption (FIPS 197, section 5.3), under a 16-byte key (AES-128) or
    a 32-byte one (AES-256), and PKCS #7's padding (RFC 5652, section
    6.3): 1 to 16 bytes, each the padding's length, so a ciphertext is
    always whole blocks and one block longer than the plaintext rounded
    down. The IV is 16 bytes: draw a fresh one, `random.bytes(16)`, for
    each message. Decryption checks every padding byte with no early
    exit and gives one `CryptoError` for a length that is not whole
    blocks and for padding that is not PKCS #7's, and zeroes the
    plaintext before it refuses. CBC has no tag, so a changed ciphertext
    decrypts to changed text, or fails its padding, and a decrypter who
    answers whether the padding held lets a sender read the plaintext
    back (Vaudenay, 2002). Use it to read what another system wrote, and
    check a MAC of the ciphertext first, as Fernet does; to seal data of
    your own, prefer `crypto.chacha20Poly1305Seal` or
    `crypto.aes128GcmSeal`. tests/l8_crypto.rs runs NIST SP 800-38A's CBC
    vectors and FIPS 197's block vectors, both key lengths, on each
    target.
23. A Fernet token (https://github.com/fernet/spec, Spec.md), as
    Python's `cryptography.fernet` makes and reads it: the version 0x80,
    the time as 8 big-endian bytes, the 16-byte IV, the AES-128-CBC
    ciphertext, then HMAC-SHA-256 over all of it, in base64url with its
    padding. The key is its 44 characters, as `Fernet.generate_key()`
    writes them: 32 bytes of base64url and "=", the first 16 bytes the
    HMAC key and the last 16 the AES key. Native decodes it in the unit,
    with no branch on a character; a key of another form is its own
    `CryptoError`. `fernetEncrypt` takes the time and the IV from its
    caller, since `crypto` holds no capability: `iv <=
    random.bytes(16)!` and `clock.nowMs() / 1000`, in seconds.
24. `fernetDecrypt` decodes the token, skipping ASCII white space, so a
    token read from a file with its line break opens, and requiring its
    `=` padding, as Python does. Python's decoder also drops any other
    character that is not base64 and takes `+` and `/`; LightScript
    refuses those. It then checks the tag over all
    32 bytes with no early exit before it decrypts; no byte of the
    plaintext, and not whether its padding held, comes out unless the tag
    matched, since the tag's verdict masks both, as item 15 says of a
    GCM tag. A
    token that is not base64url, too short, not whole blocks, of another
    version, under another key, changed anywhere, or with padding that
    is not PKCS #7's gives the one error "the token is not valid", as
    Python raises `InvalidToken` for each. `fernetDecrypt` ignores the
    token's time, as `Fernet(key).decrypt(token)` does without a `ttl`;
    `fernetDecryptWithin` also refuses a token older than `ttl` seconds
    or more than 60 seconds in the future, as `decrypt_at_time` does.
    tests/l8_crypto.rs runs the spec's generate, verify and invalid
    vectors on each target. On node, OpenSSL's AES-CBC and HMAC run
    under the same checks, made in JS.

25. An RSA key is the DER of PKCS #1 (RFC 8017, appendix A.1): a
    private key its RSAPrivateKey, a public key its RSAPublicKey. The
    loaders take a PEM "PRIVATE KEY" (PKCS #8), as `openssl genpkey
    -algorithm RSA` writes it and a Google service account's JSON holds
    it in `private_key`; an "RSA PRIVATE KEY", as `openssl genrsa
    -traditional` writes it; a "PUBLIC KEY" (SPKI), as `openssl rsa
    -pubout` writes it; and an "RSA PUBLIC KEY"; and the DER of each. Text
    before a PEM's BEGIN line, as `openssl pkcs12` writes, is skipped. A
    key is refused, with a `CryptoError` that says why, unless its
    modulus is 2048, 3072 or 4096 bits, it has two primes, its algorithm
    is rsaEncryption (an RSA-PSS key and an EC key are refused), e is odd
    and from 3 to 2^32 - 1, and it is not encrypted. A private key's
    loader signs once with it, so a key whose parts do not agree (n is
    not p q, e dp is not 1 mod p - 1, e dq is not 1 mod q - 1, or q qInv
    is not 1 mod p) is refused there; that takes as long as a signature.
    `rsaPublicKey` signs once with its key in the same way, so it refuses
    the same keys and takes as long.
    The stored d is not used for signing, only the CRT parts p, q, dp,
    dq and qInv, and each secret INTEGER must be DER's positive, minimal
    one. Each CRT field must fit in half the modulus's byte length. A private
    key the loaders give is zeroed natively when its last reference
    goes, as item 21 says of a P-256 key, and a PEM's base64 is decoded
    in the unit with no branch on a character; the caller's own PEM text
    or DER, and the copy of a PEM's text that the loader makes, are not
    zeroed. On node, the key's numbers pass through BigInts and strings,
    which cannot be zeroed.
26. `rs256Sign` hashes `message` with SHA-256 and encodes it as EMSA-PKCS1-v1_5
    does, so one key and one message always give the same bytes, on both
    targets, as RFC 7515's JWS and `openssl dgst -sha256 -sign` give
    them, and it needs no `random`. Natively it runs in the `crypto`
    unit (runtime/crypto-rsa.lsc): 64-bit Montgomery arithmetic, the
    Chinese remainder theorem, a fixed 4-bit window over each exponent's
    full length read by masks, base blinding of each half by a value
    drawn from RFC 6979's HMAC-DRBG over the key's secret parts and the
    digest, checks of the key's parts, and a check of the signature with
    e before it leaves the unit, so a fault gives a `CryptoError`, never a
    wrong signature. It takes no branch and no memory index from the
    key's secret parts,
    which tests/compiler_lsc_secrets.rs checks as item 12 says (its RSA
    control is in `rsaSelect`); the numbers live in a workspace in the
    call's own buffer, which the unit zeroes before it returns. A 2048-bit
    signature takes tens of milliseconds natively, a 4096-bit one some
    hundreds, in a dev build. On node, OpenSSL signs and verifies, after
    the same checks of the key's parts, made in BigInt with no
    constant-time claim, and with OpenSSL's own blinding. `rs256Verify` takes a signature exactly
    as long as the modulus and below it, and an encoding equal to the one
    it makes, so no other encoding of the digest verifies.
    tests/l8_crypto.rs runs RFC 7515 A.2, OpenSSL's keys and signatures
    of 2048, 3072 and 4096 bits, and the refusals, on each target.

```lsc-error
// error: `hash.sha256` takes one Bytes or none, found 2
// fix: a tag of a message under a key is `hmac.sha256(key, message)`.
fn main[log]():
  key = "k".bytes()
  log(hash.sha256(key, "message".bytes()).finish().hex())
```

```lsc-error
// error: a `hash.Sha256` is a handle with no fields: use its methods
// fix: read what a SHA-2 state has taken with its digest: `h.finish()`.
fn main[log]():
  h = hash.sha256("abc".bytes())
  log(h.taken)
```

## Libraries

The packages in `lib/` are built into `lsc`. Import each one as
`lsc/<package>`, with no flag. A program with a `package.lsc` (see
"Modules") gets them too, unless its package.lsc names an `lsc/...`
registry dependency or one named `lsc`, or its folder holds an `lsc/`
folder of its own: there, `import lsc/json` fails with "names no
module".

```lsc
import lsc/json
import lsc/regex
import lsc/sha256
import lsc/path

fn main[log]() -> null | json.JsonError | regex.RegexError:
  doc = json.parse("{\"name\": \"ada\", \"tags\": [\"x\", \"y\"]}")!
  root = doc.root()
  log(doc.getString(root, "name")!)
  tags = doc.get(root, "tags") ?: -1
  for i in doc.items(tags): log(doc.string(i)!)
  mut w = json.jsonWriter()
  now w.objectStart()
  now w.key("ok")
  now w.bool(true)
  now w.end()
  log(w.text()!)
  re = regex.compile("[0-9]+")!
  log(re.find("ab 42 c")?.text() ?: "none")
  log(sha256.sha256Text("abc").slice(0, 16) ?: "")
  log(path.join("/srv/app", "../logs", "a.txt"))
  log(path.isWithin("/srv/app/../x", "/srv/app"))
  null
```

```output
ada
x
y
{"ok":true}
42
ba7816bf8f01cfea
/srv/logs/a.txt
false
```

`lsc/http` holds no capability: the caller connects, and passes the
`Stream`. The test checks this example, but does not run it:

```lsc-check
import lsc/http
import lsc/jsonpath

fn fetch[net](host: str, path: str) -> http.Response | http.HttpError | IoError:
  s <= net.connect(host, Port(80))
  http.send(s!, http.request("GET", http.authority(host, Port(80)), path).withReadTimeout(5000)).await

fn main[net, log]() -> null | http.HttpError | IoError | jsonpath.QueryError:
  got <= fetch("example.com", "/")
  response = got!
  log(response.status)
  mut body = response.body
  all <= now body.readAll()
  log(all!.length())
  out = jsonpath.jqRun("{\"a\": 7}", ".a / 2", jsonpath.jqOptions())!
  log(out.text)
  null
```

`lsc/websocket` is a WebSocket client (RFC 6455) over a connection the
caller opened: `http.plain(s)` makes a Stream from `net.unix` or
`net.connect` an `http.Conn`. It masks each frame with a fresh key,
answers each ping, and gives each message whole. Each call takes a
timeout in milliseconds, or `null` for none: a receive past it gives
`TimedOutError("timed out")` and leaves the connection open. The test checks
this example, but does not run it:

```lsc-check
import lsc/http
import lsc/websocket

fn ask[net, clock, random](path: str, request: str) -> str | http.HttpError | IoError:
  s <= net.unix(path)
  hs = websocket.handshake("localhost", "/").protocol("jsonrpc")
  mut ws <= websocket.connect(http.plain(s!), hs, 5000)!
  await now ws.sendText(request, 5000)!
  event <= now ws.receive(30000)!
  await now ws.close(1000, "done", 2000)!
  if event.kind == "close": return http.HttpError(message: f'closed with ${event.code}')
  event.text

fn main[net, clock, random, log]() -> null | http.HttpError | IoError:
  reply <= ask("/tmp/app.sock", "{\"id\":1,\"method\":\"ping\"}")!
  log(reply)
  null
```

`lsc/time` reads and writes RFC 3339 timestamps at `Z` or a fixed offset.
It reads no clock: pass it `clock.nowMs()`. Its calendar, patterns,
durations and time zones: `lsc doc time`.

```lsc
// run: lsc run --dev main.lsc
import lsc/time

fn main[log]() -> null | ParseError:
  print(time.formatMs(1762095845123))
  t = time.parse("2025-11-02T10:04:05.5-05:00")!
  print(t.ms)
  print(time.Timestamp(...t, offset_minutes: 60).format(0))
  bad = time.parseMs("2025-02-29T00:00:00Z")
  if bad is ParseError: print(bad.at.text() + ": " + bad.message)
  null
```

```output
2025-11-02T15:04:05.123Z
1762095845500
2025-11-02T16:04:05+01:00
8: day 29 is out of range: February 2025 has 28 days
```

Each row is the summary at the top of its package's
`lib/<package>/package.lsc`.

| Package | Public API |
| --- | --- |
| `lsc/bigint` | Integers of any size, for public values: `parse(text)`, `parseHex(text)` → `BigInt \| ParseError`; `fromInt(n)`; `fromBytes(b)`, unsigned big-endian. `BigInt`: `add`, `sub`, `mul`, `compare`, `neg`, `abs`, `sign`, `isZero`, `isOdd`, `bitLength`, `byteLength`, `bit(i)`, `shiftLeft(n)`, `shiftRight(n)`, `text()`, `hex()`; `divmod(d)` → `(BigInt, BigInt) \| BigIntError`, truncating; `mod(m)`, in `0..m-1`, and `modPow(e, m)` → `BigInt \| BigIntError`; `toInt()` → `int \| BigIntError`; `toBytes(length)` → `Bytes \| BigIntError`. `==` compares the values the package's functions give; for a `BigInt` built from its fields, use `compare` |
| `lsc/browser` | A completion policy's reply to the browser host's typed text, with no capability: `Completion(insert:, glyph:, label:)`; `encodeSuggest(token, items)` → `str \| CompletionError`, `""` for no items, else `"<token>\n<insert>\t<glyph>\t<label>"`, one line per item; `encodeConvert(token, insert)` → `"<token>\n<insert>"`. The error's `message` names the broken rule: the token non-empty with no newline, at most 8 items, each field non-empty, with no control character (U+0000 to U+001F, U+007F) or bidi override or isolate (U+202A to U+202E, U+2066 to U+2069), and at most 256 UTF-16 units |
| `lsc/catalog_server` | An MCP server for a package's `@op` functions. `lsc catalog --serve` writes the module that uses it (docs/c0-catalog.md, "Serve") |
| `lsc/catalog_web` | Catalog as `lsc/web` middleware, with no capability (docs/l11-catalog-web.md): `versioning(version, doc_prefix, deprecated)` → `Versioning \| VersioningError`, with `Deprecated(path, replacement, since_ms, sunset_ms)`: `Catalog-Version`, RFC 9745 and 8594 headers, an MCP notice, 410 at the sunset; `rateLimiter(costs, policies, most_buckets)` → `RateLimiter \| RateLimitError`, with `Cost(path, units)` and `Policy(name, kind, quota, window_s)`: token buckets, 429, `RateLimit` headers; `meterEvent(req, costs)` → `MeterEvent \| null` and the `Meter` interface; `releaseCheck(old, new, old_version, new_version, release_ms)` → `Release \| ReleaseError`, over two `lsc catalog --dump` documents; `httpDate(ms)`, `parseVersion(text)` |
| `lsc/crdt` | `Doc()` → `CrdtDoc` (`apply`, `applyAll`, `nextId`, `ops`, `mapState`, `seqValues`), `merge(logs)`, `encode(ops)`, `decode(bytes)`, `opHash(op)`, `Fugue()` → `FugueSeq` (`insert`, `delete`, `values`, `length`), `LwwMap()`, `Id(counter:, replica:)`. Most calls give `T \| CrdtError` |
| `lsc/css` | `quote(text)` → `str`: `text` as a CSS string, with its quotes, safe inside a `<style>` element and a quoted `style="..."` attribute |
| `lsc/csv` | RFC 4180 CSV, with no capability (`lsc doc csv`): `parse(text)` → `List<List<str>> \| ParseError`; `parseMaps(text)` → `List<Map<str, str>> \| ParseError`, under a header row; `write(rows)` → `str`; `parseWith`, `parseMapsWith` and `writeWith` take `options()`; `readRows(s)` and `readMaps(s)` read a Stream as it comes; `parser(options)` reads text in pieces |
| `lsc/done` | Done files, a program's own file of the keys of work already done, one per line, as pure functions of its text with no capability: `isDone(done, key)` (a whole line, key and lines trimmed), `doneWith(done, key, keep)` → the text with `key`, trimmed, as its newest line, blank lines and an older copy dropped, at most the newest `keep` |
| `lsc/flags` | Command lines: `command(name, summary)` with `.flag(f)`, `.arg(a)`, `.subcommand(c)`; `boolFlag`, `intFlag`, `stringFlag`, `listFlag`; `arg`, `optionalArg`, `restArgs`; `parse(program, args.list())` → `Parsed \| Help \| FlagError`; `read(program, args.list())` → `Parsed \| Exit`, which gives the help or refusal `Exit` for a program to write and return. Every call: `lsc doc flags` |
| `lsc/git` | Git's object and pack formats, with no capability (lib/git): `Kind` (`.commit`, `.tree`, `.blob`, `.tag`), `Object`; `encodeObject`, `objectId`, `idHex`, `idFromHex`, `encodeLoose`, `decodeLoose`, `decodeObject`, `loosePath`; `parseTree`, `encodeTree`, `sortEntries`; `parseHeaded`, `encodeHeaded`, `parseCommit`, `encodeCommit`, `parseTag`, `encodeTag`; `applyDelta`; packs: `checkPack`, `readEntry`, `indexPack`, `checkConnected(pack, tips, max)` → `PackIndex \| ParseError \| IoError` (`indexPack`, plus, as `git index-pack --strict`, every object any object in the pack names in the pack, of the kind named, and each tip in it; a tree entry's mode read as git reads it, `TreeEntry.names()` and `isTree()`), `verifyPack`, `objectAt`, `findObject`, `encodePack` → `WrittenPack \| IoError`, and `packWriter(count)` → `PackWriter`, a pack of any size a piece at a time (`header()`, `add(o, level)`, `finish()` → `WrittenTail`); the v2 index: `parseIndex` → `PackIndex \| ParseError`, `encodeIndex`. `encodeTree`, `encodeHeaded`, `encodeCommit`, `encodeTag`, `encodePack` and `encodeIndex` take a most size, kept to `object_limit`, and give a `TooLargeError` past it; `encodeLoose`'s is kept to `gzip.zlib_limit`; `encodeObject`, `encodePack` and `PackWriter.add` refuse an object over `object_limit`, and `encodePack` and `PackWriter.add` zlib data past `gzip.zlib_limit`, each with a `TooLargeError`; `packWriter` and `add` take no most size. Each reader that makes bytes (`decodeLoose`, `decodeObject`, `applyDelta`, `indexPack`, `checkConnected`, `verifyPack`, `objectAt`, `findObject`) takes one and refuses an object over it with a `ParseError`. Two `TooLargeError`s come from inflating: the pack readers (`indexPack`, `checkConnected`, `verifyPack`, `objectAt`, `findObject`) give `gzip.unzlibAt`'s for an entry that inflates past the size its header gives, and `decodeLoose` gives `gzip.unzlib`'s when the inflated bytes pass the limit plus 32. `decodeLoose` gives an `InvalidError` for a `max_bytes` below 0, and `PackWriter` one for an object past its count, an object added twice or a `finish()` short of its count. Other bad input is a `ParseError` |
| `lsc/gzip` | DEFLATE and its gzip and zlib formats, with no capability (`lsc doc gzip`): `gzip(b, level)`, `deflate(b, level)`, `zlib(b, level)` → `Bytes`, at a level 0 to 9; `gunzip(b, max_bytes)`, `inflate(b, max_bytes)`, `unzlib(b, max_bytes)` → `Bytes \| ParseError \| IoError`, never more than `max_bytes` bytes; `unzlibAt(b, start, max_bytes)` → `Unzlibbed \| ParseError \| IoError`, one zlib stream from `start` and where it ends; `zlibWithin(b, level, max_bytes)` → `Bytes \| IoError`, `zlib` that stops with a `TooLargeError` as its output passes `max_bytes`, kept to `zlib_limit`; `crc32(b)`, `adler32(b)` → `uint32`, and `crc32Update(crc, b)`, `adler32Update(adler, b)` for data in pieces; `gunzipper(max_bytes, chunk: n)` → `Gunzipper`, a streaming gunzip (`push(piece)`, `next()` → a chunk, null for more input, or End, `finish()`), and `gunzipStream(s, max_bytes)` → an iterator of chunks over a Stream |
| `lsc/hold` | Holds, pure leases a program keeps in its own records, on the caller's clock, with no capability: `Hold(holder:, until_ms:)`, `holdUntil(since_ms, ttl_ms)`, `holdAlive(h, now_ms)` (held up to and at `until_ms`), `takeHold(cur, holder, now_ms, ttl_ms)` → `Hold \| null` (null: another holder's is alive; the holder's own renews), `holdChain(until_ms, beats, ttl_ms)` → `(int, bool)`, the end of the continuous renewals and whether every beat joined |
| `lsc/http` | Client: `request(method, host, path)` → `Request`, with `.header(n, v)`, `.withBody(b)`, `.withReadTimeout(ms)`; `authority(host, port)`, `port` a `Port`; `encodeRequest(req)`; `writeRequest(s, req)`; `send(s, req)` and `readResponse(s, method)` → `Response \| HttpError \| IoError`, where `s` is a `Stream` or an `http.Conn`, such as a TLS connection (`lsc doc http`). `Response`: `status`, `reason`, `headers`, `body` (`now body.read()`, `now body.readAll()`, `now body.close()`); `events(body)` reads server-sent events. Server: `requestLimits()`, `readRequest(...)`, `responseWriter(conn, status, reason, headers, length, timeout_ms)` → `ResponseWriter \| HttpError \| IoError`, a body sent in pieces, sized or chunked, each piece's write within `timeout_ms` (`now w.write(b)`, `now w.finish()`, `now w.abort()`, `w.sent`), `encodeResponse(...)` (an empty body on a 1xx, 204 or 304 is no body; a 205 goes out with `Content-Length: 0` and is refused a body), `encodeAnswer(method, status, reason, headers, body)` → `ResponseBytes \| HttpError` (`bytes`, and `dropped`: the body or Content-Length a 1xx, 204, 205 or 304 went without, for the log), `encodeRefusal(e)` (a 413 sends the `RequestLimits.body_too_large` hook's `Refusal` when set, and any refusal the `RequestLimits.refused` hook's), `encodeServerError(head_only)` (the 500 to send when `encodeResponse` refused an answer; `head_only: true`, for a HEAD request, leaves out its body). WebSocket: `webSocketAccept`, `webSocketUpgrade`, `webSocketResponse`, `webSocketReader`, `webSocketText`, `webSocketBinary`, `webSocketPing`, `webSocketPong`, `webSocketClose`; a client's: `webSocketRequest(req, key, protocols)`, `webSocketAccepted(head, key, protocols)`, `webSocketClientReader()`, `webSocketMask(frame, key)`. `Conn`, a connection as an interface (`read`, `write`, `close`), and `plain(s)` → `Conn` for a Stream. RFC 9457 problems: `problem(status)` → `Problem`, with `.withDetail(d)`, `.withType(uri)`, `.withInstance(uri)`, `.withMember(name, json)`, `.withString(name, s)`, `.withInt(name, n)`; `problemJson(p)` → `str \| HttpError`, `problemResponse(p, headers)` → `Bytes \| HttpError`; `reasonPhrase(status)`, `jsonString(s)` |
| `lsc/https` | A whole request to an `http:` or `https:` URL, and TLS connections, with the system's roots (`lsc doc http`), holding `net`, `clock`, `random`, `fs.read`, `env` and `task`: `get(url)`, `request(method, url)` → `FetchRequest`, with `.header(n, v)`, `.withBody(b)`, `.withTimeout(ms)` (30 s for the whole request), `.withMaxBytes(n)` (16 MiB), `.withRedirects(n)` (none), `.withoutRedirectBody()` and `.withRoots(roots)`; `fetch(req)` → `FetchResponse \| HttpError \| IoError \| TlsError \| ParseError` (fields `url`, `version`, `status`, `reason`, `headers`, `body`); `fetchInto(req, f)`, `f` a `FileHandle` that writes, → `FetchedInto` (fields `response`, `size`, `sha256`) or the same errors, the body written to `f` as it comes; `connect(host, port, alpn, timeout_ms)`, `port` a `Port`, → `TlsStream \| IoError \| TlsError`, whose `t.wipeSecrets()` zeroes its keys and closes it after a `read` or `write` that `within` stopped |
| `lsc/icons` | lucide's icons as data, with no capability: `Icon(name:, shapes:)`, one function for each icon by lucide's file name in camelCase, as `x()`, `arrowLeft()` and `trash2()`, and `all()`; `draw(icon, size, attrs)` → `ui.Node<M>`, an inline `svg` `size` pixels square drawn as lucide draws it (stroked in `currentColor`, 2 wide, round caps and joins), hidden from assistive technology unless `attrs` hold `ui.label(...)`, where an attribute in `attrs` takes the place of lucide's of the same name, as `ui.svgAttr("stroke-width", "1.5")`. tools/generate-icons.lsc writes lib/icons/lucide.lsc from lucide's git repository at one tag, with its ISC licence (lib/icons/LICENSE) |
| `lsc/jobs` | A durable job queue on River's design (`lsc doc jobs` has its guide, examples and behaviour, and this row its whole API): `JobState` (`.scheduled`, `.available`, `.running`, `.retryable`, `.completed`, `.cancelled`, `.discarded`), `Job`, `Kind(name:, timeout_ms:, max_attempts:, max_backoff_s:)`, `EnqueueRequest`, `Unique(key:, preset:, period_s:)` with `Uniqueness` `.coalesce` or `.once`; the log's records, `Change`; `emptyState()` → `State`, with `now st.apply(change, mono_ms)` and `st.snapshot()`; `startSnapshot(st)` → `SnapshotBuild`, the same records built a chunk at a time while the state changes (`now b.note(st, changes)` before each change applies, `now b.step(st, n)`, `b.done()`, `now b.take()`); the rules, each giving the records it decided: `enqueueJob`, `fetchJobs`, `startRun`, `beatRun`, `finishRun` (outcomes `Done`, `Retry(message:)`, `Cancel(reason:)`, `Snooze(ms:)`), `rescueRuns`, `cancelJob`, `retryJob`, `pruneJobs` (it reads the ended jobs by when they ended, only as far as those old enough) and `pruneJobsByWalk` (the walk of every ended job it replaced, `ServeConfig.prune_by_walk`'s kill switch), `switchTriggers`, `triggersOn`, `nextWakeInMs`, `backoffMs(attempt, max_backoff_s, jitter_permille)`; periodic schedules: `Schedule`, `Calendar` (UTC), `CatchUp` `.latest` or `.each`, `checkSchedule`, `schedulesDue`, `nextScheduleInMs`, `latestMatch`, `earliestMatch`; the log store, which uses the `fs` it is given, so grant it `fs.under(<state folder>)`: `openLog[fs](dir, now_ms, mono_ms, limit_bytes:, queue_capacity:)` (both optional) → `Opened(replayed:, writer:) \| IoError \| LogError`, replaying to the last whole record; `LogWriter`: `submit(changes)` and `compact(snapshot)` → `Channel<Synced \| IoError> \| Full \| Stopped` (Stopped after `stop()`), never blocking, and `compactLater()` → `CompactLater(reply:, snapshot:) \| Full \| Stopped`, a compaction placed now whose snapshot is sent on `snapshot` once built; and the writer task `run[fs, task, clock](start_bytes)`, one write and sync for every batch waiting; `encodeLine`, `decodeLine`; the server, `serve[fs, clock, random, listen, task, log](cfg: ServeConfig)` → `null \| IoError`: a worker port and a forge port on 127.0.0.1 and an admin unix socket in its state folder, its config landed (`ServeConfig`, `Follower(unit:, host:, owner:, timeout_ms:, max_backoff_s:, max_attempts:, on_push:, on_release:)`, `Caller(name:, host:, queues:, kinds:, owner:)`), each caller's token read from its credentials folder and kept only as a sha256; it returns the error that broke its log, so its unit restarts it; `sudoRefusal(sudo_uid, args, followers)` → `str \| null`, what `lsc-jobs` refuses under sudo: it fails closed, so root (`SUDO_UID` 0) runs everything and every other caller only `triggers off\|on [<one follower>]` and `help`; `ping_kind` and `pingKind()`, the kind of the admin ping (`POST /v1/ping`, `lsc-jobs ping`); `percentEncode(s)` and `percentDecode(s)` for admin query values; the protocol, `FetchRequest`, `WireJob`, `FetchAnswer`, `LeaseRequest`, `PulseAnswer`, `EndRequest`, `WireOutcome`, `EnqueueWire`, `EnqueueAnswer`, `Refusal`, the admin structs, and `protoUsed(theirs)` (versions n and n-1); the client, `Client(url:, token: Secret<str>)`, `call[net](c, path, body, timeout_ms)` → `Answer \| IoError`, and `enqueue[net, clock](c, req, timeout_ms)` → `Queued(id:, deduped:) \| EnqueueError`, which retries a 429, a 5xx or no answer at 0.5, 1, 2 ... up to 10 s until `timeout_ms`; the worker, `work[net, clock, task, proc, fs, env, log](cfg: WorkerConfig, runner: Runner)` → `null \| IoError`, which leases jobs for `slots` at once, runs each body as a task (`/v1/start` first, the start report as it starts, a beat every `beat_ms`, cancelled at its timeout, on a `lost` or `cancel` pulse and after `cut_off_ms` unanswered) and returns when its `binary` changes; `Runner` (`units`, `runJob`, `ended`), the kinds a worker runs, each passing its kind only the grants it names; `JobCtx` (with `key()`, the idempotency key); `HostKinds` (`unit`, which starts one of the host's own units by `svc.start`, the `discard-notice` and `flood-notice` kinds, sent with the mail tool, and `ping`, Done at once with no grant used); the backstop (backstop.lsc), a follower's own timer run: `Backstop` (its `env`, the mail tool's environment), `backstopBegin[fs, clock, proc, env?](b, owed)` → `Gate \| IoError`, `backstopEnd[fs, clock, proc, env?](b, g, done: RunFound)` → `EndLines \| IoError` (granted `env` with no `b.env`, the mail tool gets this program's PATH and HOME), `poEnv(env_list, home)` → the list with HOME added where it has none, and the pure `decide(Seen)` → `Decision` |
| `lsc/json` | `parse(text)`, `parseStrict(text)` → `Doc \| JsonError`; `Doc` reads by node: `getString(i, key)` → `str \| JsonError`, `getStringOr(i, key, fallback)` → `str`, `optString(i, key)` → `str \| null \| JsonError`, and the same for `Int`, `Float` and `Bool`; `jsonWriter()`, `quote(s)`, `jcs(doc, i)`; `decode<T>(text)` → `T \| DecodeError` and `encode<T>(value)` → `str \| JsonError`, written for each `T`. Every call: `lsc doc json` |
| `lsc/jsonpath` | `query(doc, path)` → `List<int> \| QueryError`, `compile(path)`. jq: `jq(program)`, `jqOptions()`, `jqRun(input, program, options)` → `JqResult \| QueryError` (fields `outputs`, `text`), `jqLines`, `toJson`, `jqText`, `rawText` |
| `lsc/jsonschema` | JSON Schema (draft 2020-12 subset), with no capability (`lsc doc jsonschema`): `compile(text)` → `Schema \| SchemaError`; `validate(schema, doc, i)` → `List<Violation>`, `[]` when valid, each with `instance`, `keyword`, `schema` and `message`; `validateText(schema, text)` → `List<Violation> \| JsonError` |
| `lsc/log` | A leveled logger, imported as `import lsc/log as logger`: `new()` → `Logger`, with `.level(name)` → `Logger \| LogError`, `.jsonLines()`, `.textLines()`, `.with(fields)`; `field(key, value)`; `l.debug(m)`, `l.info(m)`, `l.warn(m)`, `l.error(m)` on stderr; `l.line(level, m)` → `str \| LogError`; `l.enabled(level)`. Every call: `lsc doc logging` |
| `lsc/migrate` | Migrations for an app's data, with no capability: `Step(id:, summary:, body:)`; `Record`, an interface with `done()` → `List<str> \| RecordError` and `now r.apply(step, at)` → `bool \| RecordError`, which a database's record fits; `Memory(marks: [])`, a record in memory that marks steps and runs no body; `plan(steps, done)` → `Plan \| PlanError`; `run(mut record, steps, at)` → `Report \| MigrateError`; `check(record, steps)` → `Report \| PlanError \| RecordError`; `report.text()`, lines that read like what `lsc migrate` prints |
| `lsc/notedb` | NoteDB's paired files: `foo.md`, edited by hand, beside `.foo.md.note`, a SQLite replica of its lsc/ot history. Lines as a tree: `treeOfText`, `textOfTree`, `diffOp(tree, text, mut mint)`. `newReplica(author, doc, random)` → `Replica` (`ingest(text, ms)` and `ingestOver(base, text, ms)` → `Ingested` or `TooLarge`, `outgoing()`, `absorb(answer)` → `Absorbed` with `lost` lines, `status()`, `takeEvents()`), `replay(author, doc, random, events)`; `openSidecar[fs, random](path)` → `Sidecar` (`meta`, `events`, `append`, `appendWith`, synchronous=FULL), `sidecarPath(md)`; the server side `newHub()` → `Hub` (`open`, `receive`, `since`, `text`, `textAt`), `pullJson`, `answerJson`; tailnet trust in `trust.lsc` |
| `lsc/oslog` | The system log as records, holding `proc` and `clock`, granted `proc` for the one tool (`lsc doc system`): `show[proc.only("/usr/bin/log")](q, timeout_ms: t)` → `List<Entry> \| IoError` from `log show --style ndjson` or `journalctl -o json`; `stream(q)` → `Follow`, whose `nextEntry(timeout_ms: t)` → `Entry \| End \| IoError` and `stop()`; `Query(level:, os:, predicate:, units:, matches:, last_ms:, start_ms:)`; `Entry`: `time_ms`, `process`, `pid`, `subsystem`, `level`, `priority`, `message`, `raw` |
| `lsc/ot` | `apply(tree, op)`, `transform(a, b, side)`, `parseOpText(s)`, `treeOf(blocks)`, `paragraph(id, text)`, `markdown(tree)`. `apply` and `parseOpText` give `T \| OtError`; the others cannot fail |
| `lsc/outbox` | Sends that must happen once, as intents under an idempotency key, pure (a pruned key is remembered, the newest `remember_max`, 4096 by default; past that, or in a fresh outbox after a stop, since `close` hands over entries and not `remembered`, it reads as new): `Outbox<T>()`; `now o.offer(Entry(key:, group:, fingerprint:, payload:, queued_at:, next_at:))` → `Offered` (`.queued`, `.same` for a replay of the key with its group and fingerprint, `.conflict` for another request under it, `.closed`); `now o.claimDue(now_ms)` hands out each group's oldest unsent entry when it is due, one attempt per group until `now o.release(group)`; `now o.markAttempt(key)` (uncertain from here); `now o.settle(key, outcome, now_ms, policy)` with `Accepted()`, `Refused(status:, reason:)`, `NoAnswer(maybe:)` or `Cut()` → `Settled<T> \| null` (`entry`, `final`; a refusal's `status` is kept on the entry); `Policy(backoff: retry.Backoff(...), patience_ms:, gave_up:, uncertain_reason:)`; `due`, `get`, `group`, `unsent`, `keep(e, now_ms)`, `put`, `prune(shown, now_ms, keep_ms)`, `close()`; `now o.supersede(group, by_key, now_ms)` fails a group's unsent entries and marks its in-flight one (it ends failed unless accepted); `markAttempt(key, attempt_id)`; `foldEvents(events, live)` rebuilds an outbox from the `EvOffer<T> \| EvOther` log (`EvOffer`, `EvAttempt`, `EvSettle`, `EvSupersede`, `EvPrune`, `EvRelease`, `EvRemember`, plain structs `json.codec` encodes), an attempt whose id is not in `live` reading as uncertain; `settleAttempt(key, attempt_id, ...)` → `Settled<T> \| Stale` settles only the entry marked with that attempt; the durable form, shared by processes, is lsc/outbox_durable. A page's sends while it may be offline (queue.lsc): `emptyQueue(owner, online, policy)` → `Queue \| QueueError` (an empty owner refused), a `Queue` over `Outbox<Post>` (`Post(path:, body:)`, a JSON body; its fingerprint `fingerprintOf(post)`, 32 hex digits of a SHA-256), which drops sent sends older than its `keep_ms` (10 minutes) as it enqueues and settles, remembering their keys (`page_remember_max`, 128), and keeps a failed send until `now q.dismiss(key)`; `now q.enqueue(key, group, post, now_ms)` → `Offered \| QueueError` (it drops every sent send before it refuses one for room; refused, nothing kept, when its text would still pass `saved_max_units`, 131,072, a thirty-second of one `storage` value); `waiting()`, `sent()`, `failed()`, `get(key)`; `now q.setOnline(online, now_ms)` (back online, every waiting send is due at once); `now q.claim(now_ms)`, each group's due send marked, none offline; `now q.settle(key, outcome, now_ms)` (null, changing nothing, unless `key` is in flight); `nextAt()`; `prune(shown, now_ms, keep_ms)`; `encode()` → `str \| QueueError` (refused only past `value_max_units`, 4,194,304, one value, so a queue saved under a larger cap still saves and drains; the text an enqueue measured, `restore` read or `now q.keep()` (→ `str \| QueueError`) encoded, is kept as `q.encoded`, an `Encoded`, and given again while it is the queue's as it is, so an enqueue and its save encode once, and a save after `keep()` and the next `restore` over that queue encode nothing more) and `restore(text \| null, owner, online, policy, known:)` → `Queue \| Dropped \| QueueError` (a send in flight comes back uncertain; `known`, a queue the caller holds, is given back with no decode when `text` is its own text (kept, or encoded once) and none of its sends is in flight; a value saved under another owner is `Dropped(count:, settled:, queue:)`, never restored; an empty owner refused; `keep_ms` kept); `outcomeOf(status)`; `pagePolicy()` (1 s doubling to 30 s, a week's patience) |
| `lsc/outbox_durable` | The durable form of lsc/outbox's `Outbox<T>`: a log in a folder that any number of processes share, on lsc/store; native only (`import lsc/outbox_durable`; the pure `Outbox<T>`, the events and `foldEvents` are lsc/outbox's): `Durable(dir:, codec: json.codec<EvOffer<T> \| EvOther>(), name:, limit_bytes:, fault_compaction:)` (`limit_bytes` a fixed compaction threshold, null for the default rule below; `fault_compaction` a test seam: a due compaction reports a failure instead of running): files `.lock`, `outbox.log`, `.claim-<id>`; one transaction at a time, `begin(d, wait_ms, from:)` → `Txn<T> \| DurableError` (lock, replay, rebuild; with `from:` an earlier `Txn.cache`, a `Cache<T>`, only what was written since unless a compaction replaced the file, `Txn.read_from_start` saying which), its `offer`, `supersede`, `settle`, `settleAttempt`, `prune`, `release` (each applied and recorded), `end(txn)` → `Committed \| DurableError` (append, wait for Synced; from then on a success, with a compaction's failure as `warning`; compact when the log is 64 KiB and twice its live snapshot; stop the writer, release) or `abandon(txn)`, or `endNow(txn)` → `Committed \| DurableError` (with `fs` alone, no task: the batch is written in the caller through `TypedLog.appendNow`, never compacted, and `.lock` is let go; a message starting "outcome uncertain" means the batch may be in the log, so replay with a fresh `begin`); a send outside the lock: `claim(d, now_ms)` → `List<Claimed<T>> \| DurableError` (one attempt id each, its `.claim-<id>` flock taken before `EvAttempt` is written and held across the request) and `settleClaim(d, claimed, outcome, policy, now_ms)` → `Settlement<T> \| DurableError` (`settled`, `warning` as `Committed`'s; `EvSettle` with the attempt id, synced, lock let go, then the claim released; `stale` and nothing written when the entry is no longer marked with that attempt); `claimFrom(d, now_ms, from:)` → `Claims<T>` (`claimed`, `warning`) and `settleClaim(..., from:)` take `begin`'s `from:` and give back their transaction's `cache` and `read_from_start`; a claimer that died leaves its entry uncertain and its group free on the next transaction (liveness is a `takeLock` of the claim, not a pid); the ordering, ownership and crash cases are in durable.lsc's header |
| `lsc/page` | A view's loop on a page, holding `dom`, `net` for its requests and `clock` for a component's timers, for `lsc build --target dom` only, as a page's `main` runs it: `s: page.Screen<Msg> = page.screen(64)`, the loop's inbox of `capacity` items (1 to 65,536) and the page's grants; `let mut shown: page.Shown<Msg> = page.empty()`, what the page shows before the first render; in `tasks.all:`, `task page.listen(s)`, the listener, which sends the loop one token for each record the page queued, in order; then each turn `now shown = page.render(s, shown, view(m))`, which applies the view, diffed from what the page shows, as one patch list (the first starts with the `parts` patch of `ui.printPatches` where the view places components), and gives a `Shown` whose `error` is what it refused or why it mounted the page again, and names each component instance whose effects the page refused because its request ids ran out, with how many, and `e <= page.next(s, mut shown)` → `ui.Event<Msg> \| ui.Request \| ui.Stop \| ui.Broken \| null`: what the user did or an effect's outcome (`ui.got(msg)` sent to `s.inbox`) as a `ui.Event` whose `msg` goes to `update`, with the control's `value` and `checked` and a key event's `key` and modifiers; a `ui.Broken` (`why`) for an image the page could not show, a link to a host it does not name, or a loop that cannot go on; or null once the inbox is closed or the task is asked to stop. A record whose handler is in a component's view, and a reply to a component's request, run that instance's `update` (`ui.route`, `ui.answer`): `next` applies the list that draws what changed, with no view of the app's, to `shown`, and gives what the steps queued, one item a call and in order, before it takes another record or reply: an out under the root as a `ui.Event`, a `ui.Request` (`instance`, `id`, `kind`, `path`, `body`, `ms`, `lasts`) for the loop to run, and a `ui.Stop` (`instance`, `id`) for it to end the timer or subscription it runs for that pair. A render's queued items, from `init` and `changed`, come after those queued before it, and its `ui.focus` ids are focused after its list. `task page.run[net.page(), clock](s, request, stop)` runs the closed set and sends each reply into `s.inbox` as `ui.replied(reply)`: `read` (`net.get`) and `post` (`net.post`) once, `after` once after `ms` unless `stop` gets a value first, and `every` and `poll` (a read) each `ms` until `stop` gets a value; any other kind fails, with no request made. The loop keeps each lasting request's `stop` by (instance, id), sends to it at its `ui.Stop`, and sends to every one left as it ends (lib/page/page.lsc's head has the loop). `next` clears `shown.error` as it starts, and keeps in it every list it drew that was refused, or why it drew the page again, with what that drawing refused, and each instance whose effects it refused, in order: its message names each, joined by "; then ". Pass `render` and `next` the `Shown` the last `render` or `next` left. `page.focus(s, id)` focuses the element with that id after the next render's list; a list the membrane refuses, or that stops twice, drops it, as it drops a component's `ui.focus`. Requests to the page's own origin, which its script's `data-lsc-*` attributes declare: `r <= page.send(page.Request(method:, path:, body:, headers:))` → `Reply \| IoError`, a `Reply` (`status`, `body`, `headers`, `ok()`, `header(name)`) for every status; `s <= page.stream(request)` → `OpenReply \| IoError`, its status and headers first, then its body once, by `page.events(s)` → `Events \| IoError` (server-sent events: `e <= now events.next()` → `sse.Event \| End \| IoError`, `lastId()`, `retry()`, `resume()`), `page.text(s)` → `str \| IoError`, or `page.close(s)` → `bool`. A body is `Json(text:)`, `Form(fields:)` or null; a header or form field is `Field(name:, value:)`. A send queue that waits out the network (lsc/outbox's `Queue`, lib/page/queue.lsc): `QueueStore`, keyed text whose `get`, `set` and `remove` each wait and give a union with an error, and `PageStorage()`, the page's own `storage`; `q <= page.loadQueue(store, key, owner, online, policy, known:)` → `outbox.Queue \| outbox.Dropped \| outbox.QueueError \| IoError`, empty when nothing is saved, and a queue saved under another owner removed and given back as `outbox.Dropped` (its count), and an empty owner refused with the store untouched, and `known`, the queue the page holds, given back with no decode when the store holds its own text and none of its sends is in flight; `r <= page.saveQueue(store, key, q)` → `null \| outbox.QueueError \| IoError` (a queue with no owner never saved); `o <= page.post(entry, header)` → `outbox.Outcome`, one `POST` of the entry's JSON body with its idempotency key in `header` |
| `lsc/path` | POSIX paths by their text alone, with no capability: `join(...parts)`, `clean(p)`, `dir(p)`, `base(p)`, `ext(p)`, `stem(p)` → `str`; `split(p)` → `List<str>`; `isAbsolute(p)`, `isWithin(child, parent)` → `bool`; `relative(from, to)` → `str \| null` |
| `lsc/pin` | Finds and verifies the lsc a project's lightscript.pin names, before anything starts it (docs/update.md, "Finding the pinned lsc"): `verifiedCompiler[fs.read, env, proc](root, pin_text, explicit, use_path, also_sha256)` → `str \| Unverified`; `searchWith(root, pin_text, explicit, use_path, also_sha256, places)` → `Search` (`found`, `looked`); `locate`, `verify`, `verifyWith`, `checkExplicit`, `version`, `commit`, `sha256Row`, `hostTarget`, `targetFor`, `onPath`, `runfilesCompiler`, `testCompiler`, `testPath`, `linkFolder`, `stableLinkFolder`, `pathEntry`, `pathEntryWith`, `placesFromEnv`, `updateRootFrom`, `keyTarget`, `notFound` |
| `lsc/plist` | XML property lists, as launchd reads them, with no capability (`lsc doc plist`): `parse(text)` → `Value \| ParseError`; `write(v)` → `str \| WriteError` in plutil's layout; `getPath(v, path)` → `Value \| null`; `setPath(v, path, to)` and `removePath(v, path)` → `Value \| PathError`, which keep the other keys' order |
| `lsc/push` | Web Push for servers (lib/push/README.md), lifted out of Note: empty pushes signed with VAPID in process. `KeyFile(path).load()` (with `fs.read`; `credentialKeyFile(dir, name)`) → `Keys \| KeyProblem`, the key read once, private; `Vapid(keys:, subject:)`; `validEndpoint`, `Device`; `loadDevices(file, default_owner)` → `List<Device> \| PushError` (0600, fail-closed), `persist(p)`; the service `Push()` with `setup`, `upsert`, `remove`, `want(id, topic, urgency)`, `wantOwner(owner, topic, urgency)`, `due`, `record`; `deliver(p, vapid, poster, ttl_s, now_ms)` → `List<Result>` (`Sent`, `Gone`: a 404/410 for the device's current subscription removed it, `Failed`, `Ignored`: an answer for a subscription the device replaced, or a device removed, while the push was out), `logLines`; `HttpsPoster()`, and `FakePushService` with `FakePoster` for tests; the routes on lsc/web: `mount(mut app, hook)`, `answer(p, mount, routed, owner): device => notices` → `Step` (`web.Reply`, `Subscribed`, `Tested`), each route on the owner's devices alone, the block run for the app's own pending read of the owner's device alone (with null only under `Mount(unbound_pending: true)`), `ownRead`; `pageSetup(p)`, `thisDevice(p, mount, headers, owner)`, `deviceRows`; `manifest(name, start_url, theme_color, background_color, icons)` |
| `lsc/regex` | `compile(p)` → `Regex \| RegexError`, `compileBacktracking(p)`, `escape(s)`. `Regex`: `matches(t)`, `find(t)` → `Match \| null`, `findAt(t, i)`, `findAll(t)`, `captures(t)`, `replaceAll(t, r)` → `str \| RegexError`, `split(t)`, `groupCount()`. `Match`: `start()`, `end()`, `text()`, `group(i)`, `named(n)`, `span(i)` |
| `lsc/retry` | `Backoff(first_ms:, factor: 2, max_ms:)`: one retry policy, pure (the caller keeps the try count and the clock). `b.waitMs(tries)` → the wait after `tries` failed tries, the one that just failed included: `first_ms` times `factor` to the `tries - 1`, at most `max_ms`; a count under 1 reads as 1. `Polynomial(unit_ms:, power:, max_ms: null)`, `p.waitMs(tries)` → `unit_ms` times `tries` to the `power` (lsc/jobs's River attempt^4 s), at most `max_ms` if given. `Table(first_ms:, then_ms: [])`, `t.waitMs(tries)` → `first_ms`, then each of `then_ms`, the last repeating (the mail daemon's keep-alive: 1, 5, 30 min, then an hour); `t.count()` the waits listed, `t.lastMs()` the one that repeats; each wait 0 to a week, no jitter. `b.nextMs(previous_ms)` and `t.nextMs(previous_ms)` → the next wait from the last one, for a program that keeps the wait rather than a try count: Backoff's `previous_ms` times `factor` within `first_ms` and `max_ms`; Table's first of `then_ms` longer than it, else the last (in waitMs's order only when the waits grow strictly; it skips a repeated or shorter one). `Deadline(start_ms:, budget_ms:)`, one time budget over a call and its retries on the caller's clock: `d.usedMs(now_ms)` (at least 0), `d.leftMs(now_ms)` (the budget less that), and `d.fits(now_ms, wait_ms, min_ms)`: a retry may start after `wait_ms` only while `min_ms` would be left and the wait ends inside the budget. `jitteredMs(ms, permille)` → `ms` give or take `permille` thousandths, at least 0, the draw the caller's. `afterMs(value, now_ms)` → `int \| null`, Retry-After as a wait in ms from `now_ms`, the time the answer came: delay-seconds, or any of RFC 9110's three HTTP-date forms less now (a past date is 0); null when it is neither; more than a day is `over_day_ms` (86,400,001). `equalJitterMs(ms, drawn)` → half of `ms` plus `drawn`, which the caller draws from 0 to `equalJitterSpanMs(ms)` (clamped into it). `atLeastAfterMs(wait_ms, after_ms)` → `wait_ms`, or a server's asked wait when longer (null or negative is none). `Policy(waits:, tries: 0, deadline: null, jitter: NoJitter())`, a whole retry decision for a hand loop: `p.next(tries, now_ms, retryable)` (the whole wait, unjittered) or `p.nextWith(tries, now_ms, retryable, drawn, after_ms)` → `Wait(ms)` or `GiveUp(reason)`, giving up when the error is not retryable, the try cap (0 to a million; 0: none) is spent or the deadline has no time left (reason `give_up_not_retryable`, `give_up_tries`, `give_up_deadline`, in that order); else the waits' wait, jittered from the caller's draw (`NoJitter()`, `FullJitter()` or `EqualJitter()`, drawn from 0 to `p.spanMs(tries)`), at least `after_ms`, at most the deadline's time left |
| `lsc/scrub` | `find(b)` → `List<Match>` (each `kind`, `start`, `end`: offsets of a secret's fixed shape, never its bytes), `text(s)` → `s` with each match replaced by `(secret: <kind>)`, `lines()` → `Lines`, a stream scan: `now l.feed(chunk)` and `now l.finish()` give `List<StreamMatch>` (each `kind`, `start`, `end` from the stream's start, and `line`), and a match may span lines and chunks; `patterns()`, `mark(kind)`. A JSON field's match covers its value alone, so scrubbed JSON stays JSON where the value was quoted; an unquoted bank or routing number becomes a bare mark, which is not. |
| `lsc/search` | `walk[fs.read, task](root, walkOptions())`, `glob(pattern)`, `matcher(pattern, searchOptions())`, `search[fs.read, task](root, pattern, options)` → `List<Hit> \| IoError \| SearchError` |
| `lsc/sha1` | `sha1(b)`, `sha1Hex(b)`, `sha1Text(s)`; `sha1Parts(parts)` → `Bytes`, the digest of the parts one after another, not joined, so of any length; `sha1Start()` → `Sha1`, taken a piece at a time: `now h.add(b)`, then `h.digest()` |
| `lsc/sha256` | `sha256(b)` → `Bytes`; `sha256Hex(b)`, `sha256Text(s)` → hex `str`; `hmacSha256(key, msg)`, `hmacSha256Hex(key, msg)`. Each calls the built-in `hash.sha256(b).finish()` or `hmac.sha256(key, msg)`, which need no import, and new code should prefer them (`lsc doc crypto`) |
| `lsc/sourcelines` | Which lines of LightScript source are comment or docstring, as the lexer reads them, for a tool that scans source by line: `codeLines(text)` → `List<str>`, each line of `text` with every comment line (`//` or `#`, a `###` block, a `'''` docstring, the `#!` line) blanked to "" and a line of a multiline string kept; `codeText(text)` → `str`, the code alone with strings blanked to spaces; `endMode(text)` → `"code"`, `"string"`, `"block"`, `"doc"` or `"unsure"`; `openLine(text)` → `int \| null`; `entryModes(text)` → `List<str>`; `openAtEnd(line, from)` → `str \| null`; `strTypes(text)` → `str` |
| `lsc/sqlite` | SQLite 3.54.0's engine in LightScript, with no C; it reads and writes the SQLite 3 file format. Each layer is a module, `lsc/sqlite/<layer>`; programs use `lsc/sqlite/api`: `memory()` → `Database \| SqlError` (no capability), `openOn(btree)`. `Database`: `now db.exec(sql)` → `null \| SqlError`, `now db.query(sql, params)` → `Rows \| SqlError` (one statement, `?` parameters from `lsc/sqlite/value`'s `SqlNull`, `SqlInt`, `SqlReal`, `SqlText`, `SqlBlob`, or `api.text(s)`), `prepare`, `run`, `now db.close()`. `Rows`: `columns`, `rows`, `changes`; `Row`: `int(i)`, `real(i)`, `text(i)`, `bytes(i)`, `isNull(i)`, `value(i)`. `errorCode(e)`, `errorMessage(e)`. lib/sqlite/README.md and lib/sqlite/docs/api.md |
| `lsc/sqlite_disk` | A database file with its journal and `-wal` on a real file system, for `lsc/sqlite`: `options()` → `OpenOptions` (`read_only`, `create`, `no_follow`, `wal`, `locks`, `sleeper`, `triggers`), `openDatabase[fs, random](path, o)` → `api.Database \| api.SqlError`, `vacuumInto(mut db, path)`. SQLite's own byte-range locks, so it shares a file with real SQLite. Native only: a node build refuses `FileHandle.lock` |
| `lsc/sqlite_reader` | A read-only reader service for `lsc/sqlite`, one per process: `serve[fs, random, task, clock](reg, allowed, requests)` keeps one read-only connection per database file on the process's lock registry, and `read(requests, path, sql, params, timeout_ms)` → `api.Rows \| ReadError` asks it, so callers with no `fs` write capability read live WAL databases |
| `lsc/sqlite_registry` | The process's lock registry for `lsc/sqlite_disk` (`OpenOptions.locks`), a service, so two connections to one file in one process exclude each other as two processes do |
| `lsc/sse` | Server-sent events by the WHATWG rules, over text already decoded as strict UTF-8, with no capability: `parser()` → `Parser`, whose `now p.feed(text)` gives `List<Event> \| TooLargeError` (a partial line, an event's data and one feed's events at most 1 MiB each; after one error, every feed gives it); `p.lastId()` (as of the last blank line), `p.retry()` → `int \| null`. `Event`: `event`, `data`, `id`, `retry`. lsc/page's `page.events` reads a page's stream with it |
| `lsc/store` | The durable record store's lock, one holder at a time for a file path, which names its holder (lib/store/README.md): `takeLock(path, name, pid: 0, timeout_ms: 0)` (with `fs` and `clock`) → `Held \| Busy \| IoError`, flock(2) through `fs.lock` plus a `<path>.holder` record; `releaseLock(held)` → `null \| IoError`; `peekLock(path)` (with `fs.read`, through `fs.lockHeld`) → `Busy \| Free \| IoError`; `lockHolder(path)` → `Holder \| null \| IoError`; `holderPath(path)`, `holderWords(holder)`. `Holder`: `name`, `pid`, `since_ms`; `Held`: `path`, `holder`, `left_by` (a killed holder's record), `file`; `Busy`: `path`, `holder`; `Free`: `path`, `left_by`. Records, keyed JSON text with compare-and-swap by version: `Records(dir:)`, `makeStoreDir(dir)`; `get(s, key)` → `Got \| Missing \| StoreError`; `create(s, key, text)`, `swap(s, key, version, text)` (each also takes `writer:` and `wait_ms:`, with `fs` and `clock`) → `Wrote \| Conflict \| StoreError`; `put(s, key, text)` → `Wrote \| StoreError`; `list(s, prefix:, after:, limit:)`; `isKey(key)`. Typed: `Typed(records:, codec: json.codec<T>())` with `t.getItem(key)` → `Item<T> \| Missing \| StoreError`, `t.createItem`, `t.swapItem`, `t.putItem`. The append log: `openLog(dir, name, LogFormat(name:, version:), now_ms)` (with `fs`) → `Opened \| IoError \| LogError` (`replayed`: `texts`, `version`, `good_bytes`, `dropped_bytes`, `kept_in`; `writer`); `openTypedLog(dir, name, format, codec, now_ms)` → `TypedOpened<T> \| IoError \| LogError` (`values`, `replayed`, `log`); `LogWriter.run(start_bytes)` (with `task`, and `fs` and `clock`, each optional: with either withheld it is an IoError that says so and writes nothing), `submit(texts)`, `appendTexts(texts)` → `Synced \| IoError \| Full \| Stopped \| LogError` (a text that is empty or holds a line end is a `LogError`), `compact(snapshot)`, `compactLater()`, `stop()`, `appendNow(start_bytes, texts)` (with `fs` alone, no task: one batch written in the caller under the log's lock, never while its `run` is going; a log that is not `start_bytes` long is a `LogError`, nothing written; it never compacts) → `Synced \| IoError \| NotAppended \| LogError` (an `IoError`: the batch was cut back; a `NotAppended`: it may remain, replay first); `TypedLog<T>.append(values)`, `submitValues`, `compactValues`, each also `\| LogError`, and `TypedLog<T>.appendNow(start_bytes, values)`; `logLine(text)`, `logHeaderLine(format)`, the header line with its line end; `logWriter(dir, name, format, limit_bytes, queue_capacity)` → `LogWriter`, for a program that opens and replays its log itself (lib/jobs); `replayLog(path, format, now_ms, from:)`. A replay's `mark`, passed back as `from:` (replayLog, openLog, openTypedLog), reads only what was written since (LogMark), or the whole log once a compaction replaced the file (`from_start`). `compactLater()`'s snapshot channel takes the records in chunks, then an empty list to end them. The plain line log, no header: `readLineLog(path)` → `Lines \| IoError` (`whole`, `torn`, `size`); `appendLineLog(path, lines, rule, mode: 0o600)` (with `fs` and `clock`) → `Appended \| NotAppended \| IoError \| LogError` (`size`, `torn`: a `TornFix`; NotAppended: `error`, `torn`, `lines_may_remain`, `cut_failed`); `repairLineLog(path, rule)`; `linesOf(bytes)` → `Lines`; `TornRule` is `TornEnd(mark:, whole_json:)` (with `whole_json`, a whole JSON object left without its line end is closed with a bare newline) or `.cut`. Native only |
| `lsc/svc` | This user's background jobs, a launchd user agent or a systemd user unit, under `proc.only` of the tool and `fs.write.under(grantOf(m))`, which lets `install` make a missing folder (`lsc doc svc`): `forUser(home, uid)` (uid: `proc.selfIds().euid`) → `Manager`; `install(m, spec)`, `remove(m, label)`, `kick(m, label)` → `null \| IoError \| SpecError`; `status(m, label)`, `start(m, label, timeout_ms)` (with `clock`) → `Status \| IoError \| SpecError`; `check(spec)`; `launchdPlist(spec)` → `plist.Value \| SpecError` |
| `lsc/sync` | Local-first sync of records, pure: `plan(rules, base, local, remote)` → `Plan \| SyncError`, the record ops (`Settle`, `Create`, `Adopt`, `Push` with only the changed fields, `Pull`, `AcceptBase`, `Archive`, `Move`, and `SyncBody` under `Rules.body: MergedBody()`, a body changed on either side for the program to merge through its OT server) and typed states, conflicts and losses, each reporting Note's directory-sync line (`p.stateLines()`, `conflictLines()`, `lossLines()`). `Rules` holds each field's rule (`ThreeWay`, `ReadOnly`) and normal form; a program implements `Remote<P>` (`read`, `prepare`, `send` → `Answer`) and `BaseStore<S>` (`lock`, `load`, `save`): lib/sync/README.md |
| `lsc/testing` | Checks for tests (`lsc doc testing`): `expect(ok, message)` → `null \| TestFailure`; `expectEqual(actual, expected)` → `null \| NotEqual` (fields `message`, `at`, `expected`, `actual`); `Failure` is either. Each failure's `at` is the caller's `file:line`. `skip(message)` → `TestSkipped` (fields `message`, `at`, `lsc_testing`) ends a test that does not run here: `testing.skip(why)!`, which `lsc test` counts as skipped. `listenFree()` → `(Listener, Port) \| IoError` and `freePort()` → `Port \| IoError` give a test a free port on 127.0.0.1, drawn from 20000 to 25999 (below the ephemeral range and the port-lock users' band from 26000, above the CI guards' ports) and drawn again when taken. They need `listen` and `random`. Imported as the carried `lsc/testing`, the caller must hold both, and so must the program: its package.lsc declares them, or, in a script, `main` lists them (capabilities item 7.10). Only a path dependency on a copy of lib/testing takes a grant (`grant: [listen, random]`): there, where another package in the same build imports that copy without them, it holds neither and the call is a compile error that names that importer (item 7.9). A build that never calls them needs neither. `logCapture(capacity:)` → `LogCapture` (fields `out`, `err`, two `Channel<str>`; `outLines()` and `errLines()` take what each holds) reads back what a call wrote through `log.into(c.out, c.err)`. |
| `lsc/time` | RFC 3339 at `Z` or a fixed offset: `formatMs(ms)`, `formatNs(ns)` → UTC `str`; `parseMs(s)`, `parseNs(s)` → `int \| ParseError`; `parse(s)` → `Timestamp \| ParseError` (fields `ms`, `extra_ns`, `offset_minutes`), `t.format(digits)` → `str`; `fromMs(ms)`, `fromNs(ns)`. Calendar `Date`s, `strftime` patterns and durations; time zones: `zone(name)`, `parseZone(name, data)` → `Zone \| ParseError`, `civil(ms, zone)` → `Civil`: `lsc doc time` |
| `lsc/tls` | X25519, the TLS 1.3 key schedule and the certificate checks (docs/l8-tls.md), with no capability: `x25519(k, u)`, `x25519Base(k)` → `Bytes \| X25519Error`; `hkdfExtract(salt, ikm)`, `hkdfExpand(prk, info, length)`, `transcriptHash(messages)`, `nextTrafficSecret(secret)` → `Bytes`; `handshakeSecrets(shared, hello_hash)` → `HandshakeSecrets`, `appSecrets(master, finished_hash)` → `AppSecrets`, `trafficKeys(secret, key_length)` → `TrafficKeys` and `finishedData(secret, transcript_hash)` → `Bytes`, each or a `KeyScheduleError`. Roots: `parseRoots(pem)` (one PEM or a list) → `Roots \| TlsError`; `Roots`: `certificates` (DER), `skipped` (why each bad block is left out). `serverKey(chain, host, roots, now_ms)` → the server's key `Bytes \| TlsError`; `verifyCertificateVerify(spki, scheme, content, signature)` → `null \| TlsError`. `TlsError`: `alert`, `message` (`lsc doc tls`) |
| `lsc/tls_client` | A TLS 1.3 client on a `Stream` the caller connected (`lsc doc tls`), which checks the server's chain, host and CertificateVerify: `config(roots)` → `Config`, with `roots` a `tls.Roots`, and `.withAlpn(protocols)` and `.withTimeout(ms)`; `connect[random, clock](s, host, cfg)` → `TlsStream \| tls.TlsError \| IoError`, which reads the clock for each handshake. `connect[random, clock](s, host, cfg, keys: k)` also holds every secret it makes, a KeyUpdate's too, in `k`. `Keys` is a handle on those secrets: `keys()` → `Keys`, empty, and `wipeKeys(k)` zeroes each secret `k` holds and empties it, for a caller that stops the connect's or a `TlsStream` call's task (`within`), whose own wipes never run ("Bytes", item 8.6); a connection whose keys it zeroed fails at its next record. Copies of a `Keys` share what it holds; it has no other method, and its field is internal. `TlsStream`: `read(max, timeout_ms)` → `Bytes \| IoError \| null`, `write(b, timeout_ms)` → `null \| IoError`, `close()`, `wipeSecrets()`, which zeroes what the stream's `Keys` holds and closes it, for a caller that stopped a `read` or `write` (lsc/https's `connect` gives its stream a `Keys`), `alpn`; `t as http.Conn` for lsc/http and lsc/websocket. Its error is lsc/tls's `TlsError`: `alert`, `message` |
| `lsc/tls_roots` | The system's CA bundle for `tls.parseRoots`: `systemPem[fs.read, env]()` → `List<Bytes> \| IoError`, one PEM a file, from `SSL_CERT_FILE`, `SSL_CERT_DIR` and `bundlePaths()` (`lsc doc tls`) |
| `lsc/toml` | TOML 1.0, with no capability (`lsc doc toml`): `parse(text)` → `Table \| ParseError`; `parseDoc(text)` → `Doc \| ParseError`, whose `set(path, value)` and `remove(path)` → `Doc \| EditError` change only the edited bytes of `text()`; `write(table)` → `str \| EditError`; `table(entries)` |
| `lsc/tzdata` | `zone(name)` → `time.Zone \| ParseError`: any of tzdata's zones and links, embedded, on every target; `names()`, `version()` (`lsc doc time`) |
| `lsc/ui` | A view's tree of values for the `dom` flavor, with no capability. Every new browser frontend is written with it and `lsc/page`'s loop, never React, JSX or npm (`lsc doc guide`): `Node<M>`, where `M` is the app's message union; builders with receiver blocks, which tools/ui-builders.lsc writes into lib/ui/builders.lsc from one table: a tag's text first, then its attributes as labels in one shared order, each the attribute builder's name in snake_case (`on_click: m`, `tab_index: 0`, `aria_describedby: id`, `submit: true`, `disabled: b`, `role: .menu` and `aria_current: .page` from the case types `Role`, `AriaCurrent`, `EnterKeyHint`, `Loading`, `Decoding` and `Scope`, `keys: [ui.press("Enter", m)]`, `style: Map("width": "62%")`), any other `Attr` in `attrs: [...]`, then a block of children, `(.Kids<M>) -> List<Node<M>>`, whose items are `.tag(...)` with the same parameters, `.text(s)` and `.add(node)`: `ui.li(key: id):` over `.a(title, href: url, on_click: Open(id: id))`; a label out of order is a compile error whose help writes the call in order; a message in a top-level builder's own labels is given as a `Msg`; events `ui.onClick`, `ui.onInput`, `ui.onChange`, `ui.onSubmit`, `ui.onClose`, `ui.onToggle`, `ui.onKey`, `ui.onTypeahead`, and `ui.onCopy(text, msg)`, a button's clipboard write; `drag: ui.drag(.x \| .y, at:, snaps: [ui.snap("0px", m), ui.snap("100%", m2)], cancel:, threshold:)` on a div, section, aside, article or li, a drag the membrane runs itself: it follows the pointer through `--lsc-drag` and `--lsc-drag-progress`, which the page's stylesheet reads, `ui.html` writes `data-lsc-at` (the resting snap) for the first paint, and on release the app gets the chosen snap's message, or `cancel`; `ui.dragRoutes(view)` → `List<str>`, a lint for tests, names each drag with no button, click or key binding inside it (WCAG 2.2, 2.5.7); a control's accessible name is its required `label:` (`ui.textarea(label: "Message")`), `ui.img`'s alt text its required `alt:` and `ui.labelFor`'s control its required `control:`; `label:`, or `ui.label(name)` in `attrs:`, is the one spelling of `aria-label`. `check(node, grants)` → `null \| RenderError` and `html(node, grants)` → `str \| RenderError` (`check` checks a node as a server's page, `ui.html`, does; a mounted page's own refusals, such as a password field, come from `diff`) refuse a tag, attribute or nesting outside the allowlists, a nesting the HTML parser would read back as another tree, a URL the page's `Grants(root:, reads:, images:, links:, outbound:, saves:, form_posts:)` do not declare (`javascript:` never), a `ui.download()` link whose `href` `saves` (default `[]`) does not name, a `form`'s `action` that is not a same-origin path `form_posts` (default `[]`, a page's `data-lsc-form-posts`, apart from `data-lsc-posts`) names or a `method` other than `post` (`ui.form(action: p, post: true)` posts natively before the page mounts; mounted, its submit still never navigates; a form with only one of them is refused; `html(node, grants, form_fields: Map(...))` writes server-only hidden inputs, such as a forgery token and nonce, first in each form with an `action`, never in the tree, and refuses a name a control there also takes, a component's view included; `Field`, `Column`, `WireKind`, `InputKind` and `formJson(fields, pairs, input: .create \| .update)` → `FormJson(text:, problems:)` are a model's view data and a native post's reader, which turns form pairs into the JSON text the model's derived decode reads; `ui.form(action: p, post: true, multipart: true)` posts as `multipart/form-data`, and `ui.fileInput(label:, name:, accept:, capture: .environment \| .user, multiple:)` is a file picker, for a server's page, whose files go only by that post: one with a value, one in a form that is not multipart, either in a mounted page (`ui.diff`), and `accept`, `capture` or `multiple` off one are refused; on a server's page, `ui.monthInput` and `ui.passwordInput`, which takes no value, `min:` and `max:` on a number, date, month, time or datetime-local input, written as its type writes a value, `pattern:` on a one-line text input, `enter_key_hint:` (`EnterKeyHint`), and any autocomplete value the HTML standard's autofill grammar allows, in lowercase, card, password, one-time-code and passkey tokens included, where such a field takes no value; a mounted page takes the month field, `min:`, `max:`, `pattern:`, `enter_key_hint:` and an autocomplete that asks for no credential, each checked as a server's page checks it, and refuses `ui.passwordInput` and a card, password, one-time-code or passkey autocomplete), a `ui.newTab()` link to an `#id`, a `ui.onClick` on or inside either kind of link, a style value with an escape, a quote or a function other than `var`, `calc`, `min`, `max`, `clamp`, `repeat`, `minmax`, `rgb`, `rgba`, `hsl`, `hsla`, `oklch` and `color-mix`, and a repeated or mixed key; `html` escapes text and attributes and writes each id as `lsc-<root>-<id>`, where a root is letters, digits and `_`, and writes a combobox whose listbox is not in the paint (in a popover, which a first paint leaves out) as a plain field, without `role="combobox"`, `aria-expanded`, `aria-controls`, `aria-activedescendant` or `aria-autocomplete`, which the client writes when it mounts. `diff(mounted, view, grants)` → `Diffed(mounted:, patches:, error:)` is the keyed diff: from `emptyRoot()` or the last `Mounted`, a list of `Patch` records (`create`, `createText`, `text`, `attr`, `clear`, `style`, `unstyle`, `listen`, `unlisten`, `value`, `checked`, `insert`, `move`, `remove`, on small integer ids, root 0) for the JS membrane; keyed rows keep their ids and move the fewest times a longest increasing subsequence allows; a list that fails a check keeps its last good children while the rest is patched, and `error` says why; `diffAt(mounted, path, sub, grants)` → `Diffed` redraws only the subtree at `path`, the child indexes from the root, as `sub`, and gives exactly the patches, `mounted` and `error` the whole-page diff gives for that view; `diffAtMany(mounted, redraws, grants)` → `Diffed` redraws several subtrees, each a `Redraw(path:, sub:)`, in one patch list, with the same promise for the view with each replaced (a path under another's is dropped, and of two with the same path the later is kept); `messageFor(mounted, id, event, key)` is the message an event delivers; one component instance's engine: a component's methods give a `Step(state:, out:, effects:)`, with effects from `read`, `post`, `after`, `every`, `poll`, `focus`, `named` and `cancel`, and `liveMount`, `liveUpdate`, `liveProps` and `liveAnswer` apply one to a `Live` instance, giving the `Request`s and `Stop`s for the app's loop, which answers each with `reply(request, ok, value)`; `replyEvent(live, reply)` → `Event<E> \| null` is the event that reply gives the instance's `update`, its `ok` or `fail` message with the reply's text as `value`, or null when the request is not pending in this mount or its outcome has no message; `liveStops(live)` → `List<Stop>` gives the stops for its timers and subscriptions as it unmounts; its pending reads and posts are not stopped, and their replies are dropped; `liveDrawn(live)` → `Live` is the instance once its view is drawn, with `dirty` (its state or props changed since the last draw) cleared; `liveView(live, view)` → `Node<E>` is the instance's view with each id, and each id a `for`, `popovertarget`, `anchor`, `popupOf`, `hintFor`, ARIA reference or `#id` link names, written `<mount>-<id>` (`html` writes `lsc-<root>-<mount>-<id>`), as is a `focus` effect's id in `Ran.focus`, so two instances' ids never clash and a reference names its own view's ids only; a view's own id still can't be written that way, the root's ids are written as before, and a node a parent passes in props, rather than as kids, is scoped as the instance's own. Scoping is not isolation: any code of the page still reaches every element, and a mount number is no secret; components in the tree: `component(c, attrs, kids)` → `Node<M>` places `c`, a struct of props that implements `Component<S, E, M>` (`init`, `update`, `changed`, `view`), where `M`, the messages of the view that places it, is a struct or a union of structs, not `str` or `int`, which narrowing cannot tell from a `str` or `int` with a range, with `attrs` taking only `key` (`check`, the diff and `html` refuse any other, as a handler or a class there would have nowhere to go), and `diff`, `diffAt` and `diffAtMany` mount it (`init`, a new mount number counted depth first; a placement that would take the mount number `int.max` is refused as its list's problem, as a bad placement attribute is), keep its instance where the diff matches its place to one of the same component, skip it when its props `==` the last ones and its state has not changed (its controlled values, checked states and open states are still sent again), run `changed` then `view` when its props differ (each view drawn through `liveView`, so its ids are the instance's, `<mount>-<id>`), and unmount it with the stops for its timers and subscriptions; the node holds the instance in `part: Instance<M> \| null`, so `Node`, `Mounted` and `Diffed` no longer fit `Equal`, and `sameNodes(a, b)` compares two lists of nodes, messages included; `Mounted` gains `mounts` and `ids`, and `Diffed` gains `queue` (each instance's requests and stops, then its outs under the root as events for the app, in tree order) and `focus`; an effect that would take the request id `int.max` is refused, and `Diffed.error` names each instance whose effects a render, `route` or `answer` refused and how many, as "Search #3: the page refused 1 effect, since its request ids ran out", though the list applies; `check` leaves a placement's view to the diff, which checks its instance's view where the placement sits, a view whose top is another placement or a kid included, and the layers of the whole page, and `html` of a tree that holds one mounts it as the browser's first render does, running each instance's `init` in tree order with the same mount numbers, so its scoped ids are the browser's, and writes each instance's view, its slot holding its kids; it drops the steps' effects and outs, so no effect runs on the server and no out from `init` changes a parent in the first paint, and it refuses the tree where that render, with no out from `init` taken, would refuse part of it; it then checks the mounted page again with `check` as plain nodes, each instance's view in its placement's place, and refuses what that check refuses, so nothing a render passed is written unchecked, and starts the HTML with `<!--lsc-parts <print>-->`, `paintPrint` of the instances it mounted (none for a page with no instance; the membrane looks for it among the root's own children, so the HTML goes straight into the root; key the rows whose fields take typed text, since unkeyed instances match by place); `remount(mounted, grants)` → `Diffed` draws the page `mounted` again from nothing, for a page whose patch list stopped in the middle and which resets its root: the patches build every node anew under an empty root, with new ids, while every instance keeps its state, mount number and pending effects and is drawn from its last view, with no `init`, no `changed` and no effect asked for again, so its `queue` holds only the stops of instances it could not draw again, where a check refused that part of the page; `allStops(mounted)` → `List<Stop>` gives the stops for every timer and subscription of every instance the page holds, for a page left empty; `route(mounted, tree, record, grants)` → `Diffed` takes one `Record(id:, event:, value:, checked:, key:, shift:, alt:, ctrl:, meta:)` from the page, its message found in `tree`, the page as the user saw it: a handler in the app's own view gives the app its event in `queue` and draws nothing, and one in an instance's view runs that instance's `update` now, each out going to its parent at once (a parent component runs its own `update` on it before the next out, depth first; under the root it is an event for the app), then draws again every instance whose state changed, with no view of the app's, in one patch list that sends every controlled value, checked state and open state again, so a change the instance refused is undone; `answer(mounted, reply, grants)` → `Diffed` takes a reply the same way, and drops it unless its request is pending in the instance mounted as `reply.instance`; each sets `Diffed.taken` when an instance's `update` took the record or reply, so the page applies the list even when it is empty; `replied(reply)` → `Item<M>` carries a reply from the app's loop to `page.next`, as `got(msg)` carries an effect's outcome; `diff`, `diffAt`, `diffAtMany`, `route` and `answer` then take the outs that new or changed instances sent a parent component from `init` or `changed`, in tree order, and draw the instances that changed in the same list, for up to 64 rounds; `slot()` → `Node<E>` marks where a component's view draws its placement's `kids`, in a list of the view's own children below its top: the kids are the parent's nodes in the parent's messages, so an event in them goes to the component's parent as if the component had sent it as an out, and its `update` never sees it, and a component placed in them is the parent's, its outs going to the parent too, and their ids are the parent's, scoped to it when it is an instance; a placement whose props `==` the last ones but whose kids differ (`sameNodes`) draws its view again with no `changed`; a view has one slot, and the checks refuse a second, and a `slot()` anywhere else (the app's own view, a view's top, the kids of a placement in the view); `seen(mounted)` → `List<Seen>` lists every instance the page holds, in tree order, a parent before the instances in its view and its kids, each a `Seen(path:, component:, mount:, props:, state:, pending:, dropped:, refused:, key:)`: its place, as `section > Menu[0] > div > RowMenu[1]`, where the top of a component's view follows the component, its component's name and mount number, its props and state as `debugText` writes them, its pending effects as their request ids, each with its name and `lasts` or `repeats` where it has them, how many replies to it were dropped because their request was no longer pending there, which `answer` counts in the `mounted` it gives, how many effects its steps asked for that the page refused because its request ids ran out (`refused`, 0 by default), and its placement's `ui.key`, or null; a reply for an instance that has unmounted is dropped with no instance to count it; `paintPrint(mounted)` → `str` is 16 hex digits of FNV-1a over each instance's mount number, component, key and place, in tree order, or `""` for a page with no instance, and `printPatches(mounted)` → `List<Patch>` the one `parts` patch that gives the membrane that print (none for a page with no instance), which `lsc/page`'s first render sends before its list: the membrane moves text typed into an instance's field in the first paint (`lsc-<root>-<mount>-<id>`) only when the paint's print is the list's, and drops it otherwise, while the app's own fields keep theirs. |
| `lsc/url` | `parse(text)` → `Url \| ParseError`. `Url`: `scheme`, `username`, `password`, `host` (`str \| null`), `port` (`Port \| null`), `path`, `query`, `fragment` (`str \| null`); `text()`, `resolve(ref)` → `Url \| ParseError`, `origin()`, `authority()`, `target()`, `portOrDefault()` → `Port \| null`, `queryPairs()`, `withQuery(pairs)`, `withFragment(f)`, `withPath(p)` → `Url \| ParseError`, `hasOpaquePath()`. `encodeComponent(s)`, `encodePath(s)`, `encodeBytes(b)` → `str`; `decodeComponent(s)` → `str \| ParseError`; `decodeBytes(s)` → `Bytes`. `parseQuery(q)`, `parseForm(body)` → `List<(str, str)>`; `encodeQuery(pairs)`, `encodeForm(pairs)`; `firstValue(pairs, n)`, `allValues(pairs, n)`; `defaultPort(scheme)` → `Port \| null` |
| `lsc/utf8` | Text from Bytes that come in pieces, as a Stream's reads give them: `decoder()` → `Utf8Decoder`, whose `now d.push(b)` gives the characters the bytes so far complete and `now d.finish()` the error for an unfinished one, each `str \| Utf8Error`, with `validUpTo` counted from the first byte pushed; `lossyDecoder()` → `Utf8LossyDecoder`, the same giving `str`, with U+FFFD in place of each bad sequence. Every split gives what `b.text()` or `b.textLossy()` gives for all of the bytes |
| `lsc/wasm` | A WebAssembly 2.0 VM (no SIMD), with no capability (docs/wasm-vm.md); it validates and runs modules natively only, one memory up to 32,767 pages (just under 2 GiB): `decode(b)` → `Module \| DecodeError`, `validate(m)` → `null \| ValidationError`, `assemble(text)` → `Bytes \| TextError` and `parseScript(text)` for `.wat` and `.wast`; `Store(limits:)`, `instantiate(mut store, m, imports)` → `int \| LinkError \| Trapped`, `invoke(mut store, address, args, fuel)`, `resume`, `answer` and `answerTrap` return an `Outcome`: `Returned`, `Trapped`, `OutOfFuel` or `HostCall`; `cancel` drops the call and clears its stack without returning an `Outcome` |
| `lsc/web` | A web framework with no capability (docs/l10-web.md): `app(name, version, ops, auth)` → `App`, with `auth` `requireAuth()` or `noAuth(why)`, served at `/api/v<major>` as JSON and at `/mcp/v<major>` as MCP tools from one set of handlers; `op(path, summary, effects, schema)` with `.withOutput(s)`, `.withGet()`; `now app.use(m)` for a `Middleware` (`before`, `after`); `now app.route(method, pattern, name)`; `now app.begin(req, now_ms)` → `Reply \| Call \| Routed`, `now app.finish(call, outcome)`, `now app.answer(routed, reply)`; `done(json)`, `problem(status, code, detail)`, `invalid(op, e)`; `connection(s)` (every request lsc/http refuses gets an RFC 9457 problem: `requestRefused()`, `refusedCode(status)`, and a body over the limit `bodyTooLarge()`'s 413; an app's own `refused` or `body_too_large` wins) with `now conn.next()` (null once closed; `conn.ended` says why, for the log) and `now conn.send(req, reply)` → `Sent \| IoError` (`dropped`: what the reply went without, for the app to log); `connectionWith(s, limits, write_timeout_ms:)` (null, no deadline, by default), `now conn.stream(req, status, headers)` → `ReplyStream \| IoError` (`now rs.write(b)`, `now rs.finish()` → `Sent \| IoError`, `now rs.abort()`; chunked, sized or close-delimited) and `now conn.handOff()` → `HandOff(stream, rest)`; `encodeReply(reply, method, keep_alive)` → `http.ResponseBytes`; `router()`; `jsonReply`, `textReply`, `emptyReply`, `problemReply`; the typed server over a union `U` of `@route` structs: `routeTable<U>()`, `routeNames<U>()`, `decodeRoute<U>(routed)` → `U \| BadRequest` (`kind` `.missing`, `.invalid` or `.malformed`; a body as JSON or a urlencoded form, a field from `@cookie("<name>")`, a multipart form's plain fields and files into `MultipartFile` fields; a multipart refusal keeps its `status`), `replyTo<T>(got, status:)` → `Reply`; `cookies(headers)`, `cookie(headers, name)`; `now app.routes(table, hook)`, `now app.policy(hook)`, `app.ready()` → `null \| NoHook`, `app.anyOrigin(why)` → `null \| NoReason`, `app.startLines()`, `app.exactTargets()`, `wordsPolicy()`, `op.withAuth(word)`; a form with files: `readMultipart(content_type, body, limits:)` → `Multipart \| MultipartRefused` (`.problem()`: 415, 413 or 400 `malformed_multipart`) under `MultipartLimits(body_bytes:, parts:, head_bytes:, value_bytes:)` |
| `lsc/websocket` | A WebSocket client over an `http.Conn`, holding `clock` and `random`: `handshake(host, target)` → `Handshake`, with `.header(n, v)`, `.protocol(p)`, `.withMaxMessage(bytes)`; `connect(conn, hs, timeout_ms)` → `WebSocket \| HttpError \| IoError`. `WebSocket`: `protocol`; `now ws.sendText(text, ms)`, `now ws.sendBinary(b, ms)`; `now ws.receive(ms)` → `WebSocketEvent \| HttpError \| IoError`; `now ws.close(code, reason, ms)`. docs/l6-http.md, "The WebSocket client" |
| `lsc/which` | `which[fs.read](name, path)` → `str \| null` |
| `lsc/yaml` | YAML front matter and config subset, with no capability: `parse(text)` → `Value \| YamlError`, a `Value` being null, bool, int, float64, str, `Sequence` or an ordered `Mapping`; `write(v)` → `str` in serde_yaml 0.9's layout; `splitFront(text)` → `Front \| YamlError` and `joinFront(f)`; `toJson(v)`, `fromJson(doc, i)`; `decode(codec, text)` → `T \| json.DecodeError` and `encode(codec, value)` → `str \| json.JsonError` through `json.Codec<T>` |
| `lsc/zoneinfo` | `load[fs.read](name)` → `time.Zone \| IoError \| ParseError`: the system's time zone `name` (`lsc doc time`) |

`lsc/ui` has no memo like React's `useMemo`: `view` runs whole on every
render, so a value it works out from the model is worked out again each
time, even when the render changed something else. Keep a costly one in
the model instead: `update` works it out when its input changes, and
`view` only reads it, so a render that changes something else does not
pay for it. ReadyGo's port keeps CodeTile's QR
matrices in its gallery's model this way.
Here `cells` comes from `code`,
and a `Flip` leaves it as it is. Set it wherever its input is set, as
`start` and `Recode` do: a model with a new `code` and the old `cells`
draws the old cells.

```lsc
import lsc/ui

// A code's cells, worked out from its text at a cost, as CodeTile
// works out a QR matrix.
fn cellsOf(code: str) -> List<bool>:
  code.codePoints().map(c => c % 2 == 1)

struct Model:
  flip: bool
  code: str
  cells: List<bool>

struct Flip {}

struct Recode:
  code: str

type Msg = Flip | Recode

fn start(code: str) -> Model:
  Model(flip: false, code: code, cells: cellsOf(code))

fn update(m: Model, msg: Msg) -> Model:
  if msg:
    | is Flip: Model(...m, flip: not m.flip)
    | is Recode: Model(...m, code: msg.code, cells: cellsOf(msg.code))

fn view(m: Model) -> ui.Node<Msg>:
  ui.div():
    .button(m.code, on_click: Flip())
    .p(f'${m.cells.count(c => c)} of ${m.cells.length()} cells dark')

fn main[log]() -> null | ui.RenderError:
  m = update(update(start("K8M2QR"), Flip()), Recode(code: "READYGO"))
  log(ui.html(view(m), ui.noGrants("app"))!)
  null
```

```output
<div><button type="button">READYGO</button><p>5 of 7 cells dark</p></div>
```

To skip a whole subtree a render leaves as it is, as `React.memo`
does, place it as a component (`ui.component`): a placement whose props
`==` the ones it last drew with and whose kids are the same, with
nothing inside it changed or waiting to be drawn since, is skipped, so the render neither calls
its `view` nor diffs what it drew.
It still sends its controlled values, checked states and open states
again, as every render does. Give it as props only what the subtree
draws from; a component that draws nothing else keeps an empty state,
and its `update` passes each event on to its parent (`out: [e]`). An
event from inside it costs a second pass for now: the page draws again
for the component's `update` before the app's. The ids its view
writes are scoped to it (`<mount>-<id>`), so a label, popover or ARIA
reference in the app's own view cannot name an element there; kids
placed in its `slot()` keep their writer's ids. ReadyGo's gallery, with
its pieces in four such components and its switch outside them, flips
the switch in about a third of the time. `lsc/ui` has no lazy node,
as Elm's `Html.lazy`: a component does what one would.

lsc removed `lsc/base64`, since base64 is built in (`lsc doc bytes`).
`import lsc/base64`, and a dependency on a copy of it in a manifest or
a `--dep` flag, are errors that name each replacement: `base64.encode(b)` is `b.base64()`,
`base64.decode(s)` is `Bytes.fromBase64(s)`, the `Url` forms are
`b.base64Url()` and `Bytes.fromBase64Url(s)`, each `Lenient` form adds
`lenient: true`, and `base64.Base64Error` is `ParseError`. `lsc fix`
rewrites each call and drops the import and the dependency; then run
`lsc pkg lock` (docs/upgrading/2026-11.md, "Next release").

`lsc/utf8` decodes text that comes in pieces. A push gives the
characters that its bytes complete, and keeps the start of one that a
later push may finish; `finish()` reports one that none did:

```lsc
// run: lsc run --dev main.lsc
import lsc/utf8

fn main[log]() -> null | Utf8Error:
  euro = "€".bytes()
  mut d = utf8.decoder()
  head = now d.push(euro.slice(0, 2) ?: euro)!
  print(head.length())
  rest = now d.push(euro.slice(2, 3) ?: euro)!
  print(rest)
  more = now d.push(Bytes.fromHex("61e2") ?: euro)!
  print(more)
  cut = now d.finish()
  if cut is Utf8Error: print(cut.validUpTo)
  mut l = utf8.lossyDecoder()
  start = now l.push(Bytes.fromHex("68e2") ?: euro)
  print(start + now l.finish())
  null
```

```output
0
€
a
4
h�
```

`lsc/css`'s `quote` writes what the CSS Object Model's "serialize a
string" writes, and also escapes `"`, `'`, `&`, `<` and `>`, so no HTML
parser ends the element or the attribute early: each of them and each
control character becomes `\`, its hex code point and a space, which CSS
reads as the escape's end; `\` becomes `\\`, and NUL U+FFFD. It quotes
a value, as a `content:` string or a font family; a property name or a
selector needs more than quoting.

```lsc
import lsc/css

fn main[log]():
  name = "Bob's \"best\" </style>"
  log("h1::before { content: " + css.quote(name) + "; }")
  log(css.quote("line\nbreak"))
```

```output
h1::before { content: "Bob\27 s \22 best\22  \3c /style\3e "; }
"line\a break"
```

`lsc/path` never reads the disk: `isWithin` and `relative` do not
follow symbolic links, so compare what `fs.realPath` gives for both paths
before trusting `isWithin` with a file from outside. (`isWithin` was
`within` before the built-in `within` took that name.) A module with a local named
`path` imports it as `import lsc/path as paths`.

`lsc/url` parses and writes URLs as browsers do (the WHATWG URL
Standard), the same on native and on node. A `Url` holds each part
percent-encoded. `encodeComponent` escapes all but RFC 3986's unreserved
characters, and `encodeQuery` writes a space as `%20`; `encodeForm` and
`parseForm` are the `application/x-www-form-urlencoded` codec, with `+`
for a space. Query pairs keep their order and repeats:

```lsc
// run: lsc run --dev main.lsc
import lsc/url

fn main[log]() -> null | ParseError:
  page = url.parse("HTTPS://Bücher.example:443/docs/../a b?q=caf%C3%A9&q=2#top")!
  print(page.text())
  print(page.host ?: "")
  print(page.target())
  print(url.allValues(page.queryPairs(), "q"))
  print(page.resolve("../img/logo.png?v=1")!.text())
  print(page.withQuery([("q", "a&b c")]).text())
  print(url.encodeComponent("a b&c/d"))
  print(url.decodeComponent("caf%C3%A9")!)
  print(url.encodeForm([("name", "Ada L"), ("sum", "1+1")]))
  print(url.parseForm("a=1&b=x+y&a=%2B"))
  bad = url.parse("example.com/x")
  if bad is ParseError: print(bad.message)
  null
```

```output
https://xn--bcher-kva.example/a%20b?q=caf%C3%A9&q=2#top
xn--bcher-kva.example
/a%20b?q=caf%C3%A9&q=2
["café", "2"]
https://xn--bcher-kva.example/img/logo.png?v=1
https://xn--bcher-kva.example/a%20b?q=a%26b%20c#top
a%20b%26c%2Fd
café
name=Ada+L&sum=1%2B1
[("a", "1"), ("b", "x y"), ("a", "+")]
`example.com/x` has no scheme: write a whole URL, as in `https://example.com/`, or resolve it against one with `base.resolve(text)`
```

`lsc/bigint` holds integers of any size, in 32-bit limbs. Division
truncates toward zero, as `/` on an `int` does, and the remainder takes
the dividend's sign; `mod` gives a value in `0..m-1`. Each operation's
time depends on its values, so it is for public numbers, such as an RSA
signature check's: lsc/tls verifies RSA on it. An RSA-4096 check, a
`modPow` with the exponent 65537, takes about 0.8 ms natively and 72 ms
on node, where every limb product is a BigInt (docs/l8-tls.md, "Part
6a").

```lsc
// run: lsc run --dev main.lsc
import lsc/bigint

fn main[log]() -> null | ParseError | bigint.BigIntError:
  a = bigint.parse("123456789012345678901234567890")!
  print(a.mul(bigint.fromInt(-7)).text())
  print(bigint.fromInt(1).shiftLeft(100).hex())
  (q, r) = bigint.fromInt(-7).divmod(bigint.fromInt(2))!
  print(q.text() + " " + r.text())
  print(bigint.fromInt(-7).mod(bigint.fromInt(2))!.text())
  print(bigint.fromInt(4).modPow(bigint.fromInt(13), bigint.fromInt(497))!.text())
  print(bigint.fromBytes(Bytes.fromHex("0102") ?: Bytes.withCapacity(0)).toBytes(4)!.hex())
  bad = bigint.parse("12x")
  if bad is ParseError: print(bad.at.text() + ": " + bad.message)
  null
```

```output
-864197523086419752308641975230
10000000000000000000000000
-3 -1
1
445
00000102
2: invalid BigInt
```

`lsc/migrate` makes each step of an app's migrations once, as
lsc-89a37e35's `lsc migrate` made the compiler's rewrites of code once:
steps in the order they run, each with an id that never changes, and a
record of which have run. The record runs each step's `body`, such as
SQL, with its mark as one, through the handle it holds, so the package
needs no capability; the caller gives the time to record. The top of
lib/migrate/migrate.lsc has a SQLite record, with its
`lsc_migrations(id TEXT PRIMARY KEY, at TEXT)` table.

This example uses `Memory`, which runs no body: it only records marks,
as a test of a plan does. Its steps' SQL never runs, so a real app's
`Record` must run each body itself, as the SQLite record does. A second
run makes nothing, and a step that ran must keep its id and its place:

```lsc
import lsc/migrate

fn steps() -> List<migrate.Step>:
  [
    migrate.Step(id: "0001-notes", summary: "notes table", body: "CREATE TABLE notes(body TEXT)")
    migrate.Step(id: "0002-tags", summary: "tags on notes", body: "ALTER TABLE notes ADD COLUMN tags TEXT")
  ]

fn main[log]() -> null | migrate.MigrateError:
  mut record = migrate.Memory(marks: [])
  log(migrate.check(record, steps())!.text())
  log(migrate.run(mut record, steps(), "2026-11-05T10:00:00Z")!.text())
  log(migrate.run(mut record, steps(), "2026-11-05T11:00:00Z")!.text())
  log(record.marks.length())
  late = migrate.plan(steps(), ["0002-tags"])
  if late is migrate.PlanError: log(late.kind + ": " + late.message)
  null
```

```output
migrate: from the start, to 0002-tags: 2 of 2 steps (check: nothing ran)
  0001-notes               notes table
  0002-tags                tags on notes
migrate: from the start, to 0002-tags: 2 of 2 steps
  0001-notes               notes table
  0002-tags                tags on notes
migrate: from 0002-tags, to 0002-tags: 0 of 2 steps
2
out-of-order: the step `0001-notes` has not run, but `0002-tags` after it has: steps run in the order of the list, so move `0001-notes` after `0002-tags`
```

The built-in `ed25519` namespace needs no import, and only `ed25519.generate()` needs a capability:

| Call | Returns |
| --- | --- |
| `ed25519.key(seed)`, with a 32-byte seed | `Ed25519Key \| Ed25519Error` |
| `x <= ed25519.generate()`, which needs `random` | `Ed25519Key \| IoError`, from a random seed ("Crypto") |
| `key.publicKey()`, `ed25519.publicKey(seed)` | `Bytes` (32), and `Bytes \| Ed25519Error` |
| `key.sign(message)` | `Bytes` (64) |
| `ed25519.verify(publicKey, message, signature)` | `bool` |

### A package outside lib/

`import json` without `lsc/` names a directory beside the sources, or a
dependency. With neither, it fails: "`import json` names no module: add
the directory, or a dependency named `json`". For a name lsc does not
carry, in a file of the root package of a program with no `package.lsc`
and no `lsc/` folder in play (elsewhere lsc's own help stands), the help
names the fix where lsc finds one: a README.md in the root folder or a
folder above that gives `--dep name=<dir>` for a directory, or else a
directory `name/` at most 3 folders above, inside the folder holding
`.git`. It reads no further up than that folder, and at most 8 folders.
The help then gives the exact `Dep` line for the root folder's
`deps.lsc` and the exact flag; where the root folder is itself that
`name/`, or sits inside a program whose deps.lsc lists `name`, it says
to run the same command on that program, with its folder in place of the
file and the same flags; it gives that deps.lsc entry's `--dep` flag
only where the entry's folder exists. A `name/` that is a symbolic link
is named as a dependency by the folder it links to; one that links to
the root folder leaves lsc's own help. A package outside `lib/` comes in
one of three ways. The first two give the same dependencies and mix;
neither mixes with the third: `lsc` refuses `--dep`, and a `deps.lsc`,
for a directory that has a `package.lsc`.

1. A flag on each command: `lsc run main.lsc --dep mylib=../mylib`. The
   form is `--dep name=dir`, or one word, `--dep=name=dir`; on `lsc run`,
   the one-word form goes before the first source. Give one `--dep`
   for each package that the program or its dependencies import.
2. A `deps.lsc` in the program's root folder writes those flags down,
   so that no command, `lsc test` among them, needs one. The root folder
   holds the program's root sources: the named files, but for those its
   imports reach (Modules, item 6, in `lsc doc modules`). Each `path` is
   relative to that folder as the file system finds it, so through a
   symbolic link to the folder `..` is the parent of the link's target.
   A path row, `Dep(name:, path:)`, lists each name once and must name a
   directory; a `--dep` of the same name must name the same directory. A
   row takes no `grant`: each function names the capabilities it takes.
   A registry row, `Dep(name: "hostpick", pkg: "acme/hostpick",
   version: "0.1")`, takes a published package (item 4). The root
   folder's list is the only one read: it covers the
   imports of the dependencies' files too, and a dependency's own
   `deps.lsc`, or one in a folder above, does not count. It is data, not
   code: a named `deps.lsc`, as a shell glob over the folder names it, is
   left out of the sources, and one in any folder lsc reads that is no
   such list is an error. A `deps.lsc` beside a named source that is not
   in the root folder is an error too, since lsc would not read it: name
   one folder's sources. A folder holds a `deps.lsc` or a `package.lsc`,
   not both: lsc refuses it, naming both files; list the rows in
   package.lsc's `deps: [...]` (a registry row also needs its `registry:`),
   delete deps.lsc and deps.lock, and run `lsc pkg lock` (item 3).
   `lsc pkg publish` refuses path rows and a `registry:`, so a library to
   publish keeps its manifest in a folder of its own.
3. A manifest, `package.lsc`, beside the sources. Run `lsc pkg lock app/`
   once, then `lsc run app/`. Each dependency directory needs its own
   `package.lsc`. A package whose manifest names no dependency named
   `lsc` sees the packages built into `lsc` as `lsc/...`, unless its
   folder holds an `lsc/` folder of its own. Inside a package,
   `import lsc/<x>` names the one registry row whose `pkg` is `lsc/<x>`,
   whatever the row's name, at the version package.lock pins, so one
   source builds the same in place and as a package: the row wins over
   the built-in `lsc/<x>` and over a folder `lsc/<x>` of the package's
   own, and every `lsc/...` no row names stays the built-in one. Where
   the row and the built-in copy differ in public surface, or the row
   replaces a folder `lsc/<x>` of the package's own, `lsc check` says so
   in a warning, and goes on; a release's own rows are not warned about,
   and a release that ships its own `lsc/<x>/` files beside such a row
   builds with the row's, so those files are dead weight in it. The
   surfaces are compared as `lsc pkg diff` compares two releases, typed,
   so a re-spelling that changes no type is no difference and a change
   behind a private alias is one; the warning names the change's kind
   and its lines, and where a copy does not load it compares the `pub`
   items as written. A package that keeps a different `lsc/<x>` on
   purpose adds the entry the warning names to its `accept:`,
   `KnownSurface(pkg: "lsc/json", version: "0.2.0", carried:
   "sha256:<16 hex digits>")`: `version` is the row's release and
   `carried` a fingerprint of the built-in copy's typed surface, the one
   the warning compares, so the warning stays quiet until either
   changes and then names the entry to replace. `lsc check` also warns
   of each `KnownSurface` that quiets nothing: one whose `pkg` no row of
   the package takes, one beside the entry that quiets its row (a copy
   of it included), one whose row now has the built-in copy's surface,
   one beside the entry the warning names to replace, and one for a row
   compared with no built-in copy (lsc carries none, the package's own
   `lsc/` folder or a dependency named `lsc` takes its place, or the row
   reads no release).
   `lsc pkg lock` passes `KnownSurface` by; a deps.lsc's `Accept`
   refuses it. `lsc pkg publish` drops it from the published
   package.lsc, since a release's entries are never read and an older
   lsc would refuse a manifest that holds one; the source keeps it.
   Two rows of one `lsc/<x>` are an error naming both; an
   `import lsc/<x>` that neither a row nor the built-in packages name is
   an error naming the row to add. In a package whose `package.lsc` names
   it `<owner>/<name>`, `import <name>/<sub>` names its own folder `<sub>`
   where no dependency it sees (its own, or a deps.lsc program's) takes
   the name `<name>`, so one source tree builds both as that package and
   as a folder dependency named `<name>`.
4. A registry row in a `deps.lsc` takes a published package by its name
   and a minimum version, as a package.lsc's `pkg:` dependency does
   (docs/p2-registry.md), with `lsc/...` still implicit:
   1. The rows come from `https://pkg.lightscript.org`, whose log key
      `lsc` pins, unless the list names another with one
      `Registry(at: "https://...")`, or a directory relative to the
      folder, as `Registry(at: "../reg")`.
   2. `lsc pkg lock <dir>` resolves the rows by Minimal Version Selection,
      fetches each release into the cache (`$LSC_CACHE`, else
      `~/.cache/lsc/pkg`) and writes `<dir>/deps.lock`, package.lock's
      format under the line `# deps.lock: written by lsc pkg; do not
      edit`: each release's version, tree hash, declared capabilities and
      origin, and each version resolution read but did not select.
      Commit it; `lsc pkg lock --check <dir>` fails where it is not
      current. Path rows are not locked. A lock refuses a yanked release it
      would newly select (on a first lock too), and keeps one the old lock holds, with a warning,
      as package.lock does. Against the old deps.lock it also gates what
      package.lock gates: a signing key new to a package, a package new to
      the build that holds capabilities, capabilities no locked version
      declared, and a signed package that comes unsigned. Each is refused
      until the list holds an acceptance: one `Accept(accept: [...])` entry,
      beside the rows, whose items are package.lsc's `accept:` items,
      `NewKey(pkg: "owner/name", key: "SHA256:...")`,
      `NewPackage(pkg: "owner/name")`, `MoreCaps(pkg: "owner/name", caps:
      [net])` and `Unsigned(pkg: "owner/name")`. One the new lock already
      records is a warning to remove; one that names a change that did not
      happen is an error.
   3. `lsc pkg fetch <dir>` fills the cache from deps.lock, from the
      by-hash mirror where `LSC_PKG_MIRRORS` names one (item 5). A build reads
      no registry and no `vendor/`: it runs the selection again over the
      lock's releases in the cache, which must give the lock's versions,
      and checks each release's tree hash before it compiles its bytes. A
      release missing from the cache names `lsc pkg fetch <dir>`; a
      changed one is refused; a row deps.lock does not hold, or another
      version, names `lsc pkg lock <dir>`.
   4. Each release is a package of the program under its row's name, and
      sees every row's name, as a path row's folder does, and its own
      package.lsc's registry dependencies by their names. A release sees
      the packages the building `lsc` carries as `lsc/...` (so
      `lsc pkg publish` checks a package that imports `lsc/json` the same
      way), but for each `lsc/<x>` its package.lsc names a registry row
      for, which `import lsc/<x>` names at the version the lock pins
      (item 3).
5. A build that cannot reach the registry, such as Bazel on a CI host,
   gets each release from a by-hash mirror:
   1. Each selected release in deps.lock has a `tar sha256:<hex>` line
      under its `tree`: the sha256 of its deterministic tar, "pkg tar
      v1": POSIX ustar, one entry per file in byte order of the paths,
      mode 0644, uid and gid 0, empty user and group names, mtime 0, no
      pax or GNU header, and two zero blocks at the end; a path over 100
      bytes is split at the last `/` that leaves a name of at most 100
      bytes and a prefix of at most 155, and one with no such `/` is
      refused. A lock written before the
      line still reads; `lsc pkg lock` adds it, and `--check` names the
      lock as not current until then.
   2. `lsc pkg tar <tree-dir> -o <file>` writes one tree's tar and prints
      its sha256; `lsc pkg tar <dir> --out <folder>` writes each release
      deps.lock selects, from the cache, as `sha256-<tree hex>.tar`.
   3. `lsc pkg verify --tree <hex> <folder>` checks offline, reading no
      lock, cache or registry, that the folder's tree hash is `<hex>`, and
      fails naming both hashes.
   4. `lsc pkg mirror <dir> --to <folder | s3://bucket/prefix>` writes
      each selected release's tar as `sha256-<tree hex>.tar`, never
      replacing an object (one with other bytes is an error), reads it
      back and checks its sha256; for `s3://` it runs `aws s3 cp` with
      the environment's profile and writes no tags. `--check` only reads,
      also from an `http://`, `https://` or `file://` base URL, and lists
      each release missing. `lsc pkg mirror --release <owner/name>@<version>
      [--registry <reg>] --to <dest>` does the same for one published
      release and the releases it needs, with no lock of the caller's.
   5. `lsc pkg lock --bzl <dir>` also writes `<dir>/deps.lock.bzl`, and
      every later `lsc pkg lock` rewrites it while it is there:
      `LSC_REGISTRY_DEPS = {"<row>": {"tree": "<hex>", "sha256": "<tar
      hex>"}}`, one entry per registry row, which a Bazel repository rule
      loads; the rule holds the mirror's URL. `lsc pkg lock --check`
      fails where it differs from what deps.lock gives. Since its entries
      are the rows, a lock that writes or checks it refuses a release no
      row selects: one a row's release needs (add a row for it), or a
      version the selection read and did not select (lower the row that
      selects a later one, or remove deps.lock.bzl).
   6. `LSC_PKG_MIRRORS`, set on a host (never in a lock or a deps.lsc),
      lists the mirror's base URLs, comma-separated and tried in order,
      as `LSC_PKG_MIRRORS=https://mirror.example/pkg-mirror`; only
      `http://`, `https://` and `file://` bases are taken. The Bazel rule
      reads it, and so does `lsc pkg fetch <dir>`: while it is set, each
      release deps.lock lists that the cache lacks comes from the first
      base that serves `<base>/sha256-<tree hex>.tar` with the lock's
      `tar` sha256 and, unpacked, its `tree` hash, and no registry is
      read (only `lsc pkg lock` reads one). `lsc pkg lock --check <dir>`
      checks what it checks without the variable, from the mirror: it
      fills the cache from the mirror as the fetch does, and reads the
      registry's log from each base in turn at
      `<base>/registry/<registry>/log/` (`pkg.lightscript.org` for
      `https://pkg.lightscript.org`; a folder registry's folder name),
      over `http://` too, then from the registry itself, checked as from
      the registry: the
      checkpoint signed by the log key lsc pins, or this host pinned on an
      earlier `lsc pkg lock` (never a key a mirror offers), every entry
      against the checkpoint's root, and the pinned witnesses'
      cosignatures read beside that checkpoint, at `log/witness/<name>`
      under the same source. Each locked release must be in that
      log with the tree the lock names, and its origin is the log's; a
      downgrade, a yanked release, the update gates and `--bzl` are judged
      as `lsc pkg lock` judges them; and deps.lock must be the text
      `lsc pkg lock` would write. A deps.lock entry from a registry with no
      log fails while the variable is set, since nothing ties its tree to
      the registry. A source whose log can't be read, fails the check or
      lacks a locked release, as a mirror's older log may, is passed over
      for the next, and so is one whose checkpoint is older than the one
      this host saw; a checked log that shows a locked release blocked or
      with another tree fails at once, since a block is final, and so does
      a checkpoint signed under the pinned key, of the origin of the one
      this host saw and at least as large, that does not extend it, since
      the log forked; one of another origin is passed over. A
      mirror serves
      `log/checkpoint` uncached, since an older log that holds every
      locked release hides a block or yank written after it. A release already in the
      cache is not fetched, nor checked: a cache folder whose files changed
      is caught when a build reads it, which names `lsc pkg fetch <dir>`
      after the folder is deleted. Set but naming no base (empty, or only
      commas and spaces) is an error naming the variable, never a quiet
      fall back to the registry. A miss on every base fails, naming each URL
      tried and what it gave; a lock with no `tar` line fails, naming
      `lsc pkg lock`, and nothing is fetched unchecked. A version the
      selection read and did not select has no `tar` line either, so a
      lock that holds one (a row raised a package above what another
      release asks for) can't be fetched from the mirror until that row
      is lowered. `check`, `build`, `test` and `run` never fetch: a CI
      that uses registry rows runs `lsc pkg fetch <dir>` before them. Only
      a deps.lsc folder's fetch and `lsc pkg lock --check` read the
      variable; a package.lsc folder's still reads the registry
      (package.lock has no `tar` lines).

A `deps.lsc`, one with a registry row, then a `package.lsc`:

```text
// app/messages/view/tests/deps.lsc: the modules these tests import.
[
  Dep(name: "messages", path: "../..")
  Dep(name: "calendar", path: "../../../calendar")
]
```

```text
// app/deps.lsc: a folder, and a package from the registry, locked in app/deps.lock.
[
  Dep(name: "messages", path: "../messages")
  Dep(name: "hostpick", pkg: "acme/hostpick", version: "0.1")
]
```

```text
Package(
  name: "me/app"
  version: "0.1.0"
  capabilities: [log]
  deps: [Dep(name: "mylib", path: "../mylib")]
)
```

## JSON: the `lsc/json` package (`lsc doc json`)

```lsc
// run: lsc run --dev main.lsc
import lsc/json

fn main[log]() -> null | json.JsonError:
  doc = json.parse("{\"name\": \"ada\", \"age\": 36, \"nick\": null}")!
  root = doc.root()
  print(doc.getString(root, "name")!)
  print(doc.getStringOr(root, "nick", "none"))
  print(doc.getIntOr(root, "height", 0))
  nick = doc.optString(root, "nick")!
  print(nick ?: "no nick")
  age = doc.optInt(root, "age")!
  if age is int: print(age)
  wrong = doc.optString(root, "age")
  if wrong is json.JsonError: print(wrong.message)
  missing = doc.getInt(root, "height")
  if missing is json.JsonError: print(missing.message)
  null
```

```output
ada
none
0
no nick
36
expected string, found number
missing object key: height
```

1. A `Doc` is a parsed document, and a node is an `int`: `doc.root()`,
   then the nodes that `get`, `items` and the readers below give.
2. For each of `str`, `Int`, `Float` and `Bool`, three readers take an
   object node `i` and a `key`:
   1. `doc.getX(i, key)` gives `T | JsonError`. A missing key, a value of
      another kind, JSON `null`, and an `i` that is not an object are
      errors. Use it for a field that must be there.
   2. `doc.getXOr(i, key, fallback)` gives `T` and never fails. It gives
      `fallback` wherever `getX` gives an error, and for JSON `null`.
   3. `doc.optX(i, key)` gives `T | null | JsonError`: `null` for a
      missing key or JSON `null`, and an error for a value of another
      kind, or an `i` that is not an object. `doc.optX(i, key)! ?: fallback`
      gives a default and still refuses a value of the wrong kind.
3. `?:` replaces only `null`, so `doc.getString(i, key) ?: ""` keeps the
   error, and the checker names `getStringOr` and `optString`.
4. `Int` reads take an integer token in the `int` range: `3`, not `3.0`
   or `1e3`. `Float` reads take any number.
5. `parse` keeps a repeated key, and readers find the last one;
   `parseStrict` refuses it. A key matches after unescaping: `"\u0061"`
   is the key `a`. A lookup compares raw bytes, and decodes no key that
   is written without escapes.

```lsc-error
// error: expected `str`, found `str | lsc/json.JsonError`
// fix: doc.getStringOr(doc.root(), "name", "")
import lsc/json

fn main[log]() -> null | json.JsonError:
  doc = json.parse("{}")!
  name: str = doc.getString(doc.root(), "name") ?: ""
  log(name)
  null
```

| Call | Returns |
| --- | --- |
| `json.parse(text)`, `json.parseBytes(b)` | `Doc \| JsonError`; `JsonError` has `at` (a byte offset), `path` (as in `$.items[3].name`) and `message`; a literal names each, as `json.JsonError(at: 0, message: m, path: "")` |
| `json.parseStrict(text)`, `json.parseBytesStrict(b)` | `Doc \| JsonError`; a repeated key in one object is an error |
| `doc.root()` | `int`, the top value |
| `doc.kind(i)` | `"null"`, `"bool"`, `"number"`, `"string"`, `"list"`, `"object"`, or `"invalid"` for no node |
| `doc.string(i)`, `doc.int(i)`, `doc.float(i)`, `doc.bool(i)` | `T \| JsonError` |
| `doc.isNull(i)` | `bool` |
| `doc.len(i)`, `doc.items(i)`, `doc.keys(i)` | `int`, `List<int>`, `List<str>`; `0` or `[]` for a value that is not a list or an object |
| `doc.members(i)` | `List<(str, int)>`: each member's decoded key and its value's node, in order, repeats included, in one pass; `[]` for a value that is not an object |
| `doc.memberIndex(i)` | `Map<str, int>`: each decoded key to the node of its last member, as `get` finds it; built in one pass when called, so each lookup after it is one map lookup; empty for a value that is not an object |
| `doc.get(i, key)` | `int \| null`: the value's node, the last member of that key; `null` for a missing key, or an `i` that is not an object. It scans the object's members, as `getString` and the rest do, so a loop of them over every key of a wide object is quadratic: use `members` or `memberIndex` there |
| `doc.getString(i, key)`, `getInt`, `getFloat`, `getBool` | `T \| JsonError` |
| `doc.getStringOr(i, key, fallback)`, `getIntOr`, `getFloatOr`, `getBoolOr` | `T` |
| `doc.optString(i, key)`, `optInt`, `optFloat`, `optBool` | `T \| null \| JsonError` |
| `doc.text(i)` | `str`, the node's exact source text |
| `doc.at(i)` | `int`, the byte offset where the node starts, as a `JsonError`'s `at` counts; `0` for no node |
| `mut w = json.jsonWriter()`; `now w.objectStart()`, `listStart`, `end`, `key(k)`, `string`, `int`, `float`, `bool`, `nullValue`, `raw(text)` | then `w.text()` → `str \| JsonError`; a helper takes one as `mut w: json.JsonWriter` |
| `json.quote(s)`, `json.number(f)` | `str`, and `str \| JsonError` |
| `json.serdeNumber(f)` | `str \| JsonError`: `f` as serde_json writes an `f64` (`2.0`, `1e16`, `1e-7`), for a reader that compares bytes with a Rust program's (a hand-written writer); a typed encode keeps `number`'s text; an error where `number` gives one |
| `json.jcs(doc, i)`, `json.jcsString(s)` | canonical JSON (RFC 8785, integers only): `str \| JsonError`, and `str` |
| `json.decode<T>(text)` | `T \| DecodeError`: the value of type `T` that `text` holds; the error holds every problem |
| `json.decodeDoc<T>(doc, i)` | `T \| DecodeError`: the value of type `T` that node `i` of the `Doc` holds, by the decoder `json.decode<T>(text)` runs after it parses: `decode(text)` is `json.parse(text)` then `decodeDoc<T>(doc, 0)`, so the two give the same value and problems (paths and offsets are the `Doc`'s, from its root); `@wire(max_bytes:)` and `max_depth:` limit a text, so only `decode` applies them; `json.decodeDoc<T>(doc, i, warnings: mut dropped)` collects the `@wire(items: lenient)` warnings as `decode<T>`'s `warnings:` does |
| `json.encodeRaw<T>(value)` | `json.Raw` for a `T` whose encode can't fail (no float, no `Raw`, no `@check`, nests at most 512 deep and does not hold itself), else `json.Raw \| JsonError`: `json.encode<T>(value)`'s text as a `Raw`. For the first, the encoder's proof goes with it (the text is one value whose objects repeat no key, nesting at most the type's static bound), so a `Raw` field that holds it is written with no scan; for the second, a `T` that does not hold itself and nests at most 512 deep proves its text too, with no scan of it (its depth the larger of the type's bound and its deepest `Raw` member's, so a proved `Raw` member's proof carries through), and any other `T` gets `json.Raw.of` of the text |
| `e.problemsJson()`, `e.status()` | the problems of a `DecodeError` as a JSON array, for an RFC 9457 document's `problems` member; and its HTTP status, 400 when the text is not JSON, else 422 |
| `json.encode<T>(value)` | compact JSON: `str` when `T` holds no float, no `json.Raw` and no `@check`, nests at most 512 deep and does not hold itself (it can't fail); else `str \| JsonError`, an error for a float that is not finite, a refused `Raw` or `@check`, or nesting past 512 |
| `json.encode<T>(value, spaced: true)` | the same JSON with a space after each `,` and `:` outside a string, as hand-written JSON and Python's `json.dumps` write them; nothing else changes (no indentation, strings as they were; a `json.Raw` member's separators get one space too, none added where its bytes already have whitespace); `spaced: false` is the compact form; a `json.Codec<T>`'s `encodeSpaced(value)` gives the same |
| `json.encode<T>(value, indent: n)` | the same JSON laid out as Python's `json.dumps(value, indent=n)` lays it out: a newline and `n` more spaces after each `{` or `[`, `,` at a line's end, `: ` between a key and its value, empty `{}` and `[]` on one line; strings as they were, and a `json.Raw` member's own whitespace replaced by the same layout; `indent: 0` puts each value on its own line, unindented; not with `spaced:` (a compile error); a `json.Codec<T>`'s `encodeIndented(value, n)` gives the same |

### Typed decode and encode

```lsc
// run: lsc run --dev main.lsc
import lsc/json

struct Item:
  name: str
  qty: int in 0..100
  note: str | null

struct Cart:
  items: List<Item>
  tags: Map<str, bool>

@wire(unknown: reject)
struct Strict:
  name: str

fn main[log]() -> null | json.JsonError | json.DecodeError:
  text = "{\"items\": [{\"name\": \"pen\", \"qty\": 2, \"sku\": 7}], \"tags\": {\"gift\": true}}"
  cart = json.decode<Cart>(text)!
  print(cart.items.length())
  print(json.encode<Cart>(cart))
  bad = json.decode<Cart>("{\"items\": [{\"name\": 7, \"qty\": 200}], \"tags\": {}}")
  if bad is json.DecodeError:
    print(bad.message)
    for p in bad.problems: print(p.path + " " + p.code)
    print(bad.problemsJson())
  strict = json.decode<Strict>("{\"name\": \"a\", \"sku\": 7}")
  if strict is json.DecodeError: print(strict.message)
  null
```

```output
1
{"items":[{"name":"pen","qty":2,"note":null}],"tags":{"gift":true}}
$.items[0].name: expected a string, found a number (and 1 more problem)
/items/0/name wrong_type
/items/0/qty out_of_range
[{"path":"/items/0/name","code":"wrong_type","expected":"a string","got":"number"},{"path":"/items/0/qty","code":"out_of_range","expected":"an int in 0..100","got":"number"}]
$.sku: unknown field "sku": `Strict` has `name`
```

1. lsc writes the decoder and encoder of `T` when it links the program.
   `T` is a struct (generic and recursive ones too), `List<T>`,
   `Map<str, T>` (a key may be `str in a..b`), `T | null`, a union
   of structs (item 8), an integer type or range, `float64`, `float32`,
   `bool`, `str`, `Bytes`, `Secret<T>` (item 10), a `Port`, or an alias of one.
2. A struct is a JSON object with one member per field, in the struct's
   order. Decoding ignores a member that names no field, unless the
   struct says `@wire(unknown: reject)`, which makes each one a problem
   (that struct's members only, not those of the structs it holds). A
   missing field is a problem, except that a `T | null` field may be
   absent: it is `null`. A field with a default (`port: int = 80`) may be
   absent too, and takes its default; `encode` writes every field.
3. An integer is an integer token in its type's range: `3`, not `3.0` or
   `3e0`, and a value past the range, such as `128` for an `int8`, is an
   error. A `float64` takes any number in its finite range (`1e400` is an
   error), and a `float32` one that is finite as a `float32`; a number too
   small for the type rounds to 0.
4. `Bytes` are a base64 string (RFC 4648, with `=` padding), written
   and read by the builtins `b.base64()` and `Bytes.fromBase64(s)`, so a
   vendored `lib/json` needs no other package beside it. A `Port` is its
   number alone, an integer in 0..65535: `{"port": 8080}`.
5. `decode` goes on past a problem and gives every one, in a
   `json.DecodeError`: `object` (the type the call reads, as the program
   writes it, as `Config` or `List<Item>`), `message` (the first
   problem's, and how many more),
   `at` (its byte offset), `problems` (the first 100) and `more` (how many
   past those). Each `json.Problem` has `path` (a JSON Pointer, RFC 6901,
   as `/items/0/qty`), `at`, `code`, `expected`, `got` (the JSON kind,
   as `number`, never the value) and `message`, which starts with the
   JSONPath, as `$.items[0].qty: ...`, and names no value either. The codes are `invalid_json` (the text is not
   JSON; nothing more is read), `duplicate_key` (`decode` reads as
   `json.parseStrict` does for a strict struct, a map and a raw value, and a
   tolerant struct for a field it names: item 13), `wrong_type`, `out_of_range`,
   `invalid_format` (bad base64), `missing_field` and `unknown_field`,
   and a model's (item 11): `written_default` (`@wire(omit:)`),
   `partial_group` (`@wire(group:)`), `too_large` and `too_deep`
   (`@wire(max_bytes:)` and `max_depth:`) and `check_failed` (`@check`).
6. A union with a member that is not a struct (other than `T | null`), a
   tuple, an interface, a type parameter, a handle (a `Stream`, its
   `Reader`, a `Task`), a `Set<T>` (use `List<T>` for now) and a `Map`
   whose keys are not Strings have no JSON form: the call is a compile
   error that says what to use instead.
7. A field's JSON key is its own name, or the one it gives with
   `@wire("displayName")`. A struct that says `@wire(case: camel)` names
   each field's member in camelCase (`order_id` as `orderId`), unless the
   field gives its own. Decoding reads only the JSON name, and two fields
   with one JSON name are a compile error. `@wire(unknown: keep)` is an
   error that says it is not built yet.
8. A union of structs is an object whose tag member names its struct.
   The tag member is `type`, or the union's `@wire(tag: "kind")`; its
   value is the struct's name in snake_case (`BankAccount` is
   `bank_account`), or the struct's `@wire("visa")`. Encoding writes the
   tag first, then the struct's members. Decoding reads the tag, then the
   struct it names; a missing tag is `missing_field`, one that is not a
   string `wrong_type`, and one that names no member `out_of_range`, each
   at the tag with `expected` listing the values. A struct's
   `@wire(unknown: reject)` does not count the tag. A union that gives no
   tag, as `type MaybePayment = Payment | null`, takes the tag of the
   unions it holds. Two members with one tag value, a tag that a member's
   field also has as its JSON name, and two tags in one union are compile
   errors.

```lsc
// run: lsc run --dev main.lsc
import lsc/json

@wire("visa")
struct Card:
  number: str

struct BankAccount:
  iban: str

@wire(tag: "kind")
type Payment = Card | BankAccount

fn main[log]() -> null | json.JsonError | json.DecodeError:
  bank = json.decode<Payment>("{\"iban\": \"DE89\", \"kind\": \"bank_account\"}")!
  payments: List<Payment> = [Card(number: "4242"), bank]
  print(json.encode<List<Payment>>(payments))
  bad = json.decode<List<Payment>>("[{\"number\": \"1\"}, {\"kind\": \"cash\"}]")
  if bad is json.DecodeError:
    for p in bad.problems: print(p.path + " " + p.code + ": " + p.expected)
  null
```

```output
[{"kind":"visa","number":"4242"},{"kind":"bank_account","iban":"DE89"}]
/0/kind missing_field: one of `visa`, `bank_account`
/1/kind out_of_range: one of `visa`, `bank_account`
```

9. `lsc schema app/ -o app/schemas.lsc` writes the JSON Schema
   (2020-12) of each type the program passes to `json.decode<T>` or
   `json.encode<T>`, as functions such as `pub fn noteSchema() ->
   str`, for lib/web's operations. A struct's schema is `required` in
   each field that is not `T | null` and has no default, and says
   `additionalProperties: false` only under `@wire(unknown: reject)`; an
   integer has its type's bounds or its range. A tagged union (item 8)
   is a `$defs` entry that is `oneOf` its members, each an object with
   the tag field first as a `const`; a `Secret<T>` (item 10) is `T`'s
   schema, and a field that holds one where `encode` leaves it out says
   `writeOnly`. docs/l1-json.md, "JSON Schema", has the rules.
10. A `Secret<T>` (`lsc doc secrets`) decodes as a `T`, wrapped, and a
    problem in it is told at the secret, by the JSON kind, with no
    length, key, index or offset inside it. `encode` leaves out each
    field that holds a secret, unless the struct says
    `@wire(secrets: send)`, as a tagged union's member does too;
    `json.encode` of a type that holds one outside any struct is a
    compile error, so encode `s.reveal()`.
11. A model's rules, each a label a
    struct opts into, so a struct with none reads and writes as above:
    1. `@wire(absent: reject)` on a struct makes every member required
       on read, `T | null` and defaulted fields included, except a field
       with `omit:`. A missing one is `missing_field`.
    2. `@wire(omit: default)` on a field with a default, or `@wire(omit:
       null)` on a `T | null` field, leaves the member out when the value
       is its default or null, and decoding takes the default when it is
       absent. A member written out at that value is `written_default`,
       so each value has one byte form. The default is a literal int,
       string or bool, `null`, `[]`, an empty `Map<K, V>()` or a
       constant whose value is one of these; any other is a compile
       error.
    3. `@wire(group: "<name>")` on fields that have `omit:` leaves them
       out together, only when each is at its omit value, else writes
       them all. A group partly there is `partial_group` at each missing
       member, and one written whole at its omit values is
       `written_default`.
    4. `@wire(max_bytes: N, max_depth: D)` on the type a
       `json.decode<T>` call reads, a struct or a tagged union (beside
       its `tag:`), refuse a text over `N` bytes (`too_large`, at `""`)
       or nesting deeper than `D` (1 to 512; `too_deep`, where it opens)
       before it is parsed. A cap on a type the program decodes only
       inside another, a tagged union's member included, is a compile
       error at the cap; `encode` does not read caps.
    5. `@check(fn, "what it accepts")` on a field runs `fn`, a function
       of the struct's module that takes the field's type, gives `bool`
       and takes no capability; `@check(fn)` on a struct runs `fn` on the
       struct, which gives `null` or a `json.Refusal(path:, expected:)`,
       its `path` a JSON Pointer inside the struct. `decode` runs the
       field checks, then the struct's, on the value it built, each
       refusal a `check_failed` problem with that `expected` text;
       `encode` runs them before it writes, and the first refusal is a
       `JsonError` whose message starts `check_failed: `. A missing
       function, another signature or a capability is a compile error at
       the `@check`. A struct check builds its refusal when it runs, so
       neither member may carry a value it computed: `expected:` is a
       string literal or a constant whose value is one (any other, an
       `f'...'` included, is a compile error, `now r.expected = x` too),
       and the path is told only as far as it names a declared field: its
       first step where it names one of the struct's fields, present in
       the text or not, then, on decode, each later step the text holds,
       the problem placed at the deepest place reached; on encode only
       the first step. A first step that names no field is told at the
       struct, and so is a path without its leading `/`, as the check's
       bug, with a note that quotes nothing of it.
    6. `@sync` is designed and not built: an error says so.
    7. `@wire(nested: lenient)` on a field whose type is a struct, or a
       list, map or `T | null` of one, reads that value, and every struct
       it holds, without the refusals of items 1 to 3: an absent member
       with an initializer or `T | null` takes it, a member at its omit
       value is accepted, and a group partly there fills its absent
       members with their defaults. A member with neither is still
       `missing_field`; `unknown:`, checks and encode are unchanged. So
       one struct is read strictly where it is stored alone and
       leniently where people write it inside another. A label whose
       field holds no struct with `absent: reject`, `omit:` or `group:`
       is a compile error.
    8. `@wire(shape: array)` on a struct writes and reads it as a JSON
       array, one item per field in the order declared, as
       `[1732400000000,"error",3]` for `at_ms`, `kind` and `value`.
       Reading applies the object rules to positions: a trailing position
       the list lacks takes the field's initializer or `null`, else is
       `missing_field` at its index (`absent: reject` makes each one
       required); items past the last field are ignored, or under
       `unknown: reject` the first is `unknown_field`. A problem's path
       names the index and its message the field, as ``$.marks[3][2]
       (`value`): expected an int``. Encode writes every position, so
       `omit:`, `group:`, a field's `@wire("name")` and `case:` are
       compile errors, and so is a field that holds a secret unless the
       struct says `secrets: send`. It can't be a member of a tagged
       union. Declaration order is the format, so `lsc test` fails a
       program it compiles that decodes or encodes such a struct and that
       the `wire.lock` of its package (beside its package.lsc, or beside
       the program) does not record; `lsc schema --fingerprint
       --write <source>` writes the lock, which records each member's
       position, so a reorder then fails `lsc test`.
    9. `@wire(items: lenient)` on a `List` or `Map` field (or one
       `| null`) drops each item, or entry, that has any problem and keeps
       the rest. Each dropped one is an `item_dropped` warning, never an
       error: `json.decode<State>(text, warnings: mut dropped)`, with
       `mut dropped: List<json.Problem> = []`, adds every warning to the
       list, a failed decode's too, and without the argument they are not
       kept. A `DecodeError` holds errors only. The label is shallow: an
       item's own lists follow their own labels.
    10. `@wire(read: lenient)` on a struct reads it, and every struct it
        holds, as item 7's `nested: lenient` reads a held value, wherever
        it is read, the root of a `json.decode<T>` call included; encode
        is unchanged, so the struct is strict to write and lenient to
        read. A struct with nothing to relax is a compile error.
    11. `@wire(bad: absent)` on a field with an initializer or
        `T | null` reads a member whose own value is of another JSON type
        (`wrong_type`: another kind, or a fraction where the field is an
        integer) as absent, taking the initializer or `null`, and adds a
        `member_ignored` warning to `decode`'s `warnings:` list. Any
        other problem still refuses, a failed `@check` included. It
        can't go on a field in a `group:`, or without `omit:` in a struct
        that says `absent: reject`. `@wire(bad: null)`, its narrow form,
        on a field with an initializer that is not `T | null`, reads only
        a member written as `null` as absent, with the same warning; a
        value of any other JSON kind still refuses.
    12. A `json.Raw` field holds one JSON value's exact bytes: decode
        keeps them as the text has them, encode writes them unchanged
        after checking they are one value, repeat no key and fit in the depth left. `json.Raw.of(text)`
        makes one, trimmed, and refuses a text that is not one value or
        repeats a key; `.text()` gives the bytes. `omit: null` works on
        `json.Raw | null`; `omit: default` is a compile error.
    13. `json.fields<T>()` gives struct `T`'s members as `json.Field`s in
        the order declared: `name` (JSON name, or position in a `shape:
        array` struct), `field`, `omit`, `group`, `required` (the strict
        read refuses it absent) and `secret`.
    14. A struct with a `fn new` is decoded through it, and `new`
        overrides how a member is read (design rule 1): `json.decode`
        reads each member as `new`'s parameter takes it. A parameter of
        the field's own type is read as before. A `T | null` parameter,
        for a field of type `T`, gets null where the member is absent or
        `null`, so `new` can compute a default from another field: with
        `fn new(queued_at: int, retry_until: int | null = null)`,
        `retry_until ?: queued_at.add(life, saturate)` gives an old record
        that lacks it a deadline, and a written `0` stays `0`. A
        `json.Raw | null` parameter gets the member's own bytes, `null`
        too, and null only where it is absent, so `new` tells a bad value
        from an absent one (a `login` that is present but not a non-empty
        string becomes a sentinel, never ""). For a field that is itself
        `json.Raw`, a `json.Raw | null` parameter is the `T | null` form:
        a member written `null` gives null. Such a field needs an
        initializer, and a member at its `omit:` value is passed to `new`
        as read. Any other parameter type is a compile error at the
        `json.decode` call that builds the struct. Encode writes
        the fields, unchanged. Test: tests/json_typed/model_new_reads.lsc,
        native and node.

```lsc
// run: lsc run --dev main.lsc
import lsc/json

fn isHex(s: str) -> bool:
  if s == "": return false
  for c in s.bytes():
    if not ((c >= 48 and c <= 57) or (c >= 97 and c <= 102)): return false
  true

fn checkSpan(s: Span) -> null | json.Refusal:
  if s.end_ms < s.start_ms:
    return json.Refusal(path: "/end_ms", expected: "an end at or after the start")
  null

@wire(absent: reject, unknown: reject, max_bytes: 4096, max_depth: 8)
@check(checkSpan)
struct Span:
  @check(isHex, "lowercase hex")
  id: str
  start_ms: int
  end_ms: int
  parent: str | null
  @wire(omit: default)
  tags: List<str> = []
  @wire(omit: default, group: "sample")
  sampled: bool = false
  @wire(omit: null, group: "sample")
  rate: int | null = null

fn main[log]() -> null | json.JsonError | json.DecodeError:
  text = "{\"id\":\"ab\",\"start_ms\":1,\"end_ms\":2,\"parent\":null}"
  span = json.decode<Span>(text)!
  print(json.encode<Span>(span)! == text)
  print(json.encode<Span>(Span(...span, sampled: true))!)
  bad = json.decode<Span>("{\"id\":\"ab\",\"start_ms\":1,\"end_ms\":2,\"tags\":[],\"sampled\":true}")
  if bad is json.DecodeError:
    for p in bad.problems: print(p.path + " " + p.code + ": " + p.expected)
  refused = json.decode<Span>("{\"id\":\"AB\",\"start_ms\":3,\"end_ms\":2,\"parent\":null}")
  if refused is json.DecodeError:
    for p in refused.problems: print(p.path + " " + p.code + ": " + p.expected)
  written = json.encode<Span>(Span(...span, id: "X"))
  if written is json.JsonError: print(written.message)
  null
```

```output
true
{"id":"ab","start_ms":1,"end_ms":2,"parent":null,"sampled":true,"rate":null}
/parent missing_field: a string or null
/rate partial_group: every member of group `sample` or none
/tags written_default: the member left out at this value
/id check_failed: lowercase hex
/end_ms check_failed: an end at or after the start
check_failed: $.id: expected lowercase hex
```

12. Generic code reads and writes its `T` through a `json.Codec<T>`. `json.codec<Config>()`, written
    where the type is concrete, gives one, whose `decode(text)` and
    `encode(value)` give exactly what `json.decode<Config>(text)` and
    `json.encode<Config>(value)` give, checks and all, a model's rules
    (item 11) and its caps included. One way for each
    case:
    1. Where the type is concrete, call `json.decode<Config>(text)` and
       `json.encode<Config>(value)`.
    2. Write `json.codec<Config>()` only to hand a codec to generic code,
       at the call that hands it over. A codec called at once, as
       `json.codec<Config>().decode(text)`, is a warning, and `lsc fix`
       rewrites it to `json.decode<Config>(text)` (rule `codec-direct`).
    3. Inside generic code, call the codec it was handed:
       `codec.decode(text)`, or `codec.decodeDoc(doc, i)` for a `Doc` it
       parsed (`json.decodeDoc<Config>(doc, i)`'s generic form). `json.decode<T>`, `json.encode<T>` and
       `json.codec<T>()` with `T` a type parameter are compile errors
       that say to take a `json.Codec<T>` parameter.
    4. Don't build JSON by hand. `lsc check`,
       `lsc run`, `lsc build` and `lsc test` stop, in any file that is no test or fixture, on a `+` chain
       with a JSON key literal in it (`"{\"id\":" + json.quote(id) + "}"`, or
       a key built with `+`) and on a template with a key and an
       interpolation (`f'"id":${id}'`): write a `@wire` struct and
       `json.encode<T>`. A library may mark its hand-written helpers with
       `@prefer("<what to use instead>", rule: "hand-json")` on a function;
       the message names the replacement of the `@prefer` function the
       expression calls, else `json.encode<T> (a @wire struct)`. Left alone: a file under a directory named `tests`, `test`,
       `testdata`, `testkit`, `fixtures`, `e2e`, `bench` or `benches`, or
       named `test_*.lsc`, `test-*.lsc`, `*_test.lsc` or `*.test.lsc`; a
       literal given to `startsWith`, `endsWith`, `contains`, `indexOf`,
       `stripPrefix`, `stripSuffix` or `json.decode<T>`; a constant JSON
       literal; a `json.quote` with no key literal in its chain; and a file
       in no checkout (no `lsc-baselines.txt` or `.git` in a folder
       above it), or under a `target` or `node_modules` folder below the
       checkout's root (build output and copies, such as a test's program
       under target/tmp). A deliberate hand writer takes
       `// allow: hand-json: <reason>` on the line above the expression's
       first line, at the expression's indentation; the reason is all the
       text after the colon. A bare allow, an empty reason, `hand-json` in a
       column-1 `// allow:` list and an allow with no hand-built JSON on
       the line below are errors. Existing sites are counted in the repo's
       `lsc-baselines.txt` (a `hand-json <path> <count>` line per file, sorted,
       the path from the file's folder, found by walking up to the first
       folder that holds it, or `.git`; `--baselines <path>` names it instead,
       for the modules under its folder, with no walk): a file with more sites than its line errors at each
       site, one with fewer errors once ("stale baseline"), so a sweep
       lowers its count in the same change. Either is an error only for the
       program's own files (its root module's folders, or for a page build
       each named library's): for a file the
       program imports, it is a warning, so one file off its line fails its
       own folder's check and tests, not every program that imports it.
       `lsc fix --write-baseline hand-json`
       writes the lines, only ever lowering them (`--initial` adds the first
       lines); `--check`
       fails on a line for a missing file, a test or fixture, or a count
       above the tree's, and on a file with more sites than its line (or
       sites and no line); `--sites` lists each site. `--baselines <path>` and
       `--site-counts <out>` (each file's count written instead of judging)
       are flags of `lsc check`, `run` and `build`; `lsc test` takes
       `--baselines` and refuses `--site-counts`, since each test program
       would overwrite the file. A module's sites are kept with its text's
       digest in `lsc/hand-json/` of the cache home;
       `LSC_HAND_JSON_FACTS=off`, or `LSC_BUILD_CACHE`, `LSC_RUN_CACHE` or
       `LSC_CHECK_CACHE` set to `off`, keeps none. `LSC_HAND_JSON=off` turns the
       check off for a run.
       The same file counts `flag-catch` lines: a `catch` after one of
       lsc/flags' getters, an error of `lsc check`, `build`, `run` and `test`
       unless `LSC_FLAG_CATCH=off` (docs/l8-flags.md); since only the type-check
       finds its sites, `lsc fix --write-baseline flag-catch` counts them
       with its own checks, or writes from `--site-counts` output with
       `--counts <out>...`.

    A codec reads exactly its `T`: for a `List<T>`, hand over a
    `json.codec<List<Config>>()` too. It encodes as well as decodes, so
    a type `json.encode` refuses, such as one that holds a `Secret`
    outside a struct that sends it, has no codec either.

```lsc
import lsc/json

struct Config:
  name: str
  port: int in 1..65535

fn load<T>(codec: json.Codec<T>, text: str) -> T | json.DecodeError:
  codec.decode(text)

fn save<T>(codec: json.Codec<T>, value: T) -> str | json.JsonError:
  codec.encode(value)

fn main[log]() -> null | json.DecodeError | json.JsonError:
  configs = json.codec<Config>()
  config = load(configs, "{\"name\": \"web\", \"port\": 8080}")!
  log(save(configs, config)!)
  bad = load(configs, "{\"name\": \"web\", \"port\": 0}")
  if bad is json.DecodeError: log(bad.message)
  null
```

```output
{"name":"web","port":8080}
$.port: expected an int in 1..65535, found a number out of range
```

```lsc-error
// error: `json.decode<...>` needs a type it can see the fields of, and `T` is a type parameter here
// fix: fn load<T>(codec: json.Codec<T>, text: str) -> T | json.DecodeError: codec.decode(text)
import lsc/json

fn load<T>(text: str) -> T | json.DecodeError:
  json.decode<T>(text)

fn main[log]():
  log("x")
```

```lsc-error
// error: `json.decode` needs the type to read: write `json.decode<T>(text)`, as in `json.decode<Config>(text)`
// fix: json.decode<Config>(text)
import lsc/json

struct Config:
  port: int

fn main[log]():
  config = json.decode("{\"port\": 80}")
  log("read")
```

13. A repeated key in an object is refused by what reads the object. A
    struct that says `@wire(unknown: reject)` or `@wire(absent: reject)`
    (strict) refuses every repeated key of its object, named by a field
    or not (a lenient read of an `absent: reject` struct is tolerant); any other struct (tolerant) refuses a repeat of a key one of
    its fields names, at the second member, and reads no more of that
    object, and ignores a repeat of a key no field names, as any unknown
    key is ignored; a `Map`, and the objects in a `json.Raw`, refuse
    every repeat. An object nothing reads is not looked at.
    `json.parseStrict` refuses every repeat in the whole text.
    A struct that says `@wire(repeats: reject)` without `unknown: reject`
    also refuses a repeat of a key no field names, and any repeat inside
    the value of such a member, nested objects and lists included, a key
    written with an escape counting as the same key: what
    `json.parseStrict` refuses in that object. It scans only once a
    member that names no field appears, so a text without one costs
    nothing more. It is not
    the default because serde, and most readers that ignore unknown
    members, ignore their repeats too.

docs/l1-json.md has the details.

## Flags: the `lsc/flags` package (`lsc doc flags`)

```lsc
// run: lsc run --dev main.lsc
import lsc/flags

fn cli() -> flags.Command:
  run = (
    flags.command("run", "Run a prompt.")
    .flag(flags.intFlag("max-steps", 10, "the most steps").min(1))
    .flag(flags.listFlag("tag", "a label; may repeat").short("t"))
    .arg(flags.restArgs("prompt", "the prompt"))
  )
  program = (
    flags.command("agent", "An agent runtime.")
    .flag(flags.boolFlag("verbose", false, "say more").short("v"))
    .flag(flags.stringFlag("root", ".agent", "the state folder").valueName("dir"))
    .subcommand(run)
  )
  program

fn show(arguments: List<str>) -> null | flags.FlagError:
  read = flags.parse(cli(), arguments)
  if read is flags.Help:
    print(read.text)
    return null
  if read is flags.FlagError:
    print(read.kind + ": " + read.message)
    return null
  print(f'[${read.command}] verbose=${read.getBool("verbose")!} root=${read.getString("root")!}')
  if read.command == "run":
    print(read.getInt("max-steps")!)
    print(read.getList("tag")!)
    print(read.getList("prompt")!.join(" "))
  null

fn main[log]() -> null | flags.FlagError:
  show(["-v", "run", "-t", "a", "--tag=b", "fix", "the", "bug"])!
  show(["--root", "/tmp/c"])!
  show(["run", "--max-step=3"])!
  show(["run", "--max-steps", "0"])!
  show(["rnu"])!
  show(["run", "--help"])!
  null
```

```output
[run] verbose=true root=.agent
10
["a", "b"]
fix the bug
[] verbose=false root=/tmp/c
unknownFlag: unknown flag `--max-step`: did you mean `--max-steps`?
invalidValue: `--max-steps` must be at least 1, not 0: write `--max-steps=1` or more
unknownCommand: unknown command `rnu`: did you mean `agent run`?
Run a prompt.

usage: agent run [<flag>...] [<prompt>...]

arguments:
  <prompt>...  the prompt

flags:
  -h, --help           show this help
      --max-steps <n>  the most steps (default: 10; at least 1)
  -t, --tag <text>     a label; may repeat (repeatable)
  -v, --verbose        say more
      --root <dir>     the state folder (default: .agent)
```

A program passes `args.list()`: `read = flags.parse(cli(), args.list())`
in `fn main[args, log]() -> int in 0..255 | flags.FlagError`, then
`log(read.text)` and `return 0` for `Help`, and
`log.error(read.message)` and `return 2` for a `FlagError`. The package
needs no capability and runs the same on node.

1. Declare the command line as values, each method giving a copy:
   `flags.command(name, summary)`, then `.flag(f)`, `.arg(a)` and
   `.subcommand(c)`. A chain of calls on several lines goes in
   parentheses, bound to a name. `lsc fmt` rewrites such a chain as
   `flags.command(` ... `).flag(` ... `)`, which reads the same.
   1. Flags: `boolFlag(name, default, help)`,
      `modeFlag(name, help)` (a bool that chooses what the program
      does: no `--no-` form, one mode at a time),
      `intFlag(name, default, help)`, `stringFlag(name, default, help)`,
      and `listFlag(name, help)`, which may repeat. On a flag:
      `.short("v")`, `.valueName("path")`, `.min(n)` and `.max(n)` for
      an int, `.choices(["a", "b"])` for a string or list,
      `.required()`, and `.negatable(true)` for a bool that defaults to
      false and takes `--no-name` too.
   2. Positionals, in order: `arg(name, help)`,
      `optionalArg(name, default, help)`, and last,
      `restArgs(name, help)` for the rest.
   3. A subcommand has its parents' flags too. Every command has `-h`
      and `--help`, unless a flag takes `-h`.
2. `flags.parse(program, arguments)` reads left to right and gives
   `Parsed`, or `Help` (fields `text`, `command`) at the first `-h` or
   `--help`, or a `FlagError` at the first argument that does not fit:
   1. `--name=value` or `--name value`; `--name` alone for a bool;
      `--no-name` gives false only for a bool that defaults to true or
      declares `.negatable(true)`, and is refused for any other. A value
      that begins with `-` needs `=`.
   2. `-v`, `-abc` for `-a -b -c`, and `-j4`, `-j=4` or `-j 4`.
   3. `--` ends the flags. `-`, and a negative number such as `-5`, are
      positionals. Flags and positionals may come in any order.
   4. A word chooses a subcommand while no positional has come before;
      a command that takes both shows `(<command> | <file>)` in its
      usage line.
   5. A flag other than a list flag may be given once.
   6. A bad declaration is refused before any argument is read: an int
      default outside its `.min`/`.max`, a `.choices` default not among
      them, an empty `.choices([])`, and a default other than `0` or `""`
      on a `.required()` flag.
3. Read values by name: `read.getBool(name)`, `getInt`, `getString` and
   `getList` give the value given or the default; `optBool`, `optInt`
   and `optString` give `null` when it was not given. A positional reads
   as a str, or with `getList` for `restArgs`. Each gives
   `T | FlagError`: a name the command does not declare, or the getter
   of another kind, is the program's mistake. `read.command` is the
   subcommand chosen, `""` or as `"agent start"`, `read.mode()` the mode
   given (a `modeFlag`), its name without `--`, or `""` for none, and
   `read.help()` its help text.
4. `FlagError` has `message`, which says what to write instead,
   `kind`, `at` (the index of the argument at fault, or `null`) and
   `usage`, the command's usage line. Kinds: `"unknownFlag"`,
   `"unknownCommand"`, `"missingValue"`, `"invalidValue"`, `"repeated"`,
   `"conflict"` (two modes), `"missingArgument"`, `"extraArgument"`,
   `"missingFlag"`, and `"spec"` for a mistake in the declarations, which
   `parse` checks first.

```lsc-error
// error: unknown method `getBool` for `lsc/flags.Help | lsc/flags.Parsed`
// fix: `if read is flags.Help:` first, then `read.getBool("verbose")!`.
import lsc/flags

fn main[args, log]() -> null | flags.FlagError:
  read = flags.parse(flags.command("tool", ""), args.list())!
  log(read.getBool("verbose")!)
  null
```

docs/l8-flags.md has the details.

## CSV: the `lsc/csv` package (`lsc doc csv`)

`lsc/csv` reads and writes CSV as RFC 4180 defines it: a delimiter
between fields, a line end after each row, and a field in double quotes
when it holds a delimiter, a quote or a line break, with each quote in it
doubled. It needs no capability, and runs the same on native and node.

```lsc
// run: lsc run --dev main.lsc
import lsc/csv

fn main[log]() -> null | ParseError:
  text = "name,note\r\nada,\"likes \"\"engines\"\"\"\r\nbob,\"two\nlines\"\r\n"
  print(csv.parse(text)!)
  for m in csv.parseMaps(text)!:
    print(m)
  print([csv.write([["id", "say"], ["1", "a, \"b\""]])])
  mut tsv = csv.options()
  now tsv.delimiter = "\t"
  now tsv.line_end = "\n"
  print([csv.writeWith([["a b", "c,d"], ["", "e\tf"]], tsv)!])
  print(csv.parseWith("a b\tc,d\n", tsv)!)
  bad = csv.parse("a,b\nc,\"d\"x\n")
  if bad is ParseError: print(bad.at.text() + ": " + bad.message)
  short = csv.parse("a,b\nc\n")
  if short is ParseError: print(short.message)
  null
```

```output
[["name", "note"], ["ada", "likes \"engines\""], ["bob", "two\nlines"]]
{"name": "ada", "note": "likes \"engines\""}
{"name": "bob", "note": "two\nlines"}
["id,say\r\n1,\"a, \"\"b\"\"\"\r\n"]
["a b\tc,d\n\t\"e\tf\"\n"]
[["a b", "c,d"]]
9: row 2, column 2: `x` after the quote that ends the field: write the field in quotes and double each quote in it, as `"say ""hi"""`
row 2 has 1 field, and row 1 has 2 fields: give every row the same number of fields, or read rows of any length with `flexible: true` in `csv.Options`
```

| Call | Returns |
| --- | --- |
| `csv.parse(text)`, `csv.parseWith(text, options)` | `List<List<str>> \| ParseError`: the rows, each a list of its fields |
| `csv.parseMaps(text)`, `csv.parseMapsWith(text, options)` | `List<Map<str, str>> \| ParseError`: the rows after the header, each a Map from a column's name to its field, in the header's order |
| `csv.write(rows)` | `str`: `,` between fields and `\r\n` after each row |
| `csv.writeWith(rows, options)` | `str \| ParseError`; an error only for options that are not valid |
| `csv.readRows(s)`, `csv.readRowsWith(s, options)` | a `RowReader` of the Stream `s`: `for item in csv.readRows(s):`, each item a `List<str> \| ParseError \| IoError` |
| `csv.readMaps(s)`, `csv.readMapsWith(s, options)` | a `MapReader`: the same, each item a `Map<str, str> \| ParseError \| IoError` |
| `csv.parser(options)` | a `Parser` of text in pieces: `now p.push(bytes)` and, at the end, `now p.finish()`, each `List<List<str>> \| ParseError \| IoError`, the rows its bytes complete |
| `csv.options()` | `Options`: `delimiter` (`","`), `line_end` (`"\r\n"`), `flexible` (`false`), `max_bytes` (`1048576`), `read_timeout_ms` (`null`) |

1. Reading is strict, and the same for every call. It takes `\r\n` or
   `\n` after each row, and none after the last; a quoted field anywhere
   in a row, with delimiters, doubled quotes and line breaks of either
   kind in it, kept as they are; and a blank line between rows, which is
   no row. It drops a UTF-8 byte-order mark at the very start, as Excel
   writes one. Spaces are part of a field.
2. It refuses, as a `ParseError`: a quote in a field that does not start
   with one; anything but a delimiter or a line end after the quote that
   ends a field; a quoted field with no closing quote; a carriage return
   outside quotes with no line feed after it; a field that is not UTF-8;
   and a row whose number of fields is not the first row's, unless
   `flexible` is set. Its `message` starts with the row and the column,
   counted from 1 as a spreadsheet counts them, the header too, and with
   the line where it differs from the row, as in `row 4, column 2 (line
   6)`; `at` is the byte offset. `parse` gives no row of a text with an
   error; `readRows` and a `Parser` give every row before it first.
3. A header (`parseMaps`, `readMaps`) is the first row. No two of its
   columns may share a name, and every row needs one field for each
   column, whatever `flexible` says.
4. `write` quotes a field only when it must: when it holds the delimiter,
   a quote, `\r` or `\n`; when it is its row's only field and empty,
   which would be a blank line; and when it starts the text with U+FEFF.
   A row with no field is a blank line, which a reader skips. Any other
   table reads back as it was written, with the same options and, where
   its rows differ in length, `flexible: true`.
5. Options: change a field of `csv.options()`, as above. `delimiter` is
   one ASCII character other than a quote, `\r` and `\n`; `line_end` is
   `"\r\n"` or `"\n"` and is for writing; another value is a `ParseError`
   at 0 from the call that takes it. `max_bytes` caps one row, its quoted
   line breaks included, that a `RowReader`, `MapReader` or `Parser`
   holds, so text with no closing quote cannot fill memory: a longer row
   is a `TooLargeError`. `read_timeout_ms` bounds each read of the
   Stream, not the whole text: a read that waits longer is the Stream's
   `TimedOutError`. A value below 0 for either is an `InvalidError`. `parse` and `parseMaps` read a text that is
   already in memory, and take neither.
6. `readRows(s)` reads the Stream itself, 64 KiB at a time: give it
   `stdio.input`, a child's `p.stdout` or a socket, not a Reader. For a
   file, read the whole text and `parse` it, or give its pieces to a
   `Parser`:

```lsc-check
import lsc/csv

// The rows of a file, read a piece at a time. The file closes on every
// path, an error's too: node keeps a file open until its `close()`.
fn countRows[fs](path: str) -> int | ParseError | IoError:
  opened <= fs.open(path)
  f = opened!
  counted <= countIn(f)
  now f.close()
  counted

fn countIn(f: FileHandle) -> int | ParseError | IoError:
  mut p = csv.parser(csv.options())
  let rows = 0
  let at = 0
  while true:
    piece <= f.readAt(at, 65536)
    bytes = piece!
    if bytes.length() == 0: break
    now at = at.add(bytes.length(), saturate)
    got = now p.push(bytes)
    now rows = rows.add(got!.length(), saturate)
  last = now p.finish()
  rows.add(last!.length(), saturate)

// The sum of the `amount` column of the CSV on stdin, read as it comes.
fn main[stdio, fs, log]() -> null | ParseError | IoError:
  let total = 0
  for item in csv.readMaps(stdio.input):
    row = item!
    now total = total.add(int.parse(row.get("amount") ?: "")!, saturate)
  log(total)
  n <= countRows("data.csv")
  log(n!)
  null
```

7. There are no typed rows yet: a field is a `str`, which
   `int.parse` and `float64.fromText` read. A module with a local named
   `csv` imports the package as `import lsc/csv as csvText`.

```lsc-error
// error: module `lsc/csv` has no item `reader`: check the name, or import another module
// fix: `csv.parse(text)` gives the rows; `csv.readRows(s)` reads a Stream.
import lsc/csv

fn main[log]():
  rows = csv.reader("a,b\n")
```

docs/lib-csv.md has the details.

## TOML: the `lsc/toml` package (`lsc doc toml`)

`lsc/toml` reads TOML 1.0 to typed values, writes new documents, and
edits a document in place: an edit changes the bytes of what it edits
and no others, so comments, blank lines, spacing, quoting and key order
stay as they were, as Rust's toml_edit keeps them. It needs no
capability, and runs the same on native and node.

```lsc
// run: lsc run --dev main.lsc
import lsc/toml

fn main[log]() -> null | ParseError | toml.EditError:
  text = "[package]\nname = \"demo\"\nversion = \"0.1.0\"  # bump me\n\n# What it needs\n[dependencies]\nlog = '0.4'\n"
  doc = toml.parseDoc(text)!
  print(doc.get(["package", "version"]))
  bumped = doc.set(["package", "version"], "0.2.0")!
  serde = toml.table([("version", "1"), ("features", toml.Array(items: ["derive"]))])
  added = bumped.set(["dependencies", "serde"], serde)!
  print([added.text()])
  print([added.remove(["dependencies", "log"])!.text()])
  config = toml.parse("port = 8080\nhosts = [\"a\", \"b\"]\n[owner]\nsince = 1979-05-27\n")!
  print(config.get("port"))
  print(config.at(["hosts", "1"]))
  if since := config.at(["owner", "since"]):
    if since is toml.LocalDate: print(since.year)
  print([toml.write(config)!])
  bad = toml.parse("a = 1\na = 2\n")
  if bad is ParseError: print(bad.message)
  null
```

```output
0.1.0
["[package]\nname = \"demo\"\nversion = \"0.2.0\"  # bump me\n\n# What it needs\n[dependencies]\nlog = '0.4'\nserde = { version = \"1\", features = [\"derive\"] }\n"]
["[package]\nname = \"demo\"\nversion = \"0.2.0\"  # bump me\n\n# What it needs\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n"]
8080
b
1979
["port = 8080\nhosts = [\"a\", \"b\"]\n\n[owner]\nsince = 1979-05-27\n"]
line 2, column 1: the key a is defined twice
```

| Call | Returns |
| --- | --- |
| `toml.parse(text)` | `Table \| ParseError`: the root table |
| `toml.parseDoc(text)` | `Doc \| ParseError`: the text, its values and where each pair and header is, for edits |
| `doc.text()` | `str`: the text, byte for byte as parsed, with the edits made |
| `doc.value()`, `doc.get(path)` | `Table`; `Value \| null`, the value at `path` |
| `doc.set(path, value)` | `Doc \| EditError`: a new `Doc` with `value` at `path` |
| `doc.remove(path)` | `Doc \| EditError`: a new `Doc` without what is at `path` |
| `doc.valueSpan(path)` | `(int, int) \| null`: the byte offsets of the value text of the pair that holds `path` |
| `toml.write(table)` | `str \| EditError`: a new document; an error only for a date or time out of range |
| `toml.table(entries)` | `Table` of a `List<(str, Value)>`, in order |
| `t.get(key)`, `t.at(path)`, `t.keys()`, `t.has(key)`, `t.length()` | a `Table`'s reads: `Value \| null`, `List<str>`, `bool`, `int` |
| `t.with(key, value)`, `t.without(key)` | `Table`: a new table with `key` set in its place, or added at the end; or without it |
| `toml.kindOf(v)` | `str`: `"string"`, `"integer"`, `"table"` and so on |

1. A `Value` is `str | int | float64 | bool | DateTime | LocalDate |
   LocalTime | Array | Table`. An integer is a 64-bit `int`. An
   `Array` holds `items: List<Value>`, of any kinds mixed, and an array
   of tables (`[[x]]`) is an `Array` of `Table`s. A `Table` keeps its
   keys in the order of the text. `LocalDate` has `year`, `month` and
   `day`; `LocalTime` has `hour`, `minute`, `second` and `nanos`;
   `DateTime` has a `date`, a `time` and `offset_minutes`, east of UTC,
   which is `null` for a local date-time. Each has `text()`, as TOML
   writes it. Digits of a second past the ninth are dropped. A second
   may be 60, for a leap second, at any date and time of day, as most
   TOML readers take it; RFC 3339 allows 60 only at a real leap second,
   which this does not check.
2. Reading is strict: breaking any rule of TOML 1.0 (but the
   leap-second instant, above) is a `ParseError`, whose
   `message` starts with the line and the column, counted from 1 in
   characters, as `line 3, column 7: ...`, and whose `at` is the byte
   offset. That includes a key or a table defined twice, a header that
   reopens a table dotted keys defined, dotted keys that add to a table
   a header defined, anything added to an inline table, an integer out
   of 64 bits, a leading zero, a date not in the calendar, a control
   character in a string or a comment, and a carriage return with no line
   feed after it. A UTF-8 byte-order mark at the very start is dropped.
   It passes every TOML 1.0 case of the toml-test suite, which
   lib/toml/tests runs.
3. A path is a `List<str>`: each step a key, or in an array, the index
   in decimal, as `["bin", "0", "name"]`.
4. `set` writes the value on one line, an array as `[1, 2]` and a table
   as `{ a = 1 }`. Where a pair is already there, only its value's text
   changes, and its key, spacing and comment stay. Inside an array or an
   inline table, that whole value is written again on one line: the
   comments, line breaks and spacing inside it go, and its other items
   are written as `set` writes them (`0xFF` as `255`, `'a'` as `"a"`).
   A new key goes on a new line after the last pair of its table, with
   that pair's indent; a new root key goes after the last root pair, or
   else before the first header and the comment lines right above it,
   with the header's indent; a new table goes at the end, under
   a `[header]` (or as a dotted key in its section, where it is below an
   earlier `[[x]]` table). An index one past an array's end adds an
   item; for an array of tables, the item must be a table, which goes
   at the end, with its pairs, as a `[[x]]` section. A header reaches
   only the last table of each array of tables above it, so a table
   added to `[[a.b]]` must be under the last `[[a]]`, and a key of a
   table not yet in an array of tables is refused: add the table first.
   The new text keeps the document's line ends, `\n` or `\r\n`.
5. `remove` takes out a pair's lines, with the comment lines right
   above it; a table's header and every line of its section, with the
   comment lines and blank lines right above it, and the sections of the
   tables below it; or one table of an array of tables. Comment lines
   that start the file (after a byte-order mark, if any) are the file's
   own, as a licence is: no edit takes them out or puts a line above
   them. So `remove(["a"])` of `# about a\na = 1\n` leaves `# about
   a\n`, and `set(["r"], 1)` of `# top\n[s]\n` gives `# top\nr =
   1\n\n[s]\n`.
6. Each edit reads its new text again before it gives it, and checks
   that every value is as the edit asks: the one at `path`, and every
   other as it was (a table or array of tables on the way to `path`
   that a `remove` leaves empty may go too). So an
   edit never gives a text that is not TOML or that changes another
   value: that is an `EditError`, with `message` and `path`, as is a
   path to a table a header defines (set its keys, or remove it first),
   a path through a string, a step into an array that is not an index
   in decimal (`01`, `-1`, `x`), and a `remove` of what is not there.
   `doc.valueSpan(path)` gives the byte offsets of the value text of
   the pair that holds `path`, where an edit of it lands.
7. `write` puts a table's pairs first, then each table under a
   `[header]` and each array of tables as `[[header]]` sections, and
   writes keys bare where they can be and strings as basic strings.

```lsc-error
// error: module `lsc/toml` has no item `load`: check the name, or import another module
// fix: `toml.parse(text)` gives the root table; read the file first with `fs.readTextStrict`.
import lsc/toml

fn main[log]():
  config = toml.load("config.toml")
```

## Gzip: the `lsc/gzip` package (`lsc doc gzip`)

`lsc/gzip` compresses Bytes with DEFLATE (RFC 1951) and reads them back,
raw or in the gzip (RFC 1952) or zlib (RFC 1950) format, and computes
CRC-32 and Adler-32. It needs no capability. It is written in
LightScript, so native and node give the same bytes for the same input
and level.

```lsc
import lsc/gzip

fn main[log]() -> null | ParseError | IoError:
  text = "hello hello hello hello world".bytes()
  packed = gzip.gzip(text, 9)
  log(packed.slice(0, 10)?.hex() ?: "")
  log(gzip.gunzip(packed, 1000)!.textLossy())
  log(gzip.deflate(text, 6).hex())
  log(gzip.crc32("123456789".bytes()).text(radix: 16))
  zeros = gzip.gzip(Bytes(size: 100000), 6)
  log(zeros.length())
  big = gzip.gunzip(zeros, 4096)
  if big is TooLargeError: log("too large: " + big.message)
  bad = gzip.gunzip("hello".bytes(), 1000)
  if bad is ParseError: log(bad.at.text() + ": " + bad.message)
  null
```

```output
1f8b08000000000002ff
hello hello hello hello world
cb48cdc9c957c024cbf38b725200
cbf43926
132
too large: the output is over the limit of 4096 bytes
0: not gzip data: it does not start with the bytes 1f 8b
```

| Call | Returns |
| --- | --- |
| `gzip.gzip(b, level)` | `Bytes`: one gzip member, `level` 0 to 9 |
| `gzip.deflate(b, level)`, `gzip.zlib(b, level)` | `Bytes`: raw DEFLATE, or the zlib format's 2-byte header, DEFLATE and Adler-32 |
| `gzip.gunzip(b, max_bytes)` | `Bytes \| ParseError \| IoError`: the bytes of every member, joined |
| `gzip.inflate(b, max_bytes)`, `gzip.unzlib(b, max_bytes)` | `Bytes \| ParseError \| IoError`: the bytes of raw DEFLATE, or of a zlib stream |
| `gzip.unzlibAt(b, start, max_bytes)` | `Unzlibbed \| ParseError \| IoError`: the bytes of the zlib stream that starts at `start`, and the offset where it ends |
| `gzip.zlibWithin(b, level, max_bytes)` | `Bytes \| IoError`: `zlib(b, level)`, or a `TooLargeError` once the output passes `max_bytes` (kept to `gzip.zlib_limit`), given as it compresses |
| `gzip.crc32(b)`, `gzip.crc32Update(crc, b)` | `uint32`: the CRC-32 of gzip, zip and PNG; `crc32Update(crc32(a), b)` is `crc32(a + b)` |
| `gzip.adler32(b)`, `gzip.adler32Update(adler, b)` | `uint32`: the zlib format's Adler-32, 1 for no bytes |
| `gzip.gunzipper(max_bytes, chunk: n)` | `Gunzipper`, a streaming `gunzip`: `now g.push(piece)` → `null \| ParseError \| IoError` takes the next compressed bytes; `now g.next()` → `Bytes \| null \| End \| ParseError \| IoError` gives 1 to `chunk` (default 65536) bytes of output, null when it needs another push, End once every member has decoded and checked; `now g.finish()` says no more input comes |
| `gzip.gunzipStream(s, max_bytes, chunk: n, read_size: m)` | `GunzipReader`, an iterator over a Stream's gzip data: `for item in gzip.gunzipStream(stdio.input, max_bytes):`, each item a chunk, `Bytes \| ParseError \| IoError`, an error last |

1. The level is a range type, `int in 0..9`: 0 stores the bytes, 1 to 3
   take the first match they find, and 4 to 9 look one byte ahead for a
   longer one, with zlib's settings for each level; 6 is zlib's default.
   Level 9 makes output about the size of `gzip -9`'s. A level that may be
   out of range is a compile error, as for any range type: clamp it, as in
   `gzip.gzip(b, n.max(0).min(9))`. Each argument is positional: a
   package's function takes no labels, and `gzip.gzip(b, level: 9)` is an
   error whose help says to drop `level:`.
2. The output is a function of the bytes and the level alone, the same on
   every target and in every run, so a build can pin its hash. It is not
   zlib's output byte for byte. The gzip header has no name, a time of 0
   and the system 255 (unknown).
3. Reading takes `max_bytes`, the most bytes it may give, and there is no
   default: a few KiB of gzip can hold gigabytes. More is
   `TooLargeError`, found before the bytes past the limit are
   made; a limit below 0 is `InvalidError`.
4. Reading is strict. It takes what zlib takes, and passes zlib's own
   inflate test vectors. Anything else is a `ParseError` whose `at` is the
   byte offset where the data goes wrong: a bad block, a code that is not
   complete or not a code, a distance before the start of the output,
   data that ends early, or bytes after the end. `gunzip` reads members
   one after another, as `cat a.gz b.gz` makes them, skips a header's
   name, comment and extra field, checks its header CRC when it has one,
   and checks each member's CRC-32 and length. `unzlib` checks the
   Adler-32 and refuses a stream that needs a preset dictionary.
5. `gunzip` and the others hold all of the data in memory, in and out.
   `gunzipper` and `gunzipStream` hold the bytes pushed and not yet
   decoded (up to about twice one piece, or up to 1 MiB and a piece while
   a header is read), the 32 KiB history plus up to the larger of `chunk`
   and 32 KiB of older output not yet dropped, and at most `chunk` bytes
   of output plus 257: 4.3 MB peak RSS against `gunzip`'s 985 MB on a
   250 MB tarball, and 1.53 to 1.57 s against 1.63 to 1.64 s natively
   (three alternating runs each on one host at load 2.5 to 2.6). They decode as `gunzip` does, with the
   same checks and limit, but a chunk is given before its member's CRC-32
   and length are read, so the output is whole and right only once `next`
   gives End: keep what you write from it provisional until then. Feed
   `push` from any source: a FileHandle's `readAt`, a Stream's
   `read(max:)`, an `http.Conn`'s `read`; push one piece, then call
   `next` until it gives null. A gzip header longer than 1 MiB is a
   `ParseError` however it arrives, which `gunzip` takes; on input cut
   short the message may differ from `gunzip`'s, and a cut-off stored
   block over the limit is a `TooLargeError`. `crc32Update` and
   `adler32Update` check data that comes in pieces. There is no stream
   form of `inflate` or `unzlib`, no brotli and no zip archive reader.
6. Speed, on 274 KiB of JavaScript: natively, about 35 ms at level 1 and
   60 ms at level 9, and 6 ms to read it back; on node, 0.5 to 0.7 s to
   compress and 0.1 to 0.2 s to read back, where zlib in C takes 5 to 25
   ms and 2 ms (docs/lib-gzip.md).
7. `max_bytes` bounds the output, not the time. Reading takes time in
   proportion to the input and the output, but input made to cost the
   most (tiny blocks, each with its own codes) takes about 1 s a MB
   natively and up to 25 s a MB on node. A server that reads untrusted
   gzip on node should cap the input's size too.

Streaming: the compressed bytes go in as they are read, and the output
comes out a chunk at a time.

```lsc
import lsc/gzip

fn main[log]() -> null | ParseError | IoError:
  packed = gzip.gzip(Bytes(size: 100000, fill: 97), 6) + gzip.gzip("end".bytes(), 6)
  mut g = gzip.gunzipper(1000000, chunk: 40000)
  pushed = now g.push(packed)
  pushed!
  now g.finish()
  while true:
    got = now g.next()
    if got is Bytes:
      log(got.length())
      continue
    if got is ParseError or got is IoError: return got
    break
  null
```

```output
40000
40000
20003
```

```lsc-error
// error: module `lsc/gzip` has no item `compress`: check the name, or import another module
// fix: `gzip.gzip(b, 6)` compresses; `gzip.gunzip(b, max_bytes)` reads it back.
import lsc/gzip

fn main[log]():
  packed = gzip.compress("abc".bytes())
```

docs/lib-gzip.md has the details.

## Plist: the `lsc/plist` package (`lsc doc plist`)

`lsc/plist` reads and writes XML property lists, the format of launchd's
jobs and of macOS's settings files. It needs no capability, and runs the
same on native and node: read the file with `fs`, and write it back.

```lsc
// run: lsc run --dev main.lsc
import lsc/plist

fn main[log]() -> null | ParseError | plist.PathError | plist.WriteError:
  mut job = Map<str, plist.Value>()
  now job["Label"] = "bike.pny.hello"
  now job["ProgramArguments"] = plist.Array(items: ["/usr/local/bin/hello", "--quiet"])
  now job["RunAtLoad"] = true
  text = plist.write(plist.Dict(entries: job))!
  v = plist.parse(text)!
  label = plist.getPath(v, ["Label"])
  if label is str: print(label)
  print(plist.getPath(v, ["KeepAlive"]) is null)
  edited = plist.setPath(v, ["Nice"], 5)!
  print(plist.write(edited)!)
  bad = plist.parse("<plist>\n<dict>\n\t<key>Label</key>\n</dict>\n</plist>\n")
  if bad is ParseError: print(bad.message)
  wrong = plist.setPath(v, ["RunAtLoad", "Nice"], 5)
  if wrong is plist.PathError: print(wrong.message)
  odd = plist.write(plist.Dict(entries: Map<str, plist.Value>("Bell": "\u{7}")))
  if odd is plist.WriteError: print(odd.message)
  null
```

```output
bike.pny.hello
true
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>bike.pny.hello</string>
	<key>Nice</key>
	<integer>5</integer>
	<key>ProgramArguments</key>
	<array>
		<string>/usr/local/bin/hello</string>
		<string>--quiet</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
</dict>
</plist>

line 4, column 1: the key "Label" has no value after it
the value at `RunAtLoad` is a bool, not a dict, so it has no key "Nice"
the string at `Bell` holds U+0007, which XML 1.0 cannot hold: keep such bytes as data (Bytes)
```

| Call | Returns |
| --- | --- |
| `plist.parse(text)` | `Value \| ParseError`; the message starts with the line and column, as `line 4, column 1: ...`, and `at` is the byte offset |
| `plist.parseBytes(b)` | `Value \| ParseError`: a file's bytes, as `fs.readBytes` gives them; a binary plist, or bytes that are not UTF-8, is a `ParseError` |
| `plist.write(v)` | `str \| WriteError`: the plist in the layout `plutil -convert xml1` writes, or why it cannot be written |
| `plist.getPath(v, path)` | `Value \| null`: the value at a list of dict keys; `null` where a key is missing or a step is not a dict |
| `plist.setPath(v, path, to)` | `Value \| PathError`: `v` with the value at `path` set; missing dicts on the way are made |
| `plist.removePath(v, path)` | `Value \| PathError`: `v` without the last key of `path`; a missing key changes nothing |
| `plist.realText(x)` | `str`: a `<real>`'s text, as C's `%.17g` writes it, but below about 1e-83 (point 2) |
| `plist.kindOf(v)` | `str`: `"a string"`, `"an integer"`, `"a dict"` and so on, as errors name them |
| `plist.depthOf(v, limit)` | `int`: how deeply arrays and dicts nest in `v`, counted without the stack, stopping past `limit` |
| `plist.max_depth` | `512`: the deepest arrays and dicts may nest in a plist this package reads, edits or writes |

1. A `Value` is a `str` (`<string>`), `int` (`<integer>`), `float64`
   (`<real>`), `bool` (`<true/>`, `<false/>`), `plist.Date` (`<date>`),
   `Bytes` (`<data>`), `plist.Array` (`<array>`, field `items`) or
   `plist.Dict` (`<dict>`, field `entries`, a `Map<str, Value>`).
   Branch on it with `if v is plist.Dict:` and the like.
2. A `Dict` keeps its keys in the file's order. `write` writes a tab for
   each level, `<dict/>`, `<array/>` and `<string></string>` for empty
   ones, `&amp;`, `&lt;` and `&gt;` in text, `%.17g` reals (`0.1` is
   `0.10000000000000001`, and either zero `0.0`) and base64 data in lines
   of 76 characters less 8 for each tab, as plutil does. So a file plutil
   wrote (its keys sorted) reads and writes back byte for byte, and an
   edit changes only the lines of the key it names, but for two cases
   where `write`'s text differs from plutil's, each reading back as the
   same value: a real below about 1e-83 is written in the shortest text
   that reads back (the smallest subnormal is `5e-324`, where plutil
   writes `4.9406564584124654e-324`); and a carriage return in text is
   written `&#13;` (plutil writes it raw, and an XML reader then reads a
   line feed). A real read past float64's range, as `1e400`, is an
   infinity in both, written `+infinity` (point 5).
3. `write` gives a `WriteError` for a string or key holding a character
   XML 1.0 cannot hold: U+0000 to U+001F but tab, line feed and carriage
   return, and U+FFFE and U+FFFF. plutil writes those raw, which makes a
   file no XML reader takes; keep such bytes as `Bytes` (`<data>`). It
   also refuses a value nested more than `plist.max_depth` (512) deep, and
   a `Date` whose text is not a real date.
4. `setPath` keeps a key that is there in its place. A new key goes
   before the first key that sorts after it, by UTF-16 code unit as
   plutil sorts, so a sorted dict, as plutil writes one, stays sorted. A
   step through a value that is not a dict is a `PathError`; so are
   `removePath` with no key, a path of more than 512 keys, and a
   `setPath` whose dicts and new value would nest more than 512 deep. A
   value built in code may nest deeper; `write` refuses it.
5. `parse` reads what CoreFoundation's XML reader (CFPropertyList.c,
   which plutil and launchd use) reads, and refuses what it refuses, but
   for the differences in point 6: an XML declaration, whose encoding
   must be UTF-8 (read as there: only `encoding=` with a quote right
   after it counts, and with a byte-order mark the file is UTF-8
   whatever it says); a DOCTYPE, with an internal subset `[...]` skipped as
   CoreFoundation skips it, so an entity it declares is still unknown;
   comments and `<?...?>` instructions before and between elements, but
   not inside `<string>`, `<key>` or `<data>`; attributes on any tag,
   skipped up to the first `>`, quotes or not; the entities `&amp;`,
   `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#N;` and `&#xN;`, and CDATA
   sections in `<string>`, `<key>` and `<real>`, but not in `<data>`,
   `<integer>` or `<date>`; `<true/>` or `<true></true>` with nothing
   between, and the same for false; `<string/>`, `<key/>` (an empty
   key), `<dict/>` and `<array/>`; integers in decimal or `0x` hex, with
   white space and a sign before them (`-0x10` is -16) and nothing after
   them; reals as C's `strtod` reads them, with white space before and
   nothing after, at least one mantissa digit (`.5` and `5.`, not `.`
   or `.e2`), a value past float64's range as an infinity (`1e400`) or a
   zero (`1e-400`), and `nan`, `inf`, `infinity`, `+inf`, `-inf`,
   `+infinity` and `-infinity` in any case (not `-nan`); dates as
   `YYYY-MM-DDTHH:MM:SSZ` with no white space; and base64 data with
   white space anywhere. `<data/>`, `<integer/>`, `<real/>` and
   `<date/>` are refused, as there.
6. Where CoreFoundation would read a file in a way a reader could not
   see, `parse` refuses it, as a `ParseError`: a key twice in one dict
   (CoreFoundation keeps the last); a `<date>` that names no real date
   and time, such as month 13 or 29 February 2026 (CoreFoundation checks
   only that each part is two digits), and `plist.Date(text: t)` checks the same; a
   character reference above U+FFFF, as `&#x1F600;` (CoreFoundation keeps
   only its low 16 bits; write the character itself); `&#0;`; data that
   is not base64 (CoreFoundation skips such characters); a `<` inside a
   tag; an integer outside `int` (CoreFoundation also takes up to
   2^64 - 1); a year other than four digits; a declared encoding other
   than UTF-8; text after `</plist>`; and nesting more than 512 deep. A
   binary plist (`bplist00`) is not read yet: convert it with
   `plutil -convert xml1 <file>`. CoreFoundation's white space before an
   integer or a real is wider (it counts U+00A0 and other spaces);
   `parse` takes space, tab, line feed and carriage return.

## Services: the `lsc/svc` package (`lsc doc svc`)

`lsc/svc` installs, removes, reads and runs this user's background jobs:
a launchd user agent on macOS, a systemd user unit on Linux. It is named
`svc` because `service` is a keyword. Its importer grants it `proc` and
`fs.write`, and `clock` for `start` (the package declares it `clock?`, so
an importer that leaves it out still builds and can't call `start`), and
each call passes less: `proc.only` of the manager's tool
(`svc.toolOf(m)`: `/bin/launchctl` or `/usr/bin/systemctl`) and
`fs.write.under` of `svc.grantOf(m)`: its folder (launchd) or `~/.config` (systemd, two above its folder), so `install` makes any missing folder down to `svc.dirOf(m)` on a fresh account. It runs no other
program and writes no other file. Its tests run natively on Linux,
against fake tools; node and a real Mac are untested.

```lsc
// run: lsc run --dev main.lsc
import lsc/svc

fn main[log]():
  job = svc.Spec(
    label: "bike.pny.hello"
    program: "/usr/local/bin/hello"
    args: ["--quiet", "100%"]
    every_s: 300
    stdout: "/tmp/hello.log"
  )
  print(svc.check(job))
  print(svc.serviceUnit(job))
  print(svc.timerUnit(job) ?: "")
  bad = svc.check(svc.Spec(...job, label: "../hello"))
  if bad is svc.SpecError: print(bad.message)
  text = "gui/501/bike.pny.hello = {\n\tstate = not running\n\truns = 3\n\tlast exit code = 78: EX_CONFIG\n}\n"
  st = svc.readLaunchdPrint("bike.pny.hello", text)
  if st is svc.Status: print([st.runs, st.last_exit, st.pid])
  broken = svc.readLaunchdPrint("bike.pny.hello", "gui/501/bike.pny.hello = {\n\tpid = none\n}\n")
  if broken is IoError: print(broken.message)
```

```output
null
# Written by lsc/svc's install; its remove deletes it.
[Unit]
Description=bike.pny.hello

[Service]
Type=oneshot
ExecStart=:"/usr/local/bin/hello" "--quiet" "100%%"
StandardOutput=append:/tmp/hello.log

# Written by lsc/svc's install; its remove deletes it.
[Unit]
Description=bike.pny.hello (schedule)

[Timer]
OnBootSec=300s
OnUnitActiveSec=300s
AccuracySec=1s
Unit=bike.pny.hello.service

[Install]
WantedBy=timers.target

the label "../hello" starts with . or -
[3, 78, null]
launchctl print of bike.pny.hello: line 2, "\tpid = none": the pid is not a process id
```

A job installed on this machine:

```lsc-check
import lsc/svc

fn main[env, fs, log, proc]() -> null | IoError | svc.SpecError:
  m = svc.forUser(env.homeDir()!, proc.selfIds().euid)
  job = svc.Spec(label: "bike.pny.hello", program: "/usr/local/bin/hello", every_s: 300)
  await svc.install[proc.only(svc.toolOf(m)), fs.write.under(svc.grantOf(m))](m, job)!
  st <= svc.status[proc.only(svc.toolOf(m))](m, job.label)
  log(st!.state)
  await svc.kick[proc.only(svc.toolOf(m))](m, job.label)!
  await svc.remove[proc.only(svc.toolOf(m)), fs.write.under(svc.grantOf(m))](m, job.label)!
  null
```

| Call | Returns |
| --- | --- |
| `svc.forUser(home, uid)` | `Manager`: `Launchd(dir: home + "/Library/LaunchAgents", uid:)` on macOS, `Systemd(dir: home + "/.config/systemd/user", runtime_dir: "/run/user/<uid>")` on Linux; each also takes `tool:` (for a test's fake) and `timeout_ms:` (each run of the tool, 30 s) |
| `svc.install(m, spec)` | `null \| IoError \| SpecError`, waits; needs `proc` and `fs.write`: writes the job's file and loads it, replacing a job of the same label (a loaded one is stopped first) |
| `svc.remove(m, label)` | `null \| IoError \| SpecError`, waits; needs `proc` and `fs.write`: unloads it, which stops it, and deletes its file (on launchd only once launchd no longer lists the job, and an error keeps the plist and names why, a failed bootout's own words included; on systemd once its units are stopped and disabled; a missing units or agents folder is made first, as `install` makes it (item 3), so on a fresh account it deletes nothing and succeeds; and a `<label>.service` or `<label>.timer` masked in the config folder is an `IoError` that says to unmask it, with nothing stopped or deleted; a runtime mask stays and is no refusal: item 3); a job that is not there is fine |
| `svc.status(m, label)` | `Status \| IoError \| SpecError`, waits; needs `proc`: `loaded`, `running`, `state`, `pid`, `last_exit`, `runs` (item 4) |
| `svc.kick(m, label)` | `null \| IoError \| SpecError`, waits; needs `proc`: runs it now (`launchctl kickstart -k`, `systemctl --user --no-block restart`) |
| `svc.start(m, label, timeout_ms)` | `Status \| IoError \| SpecError`, waits; needs `proc` and `clock`: starts a new run without stopping one already going, and waits until that new run has ended, for at most `timeout_ms` (item 5) |
| `svc.check(spec)` | `null \| SpecError`: what `install` checks first on systemd, both managers' rules (item 2) |
| `svc.launchdPlist(spec)` | `plist.Value \| SpecError`: the plist `install` writes on macOS, after `check`'s rules less the one on line ends in arguments; it refuses `credentials` and `time_zone`, which launchd can't honour, and leaves out `max_run_s`, `jitter_s` and `catch_up` (item 6) |
| `svc.toolOf(m)`, `svc.dirOf(m)`, `svc.grantOf(m)`, `svc.pathOf(m, label)` | `str`: the tool, the folder, the folder to pass to `fs.write.under` (`dirOf(m)` for launchd; the folder two above it, `~/.config`, for systemd, so a fresh account's `.config`, `systemd` and `user` are made), and the job's file (`<label>.plist` or `<label>.service`) |
| `svc.serviceUnit(spec)`, `svc.timerUnit(spec)` | the files `install` writes on systemd: the `.service` text, and the `.timer` text or `null` with no schedule (on macOS, `launchdPlist` gives the plist) |
| `svc.readLaunchdPrint(label, text)`, `svc.readSystemdShow(label, text)` | `Status \| IoError`: what `status` reads from the tool's answer |
| `svc.bootstrap_tries` | `int` (4): how many times `install` tries `launchctl bootstrap` on macOS before it gives up, for a caller's preview |

1. A `Spec` has `label`, `program` (an absolute path, run with `args:`
   and no shell), at most one of `every_s:` (seconds), `calendar:` (a
   list of `svc.Calendar(minute:, hour:, day:, weekday:, month:)`, each
   field null for every value, weekday 0 and 7 Sunday) and `keep_alive:`
   (restart it whenever it exits; systemd waits 10 s, as launchd does;
   `restart_wait_s:` sets that wait, launchd `ThrottleInterval` and
   systemd `RestartSec=`, only with `keep_alive`),
   and `run_at_load:`, `stdout:`, `stderr:` (absolute paths it appends
   to; launchd's default is /dev/null, systemd's the journal),
   `working_dir:` and `environment:`, a list of `(name, value)`.
   **Environment values are written in clear into the job's file on
   disk** (mode 0600 when there are any, else 0644): never put a secret
   there; let the job read it from the keychain or a file only the user
   can read. Its priority: `nice:` (0 to 19, null for the manager's 0;
   launchd `Nice`, systemd `Nice=`), `process_type:` (`.standard`,
   `.adaptive` or `.interactive`, launchd's `ProcessType`, no systemd line;
   there is no `.background`, which stalls our jobs on a busy Mac) and
   `low_priority_io:` (launchd `LowPriorityIO`, systemd
   `IOSchedulingClass=idle`; off unless a trial shows the job still
   completes on the loaded Mac). systemd only (item 6): `credentials:`
   (names imported with `ImportCredential=<name>`, one line each),
   `max_run_s:` (1 to 604800, `TimeoutStartSec=<n>s`, so a hung run
   can't hold back its timer; not with `keep_alive`), `jitter_s:` (1 to
   86400, `RandomizedDelaySec=<n>s` in the timer; only with `every_s` or
   `calendar`), `catch_up:` (`Persistent=true` in the timer, a calendar
   time missed while the host was off runs at boot; only with
   `calendar`) and `time_zone:` (an IANA name written after each
   `OnCalendar=` time, as `*-*-* 08:00:00 America/New_York`; only with
   `calendar`, not with `run_at_load`; svc reads no tz database:
   systemd drops an `OnCalendar=` line whose zone it doesn't know, so the timer, which then has no trigger, fails to load and install's `systemctl enable --now` fails; `check` refuses `time_zone` with `run_at_load`, whose `OnBootSec=1s` would keep that timer loading.). A credential's name, never its
   secret, is in the Spec and the unit. A name is imported from this
   user's manager (`user@<uid>.service`), so every unit of the uid can
   import what that manager holds; so no such drop-in belongs on a user
   that a build host's sandbox runs untrusted code as.
2. `check` refuses, as a `SpecError`: a label that is not 1 to 200 of
   `A-Z a-z 0-9 . _ -` or starts with `.` or `-`, a program or log path
   that is not absolute or not in plain form (an empty, `.` or `..` part,
   or a trailing `/`, which systemd refuses or ignores; `/` itself only
   as a `working_dir`), a program path
   holding a quote or a backslash (systemd refuses it), a control
   character or U+FFFE or U+FFFF in any text (a launchd plist, XML 1.0,
   cannot hold the last two; refused for systemd too; `launchdPlist`
   takes a line feed or carriage return in an argument, item 6), an environment
   name that is not `[A-Za-z_][A-Za-z0-9_]*` or is given twice, a
   `stdout`, `stderr` or `working_dir` ending in `\` or a space (a unit
   file can't hold one), a calendar time with both `day` and `weekday`
   (launchd runs on either, systemd only on both), more
   than one of `every_s`, `calendar` and `keep_alive`,
   `restart_wait_s` without `keep_alive`, a credential name that is not
   1 to 64 of `A-Z a-z 0-9 . _ -` (no glob, no `/`) or is given twice,
   `max_run_s` with `keep_alive`, `jitter_s` without `every_s` or
   `calendar`, `catch_up` without `calendar`, and a `time_zone` that is
   not 1 to 64 of `A-Z a-z 0-9 _ + - /` with no empty part (no leading,
   trailing or double `/`) or comes without `calendar` or with
   `run_at_load`. `install`,
   `remove`, `status` and `kick` check the label before they run anything.
3. `fs.write.under(dir)` covers `dir` while it is missing, and a grant of a
   folder above it covers the folders below it, so `install` and `remove`
   make every missing folder from the grant's folder down to `dirOf(m)`, one
   at a time, and `remove` then finds nothing to delete (`svc.grantOf(m)`
   is the grant that does this on a fresh account). A
   missing folder the grant does not reach gives a `SandboxError` that says
   to make it first with `fs.makeDirs(svc.dirOf(m))`, or to grant
   `svc.grantOf(m)`.
   On macOS the plist is in plutil's layout, at
   `<dir>/<label>.plist`, and the job is `gui/<uid>/<label>`: `install`
   runs `launchctl enable`, `bootout`, then `bootstrap`. A bootout can
   return before launchd is done with a running job, so it asks `launchctl
   print` until the job is gone (up to 1,000 times; the package holds no
   clock) and tries a failed bootstrap `svc.bootstrap_tries` times (4), about a second (200
   prints) apart. On Linux it first asks `systemctl --user is-enabled`
   of `<label>.timer` and `<label>.service`, and refuses with an
   `IoError` that says how to unmask it when either is `masked` (a link
   to /dev/null in the user's config folder: `systemctl --user unmask`)
   or `masked-runtime` (one under /run: `systemctl --user unmask
   --runtime`): a mask is someone's stop, and writing the unit over
   the link, or into the config folder above the /run one, would lift
   it. The config folder outranks /run, so while a unit file of that
   name is there a runtime mask does not apply, and `is-enabled` says
   the file's state, not `masked-runtime` (checked on
   systemd 255). `remove` asks the same first and
   refuses only `masked`, before it stops, disables or deletes
   anything, since deleting that link would lift the mask. A runtime
   mask is no refusal: stop, disable and the deletes in the config
   folder leave the /run link, and the unit reads `masked-runtime`
   after (the same run), so the stop holds. Then `install`
   stops and disables the old units and
   checks with `systemctl show` that they are inactive and not enabled,
   then writes `<label>.service`, and `<label>.timer` for a schedule
   (`OnBootSec=<every_s>` and `OnUnitActiveSec`, or `OnCalendar`, with
   `OnBootSec=1s` for a job's `run_at_load`; never
   `OnActiveSec=`, which systemd 255 re-arms on each `daemon-reload`, so
   a job ran again on every reload), with each word
   of the command quoted, `%` doubled and the command line starting
   with `:` (`ExecStart=:"<program>" ...`), so systemd expands no
   specifier and no variable, in `argv[0]` either; then `daemon-reload` and `enable --now`
   of the timer, or of the service for `keep_alive`. For an `every_s`
   job, `systemctl --user --no-block start <label>.service` follows the
   timer's enable: its first run, at install, `run_at_load` or not,
   which anchors `OnUnitActiveSec` (a timer with no run to count from may
   never fire where the user manager reloads often). After a reboot it
   runs at boot + `every_s`. A calendar job's install starts no run. Every `systemctl` run gets `XDG_RUNTIME_DIR` from
   `runtime_dir` and nothing else of this program's environment.
4. `status` on macOS reads `launchctl print gui/<uid>/<label>`, which
   has no machine format: only the job's own top-level `state`, `pid`,
   `last exit code` (`78: EX_CONFIG` is 78, `(never exited)` null) and
   `runs` lines. Exit 113 is a job launchd does not have (`loaded`
   false). An answer it cannot read, such as no header naming the job,
   no closing `}`, no `state`, a field twice or a value that is not a
   number, is an `IoError` that names the line, never a `Status` of
   zeros. On Linux it reads `systemctl --user show <label>.service
   --property=LoadState,ActiveState,SubState,MainPID,ExecMainCode,ExecMainStatus`:
   `state` is `ActiveState (SubState)`, `last_exit` is the exit status
   when the program exited (a signal gives null), and `runs` is null.
5. `start` runs a job once more and waits for that run, where `kick`
   kills a running copy and returns at once. It answers with a run that
   began after the call, so the run reads whatever the caller changed
   first: a run already going when it is called may have begun before,
   so `start` waits for that one to end, then starts its own. On Linux it
   reads `InvocationID` with `status`'s properties, runs `systemctl
   --user --no-block start <label>.service`, then reads until the id
   differs from the one before the start and `ActiveState` is `inactive`
   or `failed`. On macOS it reads `runs`, runs `launchctl kickstart
   gui/<uid>/<label>` without `-k`, then reads until `runs` has passed
   that count and the state is `not running` again (launchd counts a run
   as it spawns it, so `spawn scheduled` and `xpcproxy` are a run still
   starting); a run going or starting before the call is waited for the
   same way. A run the job's own timer began
   after the last read before the start answers as well. It reads 50 ms apart at first,
   doubling to 1 s. It gives the `Status` read when the run had ended
   (`last_exit` is that run's exit status, null for a signal); a
   `TimedOutError` naming the last state read when `timeout_ms` passes
   first, with the run left going (the next `start` waits for it); or the
   `IoError` the tool or its answer gave. It is for jobs that end: a
   `keep_alive` job never does, so `start` waits out its timeout. On
   Linux the unit must stay loaded between runs, as a timer's service or
   an enabled unit does (every job `install` writes with a schedule,
   `keep_alive` or `run_at_load`); systemd unloads an unreferenced unit
   when it ends, its `InvocationID` then reads empty, and `start` times
   out.
6. The systemd-only fields on macOS: `launchdPlist`,
   and so `install` on launchd, applies `check`'s rules but one: it
   takes a line feed or carriage return in an argument, which a plist
   holds and a unit's `ExecStart=` can't (a `/bin/sh -c` script of
   several lines). It refuses with a `SpecError` a field whose
   loss would change what the job does or when it runs: `credentials`
   (launchd imports none; a Mac job reads its secret from the keychain
   or OpenBao) and `time_zone` (`StartCalendarInterval` has no zone, so
   the hour would move with the Mac's own). It leaves out a field whose
   loss costs only a bound, a spread or a catch-up after power-off:
   `max_run_s` (launchd.plist(5): `TimeOut` "is no longer
   implemented"), `jitter_s` (launchd coalesces timers itself) and
   `catch_up` (launchd already runs a time missed asleep, at wake). A
   job with a Linux unit and a Mac plist builds its two Specs apart.

## Jobs: the `lsc/jobs` package (`lsc doc jobs`)

`lsc/jobs` is a durable job queue on River's design: one server keeps the jobs in an append-only log, workers on any
host lease jobs from it over HTTP and run them, and callers enqueue them.
**A job runs at least once.** A worker that dies mid-run, or a lease the
server takes back, means the job runs again, so a body names each side
effect by `job.key()`, the same on every attempt: a forge comment's
marker, an HTTP `Idempotency-Key`, or a file made with `createNew: true`.
A second run then writes nothing twice. The server and the worker run
native only.

A caller enqueues a job and a worker runs it. The test checks this
example, but does not run it, since it needs a running server:

```lsc-check
import lsc/jobs

// Kind `note.write`'s body: one file per job, named by `job.key()`, so a
// second run of the same job writes nothing twice.
struct Notes impl jobs.Runner:
  units: List<str>
  dir: str

  fn runJob[proc, fs, clock, env](self, job: jobs.JobCtx) -> jobs.Outcome | IoError:
    made <= fs.writeText(self.dir + "/" + job.key(), job.args + "\n", createNew: true)
    if made is IoError and not (made is ExistsError): return made
    jobs.Done()

  fn ended[fs, clock](
    self
    job: jobs.JobCtx
    outcome: jobs.Outcome | null
    recorded: bool
  ) -> null | IoError:
    null

fn main[net, clock, task, proc, fs, env, log]() -> null | IoError:
  home = env.homeDir()!
  // The caller's token, from a file only this user reads: never argv, a
  // log or output.
  text <= fs.readTextStrict(home + "/.config/jobs-demo/token")
  c = jobs.Client(url: "http://127.0.0.1:8492", token: Secret(text!.trim()))
  req = jobs.EnqueueRequest(
    kind: "note.write"
    queue: "host/demo"
    args: "{\"text\":\"hello\"}"
    unique: jobs.Unique(key: "hello", preset: .once)
  )
  q <= jobs.enqueue(c, req, 30_000)
  if q is jobs.EnqueueError:
    log.error("not enqueued: " + q.message)
  else:
    log(f'job ${q.id}, deduped: ${q.deduped}')
  cfg = jobs.WorkerConfig(
    client: c
    host: "demo"
    queues: ["host/demo"]
    kinds: ["note.write"]
    slots: 4
    state_dir: home + "/.local/state/jobs-demo"
    binary: null
  )
  await jobs.work(cfg, Notes(units: [], dir: home + "/notes") as jobs.Runner)!
  null
```

The queue's rules are pure functions, so a program can ask them
directly: what a follower's backstop does from what it read (item 8), a
retry's wait and a unique key:

```lsc
// run: lsc run --dev main.lsc
import lsc/jobs

fn main():
  t = 1_763_740_800_000
  unit = "bike.pny.lsc-fleet"
  live = jobs.WorkerFile(written_ms: t - 20_000, host: "mac", units: [unit], proto: 1)
  seen = jobs.Seen(
    now_ms: t
    unit: unit
    worker: live
    record: null
    last_ok_ms: t - 600_000
    stale_alarm_ms: null
    owed: false
  )
  print(jobs.decide(seen).line)
  print(jobs.decide(jobs.Seen(...seen, owed: true)).line)
  print(jobs.decide(jobs.Seen(...seen, last_ok_ms: t - 1_900_000)).line)
  print(jobs.decide(jobs.Seen(...seen, worker: jobs.WorkerFile(...live, units: []))).line)
  print(jobs.decide(jobs.Seen(...seen, worker: null)).line)
  open = jobs.UnitRecord(
    job_id: 41
    enqueued_ms: t - 3_000
    timeout_ms: 1_200_000
    written_ms: t - 2_000
    state: .open
  )
  print(jobs.decide(jobs.Seen(...seen, record: open)).line)
  dead = jobs.decide(jobs.Seen(...seen, worker: jobs.WorkerFile(...live, written_ms: t - 900_000)))
  print([dead.run, dead.why == .stale])
  print(dead.alarm?.subject ?: "no alarm")
  print([jobs.backoffMs(1, null, 0), jobs.backoffMs(2, null, 0), jobs.backoffMs(3, null, 100)])
  print([jobs.backoffMs(5, null, 0), jobs.backoffMs(5, 300, 0)])
  print(jobs.uniqueKey("unit", jobs.Unique(key: unit), t))
  print(
    jobs.uniqueKey("report", jobs.Unique(key: "daily", preset: .once, period_s: 86_400), t + 5_000)
  )
```

```output
backstop bike.pny.lsc-fleet: exit: the worker is live, nothing is owed, last success 10 min ago
backstop bike.pny.lsc-fleet: run: a run is owed
backstop bike.pny.lsc-fleet: run: the last success was 31 min ago (backstop)
backstop bike.pny.lsc-fleet: run: the worker doesn't list bike.pny.lsc-fleet (triggers off)
backstop bike.pny.lsc-fleet: run: no jobs worker on this host
backstop bike.pny.lsc-fleet: run: trigger job 41 is open
[true, true]
jobs worker is dead or refused: bike.pny.lsc-fleet is on today's cadence
[1000, 16000, 89100]
[625000, 300000]
4:unit:u:-:bike.pny.lsc-fleet
6:report:u:1763683200000:daily
```

| Call | Returns |
| --- | --- |
| `jobs.enqueue(client, req, timeout_ms)` | `Queued \| EnqueueError`, waits; needs `net` and `clock`: `Queued` has `id` and `deduped`; tries again 0.5, 1, 2 ... up to 10 s apart until `timeout_ms` (at most an hour) has passed, on a failed call or an answer of 429 or 5xx; any other refusal is an `EnqueueError` at once (item 4) |
| `jobs.work(cfg, runner)` | `null \| IoError`, waits; needs `net`, `clock`, `task`, `proc`, `fs`, `env` and `log`: leases and runs jobs until `cfg.binary` changes, then returns once no job is running; an `IoError` only when `cfg.state_dir` can't be made (item 5) |
| `jobs.serve(cfg)` | `null \| IoError`, waits; needs `fs`, `clock`, `random`, `listen`, `task` and `log`: the server (item 7) |
| `jobs.checkConfig(cfg)` | `null \| InvalidError`: what `serve` refuses before it binds anything |
| `jobs.backstopBegin(b, owed)`, `jobs.backstopEnd(b, g, done)` | `Gate \| IoError`, `EndLines \| IoError`, wait; need `fs` (grant `fs.under(b.dir)`), `clock` and `proc` (grant `proc.only(b.po)`), and `env`, optional: with it, and no `b.env`, po gets this program's PATH and HOME; without either, an empty environment, which po refuses for want of HOME (item 8) |
| `jobs.decide(seen)` | `Decision`: `run`, `why`, `job_id`, `alarm` and `line`, the backstop's rule, with no I/O |
| `jobs.backoffMs(attempt, max_backoff_s, jitter_permille)` | `int`: the wait before a retry, in ms (item 3) |
| `jobs.uniqueKey(kind, unique, now_ms)` | `str`: the key a unique enqueue is deduped on (item 3) |
| `jobs.parseUrl(url)` | `(str, int) \| IoError`: a `Client`'s `http://host:port` as a host and a port |

1. A job's state is one of River's: it waits as `scheduled` (until its
   `run_at_ms`), `available`, or `retryable` (until its backoff ends);
   runs as `running`; and ends as `completed`, `cancelled` or
   `discarded`. The server prunes a completed or cancelled job a day
   after it ends (`keepDoneMs()`), and a discarded one after a week
   (`keepDiscardedMs()`), looking at most once a minute.
2. Outcomes are values. A body returns `jobs.Done(note:)`,
   `jobs.Retry(message:)`, `jobs.Cancel(reason:)` or `jobs.Snooze(ms:)`;
   an `IoError` it returns is a `Retry` with its message, and nothing a
   body does stops the worker. `Done` completes the job. `Retry` makes it
   `retryable` after its backoff, or `discarded` once it has run
   `max_attempts` times. `Cancel` cancels it. `Snooze` schedules it `ms`
   later and takes back the attempt. A job that `lsc-jobs cancel` asked to
   stop ends `cancelled` on a `Retry` or a `Snooze` too.
3. A `jobs.Kind(name:, timeout_ms:, max_attempts:, max_backoff_s:)`
   gives each run's deadline (no default), the runs before a discard (10
   by default, at most 1,000) and the most a retry waits, in seconds
   (null for no cap). A retry waits River's `attempt^4` seconds, give or
   take 10% (`jitter_permille`, -100 to 100, which the server draws),
   capped at `max_backoff_s` after the jitter, so a kind that stands in
   for a timer never waits longer than the timer did. A
   `jobs.EnqueueRequest(kind:, queue:, args:, unique:, run_at_ms:)`
   carries data, never code: `args` is JSON text the kind decodes and
   checks, and `queue` is `"default"` unless given. With `unique:
   jobs.Unique(key:, preset:, period_s:)`, an enqueue whose key a job
   holds answers that job's id with `deduped: true`. `.coalesce`, the
   default, counts a job that waits: a burst of enqueues makes one job,
   one during a run makes one more after it, and a fetch never leases a
   coalesce job while another of its key runs. `.once` counts a job in
   any state until it is pruned: an idempotent enqueue. `period_s` makes
   the key one a period of that many seconds from the epoch. A dedupe
   onto a `retryable` job makes it `available` at once.
4. A `jobs.Client(url:, token:)` names the server, `http://<host>:<port>`
   on loopback or the tailnet (no TLS: the tailnet carries it), and the
   caller's token as a `Secret<str>`, which goes only into each request's
   `Authorization` header. Read it from a credential file or the keychain;
   never put it in argv, a log or a file in git. The server answers an
   enqueue once its log has synced it, so a `Queued` job survives a crash,
   and with a unique key a try after one that did commit is a dedupe, not
   a second job. The caller logs an `EnqueueError`; where the work also
   has a timer, its backstop (item 8) does the work if the job never came.
5. A `jobs.WorkerConfig` has `client`; `host`, whose queue is
   `host/<host>`; the `queues` and `kinds` it fetches; `slots`, the jobs
   it runs at once (1 to 64); `state_dir`, `~/.local/state/jobs` on the
   fleet, for the worker file and the unit records the backstop reads;
   and `binary`, the installed binary, whose change of size, modified
   time or inode makes `work` return so the service manager starts the
   new build (null for never). Its waits default to a 15 s long-poll
   fetch (`wait_ms`, which the server holds to its own
   `fetch_wait_most_ms`), a heartbeat every 10 s (`beat_ms`), a 20 s
   cut-off (`cut_off_ms`) and reconnects from 1 s doubling to 30 s
   (`reconnect_first_ms`, `reconnect_most_ms`). A `Runner` has `units`,
   `runJob(job)` and `ended(job, outcome, recorded)`: a worker runs only
   the kinds compiled into it, and passes each only the grants it names.
   For each leased job the worker asks the server to start it
   (`/v1/start`, tried again twice when the server is busy or doesn't
   answer), and the body runs only on an `ok` answer: `cancel` reports
   `Cancel` without running it, and `lost` drops it. Then a heartbeat
   goes every `beat_ms`. It cancels the body at the kind's `timeout_ms`
   (reported `Retry`), when a heartbeat answers that the job was
   cancelled (reported `Cancel`) or taken back (nothing reported), and
   when no heartbeat has been answered for `cut_off_ms` (nothing
   reported). The server takes back a running job whose heartbeats stop
   for 30 s (`leaseMs()`), or that runs past its `timeout_ms` plus 30 s:
   a job whose run started goes back to `available` with no backoff, or
   to `discarded` when it is out of attempts. A lease whose run never
   started (no `/v1/start` answered) ends after 10 s
   (`startWindowMs()`): the job is available again with no attempt
   counted, and a late start from the worker that held it gets `lost`.
   `ended` runs after the report, with the outcome as reported (null
   when none was) and whether the server took it. A `JobCtx` has `id`,
   `kind`, `queue`, `args`, `attempt` (from 1), `max_attempts`,
   `timeout_ms`, `created_ms` and `key()`, which is `job-<id>`.
6. `jobs.HostKinds(manager:, units:, state_dir:, po:)` is the `Runner`
   of a fleet host's worker. A `unit` job (`jobs.unit_kind`), whose args
   are `{"unit": "<label>"}`, starts one of the host's own units, one in
   `units`, through `lsc/svc`: it writes the unit's record
   (`<state_dir>/<label>`, a `jobs.UnitRecord`) `open` first, waits for a
   run already going, then starts a new run and waits for it within the
   job's timeout. It reports `Done` when that run exited 0 and the run's
   own backstop didn't write `ok: false` for this job into the record,
   else `Retry` with why; a unit not in `units` is a `Retry` too.
   HostKinds also runs the `ping` kind (`jobs.ping_kind`: `Done` at once)
   and, where `po` (the mail tool) is set, the discard and flood notices.
7. A `jobs.ServeConfig` names the `state_dir` (the log and the admin
   socket `<state_dir>/admin.sock`; mode 0700), the `worker_port` (the
   worker API, `POST /v1/...`) and `forge_port` (`POST /forge`, the
   forge's webhook) on 127.0.0.1, the `credentials_dir` (one file per
   caller holding its token, as systemd's `LoadCredentialEncrypted=`
   puts them in `$CREDENTIALS_DIRECTORY`), the `repo` and `branch` whose
   events count, the `followers`, the `callers`, the `kinds` callers may
   enqueue, the `notices_queue` (a worker with `po`), the
   `package_owner`, `enqueues_per_minute` (600 a caller by default, the
   forge route's included; past it an enqueue is refused 429 and the
   caller's `owner` hears once an hour), and `fetch_wait_most_ms`, the
   longest it holds a fetch waiting for a job (15 s by default; then it
   answers with no jobs and the worker asks again). A
   `jobs.Caller(name:, host:, queues:, kinds:, owner:)` is a token, read
   from `<credentials_dir>/<name>`: `host` lets a worker lease from
   `host/<host>` and `queues` from shared queues, and `kinds` are what
   it may enqueue. The server keeps each token's sha256 only; a caller
   with no credential file is left out (its calls get 401, and the start
   line names it), and one under 16 bytes stops the start. A
   `jobs.Follower(unit:, host:, owner:, timeout_ms:, max_backoff_s:,
   max_attempts:, on_push:, on_release:)` is a host's existing unit that
   a forge event starts: a push to `branch` (`on_push`), or a release
   published or updated to full, not a draft or a prerelease
   (`on_release`), enqueues a `unit` job for it in `host/<host>`,
   coalesced on its label. The event is a hint, trusted for nothing
   else. The server answers each change only once its log has synced it,
   and answers a waiting fetch the moment a job is available. A job
   discarded out of attempts mails its follower's `owner`, or the
   `package_owner`, through a notice job, at most once an hour per owner
   and follower (or kind), with the count; a discarded `ping` or notice
   job is only logged. The model also holds periodic schedules
   (`Schedule`, `Calendar` in UTC, `schedulesDue`); v1's server runs
   none. The server from a unit:

   ```lsc-check
   import lsc/jobs

   // One caller that enqueues `note.write` and works host `demo`'s queue,
   // and one follower: host `demo`'s unit, started by a release going full.
   fn config(credentials_dir: str) -> jobs.ServeConfig:
     jobs.ServeConfig(
       state_dir: "/var/lib/jobs-demo"
       worker_port: 8492
       forge_port: 8491
       credentials_dir: credentials_dir
       repo: "org/demo"
       branch: "main"
       followers: [
         jobs.Follower(
           unit: "bike.pny.demo-follow"
           host: "demo"
           owner: "demo-owner"
           timeout_ms: 600_000
           max_backoff_s: 300
           on_release: true
         )
       ]
       callers: [jobs.Caller(name: "demo", host: "demo", kinds: ["note.write"], owner: "demo-owner")]
       kinds: [jobs.Kind(name: "note.write", timeout_ms: 60_000)]
       notices_queue: "host/demo"
       package_owner: "demo-owner"
     )

   fn main[env, fs, clock, random, listen, task, log]() -> null | IoError:
     // systemd's LoadCredentialEncrypted= puts each caller's token here.
     dir = (
       env.getRaw("CREDENTIALS_DIRECTORY")?.textLossy()
       ?: return InvalidError(message: "no $CREDENTIALS_DIRECTORY: run it from its unit")
     )
     cfg = config(dir)
     bad = jobs.checkConfig(cfg)
     if bad is InvalidError: return bad
     await jobs.serve(cfg)!
     null
   ```

8. The backstop (backstop.lsc) turns a follower's own timer into a
   30-minute backstop. The follower keeps its timer unit; each run calls
   `backstopBegin` before its work and `backstopEnd` after it, with a
   `jobs.Backstop(unit:, dir:, host:, owner:, sender:, po:)`: `dir` is
   the worker's `state_dir`, and `owner` the mail-tool mailbox an alarm goes to
   (`none` logs each alarm and mails nothing). `owed` is the tool's own
   test that a run is owed now. `backstopBegin` reads the worker file,
   the unit's record, `<unit>.last` (the last success), `<unit>.failed`
   and the host's last alarm, and `decide` lets the run exit (`run:
   false`, why `.quiet`) only when the worker is live (its file
   rewritten within a minute and listing the unit), nothing is owed, the
   last run didn't fail and one succeeded within 30 minutes. A trigger
   job open in the record (`.job`) always runs, and this run answers it.
   No worker file (`.no_worker`), triggers off (`.switched_off`) and a
   file over a minute old (`.not_live`) keep today's cadence; a file
   over 10 minutes old or one that can't be read (`.stale`), and a
   record that can't be read (`.bad_record`), also mail the owner, at
   most once an hour per host. `backstopEnd` takes a
   `jobs.RunFound(succeeded:, found_work:, work_since_ms:, detail:)`,
   from the tool's own success test: it stamps `<unit>.last` on a
   success and writes `<unit>.failed` on a failure (so a failing
   follower keeps today's cadence until a run succeeds), writes the
   outcome into an open job's record (the worker reports `Retry` for
   `ok: false`, whatever the exit status), and mails a `MISS` when a
   backstop run found work that no trigger job has in hand a minute
   later. A mail that fails is a log line, never an error. The mail tool needs
   HOME: grant `env` (it then gets this program's PATH and HOME, or the
   account's home where HOME is unset or empty), or set
   `Backstop(env: ...)`, which `jobs.poEnv(env_list, home)` builds by
   adding HOME to a list that has none. With neither, the tool runs with an
   empty environment and every alarm fails ("no home directory"), as the
   Mac's did on Nov 25 2026. A follower's timer run:

   ```lsc-check
   import lsc/jobs

   // The tool's own work, and its own success test.
   fn follow[proc, fs, clock]() -> jobs.RunFound:
     jobs.RunFound(succeeded: true, found_work: false, detail: "nothing new")

   // A follower's timer run: ask the backstop first, and exit when the live
   // worker's trigger will start the next run.
   fn main[env, fs, clock, proc, log]() -> int in 0..255:
     home = env.homeDir() catch ""
     b = jobs.Backstop(
       unit: "bike.pny.demo-follow"
       dir: home + "/.local/state/jobs"
       host: "demo"
       owner: "none"
       sender: "demo-follow"
       po: "/usr/local/bin/po"
     )
     g <= jobs.backstopBegin[fs.under(b.dir), clock, proc.only(b.po), env](b, false)
     if g is IoError:
       log.error("backstop: " + g.message)
       return 1
     log(g.decision.line)
     for line in g.lines:
       log(line)
     if not g.decision.run: return 0
     done <= follow()
     ended <= jobs.backstopEnd[fs.under(b.dir), clock, proc.only(b.po), env](b, g, done)
     if ended is IoError:
       log.error("backstop: " + ended.message)
       return 1
     for line in ended.lines:
       log(line)
     if done.succeeded: return 0
     1
   ```

9. `lsc-jobs triggers off [<follower>]` is the queue's kill switch: the
   worker files stop listing the follower (every follower, with no name),
   and each one's backstop runs on its own timer within a minute
   (`.switched_off`), with no alarm. `lsc-jobs triggers on [<follower>]`
   turns them back on, and `lsc-jobs triggers` lists them. On the server it runs as the server's user:

   ```sh
   sudo -u lsc-jobs /usr/local/lib/jobs/lsc-jobs triggers off [<follower>]
   ```

   Under sudo it fails closed (`jobs.sudoRefusal`): a caller other than
   root, such as a service account through a sudoers rule,
   runs only `triggers
   off|on [<one follower>]` and `help`, and root runs the rest. The same
   command runs the server (`serve`) and a host's
   worker (`work <host>`), lists jobs (`ls`), cancels or retries one,
   and sends one `ping` job to a host's worker and waits for it.

## System log: the `lsc/oslog` package (`lsc doc system`)

`lsc/oslog` reads the system log as records: on macOS by running Apple's
`/usr/bin/log` with `--style ndjson`, on Linux the systemd journal's
`/usr/bin/journalctl` with `-o json`. Both give one `oslog.Entry`. The
package holds `proc` and `clock` (for `nextEntry`'s deadline), and its
importer grants both, `proc` narrowed to the one tool, so it can run
nothing else. The test checks this
example, but does not run it:

```lsc-check
import lsc/oslog

fn main[proc, clock, log]() -> null | IoError:
  // a host health check's fseventsd query: an hour of fseventsd's client lines.
  q = oslog.Query(
    os: "darwin"
    level: "default"
    predicate: "process == \"fseventsd\" AND eventMessage CONTAINS \"fsevent_add_client\""
    last_ms: 3_600_000
  )
  got <= oslog.show[proc.only("/usr/bin/log")](q, timeout_ms: 90_000)
  for e in got!:
    log(f'${e.time_ms} ${e.process}[${e.pid ?: -1}] ${e.level}: ${e.message}')
  // The journal's error lines of one unit, as they come, for a minute.
  errors = oslog.Query(os: "linux", level: "error", units: ["ssh.service"])
  started <= oslog.stream[proc.only("/usr/bin/journalctl")](errors)
  mut f = started!
  until = clock.monoMs().add(60_000, saturate)
  while clock.monoMs() < until:
    left = until.sub(clock.monoMs(), saturate)
    e <= now f.nextEntry(timeout_ms: if left > 0: left else: 0)
    if e is oslog.Entry:
      log(e.message)
    elif e is End:
      break
    elif e is not TimedOutError:
      // Stop the tool before giving up: an error's stop may be unfinished,
      // and a stop that fails is said too.
      stopped_too <= now f.stop()
      if stopped_too is IoError:
        return OtherIoError(message: e.message + "; and the stop: " + stopped_too.message, path: "")
      return e
  stopped <= now f.stop()
  stopped!
  null
```

| Call | Returns |
| --- | --- |
| `oslog.show[proc](q, timeout_ms: t)` | `List<Entry> \| IoError`, oldest first: `log show` or `journalctl` run to its end. `timeout_ms:` is required and bounds the whole run, as `proc.output`'s does (`log show --last 1h` has taken 90 s); `max_bytes:` caps its output, 64 MiB by default |
| `oslog.stream[proc](q)` | `Follow \| IoError`: `log stream` or `journalctl -f -n 0`, from now |
| `e <= now f.nextEntry[clock](timeout_ms: t)` | `Entry \| End \| IoError`: the next record; `TimedOutError` when none came within `t` ms, which bounds the whole call (an error's stop included), and the stream has not ended; `InvalidError` for a `t` below 0, and the stream runs on |
| `stopped <= now f.stop()` | `null \| IoError`: SIGTERM, SIGKILL 2 s later, and a wait; `TimedOutError` if the tool still hasn't exited 2 s after that. On an ended stream, null, or the failure of the last try to stop the tool, after trying again |
| `oslog.showArgs(q)`, `oslog.streamArgs(q)` | `List<str> \| InvalidError`: the tool's arguments, which `show` and `stream` pass |
| `oslog.parseAll(os, tool, text)`, `oslog.parseLine(os, tool, n, line)` | the records of output already read, `List<Entry>` or `Entry \| null`, or an `InvalidDataError` |
| `oslog.toolOf(q)`, `oslog.thisOs()` | `str`: the tool `q` runs; `"darwin"` or `"linux"` |

1. A `Query` takes `level:`, required: the least severe level kept,
   `"debug"`, `"info"`, `"default"`, `"error"` or `"fault"` (syslog
   priorities 7, 6, 5, 3 and 2). On Linux most services write at info, so
   `"default"` (notice and above) leaves their ordinary lines out. Its
   other fields have defaults: `os:` (this program's, `"darwin"` or
   `"linux"`), `tool:` (empty: `/usr/bin/log` or `/usr/bin/journalctl`; a
   test passes a fake), `predicate:` (darwin, an NSPredicate as `log
   --predicate` takes it), `units:` (linux, each `-u`), `matches:` (linux,
   each `FIELD=value`, where a field is upper-case letters, digits and
   `_`, so no match can be read as an option such as `--vacuum-time=1s`;
   they follow a `--`), and for `show` alone, one of `last_ms:` (on
   darwin written `2d`, `1h`, `90m`, or else whole seconds rounded up,
   `2s`) and
   `start_ms:` (milliseconds since 1970; the tool takes whole seconds,
   and `show` drops the records before `start_ms` itself). `show` with
   neither would read the whole log, and is refused. An option of the
   other OS, an unknown level or OS, or `last_ms:` on a stream, is an
   `InvalidError` that names the tool, and nothing runs.
2. On darwin, `"info"` and `"debug"` add `log show`'s `--info` and
   `--debug` and `log stream`'s `--level`; `"error"` and `"fault"` add
   `messageType == error OR messageType == fault` (or the fault alone) to
   the predicate, as `(predicate) AND (...)`. On linux, each but
   `"debug"` is `-p <priority>`; `"debug"` passes no `-p`, so an entry
   with no `PRIORITY` field stays. The journal is read with `--all`, so a
   field over 4096 bytes comes whole rather than as `null`, and with `-q`:
   a user outside the `systemd-journal` group, who sees only their own
   entries, gets no hint saying so, just fewer entries.
3. An `Entry` has `time_ms` (milliseconds since 1970), `process`,
   `pid` (`int | null`), `subsystem`, `level`, `priority`
   (`int in 0..7`), `message` and `raw`, a `Map<str, str>` of every other
   field, a string as it is and any other value as its JSON text. A
   field an `Entry` field changed stays in `raw` too, so nothing of the
   record is lost: macOS's `timestamp` (microseconds and zone),
   `processImagePath` (the whole path) and `messageType` (its case), the
   journal's `__REALTIME_TIMESTAMP` (microseconds), and a journal value
   written as an array of bytes or of repeated values. Only `processID`,
   `subsystem` and `eventMessage` (macOS) and `_COMM`, `_PID`,
   `_SYSTEMD_UNIT`, `PRIORITY` and `MESSAGE` (Linux), which a field holds
   unchanged, are left out.

   | Field | macOS (`log`) | Linux (`journalctl`) |
   | --- | --- | --- |
   | `time_ms` | `timestamp`, `2026-11-09 05:46:55.788421-0500` | `__REALTIME_TIMESTAMP`, in microseconds |
   | `process` | the last part of `processImagePath` (`kernel` for the kernel) | `_COMM`, else `SYSLOG_IDENTIFIER` |
   | `pid` | `processID` (0 for the kernel) | `_PID`; null where there is none, as for the kernel |
   | `subsystem` | `subsystem` | `_SYSTEMD_UNIT`, else `_SYSTEMD_USER_UNIT` |
   | `level` | `messageType` in lower case: `default`, `info`, `debug`, `error`, `fault`; `default` for a record with none, such as an activity | `emerg`, `alert`, `crit`, `err`, `warning`, `notice`, `info`, `debug` |
   | `priority` | fault 2, error 3, default 5, info 6, debug 7 | `PRIORITY`; 6 (info) for an entry with none |
   | `message` | `eventMessage` | `MESSAGE`; a value journalctl writes as an array of bytes, one that is not UTF-8, as UTF-8 with U+FFFD for each bad sequence (`raw` keeps the bytes); a field given twice, the first (`raw` keeps every value, and each must read) |

   At the levels `default`, `info` and `debug`, `log` also gives
   activity, trace and timesync events; with no `messageType` they read
   as `default` (5), and `raw`'s `eventType` tells them apart.

   A field missing from the record is `""` in `process`, `subsystem` and
   `message`.
4. Only the machine formats are read. A
   line that is not a JSON object, a missing or malformed timestamp, a
   `processID` that is not an integer, a `_PID` that is not a positive
   integer, a `PRIORITY` that is not 0 to 7, or a
   `messageType` the package doesn't know is an `InvalidDataError` whose
   message names the tool and the line, as `/usr/bin/log: line 2: not
   JSON: ...`, never a zero or a dropped record. Such a message quotes
   up to 200 bytes of the line, which is log text: a program that logs
   its errors logs that too. `log stream`'s first line, `Filtering the
   log data using ...`, empty lines, and `log`'s closing record (an
   object with `finished` and no `timestamp`, which must come last, in
   `show` and on a stream alike) hold no record. A tool that exits other than 0 is an `OtherIoError` with
   its status and its first line of standard error (`show`) or its last
   (`stream`). On a stream, a line over 1 MiB or not UTF-8 is a
   `TooLargeError` or `InvalidDataError` naming the tool and line too.
5. A `Follow` reads the tool's output as it comes. After `End` (the tool
   exited 0), an error, or `stop`, every `nextEntry` gives the same
   again. Read it until you stop it: like any child's pipe, output nobody
   reads holds the tool once about 64 KiB waits. Its standard output is
   read in turns of at most 100 ms, and its standard error drained
   between them (up to 1 MiB a turn, without waiting) and while its exit
   is awaited, so a full error pipe never holds the tool; after its exit
   the rest of standard error is read to its end, or for up to 1 s after
   the exit was seen (counted across calls) where a child of the tool's
   holds it open, and then whatever is already there to read. A last
   line with no line end counts as a line, so the error's line is the
   last the tool wrote. `timeout_ms:` bounds the whole call, blank and other
   lines that hold no record included, and the stop that an error
   starts. Once the tool closes its output, `nextEntry` waits for its
   exit within that bound (a `TimedOutError` meanwhile), and one that has
   not exited 10 s after closing it is stopped: the stream ends with an
   `OtherIoError` naming the tool. When the stream ends with an error,
   the tool gets SIGTERM, and SIGKILL 2 s later, as far as the call's
   bound allows; call `stop` to finish that: it gives null, or the
   failure of the stop after trying again. A tool that outlives
   `stop`'s SIGKILL makes `stop` give that `TimedOutError`; on a stream
   that had not ended otherwise, each later `nextEntry` then gives an
   `OtherIoError` saying so, and on one an error had ended, that error
   still. So a `TimedOutError` from `nextEntry` always means a stream
   that has not ended, with nothing yet: a live one, a closed tool's
   exit still awaited, or an exited tool's last standard error still
   being read. A
   `timeout_ms:` below 0 is an `InvalidError` and leaves the stream
   running.
6. It runs on native; the tools are macOS's and Linux's. Its tests read
   real `journalctl` output, macOS records in the field names, order and
   forms of a real macOS 27 `log show --style ndjson` capture (its values
   replaced), and hand-written ones from the fields Apple's `log --style
   ndjson` prints, and run `show` and `stream` with fake tools
   (lib/oslog/tests). `lsc run lib/oslog/harness` runs it
   against the machine's own log.

## Logging: the `lsc/log` package (`lsc doc logging`)

```lsc
// run: lsc run --dev main.lsc
import lsc/log as logger

fn main[log]() -> null | logger.LogError:
  l = logger.new().level("debug")!.with([logger.field("service", "api")])
  await l.debug("starting")
  await l.with([logger.field("port", 8080), logger.field("tls", false)]).info("listening")
  print(l.jsonLines().line("warn", "slow request")!)
  print(l.line("error", "disk \"full\"")!)
  null
```

```output
{"level":"warn","msg":"slow request","service":"api"}
level=error msg="disk \"full\"" service=api
```

On stderr, the program writes:

```text
level=debug msg=starting service=api
level=info msg=listening service=api port=8080 tls=false
```

1. `log` is the capability's name, so the package is imported under
   another: `import lsc/log as logger`. A bare `import lsc/log` is an error
   that says so. A package that depends on a copy of it grants it
   `log.stderr`: `Dep(name: "logger", path: "../log", grant: [log.stderr])`.
2. `logger.new()` is a `Logger` that writes `info` and above as text. A
   Logger is a value: each method that changes it gives a new one.
   `.level(name)` writes `name` and each level above it, of `"debug"`,
   `"info"`, `"warn"` and `"error"`; any other name gives a `LogError`
   that lists them. `.jsonLines()` writes JSON, and `.textLines()` text
   again.
3. `.with(fields)` adds fields after the Logger's own, on each line it
   writes. `logger.field(key, value)` takes a `str`, `int`, `float64`,
   `bool` or `null` value: convert another, as `int(n)` or `x.text()`.
4. `l.debug(m)`, `l.info(m)`, `l.warn(m)` and `l.error(m)` write one line
   on stderr, with `log.err`, when the Logger's level writes theirs. They
   need `log` (or `log.stderr`), and do not wait. `l.enabled(level)` tells
   whether a level is written, before building costly fields.
   `l.line(level, m)` gives the line as a str, with no capability, for
   a program that writes it elsewhere, as through a Stream's Writer.
5. A text line is `level=`, `msg=`, then each field as `key=value`, in
   order. A value that is empty, or holds a space, a control byte, `=`,
   `"` or DEL, is quoted as JSON quotes a string; a key's such bytes are
   written `_`. A JSON line is one object, its keys in the same order. A
   float is written as `x.text()` writes it; one that is not finite is a
   string in JSON (`"NaN"`, `"inf"`, `"-inf"`). A key written twice is
   written twice.
6. A line holds no time. Add one as a field: `logger.field("time",
   time.formatMs(clock.nowMs()))`, with `lsc/time` and `clock`.
7. `log.debug(x)`, the capability's operation, stays as it was: any value,
   as `print` shows it, on stderr.
8. Native and node both run it.

## Time: the clock and the `lsc/time` package (`lsc doc time`)

The `clock` capability reads the clocks and sleeps. `lsc/time` holds the
calendar, RFC 3339 text, strftime patterns, durations and time zones; it
needs no capability, reads no clock and runs the same on native and on
node. `lsc/zoneinfo` reads the system's time zones, with `fs.read`.
Times are ints, as `clock.nowMs()` gives them: an instant is milliseconds
since 1970-01-01T00:00:00Z, and a duration or a timeout is milliseconds,
as `clock.sleepMs(ms)` and every `timeout_ms:` take it, until LightScript
has units.

```lsc
// run: lsc run --dev main.lsc
import lsc/time

fn main[clock, log]() -> null | ParseError:
  start = clock.monoMs()
  await clock.sleepMs(20)
  print(clock.monoMs() - start >= 20)
  t = time.parse("2026-11-02T09:30:00-05:00")!
  print(t.strftime("%a %e %b %Y, %I:%M %p %:z"))
  d = t.date()
  print(d.weekday())
  print(d.isoWeek())
  print(d.addMonths(3).text())
  print(time.Date(year: 2025, month: 1, day: 31).addMonths(1).text())
  print(d.daysUntil(time.parseDate("2027-01-01")!))
  print(d.at(17, 0, 0, -300).format(0))
  print(time.formatDurationMs(5_400_500))
  print(time.parseDurationMs("1h30m")!)
  null
```

```output
true
Mon  2 Nov 2026, 09:30 AM -05:00
1
(2026, 45)
2027-02-02
2025-02-28
60
2026-11-02T17:00:00-05:00
1h30m0.5s
5400000
```

| Call | Returns |
| --- | --- |
| `clock.nowMs()` | `int in 0..9223372036854`, the wall clock: milliseconds since 1970, which may jump when the system's clock is set; a clock set before 1970 reads 0, and the range ends in the year 2262, so `clock.nowMs() - started` needs no overflow check (it may be negative after the clock is set back) |
| `clock.monoMs()`, `clock.monoNs()` | `int`, a monotonic clock whose origin is the boot, shared by every native or node program on the host (`lsc/time` item 5), in whole milliseconds or in nanoseconds: it never goes back, so `clock.monoMs() - start` times an interval with no overflow check; `0` when the clock can't be read |
| `time.Date(year:, month:, day:)`, `time.parseDate(s)`, `time.fromEpochDay(n)` | a calendar `Date`; `parseDate` takes `YYYY-MM-DD` and gives `Date \| ParseError` |
| `d.weekday()`, `d.dayOfYear()`, `d.daysInMonth()` | `int`: ISO 8601's weekday, Monday 1 to Sunday 7; 1 to 366; 28 to 31, the days of the `month` field |
| `d.isoWeek()` | `(int, int)`: ISO 8601's week-numbering year and week, 1 to 53 |
| `d.addDays(n)`, `d.addMonths(n)`, `d.addYears(n)` | `Date`; a month or year added keeps the day, or takes the month's last day: January 31 and one month is February 28 or 29 |
| `d.daysUntil(other)`, `d.epochDay()` | `int`: days to `other`, and days since 1970-01-01 |
| `d.compare(other)`, `t.compare(other)` | `Ordering`, so `dates.sorted()` works; a `Timestamp` by its instant alone |
| `d.text()` | `YYYY-MM-DD`; `f'${d}'` writes it too |
| `d.at(hour, minute, second, offset_minutes)` | the `Timestamp` of that time on `d` at that offset |
| `time.parse(s)`, `time.fromMs(ms)`, `time.fromNs(ns)` | a `Timestamp`: fields `ms`, `extra_ns` (0 to 999,999) and `offset_minutes` (`+05:30` is 330) |
| `t.format(digits)`; `time.formatMs(ms)`, `time.parseMs(s)` and the `Ns` forms | RFC 3339 text (`lsc doc libraries`) |
| `t.date()`, `t.hour()`, `t.minute()`, `t.second()` | the calendar fields at `t`'s own offset |
| `t.strftime(pattern)`, `d.strftime(pattern)` | `str`; a `Date` writes its midnight at UTC |
| `time.formatDurationMs(ms)`, `time.parseDurationMs(s)` | Go's `1h30m0s`, `1.5s` and `250ms`; `parseDurationMs` gives `int \| ParseError`, also takes `d` for 24 hours, and drops the sum's part of a millisecond, toward 0 |

`strftime`'s directives: `%Y` year, `%m` month, `%d` day, `%e` day padded
with a space, `%j` day of the year, `%H` and `%I` hour (24 and 12),
`%p` `AM` or `PM`, `%M` minute, `%S` second, `%N` nanoseconds (`%3N`
milliseconds, any of 1 to 9 digits), `%s` Unix seconds, `%z` `-0500`,
`%:z` `-05:00`, `%a` `Mon`, `%A` `Monday`, `%b` `Nov`, `%B` `November`,
`%u` weekday 1 to 7 from Monday, `%w` 0 to 6 from Sunday, `%V` ISO week,
`%G` its year, `%F` `%Y-%m-%d`, `%T` `%H:%M:%S`, `%R` `%H:%M`, `%%` `%`.

1. A `Timestamp` has a fixed offset, not a time zone: its calendar
   fields and `strftime` are at its `offset_minutes`, east of UTC. To
   read `t` for a user 5 hours west of UTC, write
   `time.Timestamp(...t, offset_minutes: -300)`; for a place, whose
   offset changes, `time.civil(t.ms, zone)` ("Time zones", below).
2. Dates are proleptic Gregorian, in any year: 0 is 1 BC. `text()`,
   `format` and `%Y` write a year outside 0000 to 9999 with a sign and 6
   digits or more, as `+010000`. Nothing here fails or crashes: past the
   years an int holds, arithmetic saturates.
3. `time.Date(...)` checks the month and that the day is 1 to 31; a day
   past its month's end, as February 30, counts on into the next month in
   every method, as Go's `time.Date` does, but `daysInMonth()`, which
   reads the `year` and `month` fields. `parseDate` refuses it, and
   `d.day <= d.daysInMonth()` is false for it. `==` compares the fields.
4. `strftime` writes any other text as it is, an unknown `%` directive
   included, so a mistake shows in the output and it never fails.
5. `clock.monoMs()` and `monoNs()` count the time a Mac sleeps, but not
   the time Linux suspends. In a native program their origin is the
   boot, not the program: within one boot on one host, every native
   program reads the same clock, so a reading one process writes down
   means the same instant to another, and a later reading in any process
   is never smaller. Linux reads CLOCK_MONOTONIC (runtime/linux.lsc,
   `waitClockRead`, the clock the timed waits read too) and Apple Silicon macOS mach_continuous_time
   (runtime/darwin.lsc), each shared by the whole system. A node program
   (`--target node --main`) reads `process.hrtime`, which libuv takes
   from the same two clocks (docs/m5-capabilities.md, item 4.4), so its
   readings compare with native ones on the same host; a node library
   (no `--main`) and a page read `performance.now()`, whose origin is
   their own start, so their readings mean nothing to another process. A
   process in a Linux time namespace reads CLOCK_MONOTONIC with that
   namespace's offset, so it shares the origin only within its namespace.
   Across boots and hosts the origins differ. When the clock can't be
   read, a native `monoNs` answers `0`, and `monoMs` too; lsc's node
   runtime passes `process.hrtime`'s reading on unchecked. A real reading
   is 0 only in the clock's first nanosecond (`monoNs`) or millisecond
   (`monoMs`): just after the boot, or, in a Linux time namespace, just
   after the instant its offset makes 0, which a namespace can put long
   after the boot. Outside a time namespace, `0` means "no reading"; in
   one, a `monoMs` of `0` may also be a real reading. A `monoNs` of `0`
   is what `fs.lock`, `w.next`, `proc.output` and a Reader's timed reads
   take as a clock that can't be read. On bare metal
   (`--target aarch64-none`) there is no clock: a function that holds
   `clock` is refused ("the `clock` capability needs an OS, a driver, or a
   device"), so a bare-metal program never reads `monoNs` or `monoMs`
   (compiler/lsc/bare.lsc, `bareCapability`).
   tests/clock_mono.rs, `mono_ns_has_one_origin_for_every_process_natively`,
   checks that a parent, which sleeps a second before its first reading,
   reads the clock before and after a child whose reading falls between,
   and on Linux that the test's own CLOCK_MONOTONIC brackets all three.

```lsc-error
// error: expected `int`, found `str`
// fix: `t.strftime("%Y-%m-%d")`, as the help line says: `format` takes
// the digits of the fraction.
import lsc/time

fn main[log]():
  log(time.fromMs(0).format("%Y-%m-%d"))
```

### Time zones

`time.zone(name)` gives one of the zones lsc/time embeds, on every target
and with no capability: `UTC` (also `Etc/UTC`), `America/New_York`,
`America/Chicago`, `America/Denver`, `America/Los_Angeles`,
`Europe/London`, `Europe/Berlin`, `Asia/Tokyo`, `Asia/Kolkata` and
`Australia/Sydney`. `lsc/tzdata`'s `tzdata.zone(name)` gives any of
tzdata's zones and links, embedded in a package of its own so that only a
program that imports it carries the table (about 210 KB); each call
decodes the zone, so keep the `Zone` for the instants you show.
`lsc/zoneinfo`'s `zoneinfo.load(name)` reads any zone from the system's
tzdata, with `fs.read`. A name that is no zone is a `ParseError` from
each, never UTC. `time.civil(ms, zone)` gives an
instant's civil time in a zone: its offset, abbreviation and daylight
saving time, and its calendar fields and text.

```lsc
// run: lsc run --dev main.lsc
import lsc/time
import lsc/zoneinfo

fn main[fs.read, log]() -> null | IoError | ParseError:
  ny = time.zone("America/New_York")!
  for ms in [1710053999000, 1710054000000]:
    print(time.civil(ms, ny).strftime("%Y-%m-%d %H:%M:%S %Z %z"))
  c = time.civil(1762095845123, ny)
  print(c.format(3))
  print(c.abbreviation)
  print(c.offset_seconds)
  print(c.dst)
  london <= zoneinfo.load("Europe/London")
  print(time.civil(1751328000000, london!).strftime("%H:%M %Z"))
  null
```

```output
2024-03-10 01:59:59 EST -0500
2024-03-10 03:00:00 EDT -0400
2025-11-02T10:04:05.123-05:00
EST
-18000
false
01:00 BST
```

| Call | Returns |
| --- | --- |
| `time.zone(name)` | `Zone \| ParseError`: an embedded zone; any other name is a `ParseError` that lists them |
| `tzdata.zone(name)`, in `lsc/tzdata` | `time.Zone \| ParseError`: any tzdata zone or link, with the name asked for; any other name, another case included, is a `ParseError` |
| `tzdata.names()`, `tzdata.version()` | `List<str>`, every name `tzdata.zone` takes, in byte order; `str`, the table's tzdata release, as `2026f` |
| `zoneinfo.load(name)`, with `fs.read` | `time.Zone \| IoError \| ParseError`: the TZif file /usr/share/zoneinfo/`name`, a symbolic link there followed (Debian installs `UTC` and tzdata's other links so), or the embedded zone where that file is missing. A name that is not tzdata's form, components of letters, digits, `-`, `_`, `+` and `.` split by `/` with no `.` or `..` component, is a `ParseError`; a missing file with no embedded zone a `NotFoundError` |
| `time.parseZone(name, data)` | `Zone \| ParseError`: TZif bytes (RFC 8536, versions 1 to 4), with `at` the byte offset of the fault |
| `time.zoneDataVersion()` | `str`: the embedded zones' tzdata release, as `2026f` |
| `time.civil(ms, zone)` | `Civil`: fields `ms`, `zone` (its name), `offset_seconds` (east of UTC), `abbreviation` (`EST`, `BST`, or a number such as `+0530`) and `dst` |
| `c.date()`, `c.hour()`, `c.minute()`, `c.second()` | the calendar fields on the zone's clock |
| `c.strftime(pattern)` | `str` on the zone's clock, with `%Z` the abbreviation |
| `c.timestamp()`, `c.format(digits)` | the `Timestamp` of the instant at the offset in whole minutes, and its RFC 3339 text |

1. lsc/time goes from an instant to its civil time only. A civil time
   can name no instant (the hour skipped in spring) or two (the hour
   repeated in autumn), and there is no call from one to an instant. There
   is no local zone: neither `/etc/localtime` nor `TZ` is read.
2. Past a zone's last transition, its TZif footer's POSIX rule applies,
   as glibc and Go apply it, in the instant's year in UTC; before its
   first, its first local time type, as RFC 8536 says. A zone with leap
   seconds (tzdata's `right/` zones) is refused: Unix time counts none.
3. An offset with seconds, as New York's local mean time of -4:56:02
   before 1883, is cut toward 0 to whole minutes for `%z` and `format`:
   `-0456`, as GNU `date` writes it. `strftime` reads the zone's clock
   with its seconds, `13:43:58`; `format`'s RFC 3339 text names the
   instant, so its clock is the whole-minute offset's, `13:44:00-04:56`.
   `%z` is `-0000` for an offset west of UTC by under a minute, and for
   tzdata's `-00`, an unknown offset, as glibc writes them.
4. A `Timestamp`'s `strftime` writes `%Z` as it is: a Timestamp has an
   offset, not a zone.
5. lsc/zoneinfo reads /usr/share/zoneinfo only, on native and node
   alike; `TZDIR` is not read. tests/time_zones.rs holds every zone the
   system lists to `zdump` and GNU `date` from 1850 to 2060.

docs/l8-time.md has the details.

## HTTP and https: `lsc/http` and `lsc/https` (`lsc doc http`)

`lsc/http` speaks HTTP/1.1 and holds no capability: the caller connects,
and passes the connection (docs/l6-http.md). `lsc/https` holds the
capabilities that it does not, for two calls:
`https.fetch`, a whole request to an `http:` or `https:` URL in one call,
and `https.connect`, a TLS connection with the system's roots. A manifest
grants it six:
`Dep(name: "https", ..., grant: [net, clock, random, fs.read, env, task])`.
A script gets it with the rest of `lib/` (docs/script-mode.md).

The test checks this example, but does not run it, since it needs the
network; tests/l8_https.rs runs fetch against servers of its own, and
against real ones when asked:

```lsc-check
import lsc/http
import lsc/https
import lsc/tls

fn main[net, clock, random, fs.read, env, task, log]() -> null | http.HttpError | IoError | tls.TlsError | ParseError:
  got <= https.fetch(https.get("https://api.github.com/"))
  r = got!
  log(r.status)
  log(r.headers.get("content-type") ?: "-")
  log(r.body.textLossy())
  post = https.request("POST", "https://example.com/items").header("Content-Type", "application/json")
  sent <= https.fetch(post.withBody("{\"n\": 1}".bytes()).withTimeout(5000).withMaxBytes(65536).withRedirects(3))
  log(sent!.url)
  null
```

`https.fetch`:

1. `https.request(method, url)`, or `https.get(url)`, gives a
   `FetchRequest`: no header or body of the caller's, a deadline of 30 s,
   a cap of 16 MiB on the body, no redirect, and the system's roots.
   `.header(name, value)`, `.withBody(b)`, `.withTimeout(ms)`,
   `.withMaxBytes(n)`, `.withRedirects(n)`, `.withoutRedirectBody()` and
   `.withRoots(roots)` each give a copy with one change.
2. `https.fetch(req)`, called with `<=`, makes the request on a
   connection of its own and reads the whole answer: a `FetchResponse`,
   with `url` (the one that answered, another after a redirect),
   `version`, `status`, `reason`, `headers` (an `http.Headers`, whose
   `get(name)` ignores case) and `body`, as `Bytes`. Any status is an
   answer, a 404 or a 500 too.
3. One deadline, `req.timeout_ms`, holds for the whole request: reading
   the system's roots, the connection, the tunnel through a proxy (item
   15), the TLS handshake, the request, each redirect and the whole body.
   Past it, fetch closes the connection
   and gives a `TimedOutError`. It runs the exchange as a task
   under `within`, so it needs `task`. The stop comes at a wait, so CPU
   work between two waits, as a handshake's certificate checks (about
   20 ms natively, up to 2 s on node), can pass the deadline by that much.
4. The body is read whole, at most `req.max_bytes`: a longer one, or a
   `Content-Length` over it on a response that has a body, is
   a `TooLargeError`. `https.fetchInto(req, f)`, with `f` a
   `FileHandle` opened with `write: true`, makes the same request but
   writes the body to `f` from offset 0 as it arrives, under the same
   cap, and hashes it: a `FetchedInto` with `response` (its `body`
   empty), `size` and `sha256`, so a large download is never held whole.
   It writes the answer's body whatever its status, neither truncates nor
   syncs `f`, and on an error may leave part of a body there; a write
   that fails is that `IoError`. A body with no cap, or one to read in
   pieces of the caller's, takes `https.connect` and `http.send` (below).
5. Redirects are off: a 301, 302, 303, 307 or 308 is the answer, with its
   `location` header. `withRedirects(n)` follows at most `n`, under the
   one deadline, and one more is an `http.HttpError`. A 303 (but after
   HEAD), and a 301 or 302 after a POST, become a GET with no body and no
   `Content-Length`, `Content-Type`, `Content-Encoding`,
   `Content-Language` or `Content-Location` header, as the Fetch standard
   has them; the others keep the method, the body and the headers. A
   redirect to another origin drops `Authorization`, `Cookie`,
   `Proxy-Authorization` and `Host`, and every header whose name holds
   `key`, `token`, `secret`, `auth`, `session`, `password` or
   `credential`, as `X-Api-Key` or `Private-Token`, in any case. A
   redirect from https to http, or to a scheme other than those two, is
   an `http.HttpError`. A redirect that
   is the answer has its body read, under the cap, unless
   `.withoutRedirectBody()` asks for none: then its body is empty and
   never read, for a caller that follows redirects itself.
6. fetch writes `Host`, `Connection: close` and, for a body,
   `Content-Length` itself, and `User-Agent: lsc-https` and
   `Accept-Encoding: identity` unless the request gives its own. It
   undoes no `Content-Encoding`: a body that a server compressed anyway
   comes as sent, and `headers.get("content-encoding")` names the coding.
   It offers ALPN `http/1.1` and speaks only HTTP/1.1.
7. The URL is `url.parse`'s: `http:` or `https:`, with a host and no user
   name or password (put a credential in a header); the port is the
   URL's, else 80 or 443. An https URL's host is a DNS name: an IP
   address is `tls.TlsError(alert: 80)`, as the TLS section's
   item 12 has it.
8. The certificates are always checked, against the system's roots
   (`tls_roots.systemPem`, read at each fetch) or `req.withRoots(roots)`'s
   (`tls.parseRoots`). No field and no argument turns the check off.
9. Errors: `ParseError` for a URL that does not parse; `http.HttpError`
   for a URL refused (item 7), a response that breaks HTTP/1.1 and a
   redirect refused; `tls.TlsError` for the handshake, its `alert`
   the one sent or received; and `IoError` for the network, the deadline,
   the cap, the system's CA bundle (`InvalidDataError` when it holds no
   root), a negative timeout, cap or redirect count (`InvalidError`),
   a TLS connection cut without close_notify where only its close
   would end the body (`ClosedError`), and a proxy (item 15).
10. When the caller's own task is stopped, by `h.cancel()` or an outer
    `within`, node keeps fetch's socket open, as it keeps every stopped
    task's sockets until `close()` ("Tasks", item 7). Natively the runtime
    closes it.

`https.connect` and `http.Conn`, for a body to read in pieces, a
WebSocket over TLS, or a protocol other than HTTP. The test checks this
example, but does not run it:

```lsc-check
import lsc/http
import lsc/https
import lsc/tls

fn size[net, clock, random, fs.read, env, task](host: str, path: str) -> int | http.HttpError | IoError | tls.TlsError:
  t <= https.connect(host, Port(443), ["http/1.1"], 10000)
  stream = t!
  conn = stream as http.Conn
  response <= http.send(conn, http.request("GET", host, path).withReadTimeout(30000))!
  let total = 0
  for piece in response.body:
    now total = total.add(piece!.length(), saturate)
  total

fn main[net, clock, random, fs.read, env, task, log]() -> null | http.HttpError | IoError | tls.TlsError:
  got <= size("forge.example.com", "/")
  log(got!)
  null
```

11. `https.connect(host, port, alpn, timeout_ms)`, called with `<=`,
    gives a `tls_client.TlsStream` once the handshake has checked the
    server against the system's roots, within `timeout_ms` for the TCP
    connection and the whole handshake; past it,
    a `TimedOutError`. `alpn` lists the protocols to offer, as
    `["http/1.1"]`, or `[]` for none, as IMAPS on port 993 takes; `t.alpn`
    is the one the server chose. Each read and write then takes its own
    timeout (the TLS section's items 14 to 16), and `t.close()` waits at
    most `timeout_ms` to send close_notify. It goes through a proxy as
    fetch does (item 15), the tunnel within `timeout_ms` too. With roots
    of your own, connect with `net.connect` and `tls_client.connect`, as
    the TLS section's example does, which no proxy variable changes.
12. `http.Conn` is a connection as an interface: `read(max, timeout_ms)`
    → `Bytes | IoError | null`, `write(bytes, timeout_ms)` →
    `null | IoError`, and `close()`. A `TlsStream` fits it, as
    `t as http.Conn`, and `http.plain(s)` makes one of a `Stream`.
    lsc/http's client takes `Stream | http.Conn` in `send`,
    `readResponse`, `responseFrom` and `writeRequest`, so a program that
    passes a `Stream` works as before. lsc/websocket's `connect` takes a
    `Conn`, so `websocket.connect(t as http.Conn, hs, ms)` after
    `https.connect(host, Port(443), ["http/1.1"], ms)` is wss.
13. Over a `Conn`, a body that its framing ends (a `Content-Length`, the
    last chunk, a HEAD, a 204 or a 304) is whole when the framing says
    so, whatever follows: many servers close a TLS connection without
    close_notify after a whole response (RFC 9112, section 9.8). A body
    that only the close ends is whole only after close_notify; a TLS
    connection cut short of either gives a `ClosedError`, so a
    cut never reads as a whole body.
14. `Response.body.stream` holds the body reader's state, and is
    `Stream | http.Conn`: a program that used it as a `Stream` no longer
    compiles (docs/upgrading/2026-11.md).
15. Proxies. `https.fetch` and `https.connect` send an https
    connection through the HTTP CONNECT proxy that `https_proxy`, else
    `HTTPS_PROXY`, names (the first set and not empty, lowercase first,
    as curl reads them), unless `no_proxy`, else `NO_PROXY`, lists its
    host: a comma-separated list where `*` is every host, a name is
    itself and every host under it on a label boundary (`example.com`
    and `.example.com` match `api.example.com`, not `badexample.com`),
    and an IP address only itself; no CIDR ranges or other wildcards,
    and an entry with a port is ignored. `https.bypassesProxy(list,
    host)` is that check. `HTTP_PROXY` and `ALL_PROXY` are not read. An
    `http:` URL goes straight, and fetch reads the variables only at its
    first https hop; each redirect's host is checked again and tunnels
    on its own connection.
    1. The proxy is `http://<host>[:<port>]` and nothing more. A value
       that is not (user info, a path, a query, a fragment, `https:`,
       `socks5:`, no URL) fails a connection that would go through it,
       before any connection, with an `InvalidError` naming the
       variable; a value with user info is never echoed. HTTP hops do
       not read proxy variables. An HTTPS host matched by the selected
       bypass list skips proxy URL parsing, including malformed URLs.
       Errors from env.get propagate before bypass matching. Native
       reads reject non-UTF-8 values; Node may return replacement
       characters when raw environment bytes are unavailable.
    2. `CONNECT <host>:<port>` carries the host unresolved, once lsc/tls
       takes it as a DNS name (a host it refuses is its `tls.TlsError`,
       before any connection). A 2xx answer from HTTP/1.0 or HTTP/1.1
       opens the tunnel, and the TLS handshake runs through it for the
       URL's host, its certificate checked as on a direct connection.
       The tunnel is inside the call's deadline.
    3. Errors, all `IoError` members that name the proxy and its
       variable, as "the proxy at 127.0.0.1:8080 (HTTPS_PROXY)", its
       port always written: another status is a `RefusedError` with the
       status line (for 407, that lsc/https sends no credentials),
       whatever body follows; an answer cut short is a `ClosedError`; a
       head past 8 KiB, no HTTP/1.x status line, or a 2xx with bytes
       after its head is an `InvalidDataError`; and an error connecting
       to the proxy, or writing CONNECT or reading its answer, keeps its
       member, its message starting with the proxy. A time-out is a
       `TimedOutError`, as without a proxy ("timed out" once connected to
       the proxy). A proxy that fails never falls back to a direct
       connection.
    4. A program that must connect straight where a proxy is set lists
       its hosts in `no_proxy` (or `*`), or runs without the proxy
       variables, or gives the call
       `env.with(["https_proxy=", "HTTPS_PROXY="])` (natively).

## TLS: `lsc/tls`, `lsc/tls_client` and `lsc/tls_roots` (`lsc doc tls`)

A TLS 1.3 client written in LightScript (docs/l8-tls.md), in three
packages, split by the capabilities each needs:

1. `lsc/tls` declares none: the roots (`parseRoots`, `Roots`), the
   check of a server's certificates against them (`serverKey`) and of
   its CertificateVerify (`verifyCertificateVerify`), X25519 and the key
   schedule.
2. `lsc/tls_client` declares `random`, for its keys, and `clock`, for
   the time each handshake checks the server's certificates at: `config`,
   `connect` and `TlsStream`, on a `Stream` that the caller connected,
   as `lsc/http` works. A `TlsStream` is an `http.Conn`, as
   `t as http.Conn`, for lsc/http's client and lsc/websocket; `lsc/https`
   connects with the system's roots in one call (`lsc doc http`). A
   manifest grants it:
   `Dep(name: "tls_client", ..., grant: [random, clock])`.
3. `lsc/tls_roots` declares `fs.read` and `env`, to read the system's
   CA bundle: `Dep(name: "tls_roots", ..., grant: [fs.read, env])`. A
   program with its own roots does without it.

The test checks this example, but does not run it, since it needs the
network; tests/l8_tls_live.rs runs the same steps against real servers:

```lsc-check
import lsc/tls
import lsc/tls_client
import lsc/tls_roots

fn firstBytes[net, random, clock, fs.read, env](host: str) -> Bytes | null | tls.TlsError | IoError:
  pems <= tls_roots.systemPem()
  roots = tls.parseRoots(pems!)!
  s <= net.connect(host, Port(443), timeout_ms: 10000)
  cfg = tls_client.config(roots).withAlpn(["http/1.1"]).withTimeout(10000)
  t <= tls_client.connect(s!, host, cfg)!
  await t.write(("GET / HTTP/1.1\r\nHost: " + host + "\r\nConnection: close\r\n\r\n").bytes(), 10000)!
  first <= t.read(16384, 10000)
  await t.close()
  first

fn main[net, random, clock, fs.read, env, log]() -> null | tls.TlsError | IoError:
  got <= firstBytes("example.com")
  first = got!
  if first is Bytes: log(first.length())
  null
```

The roots come from PEM text. A bad block is left out, and named, while
the rest are read:

```lsc
// run: lsc run --dev main.lsc
import lsc/tls

fn amazonRootCa3() -> str:
  (
    "-----BEGIN CERTIFICATE-----\n"
    + "MIIBtjCCAVugAwIBAgITBmyf1XSXNmY/Owua2eiedgPySjAKBggqhkjOPQQDAjA5\n"
    + "MQswCQYDVQQGEwJVUzEPMA0GA1UEChMGQW1hem9uMRkwFwYDVQQDExBBbWF6b24g\n"
    + "Um9vdCBDQSAzMB4XDTE1MDUyNjAwMDAwMFoXDTQwMDUyNjAwMDAwMFowOTELMAkG\n"
    + "A1UEBhMCVVMxDzANBgNVBAoTBkFtYXpvbjEZMBcGA1UEAxMQQW1hem9uIFJvb3Qg\n"
    + "Q0EgMzBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABCmXp8ZBf8ANm+gBG1bG8lKl\n"
    + "ui2yEujSLtf6ycXYqm0fc4E7O5hrOXwzpcVOho6AF2hiRVd9RFgdszflZwjrZt6j\n"
    + "QjBAMA8GA1UdEwEB/wQFMAMBAf8wDgYDVR0PAQH/BAQDAgGGMB0GA1UdDgQWBBSr\n"
    + "ttvXBp43rDCGB5Fwx5zEGbF4wDAKBggqhkjOPQQDAgNJADBGAiEA4IWSoxe3jfkr\n"
    + "BqWTrBqYaGFy+uGh0PsceGCmQ5nFuMQCIQCcAu/xlJyzlvnrxir4tiz+OpAUFteM\n"
    + "YyRIHN8wfdVoOw==\n"
    + "-----END CERTIFICATE-----\n"
  )

fn main[log]() -> null | tls.TlsError:
  bad = "-----BEGIN CERTIFICATE-----\nMAMCAQE\n-----END CERTIFICATE-----\n"
  pem = "# Amazon Root CA 3\n" + bad + "Certificate:\n    Data: ...\n" + amazonRootCa3() + amazonRootCa3()
  roots = tls.parseRoots(pem.bytes())!
  print(roots.certificates.length())
  print(roots.certificates.get(0)?.length())
  for line in roots.skipped: print(line)
  none = tls.parseRoots(bad.bytes())
  if none is tls.TlsError: print(none.alert.text() + ": " + none.message)
  null
```

```output
1
442
block 1 at line 2: not base64: the length is not a multiple of 4
80: the PEM holds no root: its one CERTIFICATE block is left out (block 1 at line 1: not base64: the length is not a multiple of 4)
```


The roots and the certificate checks, in `lsc/tls`:

1. `tls.parseRoots(pem)` gives `tls.Roots`, or a `tls.TlsError` with
   alert 80, internal_error, when the PEM holds no root, holds more than
   4,096 roots or 8,192 CERTIFICATE blocks, or is longer than 16 MiB: an
   empty `Roots` would only make each connection fail later. `pem` is
   `Bytes`, or a `List<Bytes>` of several PEMs, such as the files
   `systemPem` reads: each is read on its own, so a block cut across two
   of them is no root, and the bounds hold for all of them together. It
   reads PEM (RFC 7468) leniently with white space and strictly with the
   rest:
   1. Text outside a block is passed over, whatever it holds, such as the
      `openssl x509 -text` dump that macOS's bundle holds beside each
      root. A line ends in LF, CR LF or CR, and a BEGIN or END line
      stands alone on its line, white space around it aside.
   2. Inside a block, white space may stand anywhere; the rest must be
      the one canonical base64 of the certificate, as
      `Bytes.fromBase64` reads it, so no header lines.
   3. Only CERTIFICATE blocks are read, as Go reads a bundle. A block of
      another label, as `PRIVATE KEY` or OpenSSL's `TRUSTED
      CERTIFICATE`, is passed over.
   4. A copy of a root already read is dropped.
2. A CERTIFICATE block that does not decode or parse as a certificate
   is left out, and one line of `roots.skipped` names it: its number
   among the CERTIFICATE blocks, the line of its BEGIN, and why, after
   `file <n>, ` when `pem` is a list of more than one. One bad
   root never fails the rest. A block with no END line ends at the next
   BEGIN or at the end of the text, and a block of more than 87,380
   base64 characters, white space aside, a certificate of more than
   65,535 bytes, is left out unread. A message quotes the PEM's text
   clipped, with each byte outside printable ASCII written `\xHH`.
3. A root that root programs removed, distrusted or retired is left out
   and named the same way, whatever bundle holds it. lsc/tls's list
   (lib/tls/distrust.lsc) holds 108 roots, by the SHA-256 of their DER
   and of their subject and key, so the same root issued again with
   another serial number is left out too: each root Mozilla removed
   (CCADB's report of Nov 5 2026), unless Mozilla includes it issued
   again under the same subject and key; each root whose TLS
   certificates Mozilla or Apple distrusts after a date, once that date
   and 398 days, the longest a TLS certificate lasted, have passed
   (Entrust's and AffirmTrust's, NetLock Arany, ComSign Global Root CA,
   GLOBALTRUST 2020); and one root of macOS's bundle that neither store
   holds for TLS. macOS's /etc/ssl/cert.pem, a stale copy, holds 36 of
   them.
4. `roots.certificates` holds each root's DER, once, in the order of the
   PEM, and is what a connection trusts. A `Roots` made by hand, as
   `tls.Roots(certificates: [der], skipped: [])`, or changed with a
   spread, as `tls.Roots(...roots, certificates: [mine])`, trusts
   exactly its `certificates`, each of which must parse and not be
   distrusted, else the connection fails with alert 80. A `Roots` holds
   no parsed form that could differ from them: each connection parses
   the roots again, about 20 ms for macOS's 92 natively, and for
   Ubuntu's 117 about 13 ms natively and 26 ms on node (Nov 5
   2026).
5. `tls.serverKey(chain, host, roots, now_ms)` is the check a handshake
   makes of the server's certificates: `chain` is the DER of the
   Certificate message's certificates, the leaf first, and `now_ms` the
   time in milliseconds since 1970. It gives the leaf's
   SubjectPublicKeyInfo, in DER, the key that signs the server's
   CertificateVerify, once a path leads from the leaf to a root of
   `roots.certificates` at that time and the leaf names `host`; else a
   `tls.TlsError` with the alert a client sends: 80 for a `Roots` that
   item 4 refuses, 48, unknown_ca, when no path leads to one of its
   roots, 45, certificate_expired, for a certificate out of its validity,
   43, unsupported_certificate, for a signature algorithm or a key it
   does not take, and 42, bad_certificate, for the rest, a leaf that
   does not name the host among them. A path may not pass through a
   certificate that carries a distrusted root's subject and key. A leaf
   that is itself one of `roots.certificates` needs no path: that pins
   it. The leaf's key must be one a CertificateVerify can use: RSA of
   2048 to 4096 bits, P-256, P-384 or Ed25519. A certificate's own
   signature may be ECDSA with SHA-256 or SHA-384 whatever its signer's
   curve, as Go and OpenSSL take it (a CertificateVerify may not); RSA's
   algorithms are taken with their parameters NULL or absent (RFC 4055);
   and a keyUsage must be DER, with no trailing 0 bits.
6. `tls.verifyCertificateVerify(spki, scheme, content, signature)` is
   the check of the server's CertificateVerify (RFC 8446, section
   4.4.3): null when `signature`, by the TLS SignatureScheme `scheme`,
   signs `content` under the key `spki` that `serverKey` gave. It takes
   ecdsa_secp256r1_sha256 (0x0403), ecdsa_secp384r1_sha384 (0x0503),
   rsa_pss_rsae_sha256 (0x0804) and ed25519 (0x0807); any other, the
   RSASSA-PKCS1-v1_5 schemes that sign only certificates among them, is
   `TlsError(alert: 47)`. `lsc/tls_client` calls it and `serverKey`;
   a program needs neither unless it makes its own handshake.
7. `tls_roots.systemPem()` gives the system's bundle as `List<Bytes>`,
   one PEM a file, each as it reads, as Go reads them on Linux, on every
   platform: the file that `SSL_CERT_FILE` names, when it is set and not
   empty, else the first of `tls_roots.bundlePaths()` that reads; then
   each file of each directory that `SSL_CERT_DIR` names, a list
   separated by `:`, each directory once and its files in byte order of
   name. A path that does not read is passed over. When nothing
   reads, it gives an `IoError` that names each path tried; past 16 MiB
   in all, more than 10,000 names in the directories in all, or more
   than 64 directories, a `TooLargeError`.
8. `bundlePaths()` is `["/etc/ssl/cert.pem"]` on macOS: the bundle the
   system ships, so a root added to or distrusted in the Keychain does
   not count. It is older than Apple's own store, so item 3's list
   matters there (docs/l8-tls.md, "Risks and open questions", item 8).
   Elsewhere it is Go's list, from `/etc/ssl/certs/ca-certificates.crt`
   (Debian, Ubuntu) to `/etc/ssl/cert.pem` (Alpine).
9. Each file is read through `fs.open`, the same natively and on node:
   a link is followed, only a regular file is read, and a FIFO or a
   device, as `/dev/zero`, is passed over, never waited on. So a native
   build on Intel macOS, which refuses `fs.open`, refuses
   `tls_roots.systemPem` too: build with `--target node` there.

The connection, in `lsc/tls_client`:

10. `tls_client.connect(s, host, cfg)` checks the server before it
    gives a `TlsStream`: the chain to a root of `cfg`'s `tls.Roots` at
    the time it reads from `clock` as the handshake starts, so a `Config`
    made once serves every later connection, and the host name, through
    `tls.serverKey` (item 5), then the CertificateVerify, through
    `tls.verifyCertificateVerify` (item 6), then the server's Finished.
    A failure is the `tls.TlsError` of the
    check, its alert sent to the server: 42, 43, 45, 48 or 80 as item 5
    gives them, 47 for a CertificateVerify scheme the client did not
    offer or one that may not sign it, and 51, decrypt_error, for a
    CertificateVerify or a Finished that does not verify. No field of
    `Config` and no argument turns a check off.
11. It speaks TLS 1.3 only: the suites TLS_AES_128_GCM_SHA256 and
    TLS_CHACHA20_POLY1305_SHA256, the groups X25519 and secp256r1, a key
    share for each in the one ClientHello, server_name and ALPN.
    It has no 0-RTT, resumption or client certificate. A server that
    speaks only TLS 1.2 gives `TlsError(alert: 70)`, protocol_version.
12. `host` is a DNS name. An IP address, a name that is not ASCII (give
    its `xn--` form) or an ALPN name that is not 1 to 255 bytes is
    `TlsError(alert: 80)`, internal_error, with nothing sent.
13. `connect` waits for its `Stream`'s I/O, so it takes `<=`, as
    `http.send` does (Tasks, item 2). On an error it sends its alert,
    closes the `Stream`, and gives the `TlsError` (`alert` is the alert
    sent or received, and `message` says why) or the `Stream`'s
    `IoError`.
    `cfg.withTimeout(ms)` bounds each read of the handshake, not the
    handshake as a whole. The handshake takes at most 1,114,112 bytes of
    records from the server, headers and padding included; one more is
    `TlsError(alert: 10)`, unexpected_message.
14. `t.read(max, timeout_ms)` gives at most `max` bytes, 1 or more, and
    `null` once the server has sent close_notify. A connection that ends
    without close_notify is `ClosedError`, so a cut
    connection never reads as a whole one; some servers end so after a
    whole HTTP response, which its own framing then tells. A record that
    fails a check is `InvalidDataError`, whose message names
    the alert; the client sends it, closes the `Stream`, and every later
    read and write gives the same error. A read past `timeout_ms` gives
    `TimedOutError`, and the connection stays usable. The
    deadline is per read of the `Stream`, and one call may read it more
    than once; it does not count the wait for another task's read, nor
    the wait to send what the read must send (an alert, or a KeyUpdate
    the server asked for), which waits for a write in progress in another
    task and for the socket when it is full.
15. `t.write(b, timeout_ms)` sends records of at most 16 KiB, and gives
    `null` or an `IoError`. It waits at most `timeout_ms` milliseconds for
    the `Stream`'s write, or as long as it takes when that is `null`, and
    not for a write in progress in another task. Past it, it gives
    a `TimedOutError`, and since part of a record may have gone,
    every later write gives that error too; reads go on. KeyUpdate goes both
    ways by itself, and a NewSessionTicket is checked and dropped. At
    most 32 records and messages in a row may carry no data (empty
    records, user_canceled alerts, NewSessionTickets, KeyUpdates); the
    33rd fails the read with unexpected_message.
16. `t.close()` sends close_notify, then closes the `Stream`; later
    reads and writes give `ClosedError`. `withTimeout`'s
    bound holds for the close_notify's write too. Natively, `close`
    zeroes the connection's keys, as a failure does, a KeyUpdate the keys
    it retires, and the end of the handshake, done or failed by an alert
    or the `Stream`'s `IoError`, its own keys and the X25519 and P-256
    private keys
    (with the connection's keys too when `connect` gives the `IoError`,
    as when the client's Finished cannot be sent); node makes no such
    claim (docs/l8-tls.md, "Risks and open questions", item 11). Copies
    of a `TlsStream` share one connection, and one read and one write
    may wait at once in two tasks.
17. `t.alpn` is the protocol the server chose by ALPN, or `null`. The
    other fields, `stream`, `reading`, `writing` and `timeout_ms`, are
    internal and may change: a write to `t.stream` goes past TLS, and
    `reading` and `writing` hold the connection's keys.

## Commands

```sh
lsc run main.lsc                 # compile (cached) and run
lsc run src/ -- a b              # a directory; program arguments after --
lsc run --dev main.lsc           # a dev build: --dev before the first source
lsc check main.lsc               # parse and type-check only
lsc check --lib lib/             # a library: `main` is optional
lsc doc List.join                # one symbol's doc: fs.readTextStrict, json.parse
lsc build main.lsc -o app --memory 256_mib --stack 32_mib
lsc build --stamp commit=$(git rev-parse HEAD) main.lsc -o app  # build.get("commit")
lsc sources main.lsc             # the files a build reads, with their sha256
lsc build --timings main.lsc     # each build phase's time on stderr
lsc fmt --write main.lsc         # format in place; --check to verify
lsc fmt a.lsc b.lsc lib/         # several paths or a folder: checks them, as --check; names the --write command if one is not formatted
lsc fix main.lsc                 # rewrite old spellings only; --fmt also formats
lsc migrate                      # check the project and record this lsc, once (no rewrite: `lsc fix`; the migrations were lsc-89a37e35's)
lsc migrate --from 2026-11 --wait-on-error main.lsc # lsc-89a37e35's migrate also made a block's `!` wait; this lsc names it as due, or says the project is past it
lsc migrate --bubble-errors main.lsc # lsc-89a37e35's migrate passed a dropped error up with `!` where it could; this lsc only checks the builds
lsc refactor rename Point Vec2 .  # rename with every use: `lsc doc refactoring`
lsc schema . -o schemas.lsc      # JSON Schema of each type json.decode<T> reads
lsc schema --fingerprint --write .  # wire.lock: each model's wire shape; lsc test checks it
lsc expand main.lsc --type Config   # the code lsc derives from a model, by target
lsc run --target node main.lsc   # compile to JavaScript and run with node
lsc pkg lock app/                # write app/package.lock from package.lsc
lsc pkg verify --tree 51eb94cd... out/greet  # an unpacked release's tree hash, offline
lsc json -r '.items[].name' a.json  # a jq program, as jq runs it (item 17)
lsc stats --since 7d --by repo   # p50/p90/p99 of lsc's own times: docs/timings-log.md
lsc release-for 4e011538         # in a LightScript clone: the newest release at or before it, `<tag> <commit> <sha256> <url>`
lsc carried export --with-deps ot vendor/  # lsc/ot and what it imports, byte for byte as this lsc carries them (item 20)
lsc fingerprint --canary c.txt --tree canary/  # codegen fingerprint for Bazel's compile key: `fingerprint <sha256>`, or `binary <sha256>` and a warning
lsc test                         # run every test under this folder
```

1. `lsc build` takes `--memory <size>` and `--stack <size>`. The native
   heap grows on demand by default; `--memory` opts into a fixed heap cap.
   Hosted task stacks also grow on demand; `--stack` opts into a separate
   finite budget. Freestanding task stacks retain their 16 MiB default. A
   program reads them with `mem` (see "Memory budgets" under
   Capabilities). A size is bytes, or a number with a byte unit as the
   source writes one: `256_mib` is 256 x 2^20 bytes and `256_mb` is
   256,000,000 (`kib`, `mib`, `gib`; `kb`, `mb`, `gb`; `b`). The old
   spelling, `256mb`, is an error that says what to write, and `lsc fix`
   rewrites it in a script's `#!` line.
2. `lsc run` takes both, before the first source:
   `lsc run --memory 256_mib main.lsc`. A `--memory` after
   the source goes to the program. docs/script-mode.md item 6 has the
   rules. Each leading argument that is a `.lsc` file or a directory is a
   source, so `lsc run lib main.lsc` runs one program of both; the first
   other argument, and everything after `--`, goes to the program. A
   directory with no `.lsc` files after the first source is an error that
   shows the command with `--`, its flags kept: `lsc run --dev
   extract.lsc outdir` says "`outdir` has no .lsc files: ... as in `lsc
   run --dev extract.lsc -- outdir`".
3. A file whose first line is `#!/usr/bin/env -S lsc run` runs directly
   after `chmod +x`.
4. `lsc run` and `lsc test` keep each native program in
   `~/.cache/lsc/run/` (`lsc run --os-sandbox` in the account's own
   `<home>/.cache/lsc/run/`, whatever `XDG_CACHE_HOME` or `HOME` say,
   and where it can't write that folder builds once, keeping nothing, in
   a fresh folder in `/var/tmp/lsc-<uid>`, which every confined start
   makes and leaves out, refusing where another account owns it, or,
   where that folder can't be made, in a fresh private folder in
   `TMPDIR`; a run whose cache takes no new folder builds once, keeping
   nothing; `lsc doc sandbox`), and `lsc build` keeps its executables, and the
   module checks, lowerings and links it reuses, in `~/.cache/lsc/build/`:
   a build of an unchanged program compiles nothing, and `lsc build` copies
   the kept program to its output. `LSC_RUN_CACHE=off` turns both off and
   `LSC_RUN_CACHE_LOG=1` says what they did. A release lsc keys both by its semantic digest, which leaves out the comments nothing reads and the spacing within a line of its own sources; `LSC_CACHE_IDENTITY=code` keys them by its code digest instead (the only value it takes, as for the other switches). `LSC_RUN_CACHE_MAX_BYTES` sets
   `run/`'s size limit (default: 8 GiB); `LSC_BUILD_CACHE_MAX_BYTES`, else
   `LSC_RUN_CACHE_MAX_BYTES`, sets `build/`'s (default: 1 GiB); `build/`'s prune keeps every entry stored or renewed in the last 1,200 s, twice `LSC_CACHE_RENEW_AFTER`'s window, so none used in the last 600 s goes; where those alone pass the limit, `build/` stays over it until they age out. lsc keeps
   no part cache. `LSC_RUN_BUILD_ONLY=1 lsc run <program>` builds the
   program and keeps it (or finds it kept) and exits 0 without starting
   it; with no run cache to keep it, it builds and keeps nothing; a
   `--target node` run is not covered. A miss while another `lsc run` builds the same program
   waits for that build, at most `LSC_RUN_CACHE_WAIT_S` seconds (default
   600; 0 never waits), and an `lsc test` waits the same way for another
   `lsc test`'s build of the same test, or, for a program test (`main` and
   no `it` blocks), an `lsc run --dev` of the file. docs/script-mode.md has
   the rules. `LSC_TEST_BUILD_POOL=<slots>:<folder>` makes every `lsc test`
   that names the same folder share `<slots>` build slots, flocks of
   `<folder>/slot.<i>`: a test whose build misses the cache takes one
   before its check and build start and gives it back before the test runs,
   so the test builds of every `lsc test` that names the folder stay within
   the pool, however many run; a program a test builds itself takes no slot
   (compiler/lsc/build_pool.lsc). A build that waits says so on standard
   error after 3 s and each 30 s, its verdict says how long it waited, and
   where some build waited a second or more, a last line on standard
   error gives the run's waits in all; a value that is not a pool refuses
   before any test is found. `lsc run` keeps its
   program as `<key>/<name>`, so `ps` and Activity Monitor show the
   program's name: a tool file `review.lsc` runs as `review`, and
   one named `main.lsc` in a `deploy` folder as `deploy`. A run with the cache
   off runs it as `named/<name>` in its build folder, so it shows the
   name too. `--target node` sets node's `process.title` to the name,
   which Linux shows as the process's name and in place of its command
   line in `ps -o args` (`args.list()` is unchanged); on macOS, whether
   Activity Monitor shows it is not yet checked. The `lsc` process that
   started the program waits beside it and passes on its signals.
   1. A build's bytes depend on the sources and the compiler, never on the
      folder `-o` names; an arm64 macOS program's also depend on its file
      name, which its ad-hoc signature names
      (docs/upgrading/next/a-macos-program-is-signed-under-its-file-name.md).
      When `-o` names a symlink, the program goes to the file the link
      leads to. The path names a whole program at every moment: lsc
      writes the new one beside it (from the build cache's entry where
      the program is the entry's own bytes: a block-sharing clone where the
      file system can, else a read-only (0555) hard link of the entry where
      `LSC_OUTPUT_LINK` is on, else a copy; `LSC_OUTPUT_FROM_ENTRY=off`
      writes the bytes) and, where a file is
      there, swaps the two in one step (`fs.swap`: `renameat2` with `RENAME_EXCHANGE` on
      Linux, `renameatx_np` with `RENAME_SWAP` on macOS). The old program
      waits at `.<name>.lsc-old-<pid>` beside it, a hidden name of lsc's
      own, as its temporary `.<name>.lsc-<pid>` is, until the build's
      lines are printed, and is removed then, whoever owns it, as the
      rename over `-o` would unlink it; where the front door's command
      child runs the build, it removes it after it has written its
      status, so `lsc` returns without waiting for the free
      (`LSC_ASIDE_AFTER_STATUS=off` removes it before the status); a build
      that ended before that, or whose child `lsc`'s return ended first,
      leaves it, and the next build that swaps a program into that `-o`
      removes it where it is this user's. That sweep removes only this
      user's regular files with that exact name, never a link, a folder,
      another user's file or a user's own `<name>.old-2`. Where nothing is at `-o`, or the file system cannot
      swap, the new program is renamed over it. `LSC_OUTPUT_EXCHANGE=off`
      always renames, as before; on ext4 a rename that replaces a file
      first starts writing the new one to disk (`auto_da_alloc`), about
      470 ms for a 197 MB program.
   2. `lsc sources main.lsc [--tests | --lib] [--dep name=dir]... [--target node|js|dom]`
      prints each file on disk that the build reads, as `<sha256>  <path>`
      lines in path order, the format of `sha256sum`: every source file of
      every module the program imports, and the manifests, lock and
      `catalog-read-overrides.toml` it reads. A build is native unless
      `--target` names another, and reads only the files that build for
      its target (`x.dom.lsc` for `dom`, `x.js.lsc` for every JS target).
      The files of the packages lsc carries are not on disk; lsc's own
      hash pins them. `--tests` lists what `lsc check --tests` reads, a
      folder's test files and the modules only they import too; `--lib`
      lists what `lsc check --lib` reads, the same list.
   3. A build that is not kept goes to a new folder,
      `$TMPDIR/lsc-run-<random>/` (`lsc-build-<random>` for `lsc build`),
      and a `--target node` script to `$TMPDIR/lsc-run-js-<random>/`. Each
      has a random name, mode 0700, and is removed after the run. When
      `TMPDIR` is empty or relative, lsc uses `/tmp`.
5. `--opt-level` is gone: lsc builds with its own code generator and runs
   no clang, so `lsc build` and `lsc run` refuse it (docs/upgrading).
   Historical: the Rust lsc took `--opt-level 0|1|2`, clang's level,
  and kept one cache entry per level.
6. `--timings` on `lsc build` and `lsc run` prints the time of each phase
   on stderr, one line each, as `lsc timing: lower 1140 ms`. `lsc build`
   prints `load` and `cache` (the key and the lookup), then on a miss
   `parse`, `typecheck`, `prepare`, `instantiate`, `bind`, `units`,
   `lower`, `encode`, `link` and `store`, and last `build`, the whole command; with the
   cache off or unusable, no `cache` or `store`. `lsc run`
   prints `build` (or `parse`, on a hit) and `run`. A build the cache
   holds compiles nothing.
   `lsc build` and `lsc check` end with a summary line on stderr where
   they took 1 s or more on a terminal; `lsc build --timings` always
   prints it: `built build/agent: checked 144 modules (130 cached), lowered
   726 runs (708 cached) in 10.5 s`. `LSC_BUILD_SUMMARY=on` or `off`
   prints it after every build and check that passes, or never; `lsc
   run`, `lsc test`, `lsc build --page` and `lsc check --each` print none
   (docs/build-speed.md,
   "The summary line").
7. `lsc --help` lists the others: `ir`, `ast`, `msl`, `caps`, `catalog`,
   `diagnostics`, `stats`, `update`, `pin upgrade`, `pin path` and `pin verify`. `lsc pkg` is not in that list; `lsc pkg` alone prints its
   commands (`lock`, `fetch`, `vendor`, `audit`, `diff`, `publish` and more).
8. `lsc test` finds and runs test programs: see `lsc doc testing`.
   A refusal that is not at a place in a source prints as one line,
   `error: <message>`, as an error in a source prints as
   `<file>:<line>:<col>: error: <message>`; either way the exit status
   is 1.
9. `lsc fix` rewrites old spellings, such as `proc.pid()` to
   `proc.selfPid()`, `...` to `pass` and a builtin wait's deadline with
   no label, `p.wait(5000)`, to `p.wait(timeout_ms: 5000)` (Capabilities,
   item 3), and changes nothing else in a file: its spaces, line breaks
   and comments stay as they were, whether or not the file is in
   `lsc fmt` form. The one addition is a space before a `pass` that a
   word touches: `return...` becomes `return pass`. A second run changes
   nothing. It logs each edit it makes and prints a summary (item 9.5),
   and exits 0 when nothing is left to fix, whether or not it changed
   files (item 9.5.7). Where a new name behaves differently from the old
   one (`fs.readText` to `fs.readTextStrict`, `float64.parse` to
   `float64.fromText`, `mem.used` to `mem.taken`), it prints a warning at
   the call that says what to check by hand. It also removes each
   capability that a function holds and never uses, and each that a
   call's list passes and the callee does not need (Capabilities, item
   1). `--check` writes nothing: no source, log, provenance pointer or notice.
   It prints the files and edits it would change and exits 3 if there are any.
   `--prod` also rewrites each named-root `print` to `log.out`;
   `--fmt` also formats named-root files it writes, as `lsc fmt --write` does;
   `--fluent` makes only the opt-in rewrites of loops onto `flatMap`,
   `map`, `minBy` and `maxBy` (item 9.14); `--saturate` makes only the
   overflow rewrites to `saturate` (item 9.16).
   It makes only fixes: rewrites whose error names one answer, which
   means the same on code of any age. One fix picks among the answers
   its error names, by the design rule: a plain `int` counter's step gets
   `saturate`, and `lsc fix` prints a `note:` at each such edit (item
   9.9). A rewrite that depends on which lsc the code was written for is
   a migration, lsc-89a37e35's `lsc migrate` (item 10):
   `lsc fix` leaves its old form, exits 1 and prints
   `` lsc fix: left 1 old form that only `lsc migrate` rewrites, ... ``
   with the rule and the `lsc migrate` to run. It also
   rewrites the old literal spellings that the lexer refuses, as `lsc fmt`
   writes them: `c'x'` as `char'x'`, `r'...'` as `raw'...'`, and a plain
   `"..."` that interpolates as `f'...'`, with a `'` in its text as
   `\'`; an interpolated expression keeps its text. So `lsc fix` reads a
   file that has both an old literal and an old built-in name. An error
   that `lsc fix` prints is placed in the file as it writes it, or, with
   `--check` or where an error stops it, as it would write it: an import
   it adds moves the lines below it, and a rewrite earlier on the line,
   as a respelled literal, moves the column: a `c'x'` before the error
   puts it 3 columns to the right of where it is in the file on disk. A
   declared local dependency's files (`--dep util=../util`, or an entry in
   the initiating root's `deps.lsc`) are repaired by ordinary fix too, in
   the invoking program's load context. Only loaded files are eligible;
   dependency folders' own `deps.lsc` files are not traversed. Canonical
   aliases are counted once. A declared sibling or vendored folder is
   eligible, including a symlinked dependency root, but a source symlink
   is never replaced and no source may escape its declared folder.
   `--root-only` leaves dependencies unwritten, the old default.
   A file whose bytes changed between the fix's read and its write is
   left as it is: `<path>: changed since read, not fixed` is printed and
   the run fails; the other files are still written.
   `--deps` was removed and gives an error, not a silent alias.
   Manifest `package.lsc` path dependencies, registry packages, caches,
   carried modules and stdlib remain unwritten. To repair a path package,
   run `lsc fix` on it as the root. Source-only edits do not stale
   consuming locks; dependency or capability manifest edits may require
   `lsc pkg lock`. Local source repair never relocks implicitly.
   A read-only rewrite plan selects only directories with actual proposed
   edits. Those canonical source directories are locked, then texts are
   reloaded and verified; a changed lock set is released and reacquired
   for at most three attempts, then fails without source writes. Ordinary
   `--root-only`, `--errors-only` and `--saturate` share this protocol;
   dedicated `--str`, `--log-lines`, `--docstrings` and `--fluent` keep
   existing locking.
   This serializes writers, not unlocked input readers.
   Failure to lock writes no source. This is not
   a cross-directory transaction: an I/O failure after an earlier file
   was written reports the partial result honestly. Folder headings and
   file verdicts identify the edits. The initiating project's
   `.lightscript/fix.log` is the one edit log; an edited source folder
   outside that project receives `.lightscript/fix-origin` pointing to
   the initiating project and its exact log. No dependency edit log is
   written. `--check` creates or changes none of these files.
   Automatic build/check/run repair keeps its error-only filter and
   writes only the program's own folder: it always runs with
   `--root-only`, so an error in a dependency's folder stands, with a
   line that names the folder to run `lsc fix` on. A tree whose root
   holds a `.lsc-no-autofix` file is not written at all: the root is the
   first ancestor of the program's folder that holds the file, and the
   search stops at the first ancestor that holds `.git`. Where it is
   found, the build behaves as with `--no-fix` and says so.
   `--fix-root-only` is accepted and says what the default does;
   `--no-fix` or `LSC_FIX=off` disables the repair. `lsc test` never
   runs automatic repair. Dedicated `--fluent`, `--str`, `--log-lines`,
   `--docstrings` and `--saturate` transforms keep their prior scope, as do the opt-in
   `--prod` and `--fmt` effects on named roots.
   A package with no `main` is fixed as a library, checked as a program
   that imports it checks it.
   1. A `mut` binding that is reassigned, which is an error ("cannot
      reassign `x`: it is a `mut` binding, not `let`"), is declared
      `let mut`: `mut x = []` becomes `let mut x = []`, which allows
      both, as `mut` alone did before.
   2. A function with any other error keeps its text, but for the
      repairs of items 9.1, 9.6 to 9.9, 9.11 and 9.15 (and, by lsc-89a37e35's `lsc migrate`,
      those of items 10.1, 10.4, 10.5, 10.6 and 10.8): `lsc fix` prints
      the error, rewrites the rest of the program, says how many repairs
      it made in those functions, and exits 1. Fix the error and run it again. An
      error outside any function's body, as in a struct or a signature,
      stops it before it writes a file. A syntax error that no rule
      rewrites, in one named file fixed without `--dep`, is the one
      exception: the old spellings and syntax rewrites `lsc fix` made in
      that file before it are written all the same, each listed, then the
      error left is printed at its line, and `lsc fix` exits 1. Each such
      edit is a valid rewrite on its own, so the file's next error is the
      one left. In a folder, several files or a run with `--dep`, such an
      error still stops it before it writes.
   3. Each file gets the imports it uses that only another file of its
      folder wrote ("Imports in a folder of files"), at its top, in the
      style of its own imports: `lsc fix: added 3 imports to 2 files`. It
      writes these only when the program links to the same items as
      before; a program that does not link for another reason gets none.
      An `as` name that only kept a module's name clear of another file
      stays: it builds, and lsc-89a37e35's `lsc migrate` took it off (item 10.3). It
      changes no other byte: each line keeps its line break, and an empty
      file stays empty. Where other files import one name from different
      modules, it writes nothing and says why: add the import the file
      means. `lsc fix` on a package also reaches each module
      of the package that its root does not import, as a library's that
      only another package imports: the folder is linked on its own as a
      module of the package and gets its imports and every other fix of
      this item, an old built-in name's among them. Two kinds of folder
      are left as they are, each with a line that says so: a folder of
      programs that each have a `main`, since `lsc fix` takes one program
      at a time (`` lsc fix: left `kit/progs` as it is: it is a folder of 2
      programs, each with its own `fn main`; run `lsc fix` on each
      program, as `lsc fix kit/progs/one.lsc` ``), and one whose files it
      cannot read, as one with an unterminated `${`, whose error is
      printed, with exit status 1. One that links with an error the fix
      does not repair gets the rest, as item 9.2 says, and the error is
      printed once, with exit status 1. Then `lsc pkg lock` each package
      whose lock `lsc pkg lock --check` reports: a lock records its path
      dependencies' tree hashes.
   4. A call of a package lsc removed becomes what replaced it, by what
      the call resolves to, through an alias or `.{...}` too:
      `base64.encode(b)` becomes `b.base64()`, `base64.decode(s)`
      `Bytes.fromBase64(s)`, and so on ("Libraries", after the table),
      with parentheses where the argument needs them, and
      `base64.Base64Error` becomes `ParseError` in the file of each
      import of the package. A module at the path lsc/base64 that is the
      program's own, in an `lsc/` folder or under `--dep lsc=dir`, is
      left as it is. The import's lines go, and so does the root
      package.lsc's dependency on a copy of the package, once no file of
      the package imports it; `lsc fix` then says to run `lsc pkg lock`.
      It does this once no function has another error. It refuses, and
      writes nothing, where the rewrite would change what the program
      does:
      where a type holds both `Base64Error` and `ParseError`, which the
      rewrite would make one type; where an `is` test or a pipe case
      whose target holds `ParseError` or `Base64Error`, at any depth, as
      `Wrap<ParseError>` or `List<Base64Error>` does, would then answer
      otherwise for a value it may test, as in each instance of a generic
      function, whatever its type arguments, or on an interface value;
      where a `fits` test, or an `is` test for an
      interface, would, since it compares fields and methods that the
      rewrite changes; and where the program's own function named
      `base64` or `base64Url` takes the receiver, beside which the
      rewritten method call would be an error (items 10.1 and 10.8). It
      refuses, too, where the rewritten program does not check,
      naming the call it rewrote where the error is in that call's
      text, else the type it rewrote on that line, as for a
      `Base64Error` literal whose `at` may be negative (a `ParseError`'s
      `at` is `int in 0..2147483647`) or a `Base64Error` written as JSON
      (a `ParseError` has no JSON form); and where a dependency of the
      package depends on a copy, which it does not write: copy that
      dependency again from the release. A dependency's file that imports
      the package, as a `--dep` folder of the user's own may, is not
      written: `lsc fix` names it and exits 1, and says to run `lsc fix`
      on it once `lsc fix` of each program that uses it refuses no
      rewrite, since fixed alone it cannot see what they do with its
      types. A `Base64Error` that is now a `ParseError` shows as one: its
      text form names `ParseError` and puts `message` before `at`.
   5. `lsc fix` logs each edit it makes, so the person or agent who ran
      it can see every change (L1.3), and prints a summary on standard
      error (Nov 5: "Prefer every change. Can go into a log file
      though and only echo some kind of summary"). The log is
      `.lightscript/fix.log` in the project's root, the folder that
      `lsc migrate` takes for the first source (item 10): the nearest
      one above it that holds `lightscript.migrated`, else the one with
      `lightscript.pin` in its git checkout, else the checkout's root.
      For `lsc fix app` where `app/other.lsc` imports nothing that it
      uses from `creds`, and calls `proc.pid()`, the terminal shows:

      ```text
      lsc fix: added 1 import to 1 file: an import applies only in the file that writes it
      lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote
      lsc fix: proc-self-pid at 1 place: `proc.pid()` is `proc.selfPid()`
      lsc fix: made 2 edits in 1 file; each edit is in .lightscript/fix.log
      ```

      and the log has the run, each file's line, then each edit at its
      line with the text before and after, then the summary:

      ```text
      # `lsc fix app`, run in /home/me/proj: each path below is from there
      app/other.lsc: fixed
      app/other.lsc:1:  [per-file-imports]
        + import creds
        +
      app/other.lsc:7: `proc.pid()` -> `proc.selfPid()`  [proc-self-pid]
      lsc fix: per-file-imports at 1 place: a file gets the imports it uses that another file of its module wrote
      lsc fix: proc-self-pid at 1 place: `proc.pid()` is `proc.selfPid()`
      lsc fix: made 2 edits in 1 file
      ```

      1. A changed line is one edit, shown without the indentation both
         sides share. A line longer than 100 characters shows the change
         with 30 characters on each side, and `…` where text is left out.
      2. Lines added or removed are one edit: a block of `-` and `+` lines
         under the line where they start, at most 10 on each side. Line
         breaks that changed are one edit for each kind of change, such
         as `LF -> CRLF`, at its first line, with how many lines it
         changed: `--fmt` makes each line CRLF where a file has one CRLF
         line.
      3. The line number is the line in the file on disk when `lsc fix`
         ends: the line as written, or, with `--check` and for a
         dependency's file, the line as it still is.
      4. An edit's first line ends with the rules that wrote it, in the
         order they first fired, as `  [str-index, main-signature]`: each
         rule that wrote one of its lines, or, for a block that only
         removes lines, removed them. `lsc fix` follows each line a rule
         wrote, in the text the rule rewrote, through each later text to
         the file as written; an edit it cannot follow that way names no
         rule rather than a guess. A block that holds lines of two rules'
         edits names both. An edit no rule wrote has no tag: formatting, a
         line break, a capability never used that the fix drops, an old
         Map literal's pairs; nor does a line of one package's rewrite
         where `lsc fix` rewrites calls of two different packages lsc
         removed, nor `--fluent`'s, `--str`'s or `--log-lines`' formatting
         after their rewrites.
      5. `--check` says `would fix` and `would make`, and prints each
         file's line, `<file>: would fix`, on the terminal too, as it did
         before the log. A file the fix does not write, as a declared
         dependency's under `--root-only`, is `<file>: would fix
         (dependency; not written)`; a declared local dependency's file
         the default scope writes says `fixed (local dependency source)`.
         The count gives unwritten dependency edits apart: `1 edit in 1 dependency file not
         written`. With `--fmt`, a file's line says `fixed`, `formatted`
         or `fixed and formatted` (`would fix or format` with `--check`),
         and its edits include the formatting. A module that the root
         does not import (item 9.3) is fixed but not formatted, so its
         line says `fixed` or `would fix`.
      6. The summary has a line for each rule that made an edit, in the
         order they made them, with how many places it made one at and
         what it rewrites (`lsc migrate --list` lists every rule). A
         place is where a rule rewrites, counted once, a dependency's
         files included: a function it renames is one place, its
         declaration, and the imports added to a file are one. The count
         is of edits, in the log's sense, so the two need not agree, and
         `--fmt`'s formatting has no rule. Every other line `lsc fix`
         prints, as the import lines above, a warning, or a dependency
         that `lsc fix` drops from `package.lsc` (item 9.4), which is not
         counted as an edit, prints as it did, each one.
      7. A run that changes nothing prints nothing and writes no log; the
         log of the last run that changed something stays. Each run that
         changes something writes the whole log again (`--check` writes
         no log), at once, so a reader never sees half of one, and the
         folder's `.gitignore` keeps it out of git. Where the log cannot
         be written, as in a folder that is not writable, each edit goes
         to the terminal as the log would have it, then `lsc fix: cannot
         write <path>: <error>, so each edit is above`. The exit status is
         0 when nothing is left to fix, whether or not it changed files
         (Nov 5: "Changing things isn't a failure case!"); 1 when
         an error or an old form only lsc-89a37e35's `lsc migrate` rewrote is left, or
         on a usage error; 3 when `--check` finds a file it would change,
         or, with `--exit-changed`, when it changed one. A dependency
         dropped from `package.lsc` is a change too. 1 wins over 3: a run
         that changed files and left an error or an old form exits 1.
         Its errors print before the summary, and the old forms that
         only lsc-89a37e35's `lsc migrate` rewrote after it. The log's folder is never
         part of a package: `lsc pkg publish` and a lock's hashes leave
         it out.
      8. `lsc migrate` (item 10) makes no fix and writes no log;
         lsc-89a37e35's made the same fixes and printed its own edits on
         standard output. Of these lines it printed only the `would fix`
         ones and the line for a dependency it dropped from `package.lsc`.
      9. `LSC_FIX_LOG=off` writes no log, and looks for no project root
         to put one in: each edit goes to the terminal, as the log would
         have it, then the summary and `lsc fix: made 2 edits in 1 file;
         LSC_FIX_LOG is off, so each edit is above`. So a fix of a file
         in a scratch folder inside a checkout, as a test makes, leaves
         the checkout alone. Unset or empty, the log is in the project's
         root, as above. Any other value, such as a path, is an error
         before `lsc fix` reads a source, and it exits 1.
      9. `LSC_FIX_CARRIED=report` reads lsc's carried library modules (an
         `import lsc/jobs`'s files) as their author's fix would, and each
         carried file the rules would edit is
         named on standard error, never written, one line each with the
         rules and their counts, as `lsc fix: carried lib file
         lsc/jobs/client.lsc: dead-type-test (1 edit)`. With `--check`
         such a file makes the run exit 3 (1 wins, as item 6 says, where
         a carried file also keeps an error no rule repairs). The
         program's own files are fixed as usual. Unset, empty or `off`,
         `lsc fix` asks no edit of those modules, so a fix proposes no
         edit to a file it cannot write. Any other value is an error before
         `lsc fix` reads a source, and it exits 1.
   6. N40's first spelling of a task group, `with tasks.all:` or `with
      tasks.settle:` (or `with (tasks.settle):`), loses its `with`:
      `tasks.all:`. A loop header after a group, as `tasks.all for x in
      xs:`, moves into the block as item 10.5 says.
   7. A wait for a call that waits on no path, of a function of the
      program's own or a built-in one ("nothing to wait for", Tasks,
      item 2.2), is dropped (the `needless-wait` fix): `x <= f()` becomes
      `x = f()`, `n <= xs.length()` becomes `n = xs.length()`,
      `if x <:= f():` and the head binding `if x <= f():` become
      `if x := f():` (`(x := f()) and ...` before `and`), and `await f()`
      becomes `f()`. A built-in whose error says more, as `reader`'s
      "makes a Reader and does not do I/O", keeps its wait and its error.
      A `!` on a value that cannot fail ("nothing to bubble") goes the
      same way (the `needless-bang` fix): `x = f()!` becomes `x = f()`,
      and `f().await!!` becomes `f().await!`. On a `T | null` the `!`
      stays, since its `null` takes a value or a way out with `?:`.
   8. A `let` with no type written takes its first value's type, and a
      union keeps its members' ranges: `let at = s.indexOf(x)` is an
      `int in 0..2147483647 | null` since the release after 2026-11
      (Integers, item 2.4). A later value outside the range, as
      `now at = -1`, is an error ("cannot prove that the value fits in
      `int in 0..2147483647`"), whose first help names the union with
      plain members. `lsc fix` writes that type on the `let`:
      `let at: int | null = s.indexOf(x)`.
   9. A plain `int` counter's step that the checker cannot prove fits,
      `now n = n + 1`, becomes `now n = n.add(1, saturate)`, which stops
      at `int.max` (the `saturate-counter` fix). Only where all of these hold: `n` is
      declared once in its function, by `let n = <literal>`,
      `let n: int = <literal>` or `let n: int64 = <literal>`, with the
      literal from -2^53 to 2^53; no parameter, loop, closure, pattern or
      second `let` there has its name; every write to it in the function
      is `now n = n + 1` or `now n = n.add(1, saturate)`; and the program
      has no function of its own named `add`. Such a counter takes over
      9.2 × 10^18 steps, 292 years at a billion a second, to reach
      `int.max`. Anything else, a field, an `int32`, a step of 2, a start
      or step from input, a reset or a decrement, keeps its error, whose
      help names `wrap`, `saturate` and `checked`. Each edit's note goes
      to the terminal, never cut or collapsed, and under its edit in the
      log (item 9.5), and the count says how many:

      ```text
      forever.lsc:4: note: `runs.add(1, saturate)` stops at `int.max`, 9223372036854775807, instead of overflowing; if reaching it is a bug, write `runs.add(1, checked)` and handle `null`
      lsc fix: saturate-counter at 1 place: a plain `int` counter's step that the checker cannot prove fits, `now n = n + 1`, is `now n = n.add(1, saturate)`, with a note
      lsc fix: made 1 edit in 1 file, 1 with a note; each edit is in .lightscript/fix.log
      ```

      lsc-89a37e35's `lsc migrate` printed the same note lines. In a function with
      another error, a step the check reaches before that error is
      rewritten and counted (item 9.2). `now n += 1` is not LightScript:
      its parse error says to write `now n = n + 1`.
   10. A program's own top-level item that takes a built-in name, an
       error ("`Watch` is a built-in name, so your `service Watch` cannot
       take it"), is renamed with every use of it, in every module:
       `Watch` becomes `MyWatch` and `within` `myWithin` ("Names", item
       3). Each rename is printed with its count of uses. So is an import
       whose name is a built-in name, as `import lsc/json as uuid`, which
       becomes `as myUuid` with every use in its module.
   11. A call of a function of the program's own that waits, written
       without its wait (rule S9, Tasks, item 2), takes the wait that runs
       the same (the `missing-wait` fix): `x = f()` becomes `x <= f()`, or
       `await f()` where `f` gives no value to bind (any other binding of
       such a call, as `let x = f()`, keeps its error), `if x := f():` becomes
       `if x <:= f():`, a statement `f()` or `f()!` becomes `await f()` or
       `await f()!`, `return f()` becomes `return await f()`, and a call
       inside a line takes `.await`, so `log.out(f(x))` becomes
       `log.out(f(x).await)` and the order of the line's calls stays.
       `now c.bump()` as a statement or a block's last line becomes
       `await now c.bump()`, and one inside a line takes its wait
       around the `now`: `log.out(now c.take())` becomes
       `log.out((now c.take()).await)`. It adds no `!`, and it drops a
       needless `.await` inside a line: `log.out(pure().await)` becomes
       `log.out(pure())`.
   12. A call of an interface requirement that lists `task`, through an
       interface value or a generic bound, written without its wait (a
       JS object's method may meet it with a promise), takes its wait as
       item 11 writes one: `r = host.fetch(p)` becomes
       `r <= host.fetch(p)`, and a function that then waits is its
       callers' item 11.
   13. In a program built for node or js (a `.node.lsc` or `.js.lsc`
       source, or `// targets:` lines that name node or js), a
       requirement that lists `task`, in an interface that a library
       export takes as a JS object, whose result has no `IoError` member,
       takes one (the `host-io-error` fix): `fn fetch[task](self, p:
       str) -> str` becomes `-> str | IoError`, and one with no
       result `-> null | IoError`, whose implementations with no result
       then declare `-> null` (and end in `null`). Where the code calls
       it, the `IoError` is yours to handle; a dependency's requirement
       keeps its error, with the line to write there.
   14. `lsc fix --fluent` makes only the opt-in rewrites of hand-written
       loops onto List's methods, and none of
       the fixes above, so it does not mix with `--prod` or `--fmt`. Each rule is a row of one table, with
       its name, pattern, conditions and template:
       1. `flat-map`: `let out: List<U> = []` (or `mut`) just before a
          `for x in xs:` whose one statement is
          `now out = out.concat(e)`, or an inner
          `for y in e: now out.push(y)`, becomes
          `out = xs.flatMap(x => e)`.
       2. `map`: the same, where `e` is a list of one value, `[v]`,
          becomes `out = xs.map(x => v)`, which calls its closure once
          for each element, in order, as `flatMap` would.
       3. `min-by` and `max-by`: a best-so-far loop that keeps an
          element, or an element and its key, and replaces them when
          `key(x) < key(best)` or `key(x) > key(best)`, becomes
          `best = xs.minBy(x => key(x))` or `best = xs.maxBy(...)`.

       Every rule leaves a loop whose body holds `!`, `return`, `break`,
       `continue` or `yield`, changes a binding other than its own, or
       reads its binding other than as the pattern does, one whose
       binding is not declared just before it, and one with a comment
       inside the code the rewrite copies, which would then be written
       twice. The receiver must be a List, and each method call a rule
       writes must reach the built-in method. `min-by` and `max-by` also
       leave a loop that binds anything before its test but `b = best`
       and the key the test reads, as a `_ <= log.out(...)` line, which
       the rewrite would drop; one that stores a key other than the one
       it tests; one whose `best is T` test does not cover every element;
       and one where the first
       element need not replace, as one whose key starts at a value
       (`let best_len = 0`, so `longest([""])` keeps `null` where
       `maxBy` keeps `""`); where the test is `<=` or `>=`, which keeps
       the last element on a tie; where the key is not an integer or a
       str (`<` and `>` treat a float's NaN and -0.0 unlike `Order`);
       where the key does anything but read bindings the loop does not
       change, fields, literals and the built-in `length()`, with
       arithmetic proven not to overflow, as a key that calls a function
       or a method the program declares, even one named `length` or
       `add`, does, and where
       the start of a key binding of the loop's own does more than that;
       and where that key binding is read after the loop. The
       rewritten binding keeps `let`, `mut` or `let mut` where the code
       after the loop changes it, and takes each comment of the lines it
       replaces above it. Each rewrite is checked again: where the
       program then has a new error or warning, the binding another type,
       or the call a method other than the built-in, the rewrite is
       dropped and noted with why. The binding drops its written type
       where the call's own type is the same, and keeps it where only
       that checks the same, as in `out: List<str> = xs.map(...)` for
       a `map` whose closure's type is narrower. `--check`
       writes nothing, not even the log, and notes each loop it finds:

       ```text
       a.lsc:7: note: this loop could be `xss.flatMap(xs => xs)`
       a.lsc:32: note: this loop could be `xs.maxBy(...)` but keeps the last greatest element on a tie
       lsc fix --fluent: flat-map: 1 would be rewritten, 0 left
       lsc fix --fluent: map: 0 would be rewritten, 0 left
       lsc fix --fluent: min-by: 0 would be rewritten, 0 left
       lsc fix --fluent: max-by: 0 would be rewritten, 1 left
       ```

       It exits 3 only when there is a rewrite it would make, so a CI
       check that runs it goes green once each rewrite is made, whatever
       places are left. Without `--check` it writes the rewrites, logs
       each edit and prints a summary line for each rule as item 9.5
       says, then the same counts with `rewritten`, and a line that says
       `--check` names each place it left; a file in `lsc fmt` form stays
       in it. It exits 0, or 3 with `--exit-changed` where it changed a
       file. A program that does not check gets no rewrite: the error is
       printed, with exit status 1.
   15. A call of a function that needs a capability, from one that does
       not hold it ("`tick` needs `clock`; `mid` does not hold it"), where
       the error's help says to list it in a declaration, lists it there:
       `fn mid()` becomes `fn mid[clock]()`, and `fn top[log]()` becomes
       `fn top[log, clock]()`. A function with type parameters takes it
       after them, `fn f<E: Equal>[clock](...)`. `lsc fix` then checks the
       program again, so each caller that now lacks it gets it the same
       way, up the chain of direct callers, through modules, to `main`. A
       capability listed in `main` changes what the program asks for when
       it runs, so it gets a note beside its file and line, and under its
       edit in the log:

       ```text
       main.lsc:12: note: listed `clock` in `main`: the program now asks for `clock` when it runs
       ```

       A library's `pub fn` is listed too, since it does not compile
       without the capability, and each importer's call then needs it in
       turn. It makes no edit, and the error stays, where the help names no
       declaration (a service, a computed constant, a default), where a
       call's own capability list leaves the capability out (that list is
       what to change), where the function's list is empty across lines,
       and where the capability is listed already. A list across lines
       takes it on its last item's line, after that item and before a
       comma or comment that follows it (`log, clock,`), so no line is
       added. A run with `--grant`s that do not grant a
       capability `main` now lists is refused at launch, as for any
       capability `main` lists.

   16. `lsc fix --saturate <file>...` makes only the overflow rewrites to
       `saturate`, at sites whose overflow error the check gives on
       plain `int` or `int64`: the plain counter's
       step of item 9.9, and three shapes that plain `lsc fix` and
       `lsc migrate` never write. It makes none of the other fixes, so it
       does not mix with `--prod`, `--fmt`, `--fluent`,
       `--docstrings` or `--str`; a file that needs another fix first is
       refused with nothing written (run `lsc fix`, then
       `lsc fix --saturate`). The shapes, each its own rule:
       1. `saturate-counter-steps`: a counter's step `now n = n + k`,
          `k` a literal from 1 to 8, of a `let` local of the function
          that starts at a literal within ±2^53 and that only such steps
          and resets to a literal within ±2^53 write; never a field.
       2. `saturate-deadline`: `t + d` or `d + t`, where `t` is a clock
          reading, a call of `clock.nowMs()`, `clock.monoMs()` or
          `clock.monoNs()` or a local bound once to one and never written
          again, and `d` a name, an integer literal, a field or a call
          that is not a reading, with the whole sum on one line; not
          `t + t`, `t * x`, or any `t - d` (`clock.nowMs() - start` is an
          elapsed time, not a deadline). It becomes `t.add(d, saturate)`,
          which stops at the far future or the far past.
       3. `saturate-test-check`: in a `*.test.lsc` file only, an
          `expectEqual(actual, expected)` whose whole `actual` is one
          `a + b`, `a - b` or `a * b` of names, field paths or literals,
          and whose `expected` holds no site the check refused, as
          `expectEqual(ld.shrunk + ld.gate_held, 7)`: a saturated
          `actual` makes the check fail unless it expects that value.

       Every other site keeps its error: indexes (`at + 2`), sizes,
       products, money and units, narrower types, and any other
       arithmetic in a test. Each edit prints a `note:` that says where
       its value stops and how to choose `checked` instead; a counter's
       note is item 9.9's. One run settles a chain, where saturating
       one site makes the next one fail, in rounds of checks, and the
       summary says how many. Where no site qualifies it says so. Each
       edit it writes is an `edit` record in the diagnostics log
       (docs/a2-diagnostics-log.md), with its rule, file, line, the
       commit of the file's git checkout and the text written.
   17. A binding error whose first line names the keyword to write
       (`binding-keyword`) gets it at the declaration, which is the last
       of that name before the error in a block that holds the error, or
       for the `mut`-scalar error the declaration the error is at, and
       only where the error's help says `lsc fix` makes the edit (a type
       that can't be `mut` gets no such line):
       - "cannot reassign `x`: it is an immutable binding": `x = 3`
         becomes `let x = 3`;
       - "`x` is not a `mut` binding; declare it with `mut x = ...`" (or
         `let mut x = ...`): `x = [1]` becomes `mut x = [1]`, and `let x
         = [1]` becomes `let mut x = [1]`;
       - "`mut` is for a struct, List, Map, Set or Bytes changed in place,
         and `x` has type `int`: declare it with `let`": `mut x = 0` (or
         `let mut x = 0`) becomes `let x = 0`;
       - "`x` is already declared as an immutable binding" (or "as a `mut`
         binding"), at a second `x = ...`: the first declaration takes
         `let` (or `let mut` for its `mut`), and the second becomes
         `now x = ...` (or `now x <= ...`).
       Each of these errors' help says "`lsc fix <file>` makes this edit"
       where it does, and a line that says what each keyword allows, the
       same under every one of them. It replaces only the words before
       the name, so no line is added. A parameter, a `for` head, a `:=`
       name, a second declaration with a keyword or a type of its own,
       and a service's field keep their error.
   18. `lsc fix --log-lines <file or folder>...` makes only the opt-in
       `log-lines` rewrite, step A's move of log lines to calls that never
       fail or wait: each log line that drops its result becomes the plain
       call.
       `_ <= log.out(x)`, a statement `await log.out(x)` or
       `log.out(x).await`, and `_ = log.out(x).await` become `log(x)`;
       the same forms of `log.err(x)` become `log.error(x)`, and of
       `log.debug(x)` become `log.debug(x)`. It reads each file's syntax
       and scopes, not its types, so it needs no check of the program:
       - where a file of the folder (one namespace) has a top-level item
         named `log`, an info line becomes `log.info(x)`, since `log(x)`
         there calls that item;
       - a top-level item where a local or parameter is named `log` is
         left as written: that name hides the capability;
       - a form that acts on the result stays: `w <= log.out(x)`,
         `x = log.out(x).await`, a `!` or a `catch`, a log line inside
         another expression, and a statement `await log.out(x)` whose
         value is its function's result, as the last statement of a
         function with a return type or of a test, or of an `if` or a
         `case` arm that is;
       - the byte and secret writes stay, and so does an `await f()` on a
         function that only logged: their rows come with step A's
         standard-output and standard-error pieces and the typer's wait
         entry for `log`.
       A line with a comment or a line break between its start and the
       call's `(`, or a comment before its `.await`, stays; a call whose
       arguments span lines is rewritten. It makes none of the
       other fixes, so it does not mix with `--prod`, `--fmt`, `--fluent`,
       `--flag-catch`, `--docstrings`, `--str`, `--saturate` or
       `--errors-only`. A file in `lsc fmt` form stays in it. `--check`
       writes nothing and exits 3 where it would rewrite; otherwise it
       writes the rewrites, logs each edit, prints a summary line, and
       exits 0, or 3 with `--exit-changed` where it changed a file. A file
       that does not parse is not written, and the run exits 1. Its
       `log(x)`, `log.info(x)` and `log.error(x)` build only with an lsc
       that has step A's plain log calls, so run it once your builders
       have that release.
10. `lsc migrate` moves a project to this lsc. This lsc makes no
    rewrite itself: the migrations, rewrites that keep what code written
    for an older lsc meant, which on code written today would be a guess,
    and the fixes of item 9 that its `lsc migrate` made too, were made by
    lsc's last Rust release, lsc-89a37e35. A migration is due unless
    the project's `lightscript.migrated` lists it, or `--from <version>`
    (`--from 2026-11`, `--from lsc-0672d078`) names an lsc no older than
    the release that made its old form an error, or, without `--from`, a
    `lightscript.pin` does (with a record, only a pin at lsc-89a37e35 or
    later counts). Where one is due, this `lsc migrate` stops without
    writing a source or the record, names the migrations and says to run
    that release's `lsc migrate` first, then this lsc's. Where none is
    due, it checks each build, prints `0 of <n> migrations` and `changed 0
    files`, and, with no source, records this lsc in `lightscript.migrated`
    only if every build passes and `--check` was not given. `--check`
    writes nothing, not even the record, and `--list` prints each rule
    with its release. Run `lsc fix` for the repairs of item 9.
    docs/upgrading/README.md has the rest. The migrations, in the words of
    the release that made them, each with the commit that made its old
    form an error:
    1. `new-methods-plain-call` (1f5e44d6, 2026-11-04). A method call of
       the program's own function, which is an error once a built-in
       method has the same name ("`join` is both a method of
       `List<str>` and a function in scope"), becomes a plain call of
       that function: `words.join(",")` becomes `join(words, ",")`. The
       repair is made only for a method added since the oldest pin that
       lsc supports (Oct 7 2026), where the call called the function:
       `List`'s `join`, `indexOf`, `first`, `last`, `isEmpty`, `filter`,
       `find`, `findIndex`, `any`, `all`, `count`, `unique` and `sorted`,
       `Map`'s `lookup`, `Bytes`'s `indexOf`, `lastIndexOf`, `contains`,
       `startsWith`, `endsWith`, `split`, `equalSecret`, `textLossy` and
       `setBytes`, and `Stream`'s `isTerminal` and `reader`. The 2026-11
       release has them all, so `--from 2026-11` does not make it. A
       method that was always built in, as `List.get`, keeps its error,
       and so does a call whose plain call the check refuses, as
       `xs.first()` beside a `fn first(c: Config)`. `List`'s `sortWith`,
       added since that pin too, became `sortedWith` after the 2026-11
       release, so `xs.sortWith(3)` beside a `fn sortWith` of the
       program's is the rename's error, whose help gives the plain call
       to write, `sortWith(xs, 3)`; `lsc migrate` does not write it. A
       changing call of a binding, as `now b.setBytes(0, x)` beside a
       `fn setBytes(mut b: Bytes, ...)`, becomes `setBytes(mut b, 0, x)`,
       where the function takes its first parameter `mut`. A method added
       since the 2026-11 release is item 10.8's.
    2. `wait-on-error` (808155de, 2026-11-05), only with
       `--wait-on-error`, as in
       `lsc migrate --from 2026-11 --wait-on-error main.lsc`. It keeps the
       waits of a `!` written for an older lsc, whose `!` waited for an
       `await:` block's tasks as a `return` does (Tasks, item 9.3), in a
       `tasks.all:` block. Writing the block as `tasks.settle:`
       keeps them with less change, and is what item 10.5 writes for an
       `await:` that a `!` can leave. Each
       `!` that a block's task may still be running at, outside a
       generator, moves to lines of its own before its statement:
       `v = f(a)` (`v <= f(a)` for a wait), then `if v is E: return v`,
       and the statement uses `v`. A name's `x!` that cannot move becomes
       `(if x is E: return x else: x)` in place, and becomes `x` where `x`
       cannot hold an error any more, as after such a test on every path
       to it (a new value of `x` on any path keeps the test). Another `!`
       that cannot move stays, with a warning that names it and says why,
       `` lsc migrate --wait-on-error leaves this `!`: ... ``: it runs
       only on some paths through its line (after `and`, `or` or `?:`, or
       in a loop's condition), it is in an `elif`'s condition, which runs
       only when the conditions before it fail, or a call or a wait comes
       before it on its line. Rewrite those by hand. The `!` of
       `task f()!` and of `[f()!, g()!]` stays. While a function has an
       error that item 9.2 leaves, it rewrites no `!`, and says so.
       `lsc fix --wait-on-error` is an error that says to run
       `lsc migrate --wait-on-error <source>...`.
    3. `import-unalias` (bde5e3e5, 2026-11-05). An `as` name that only
       kept a module's name clear of another file's local, as
       `import profiles as role_profiles` beside another file's local
       `profiles`, comes off in each file whose own names leave
       `profiles` free, and that file's `role_profiles.` becomes
       `profiles.`, in an f-string's `${...}` too. As with item 9.3's
       imports, it does so only when the program links to the same items
       as before, and an `as` name it cannot show to be free stays, with
       a line that says so.
    4. `json-error-path` (bd0973d2, 2026-11-05). A `JsonError` literal of
       a module named `json` that leaves out `path`, which is an error
       ("`json.JsonError` needs field `path`"), gets `path: ""` after its
       last field: the value RC3 built for it.
    5. `task-groups` (unreleased: the release after 2026-11). A task
       block without a group, `await:` or M18's `tasks:`, becomes
       `tasks.settle:` where a `!` can leave the block (in its
       header, its body or a nested block) and no `task f(x)!` statement
       was written for the stops, else `tasks.all:`; each keeps what
       the old block did in the 2026-11 release. A loop header, as
       `await for x in xs:`, moves into the block, one level in with its
       body (a multiline string moves whole, so its value stays), or
       into braces, `tasks.all { for x in xs { ... } }`, for a loop
       in braces. `lsc fix` leaves these, since on code written today
       which group a block means is a guess: write `tasks.all:` or
       `tasks.settle:` (Tasks, item 9.3).
    6. `loops-go-on` (unreleased: the release after 2026-11). A
       `while x <:= f():` loop whose body can go round again with an
       error in `x` ("this loop goes round again after an error", Control
       flow, item 3.2) becomes the loop it was, which goes on after an
       error: `while true:`, then `x <= f()` and `if x is null: break`,
       and `if not (more): break` for `while (x <:= f()) and more:`. It
       adds lines. A loop whose body is on the head's line stays, with
       its error, and so does a bracketed head rule with its own `and`,
       as `while (x <= f() and more):`, and a bracketed head with a
       comment between the `(` and the name.
    7. `must-handle-drops` (unreleased). A statement that drops an
       error ("Optional values, unions and errors", item 5) drops it on
       purpose, as the program did: `f()` becomes `_ = f()`, `await f()`
       and `<= f()` become `_ <= f()`, and `f().await` becomes
       `_ = f().await`. With `--bubble-errors` it writes `!` instead
       (`f()!`, `await f()!`) where the function's return type holds
       every error the statement drops, outside a closure and a
       generator, and the explicit drop elsewhere. A function with another
       error keeps its drops (item 9.2). So does a drop of a value that
       holds a resource, as `await fs.tryLock(p)` does, since `_` would
       keep the lock open to the end of the block; its error says so.
       `lsc fix` writes none of these: on code written today the error
       is yours to answer, and its message says how.
    8. `builtin-methods-win` (unreleased: the release after 2026-11).
       Every built-in method wins over the program's own function of its
       name ("Names", "Methods and your own functions"). A
       method call that reached the program's function until this
       release, which is now an error ("`x.clamp(...)` is `int`'s
       built-in method `clamp`, not your function `clamp`, which takes
       this receiver too"), becomes the plain call it made:
       `x.clamp(0, 9)` becomes `clamp(x, 0, 9)`, and
       `now b.pushUtf8(s)` becomes `pushUtf8(mut b, s)`. These are the
       methods added since the 2026-11 release, which gave way to the
       program's function until this release: S2-07's str `lines`,
       `fields`, `cut`, `stripPrefix`, `stripSuffix` and `codePoints`
       and an integer's character classes, as `isDigit`; S2-08's List
       `fold`, `sum`, `min`, `max`, `sortedBy`, `sortedWith`,
       `reversed`, `take`, `drop`, `enumerate` and `zip` and Map
       `getOr`; S2-10's Bytes `base64`, `base64Url` and `pushUtf8`;
       S2-15's integer `pow`, `remEuclid`, `clamp`, `countOnes`,
       `leadingZeros` and `trailingZeros`; S2-06's Stream `writer`;
       S1-13's task `cancel`; and lsc/time's methods of `Timestamp` and
       `Date` (src/check/own_methods.rs, `ADDED_SINCE_RC3`). Outside the
       root module, where a method call named the module's own function,
       it covers every built-in method. A call whose plain call the
       check refuses keeps its text and its error, as in item 10.1.
11. A release binary's `lsc --version` prints `lsc <commit>`. To check one
   by its sha256, build that commit with `env -i HOME="$HOME"
   PATH="$HOME/.cargo/bin:/usr/bin:/bin" LSC_RELEASE_VERSION=<commit>
   cargo build --release --locked --bin lsc --target <target>`, copy
   `target/<target>/release/lsc` to a file named exactly `lsc-<target>`,
   and run `/usr/bin/strip lsc-<target>`. On macOS the name is part of
   the bytes (strip's ad-hoc signature names the file), so a binary
   stripped in place or under another name never has the release's
   sha256. With the toolchain that the release's `manifest-<target>.json`
   names in `toolchain`, it has the release's bytes in any directory and
   as any user. A manifest with `"reproduced": false` (a follower build)
   cannot be checked this way. docs/install.md, "Rebuilding a release
   binary".
12. `lsc check --lib <source>...` checks a library, a package with no
   `fn main()`, which plain `lsc check` refuses; a `main` that is there is
   checked too. Only `check` takes `--lib`; `lsc build --target node`
   builds a library. `lsc check --lib --target node` runs the same check,
   with node's gaps (item 12.1), and does not report what the node target
   cannot export yet, such as a
   `str | null` value: `lsc build --target node` reports that when it
   builds the library. A program that imports the library exports
   nothing of it, so those gaps do not stop the program.
   1. `lsc check --target node` refuses what `lsc run --target node`
      would refuse, in the same order: the node target's refusal of the
      whole program (a GPU kernel, the camera); then, for a program but
      not with `--lib`, its rule that a node program has no exports, so a
      root `pub fn` or `pub service` is an error; then each construct the
      node target does not take yet, every one as an error. A native
      `lsc check` and `lsc run` warn of the same constructs, and keep
      their exit status, only for a program that declares node as a
      target with a line such as `// targets: native, node` in a file of
      its root module; a module's or a dependency's own line does not
      count. `LSC_NODE_GAPS=off` turns those warnings off. A program with
      no `// targets:` line is native.
13. `lsc doc <name>.<member>` prints one symbol's doc: a built-in type's
    method or function (`lsc doc List.join`, `lsc doc int.parse`,
    `lsc doc float64.fromText`), a capability's operation
    (`lsc doc fs.readTextStrict`, `lsc doc stdio.input`), `math`'s and
    `ed25519`'s functions (`lsc doc math.sin`, `lsc doc ed25519.verify`),
    or an item of a package lsc carries, with its declaration and comment
    (`lsc doc json.parse`, `lsc doc json.Doc`,
    `lsc doc json.Doc.getString`, `lsc doc lsc/path.join`).
    `lsc doc path` lists a package's items when it has no topic of its own.
14. An unknown name, method, field, type, label, capability, operation or
    module item gets a `help:` line with the name it most likely means,
    as in ``did you mean `length`?``, when one is close: the same name in
    another case or with `_`, or, for a name of 4 bytes or more, one at
    most a third of its length in edits away. Two names as close give no
    guess.
15. `lsc fmt` takes each file it is named, and each `.lsc` file of a
    folder it is named, on its own: it reads no import and compiles no
    program, so a module file, a library and a test that builds only with
    a dependency format alike, and it takes no `--dep`. `--check` names
    each file that is not in `lsc fmt` form, `<file>: not formatted`,
    with an indented line under it: its first differing line, as written
    and as `lsc fmt` writes it (or, for nonempty formatted output, when
    the texts match after removing their trailing LF and CR characters
    and the final line endings are missing or multiple, that the file
    must end in exactly one newline, or that it holds only white space;
    a single final LF changing to CRLF is shown as a line difference), and `lsc fmt --write <file>`,
    the command that fixes it.
    `--write` rewrites each one
    whose formatted text has the same syntax tree, and goes on past a
    file it cannot format, as one that does not parse. Either exits 1
    when any file failed. With neither flag, one file named alone prints
    its formatted text; several paths, or a folder, are checked as `--check`
    checks them, and when one is not formatted a last line names the
    `--write` command for the same paths.
16. `--stamp name=value` gives the build a stamp, as a commit or a build
    date, which `build.get("name")` reads: `lsc build --stamp
    commit=$(git rev-parse HEAD) main.lsc -o app`. `check`, `ir`, `build`
    and `run` take it, any number of times, before the first source for
    `run`; `--stamp=name=value` is one word. A stamp is an input of the
    build, as a source is: the same sources and stamps give the same
    program, `lsc run`'s cache keeps each set of stamps apart, and nothing
    else of the build host, its clock or its environment, gets in. A name
    starts with a letter, then letters, digits, `_`, `.` or `-`, at most
    64 bytes; a value is any text, `=` included. A name given twice is an
    error.
    1. `build.get("name")` is `str | null`: the value, or `null` when
       the build has no such stamp, so a program checks the same stamped
       or not. The name must be a str literal: the names a program
       reads are fixed when it compiles, as its stamps are. `build` needs
       no capability, and a local or a module of the program's own named
       `build` keeps its name. A function, struct or service named
       `build` in a module other than the root hides the namespace
       there, and `build.get` is an error that names it; a root item
       named `build` leaves `build.get` alone in every other module.

```lsc
fn main[log]():
  log("version " + (build.get("commit") ?: "unversioned"))
```

```output
version unversioned
```

17. `lsc json [flags] '<jq program>' [file...]` runs a jq program as
    `jq` does, so a script's `jq` call ports one for one: `lsc json -r
    '.tool_input.command // empty'`. It reads the files in order as one
    stream of values, or standard input with none, and prints each
    output as jq prints it. The program is jq's language, the subset
    lib/jsonpath runs (`jsonpath.jqRun`, docs/l3-jsonpath.md), compiled
    into lsc, so it starts as fast as `lsc fmt`.
    1. Flags, as jq's: `-r`, `-j`, `-c`, `-S`, `--indent n` (-1 to 7;
       -1 is a tab), `--tab`, `-n`, `-s`, `-R`, `-e`, `-f <program
       file>`, `--arg name value`, `--argjson name text`, `--slurpfile
       name file`, `--rawfile name file`, and `-M`, which changes
       nothing. Short flags join, as `-rc`. A word that starts with `-`
       and a letter is a flag, so `-1` and `-(1)` are programs; flags may
       come after the program, and `--` ends them. The last of `-c`,
       `--tab` and `--indent` wins, and a name given twice keeps its
       first value and its file is never opened, as in jq. A file `-` is
       standard input. `$ARGS.named` holds the named arguments. Any other
       flag is a usage error. `lsc json --help` lists them.
    2. `--env`, not jq's: `$ENV` and `env` are the environment. Without
       it they are empty, and a program that names them is refused
       (status 2) rather than reading nothing silently: `lsc json --env
       -n 'env.HOME'`.
    3. The program compiles before any input is read. Without `-s`, and
       unless the program names `input` or `inputs`, each input value
       runs as soon as it ends, at its closing bracket or quote (a
       number, `true`, `false` or `null` at the byte after it), and its
       outputs print then, as jq's do, so `tail -f log | lsc json -c .` follows the log.
       With `-s`, or a program that names `input` or `inputs` (outside a
       comment or a string, though inside a string's `\(...)`; not as a
       field `.input`, a variable `$input` or an object key before its
       colon, `{input: 1}`; a shorthand key `{input}` counts as a call),
       the input is read whole first; under `-n`, a program that
       names neither reads nothing, so it never eats a `while read`
       loop's standard input. A call that never runs, as in `def f:
       input;`, still reads. Where a value ends depends only on the bytes,
       never on how reads split them: `1 [` and `1[` run the 1 at once. `now` is read for each
       run, so values that come minutes apart see times minutes apart; the
       values one read gives, or one file, run together and share it.
    4. Exit statuses, as jq's: 0; with `-e`, 1 when the last output is
       `false` or `null` and 4 when there is none; 2 for a usage error, a
       file it cannot read (after running on the others), input that is
       not JSON or not UTF-8 (after the outputs of the values before it,
       or with `-R` the lines; with `-s`, which runs once on all of it,
       no output), or a failed write; 3 for a program that does
       not compile, names a variable nothing defines, holds only
       comments, or that the subset refuses, with what it refuses and the
       byte it stopped at, before any input is read; 5 when the program
       fails as it runs on the last input value, after the outputs
       before the failure (a value that fails before one that does not
       leaves 0, as in jq), and for bad JSON that `input` or `inputs`
       reaches; 141, with no message, when standard output's reader has gone, as `jq
       ... | head -1` shows in a shell. Errors go to standard error; it
       never crashes.
    5. What the subset refuses, each status 3 with its name
       (docs/l3-jsonpath.md, "The jq subset", item 8): `label` and
       `break`, `import` and `include`, destructuring (`. as [$a, $b]`)
       and `?//`, `$__loc__`, `@base32` and `@base32d`, and each builtin
       it lacks, such as `input_line_number`, `tostream` or `strptime`
       (``unknown function `name` ``). Its runtime messages, and the
       places where it follows the jq 1.7.1 binary over jq's manual, are
       that document's items 6 and 7.
    6. Where it differs from jq 1.7: input and files are strict UTF-8,
       where jq puts U+FFFD (item 4 says what still runs); input that is
       not JSON exits 2, where jq 1.7 exits 5; after `input` or `inputs`
       takes a parse error, jq may read on past it, and `lsc json`
       exits 2 instead unless the error is at the input's end, saying the
       rest was not read; `nan` is not JSON input;
       `--indent` takes only a number; and `--env` above.
18. When `lsc build`, `lsc check` or `lsc test` starts on a Linux host
    whose 1-minute load (/proc/loadavg) is above twice its online CPUs
    (/sys/devices/system/cpu/online, else the CPUs lsc may use,
    `env.cpuCount()`), and the host sets `LSC_LOAD_WARNING_HINT` (until
    the release that drops the host fallbacks, also where a nonempty
    PATH entry holds a file or link named `pick-host`), it prints one
    line on standard error, `warning: this host is at <load> on <n>
    online CPUs; <hint>`, with the generic `run `lsc <command> <paths>`
    on a PR-isolated build host instead, started from a trusted
    checkout of main, never from the candidate checkout` where the hint
    is unset, and goes on. When writing the
    warning succeeds, standard output, the remaining standard error and
    the exit status are unchanged. A failed warning write follows the
    normal stdio rules and can turn success into exit 141 for a broken
    pipe or 1 for another write failure. It is quiet where the load can't
    be read (macOS), under `LSC_LOAD_WARNING=off`, in a child of lsc,
    under a host reservation (`LSC_RESERVED_HOST` or `LSC_RESERVED_JOBS`,
    or the older `PICK_HOST` or `PICK_JOBS`), under CI
    (`LSC_CI_PIDS`), and in a test run that names its compiler
    (`LSC_TEST_COMPILER`); the repo's cargo and Bazel tests set
    `LSC_LOAD_WARNING=off`. `LSC_LOADAVG_FILE` and `LSC_CPU_ONLINE_FILE`,
    for lsc's tests, read other files in place of /proc/loadavg and the
    CPU list.
19. A failed `lsc build`, `lsc check` or `lsc run` whose errors `lsc
    fix` repairs, as the line above them says ("`lsc fix main.lsc`
    repairs this error"), runs `lsc fix --errors-only --automatic --root-only` on
    the same sources, lists each edit as `lsc fix` does, and builds again.
    `--automatic` is the internal flag used by automatic repair: it implies
    `--root-only`, so it never writes a dependency folder, and refuses a
    source folder in another checkout before source writes. A copied
    command keeps that policy; manual `lsc fix` without the flag retains
    its manual scope and permission policy. A build
    or check that then passes exits 3, not 0, and its last line says it
    passed only after `lsc fix` edited the source, so a script or runner
    that builds and then runs the binary does not go green on source
    that fails as written; the next build of the edited source exits 0.
    `lsc run` then runs the program as usual, with its own exit status.
    `lsc run` never writes its sources: it asks `lsc fix --check` which
    files the fix would write, fixes a scratch copy (those files copied,
    everything else linked to the real tree; a tool named by an absolute
    path or `../` is copied where it is), runs the program from the copy
    and removes it, and says it "fixed in a copy", naming the `lsc fix`
    that writes the edits. Its edits are listed on standard error, and the
    checkout's `.lightscript` gets no log, lock or note. The fix in the
    copy refuses, before it writes anything, a file that is a link or whose
    folder leads out of the copy; the run then fixes nothing and says
    "the fix would write <file>, outside the copy; nothing written". A
    folder on the way that can't be listed can't be copied either: the run
    fixes nothing and names the `lsc fix` to run.
    The copy is `lsc-run-copy-<32 hex digits>` in `$TMPDIR` (else
    `/tmp`), and the run holds a lock on its `.lsc-run-copy.lock` for as
    long as it runs from it. A run killed before it removes its copy
    leaves it there, and the next run that makes a copy first removes each
    such folder of the user's own whose mtime is over a day old and whose
    lock file is there and held by no process. A copy whose run still
    holds its lock stays, however old, and so does one with no lock file
    (made by an lsc from before the lock). A link with that name, and what
    a link in an old copy leads to, stay; a folder it can't remove stays,
    and the run goes on.
    `LSC_FIX_RUN_WRITES=on` makes it fix in place, as `build` and `check`
    do.
    `lsc test` never fixes: it tests the source as written, whatever
    `LSC_FIX` says. A build that passes
    never runs it. A prod build's "`print` is for dev builds" runs it too,
    with `--prod-prints`: each `print` of a number, a bool or a string
    becomes `_ <= log.out(x)`, as `lsc fix --prod` writes it, which writes
    the same bytes on standard output (tests/fix_prod_prints.rs runs both),
    with the waits and the `log` capability the change needs; a `print` of
    any other value stays the build's error, and where the rewritten
    program does not check, every `print` does. `--prod-prints` goes only
    with `--errors-only`. Every native prod build's, check's and run's fix
    (no `--dev`, `--tests`, or node, dom or js `--target`) passes
    `--prod-prints`, whatever its first error said, and the "ran `lsc fix
    ...`" line names it. A failed `lsc build` or
    `lsc check` of `.lsc` files whose only errors are that refusal then
    prints a `--dev` check's errors after it, up to 3, under "with `print`
    allowed (a `--dev` check), the errors behind it:". Where its own fix
    ran with `--prod-prints` and those errors remain, so the fix took its
    rewrite back, the `--dev` check's errors come first, then the
    refusal, then "once the errors above are fixed, the build's fix
    rewrites each `print` of a number, a bool or a string in the program's own folder as `_ <=
    log.out(x)`"; where the `--dev` check passes, as for a `print` of a
    List, the refusal still comes first.
    `LSC_PRINT_NEXT=off` turns both off.
    `--errors-only` makes only the edits an
    error asks for: it leaves a snake_case function's name, a capability
    held and never used (warnings) and an old `Map([...])` literal, and,
    as ordinary `lsc fix` does, may repair loaded declared local source
    dependencies, but never package/registry/cache/carried or stdlib files.
    A manual `lsc fix` may repair them; the automatic one never does
    (`--fix-root-only`, always on there, leaves local dependencies
    unwritten) and writes no tree that holds `.lsc-no-autofix`. `--no-fix` (among a command's own flags, before `lsc
    run`'s source) or `LSC_FIX=off` turns it off; inside CI it writes
    nothing and fails as before, naming `lsc fix`: where `CI` is set to
    anything but `false` or empty (`CI=0` included), or `JENKINS_URL`,
    `TF_BUILD` or `TEAMCITY_VERSION` is set, or on a strict runner (`LSC_STRICT_RUNNER=1`) or under a host reservation (`LSC_RESERVED_HOST`; until the release that drops the host fallbacks, also `USER` `pr-run` or `pr-gate`, `MAC_CI_SANDBOX` or `PICK_HOST` set). `LSC_FIX=on` turns it on
    there too, for an agent whose loop sets `CI`; `--no-fix` wins over
    it, and any other value of `LSC_FIX` is an error. A CI that sets none
    of those variables should set `LSC_FIX=off`, or it goes green on
    source it repaired. Each edit goes whole to `.lightscript/fix.log`,
    no line cut short and no block cut to ten lines, or whole to the
    terminal under `LSC_FIX_LOG=off`; the first such fix in a checkout
    says once how to turn it off, and marks `.lightscript/fix-note` that
    it said so. Two commands that fix at once in one checkout take turns
    through `.lightscript/fix.lock`: the second says it waits, then fixes
    what the first left on disk and runs again. Where the fix is off (CI, our runners,
    `--no-fix` or `LSC_FIX=off`), a failed `lsc build` or `lsc check`
    whose error or one of its helps says `lsc fix` repairs it, makes an
    edit, or makes one once the other errors are fixed first runs `lsc
    fix --errors-only --check`, which writes no
    source and no log. If that
    would write nothing, the line above the errors goes, each help's
    promise reads "once the errors `lsc fix` does not repair are fixed,
    ...", and a line after the errors names where the fix stops, as `lsc
    build: `lsc fix` would write nothing here now: it stops at
    main.lsc:51:21:`, with the error there on the next line, or says it
    repairs none of the errors it meets. Where the fix stops at the very
    error shown, no such line is added, each help under that error that
    promised the edit says to make it by hand, or, where a rule that a
    build's fix leaves out but a plain `lsc fix` runs repairs that error,
    names `lsc fix <file>` and why the build leaves it out, and the helps under the
    other errors wait as above. Wherever a promise waits, a "which `lsc
    fix` makes," clause reads "which `lsc fix` makes once the errors it
    doesn't repair are fixed,". `LSC_FIX_VERIFY=off` turns that dry run
    off. The dry run stops after 15 s (`LSC_BUILD_FIX_HINT_MS`, in ms; 0
    for no limit) and leaves the promise as the check gave it, with a line
    that says it is unchecked. The fix itself, `lsc check --each`'s
    too, stops after 300 s (`LSC_BUILD_FIX_MS`, in ms; 0 for no limit):
    one that had not begun
    writing writes nothing, with a line that names the `lsc fix
    --errors-only` to run yourself; one that had begun writing finishes
    its writes first.
20. `lsc carried export [--with-deps] <package>... <dir>` writes the
    named packages of the `lsc` library byte for byte as the running lsc
    carries them, so a project can pin a vendored copy that is the
    compiler's own. A package is named as it is imported, `ot` or
    `lsc/ot`; `--with-deps` adds the packages each imports, transitively
    (`ot` brings `json` and `sha256`). Each goes in `<dir>/<name>/`, its
    files at their paths under lib/<name>/, so the folders import one
    another as lib/'s do: a program maps each to its name with `--dep
    ot=vendor/ot --dep json=vendor/json --dep sha256=vendor/sha256`, or
    the same `Dep` rows in its deps.lsc, and imports `ot`. Beside them,
    `<dir>/lightscript.carried` names the lsc that wrote them, as `lsc
    --version` prints it, each package, and each file's sha256 as
    `sha256sum -c lightscript.carried` in `<dir>` checks them. It reads
    the files as every command reads lsc's own, from the region a release
    carries, each checked against its sha256, and never a file that
    differs from the one it was built with. It refuses, writing nothing,
    a `<dir>` that exists and is not an empty folder, and a name lsc does
    not carry, listing the ones it does. `lsc carried export --help` says
    more.

### Host settings

A host that runs lsc's work for others sets these, so lsc behaves as it
does in CI there without knowing the host's own tools. Each older name in
parentheses is also read, until the first lsc release cut on or after Dec 5,
2026: for the jobs, host and hint settings only where the new one is unset;
for the runner and no-server marks, alongside the new one. `LSC_RESERVED_HOST`
itself stays: it is the neutral name for running under a host reservation.

| Setting | Meaning |
| --- | --- |
| `LSC_RESERVED_JOBS=<n>` (`PICK_JOBS`) | the jobs a host reservation grants: `lsc test`'s default `--jobs`, the cap on compiler workers and check jobs |
| `LSC_RESERVED_HOST=<host>` (`PICK_HOST`) | the command runs under a host reservation: the busy-host warning stays quiet, a failed build fixes nothing, no resident server starts |
| `LSC_STRICT_RUNNER=1` (users `pr-run` and `pr-gate`, `MAC_CI_SANDBOX`) | a runner of others' code as committed: a failed build fixes nothing, as in CI, and no resident server starts |
| `LSC_LOAD_WARNING_HINT=<text>` (a `pick-host` on PATH) | turns the busy-host warning on and is the advice it prints (Commands, item 18) |
| the file `/etc/lsc/no-server` (`/etc/pr-exec/state`) | its presence forbids a resident build server on the host |
| `LSC_PKG_MIRRORS=<base>,<base>` | the by-hash package mirror's base URLs, tried in order: `http://`, `https://` and `file://` only, such as `https://mirror.example/pkg-mirror`. Plain `http://` is fine, because deps.lock's `tar` and `tree` hashes pin the tars' bytes and the registry's log is checked against its signed checkpoint. `lsc pkg fetch <dir>` reads it, and then reads no registry; `lsc pkg lock --check <dir>` for a deps.lsc folder reads the releases and the registry's log through it, and reads the registry only where no base serves the log (deps.lsc, item 5.6); `lsc check`, `build`, `test` and `run` stay offline and name `lsc pkg fetch <dir>` on a cache miss (deps.lsc, item 5.6) |
| `LSC_CACHE=<dir>` | the package cache: where `lsc pkg lock` and `lsc pkg fetch` put each release by its tree hash, and where `lsc check`, `build`, `test` and `run` read it. Unset, it is `$HOME/.cache/lsc/pkg`; with `HOME` unset too, a command that needs the cache fails and names `LSC_CACHE`. `XDG_CACHE_HOME` does not move it. A fetch and the build that reads it must see the same value (deps.lsc, item 3) |

### Switches

Each variable below picks a mode of lsc itself. lsc reads every one
before any work: unset and empty are the switch's default, a value
matches exactly, case and all, and a value a switch does not take stops
lsc with one line naming the variable, the value and what it takes, and
exit 1. Most are a way back or a check of lsc's own work: `off` takes
the path lsc took before (a kill switch), and `verify` takes both and
fails on a difference. A variable whose value is a path, a number, a
label or a list is not a switch, and is described where it is used.

The table is written from compiler/lsc/lsc_switches.lsc (`lscSwitches`)
by `lsc run tools/switch-docs.lsc -- write`: change a switch there, not
here.

<!-- switch-docs: table, written from compiler/lsc/lsc_switches.lsc by `lsc run tools/switch-docs.lsc -- write` -->

| Switch | Values | Unset or empty | What it does |
| --- | --- | --- | --- |
| `LSC_APPEND_CHAINS` | `on`, `off` | `on` | Whether an append to a string field, or a chain of appends, grows the field's string in place rather than building a new string each time; `off` lowers each `+` as before, the kill switch. |
| `LSC_ASIDE_AFTER_STATUS` | `on`, `off` | `on` | Whether a build's command child removes the old program it swapped out of `-o` after its status is written, so the parent returns without waiting for the free; `off` removes it before the status, as before, the kill switch. |
| `LSC_BORROW_CHAINED` | `on`, `off`, `check` | on, check in CI | Whether an element read through a list held in a plain local borrows the element rather than copying it; `off` copies as before, and `check` copies and traps if the element changed. |
| `LSC_BORROW_ELEMENTS` | `on`, `off`, `check` | `on` | Whether `x = r.get(i) ?: fallback` borrows the list element rather than copying it, where nothing in scope can write the list; `off` copies as before, and `check` copies and traps at the scope's end if the element changed. |
| `LSC_BORROW_FIELDS` | `on`, `off`, `check` | `on` | Whether `x = p.f` borrows the field rather than copying it, where nothing in scope can write the field; `off` copies as before, and `check` copies and traps at the scope's end if the field changed. |
| `LSC_BRANCH_EQUAL` | `on`, `off` | `on` | Whether a string `==` or `!=` that a branch tests compares the bytes in place rather than calling the equality helper; `off` calls the helper as before, the kill switch. |
| `LSC_BRANCH_VALUES` | `on`, `off` | `on` | Whether an `and` or `or` that gives a value, or a bool binding the next `if` tests, lowers as direct branches; `off` makes the separate 1 or 0 value as before, the kill switch. |
| `LSC_BUILD_CACHE` | `on`, `off` | `on` | The build cache: a build reuses a kept executable and keeps its own; `off` builds without the cache, looking up and storing nothing. |
| `LSC_BUILD_CACHE_LOG` | `1`, `0` | `0` | The build cache's log on standard error: `1` prints each hit or miss, why a store was skipped and the step times; `0` prints none of it. |
| `LSC_BUILD_SUMMARY` | `on`, `off` | its default | A build's one-line summary of what it checked, lowered and took from caches: `on` always prints it and `off` never does; unset prints it when the build took a second or more and standard error is a terminal. |
| `LSC_CACHE_IDENTITY` | `code` | the semantic digest | What the run and build caches key the compiler by: unset, its semantic digest, which leaves out comments and spacing nothing reads; `code` keys by its full code digest instead, the way back where a hit is in doubt. |
| `LSC_CHECK_ACROSS` | `off`, `on`, `count` | `on` | Whether one program's kept check jobs serve another program: `on` shares them; `off` keys them by the whole first digest, so none are shared; `count` shares them and also prints each loaded module's closure digest. |
| `LSC_CHECK_CACHE` | `off`, `verify`, `on` | `on` | The check cache: the checker replays kept results for unchanged runs; `off` checks everything afresh, and `verify` also checks every run again and fails the build, naming the module, where a kept result differs. |
| `LSC_CHECK_CUTOFF` | `off`, `on`, `verify`, `keys` | on, its sample in CI and on our runners alone | Whether check keys take the checker's own code digest rather than the whole compiler's: `off` keys by the whole compiler, the kill switch; `on` checks about one kept run in 50 again, `verify` every one, `keys` none; unset samples only in CI and on our runners. |
| `LSC_CHECK_DECL_KEYS` | `off`, `on` | `on` | Whether each checked run is keyed by only the structs its module can reach, leaving struct fields out of its first digest; `off` keys every run by all of them, as before. |
| `LSC_CHECK_OWNERS` | `off`, `verify`, `on` | on, verify in CI | How the check lists the nodes each module owns: `on` makes the lists in one pass over the nodes; `off` scans every node for each module, as before; `verify` does both and fails on a difference. |
| `LSC_CHECK_DIGEST_REUSE` | `off`, `verify`, `on` | `on` | Whether the check reuses the last build's slot digests for a group of unchanged modules: `on` reuses them and works out about one in 32 again to compare; `verify` works out every one and fails on a difference; `off` reuses none. |
| `LSC_CHECK_REPLAY` | `serial`, `verify`, `on` | `on` | How the check replays the largest tables of a kept run: `on` applies them at the next barrier, one task a table; `verify` also applies them one after another and fails on a difference; `serial` applies each at its run, as before, the kill switch. |
| `LSC_CHECK_RELOCATE` | `off`, `on` | `on` | Whether kept check runs are keyed by node position and replayed at this build's node ids, so code that moves keeps its runs; `off` keys and replays exact ids, the kill switch. |
| `LSC_CHECK_END_KEPT` | `off`, `verify`, `on` | `on` | Whether the check's last step reads and keeps its facts by module: `off` makes every function's facts afresh, and `verify` makes them afresh too and fails where a kept fact differs. |
| `LSC_CHECK_END_PACK` | `off`, `on` | `on` | Whether the check's last step also reads and keeps its facts as one pack of every module, beside the per-module entries; `off` reads and keeps no pack. |
| `LSC_CHECK_CODEC_UNIT` | `off`, `on` | `on` | Whether the check keeps the json codecs' check as a unit of its own, keyed from the codecs' start; `off` checks them again every build with the other functions past the modules, the kill switch. |
| `LSC_CHECK_FILE_GROUPS` | `off`, `on` | `on` | Whether a large module's check runs are cut at its files into groups, each keyed by its own nodes, so an edit to one file keeps the other groups; `off` keys each run by its whole module, the kill switch. |
| `LSC_CODEC_TREE` | `off`, `verify`, `on` | `on` | Whether a build reuses the kept parse tree of the JSON codecs: `off` parses them every build, and `verify` parses them too and fails where the kept tree differs; `LSC_SOURCES_CACHE=off` also turns it off. |
| `LSC_CODEC_TREE_EARLY` | `on`, `off` | `on` | Whether the codecs' kept tree is read in a task started with the build, beside other work, where the build has enough CPU workers; `off` reads it later on the build's own thread, with the same result. |
| `LSC_COMPILER` | `lsc`, `lsc2`, `rust` | lsc, where a stand-aside is an error | Which compiler `lsc` runs: there is only one. Unset or `lsc` runs it; `rust` stops with an error, since the Rust lsc is gone; `lsc2`, its old name, reads as `LSC_FRONT_DOOR=off` until its last callers move. |
| `LSC_CONFINE_MACOS` | `on`, `refuse` | this host's default | Whether a confined start on macOS (`--os-sandbox`, `proc.start(confine:)`) runs the program under a Seatbelt profile built from its grants: `on` does; `refuse`, the kill switch, refuses such a start as before, or runs it unconfined under `best_effort`. |
| `LSC_DENSE_TYPES` | `on`, `off` | `on` | Whether the reached-only cut reads node types from a list indexed by node id rather than from a map; `off` reads the map as before, the kill switch, and both reach the same nodes. |
| `LSC_EARLY_CUTOFF` | `off`, `on`, `verify` | `on` | Whether the encode cache keys units by the encoder's own code digest rather than the whole compiler's: `off` keys by the whole compiler, and `verify` encodes every kept unit again and compares, as about one build in 50 does under `on`. |
| `LSC_EMBEDDED_UNITS` | `off`, `verify` | `on` | Whether a build takes the runtime units the `lsc` executable carries already checked: `off` checks every unit as the build runs, and `verify` checks each one too and refuses the build where a carried unit differs. |
| `LSC_ENCODE_CACHE` | `off`, `verify`, `on` | `on` | The encode cache: a build reuses code units it encoded before; `off` encodes every unit and keeps none, and `verify` encodes every unit and fails the build where a kept unit differs. |
| `LSC_ENCODE_SEED` | `on`, `off` | `on` | Whether the encode cache also starts from units other programs' builds kept; `off` seeds nothing from other programs and still uses the program's own entries. |
| `LSC_FINGERPRINT` | `on`, `off` | `on` | Whether `lsc fingerprint` builds its canary programs and prints their codegen fingerprint; `off` prints this lsc's own sha256 instead, so a key on the line holds the compiler's bytes again, the kill switch. |
| `LSC_FIX` | `on`, `off` | on, or off in CI | Whether a failed `lsc build` or `lsc check` runs `lsc fix` on the sources in place: unset, it does, except in CI; `on` does in CI too, and `off` never does, as `--no-fix` does. |
| `LSC_FIX_BATCH_DEAD_TEST` | `on`, `off` | `on` | Whether one round of the fix removes the lowest dead type test in each function at once; `off` removes one per round, as before. |
| `LSC_FIX_CARRIED` | `off`, `report` | `off` | Whether `lsc fix` looks at the library modules lsc carries: unset or `off`, it edits nothing there; `report` names each such file its rules would change, writing nothing. |
| `LSC_FIX_DIRECT_APPLY` | `on`, `off` | `on` | How the fix writes its changes to a declared dependency folder: unset, straight from the first pass where nothing it read has changed since; `off` always reloads under the lock first, as before. |
| `LSC_FIX_LOG` | `off` | a log | Where the fix reports its edits: unset, each edit goes in full to the fix log file; `off` writes no log and prints each edit on the terminal. |
| `LSC_FIX_RUN_WRITES` | `off`, `on` | `off` | Whether a failed `lsc run` fixes the sources themselves: unset or `off`, it fixes a copy and leaves the files as they are; `on` fixes them in place, as before and as `build` and `check` do, the kill switch. |
| `LSC_FIX_REUSE_DROP_CHECK` | `on`, `off` | `on` | Whether the fix's removal of unused capabilities reuses the check the round already ended on; `off` makes that check again, as before. |
| `LSC_FIX_SAME_LINK` | `check` | no check | For tests: `check` makes the fix link its modules again where it could reuse the imports step's link, and stops where the two links differ; unset does no such check. |
| `LSC_FIX_SHARE_EPOCHS` | `on`, `off` | `on` | Whether one round of the fix's rules shares each file's text with the round before rather than copying it; `off` copies, as before. |
| `LSC_FIX_TIMINGS` | `on` | `off` | The fix's timings: `on` prints a line on standard error after each pass with how long it took and how many checks it made; unset prints none. |
| `LSC_FIX_TRANSITIVE_DROP` | `on`, `off` | `on` | Whether the fix's removal of unused capabilities also removes those that only calls to functions losing one still needed; `off` removes only the direct ones, as before. |
| `LSC_FIX_TRANSITIVE_DROP_TEST` | `trust-callers` | `off` | For tests: `trust-callers` makes the transitive removal of capabilities take one whatever its callees still record; unset leaves that off. |
| `LSC_FIX_VERIFY` | `on`, `off` | `on` | Whether a failed build or check whose own fix is off makes a dry run of `lsc fix` to confirm the fix it promises; `off` skips the dry run and leaves the promise as the check gave it. |
| `LSC_FLAG_CATCH` | `off`, `on` | `on` | Whether `check`, `build`, `run` and `test` flag a `catch` placed after an `lsc/flags` getter, beyond the repo's baseline; `off` skips the check for one run, the kill switch. |
| `LSC_FREE_OFF_PATH` | `on`, `off` | `on` | Whether the compiler frees its large dying values in a separate task, off the critical path; `off` frees each where its last reference goes, as before. |
| `LSC_FRONT_DOOR` | `on`, `off` | `on` | Whether `lsc` runs its front door: a stand-aside is lsc's error (status 1), `LSC_COMPILER=rust` or a set `LSC_RUST` stops with an error, and `lsc build` may go to the build server; `off` does the command in this process, with no server, and gives the raw stand-aside report (its line, status 2), as lsc's own children and the compare tests ask. |
| `LSC_FUNC_ALIGN` | `on`, `off` | `on` | Whether every x86_64 function starts on a 64-byte line; `off` starts them on 32 bytes, as before, the kill switch. |
| `LSC_INSTANTIATE_QUIET` | `on`, `off`, `verify` | on, verify in CI and on our runners | Whether instantiation skips the function bodies the reached-only cut found quiet: `off` walks every body, and `verify`, which CI and the project's own runners take when unset, also fails where a skipped body makes an instance. |
| `LSC_JOB_DATA` | `on`, `off`, `verify` | on, verify in CI | Whether each job of a multi-job lowering stage starts with no data items of its own: `off` starts each with the stage's items, as before, and `verify` fails where the output differs. |
| `LSC_JSON_HOST_PARSE` | `on`, `off` | `on` | Whether a `--target node`, `js` or `dom` build's `json.decode<T>` first tries the engine's `JSON.parse`, guarded, with lib/json's own parse and decode as the fallback for every text the guard can't prove reads the same; `off` takes lib/json's path everywhere: slower, with the same outputs. It is the way back: anyone who traces a decode on JS that differs from native, or a JS regression, to this path sets it `off` for the builds affected, and says so on the issue. A program built with the path keeps it until it is rebuilt. The switch is to be removed no sooner than Mon Dec 21, 2026, and no sooner than 14 days after the first lsc release that carries the path, once that release's benchmark rerun and 14 nights of the parity fuzz have passed, unless a difference traced to the path shows up first. |
| `LSC_JS_NUMBER_INTS` | `on`, `off` | `on` | Whether `--target node` holds an int whose range fits within ±(2^53 - 1) as a JS `number` in parameters, return values and struct fields, and an `add`, `sub` or `mul` step with a mode (`saturate`, `wrap`) as a `number` when its result fits, and writes an `int` fallback of `?:` or `catch` in the value's own representation, converting the result once; `off` keeps them `bigint`s and coerces a `?:` or `catch` result as a whole, as before. When `off`, JS goes back to BigInt arithmetic: slower, with the same outputs. It is the way back: anyone who traces a JS regression to this lowering sets it `off`, and says so on the regression's issue. The switch is to be removed no sooner than Mon Dec 14, 2026, and no sooner than 14 days after the first lsc release that carries lib/json's number-represented offsets, once that release's benchmark rerun has passed, unless a JS regression traced to this lowering shows up first. |
| `LSC_KEEP_FACTS_STATIC` | `off`, `on` | `on` | Whether lowering marks its type facts static before its parallel jobs start; `off` leaves them as before, the kill switch. |
| `LSC_KEY_PRESENCE` | `on`, `off`, `verify` | on, verify in CI and on our runners | How the lowering keys read sparse per-node maps: `on` through a view of which nodes have entries; `off` reads every map; `verify`, which CI and the project's own runners take when unset, uses the view and fails where it is wrong. |
| `LSC_LINK_CACHE` | `off`, `verify`, `on` | `on` | The link cache: a build reuses kept per-module links; `off` links every module, and `verify` links every module too and fails where a kept entry differs. |
| `LSC_LINK_CODECS` | `off`, `verify`, `on` | `on` | Whether a build reuses the kept link of the JSON codecs: `off` links them every build and keeps none, and `verify` links them too and fails where the kept link differs. |
| `LSC_LINK_JOIN_REUSE` | `on`, `off` | `on` | Whether the link's join puts a module's node that has no kids into the program as it is: `off` copies every node of a module whose ids move, as before, in an `lsc build` or `lsc run` link. |
| `LSC_LINK_PATCH` | `off`, `verify`, `on` | `on` | Whether a rebuild where one module changed patches the last link rather than linking again in full: `off` always links in full, and `verify` does both and fails on a difference. |
| `LSC_LINK_TIMES` | `off`, `on` | `off` | Whether a build prints a line on standard error for each section of the module link inside the `parse` phase, as `lsc link times: <section> <ms> ms`, then a total that matches the phase; it reads the clock only and changes no output byte. |
| `LSC_HAND_JSON` | `off`, `on` | `on` | Whether checks flag JSON built by hand (by concatenation or templates) beyond the repo's baseline; `off` skips the check for one run, the kill switch. |
| `LSC_CACHE_RENEW_AFTER` | `600`, `0` | `600` | Seconds a cache hit leaves an entry's last-used time as it is before it rewrites it; the prune keeps every entry rewritten within twice that, so none used within it goes. `0` rewrites it on every hit, as before, the kill switch. |
| `LSC_LOAD_DIRS` | `on`, `off` | `on` | Whether the loader, and the build cache's store, hold each folder open and read its files through it; `off` opens each file by its whole path, as before, the kill switch. |
| `LSC_LOAD_WARNING` | `on`, `off` | `on` | Whether lsc warns on standard error when the host's load is above twice its CPUs; `off` keeps quiet. |
| `LSC_LOWER_CACHE` | `off`, `verify`, `on` | `on` | The lowering cache: a build reuses kept lowering results; `off` builds without it, and `verify` also lowers every module afresh and fails where a kept entry differs. |
| `LSC_LOWER_FORMS` | `off`, `verify`, `on` | off, verify in LightScript's CI | Whether each build checks that the walk over kept facts finds the leaves, stubs and bodies the walk over every function's ops finds: `verify` and `on` check and fail the build on a difference; `off` skips the check. Neither changes the output. |
| `LSC_LOWER_FREE` | `on`, `off` | `on` | Whether the lowering cache's decoded hits are freed once the program is lowered, before inlining; `off` keeps them to the process's end, as before, the kill switch. |
| `LSC_LOWER_INSTANCES_IN_G` | `on`, `off` | `off` | Whether the lowering cache's shared part holds generic instances: unset or `off` leaves them out, so an edit to a generic body keeps other modules' runs; `on` holds them, as before. |
| `LSC_LOWER_KEY_MEMO` | `on`, `off`, `verify` | on, verify in LightScript's CI | Whether lowering run keys reuse kept memos of their own part: `off` works out every key whole, and `verify` works them out too and fails where a memo differs. |
| `LSC_LOWER_INSTANCE_RUNS` | `off`, `on` | `on` | Whether generic instances get kept lowering runs of their own; `off` lowers them afresh in every build, the kill switch. |
| `LSC_MODULE_KEYS` | `off`, `verify`, `on` | `off` | Whether per-module keys decide the lowering cache's and the check cache's reuse: `on` uses them; `off` keeps the older keys; `verify` works out both and fails on a difference. |
| `LSC_LOWER_KEY` | `slot`, `reach` | `reach` | How a kept lowering run is keyed: `reach` by the nodes its functions reach, cutting runs at file edges; `slot` by its module's whole slot, as before. |
| `LSC_LOWER_RELOCATE` | `off`, `on` | `on` | Whether kept lowering runs are placed at this build's callees and node ids; `off` merges them at the kept indices, as before, the kill switch. |
| `LSC_LOWER_TYPES` | `names`, `ids` | `names` | How the lowering cache writes types: `names` writes each by what it is, so an edit that adds a type keeps unrelated runs; `ids` writes type ids, as before, the kill switch. |
| `LSC_LOWER_TEST_TWIN` | `off`, `g`, `last`, `before_last`, `g+last`, `g+before_last`, `later` | `off` | Test only: appends a twin of one type (`g` a type G holds, `last` or `before_last` the last or second to last declaration's) to the types the lowering cache's keys name, so the tests of types that share a name have a pair, or, joined by `+`, two pairs, and `later` adds two types, one with a part interned after it; `off` adds none. |
| `LSC_MODULE_KEYS_SAMPLE` | `16`, `all` | `16` | Under the check's module keys' verify, which hits' unchained keys are made again and compared with the pack's: `all` every one, as the nightly verify build sets it; `16` one in 16. It enters no key and changes no output. |
| `LSC_MODULE_INTERFACES` | `off`, `verify` | off, verify in CI and on our runners | Whether a build also works out what each module reads of its imports and logs each place that disagrees with the check's module stamp; it keys nothing and changes no output; `off` works out nothing, the kill switch. |
| `LSC_NODE_GAPS` | `on`, `off` | `on` | Whether a native `lsc check` or `lsc run` of a program whose `// targets:` line names node warns of constructs `--target node` cannot build; `off` keeps quiet. |
| `LSC_OUTPUT_EXCHANGE` | `on`, `off` | `on` | How a native build puts its program at `-o`: `on` swaps it with the old file in one step; `off` renames it over the old one, as before, the kill switch. |
| `LSC_OUTPUT_FROM_ENTRY` | `on`, `off` | `on` | Whether a native build makes `-o` from the build cache's entry (a block-sharing clone where the file system has one, or, where `LSC_OUTPUT_LINK` is on and no clone can be made, a read-only hard link, else a copy) rather than writing the program a second time; `off` writes the bytes again, as before, the kill switch. |
| `LSC_OUTPUT_LINK` | `on`, `off` | `on` | Whether a native build may make `-o` a hard link of the build cache's entry, made read-only (0555), where no clone can be made (ext4), so the program is written once; the cache serves the entry only while its recorded size, inode and mtime hold. `off` leaves the link out (clone, copy, then write), the kill switch. |
| `LSC_PACKAGE_ONLY` | `on`, `off` | `on` | Whether `lsc fix` writes `pub(package)`, narrowing, under `--rule package-only`, the `pub` items that only their package's modules use (from the repo's `lightscript.package-uses`) and declaring a new sibling use `pub(package)`; `off` writes `pub` as before and narrows nothing, the kill switch. |
| `LSC_QUOTE_NEXT` | `on`, `off` | `on` | Whether a one-file build or check stopped by a single-quoted string also shows the first error the quote hides; `off` shows only the quote's error, the kill switch. |
| `LSC_REACHED_CHECK` | `auto`, `reached`, `full` | `auto` | Which type check a reached-only build (`lsc test`, `lsc run --dev`) runs: `auto` takes the kept full check where most library bodies are reached; `reached` always checks only the reached bodies; `full` always takes the full check. |
| `LSC_REACHED_ONLY` | `off`, `verify`, `on` | `on` | Whether `lsc test` and `lsc run --dev` lower only the functions reached from `main`: `off` lowers every function, and `verify` cuts again walking every kept function and fails where the two differ. |
| `LSC_REACHED_SERVICES` | `on`, `off` | `on` | Whether a reached-only build drops the services no reached node names; `off` keeps every service whole, as before, the kill switch. |
| `LSC_REACHED_SKIP` | `on`, `off` | `on` | Whether a reached-only build finds the dropped functions by walking only their nodes and the kept ones that may share them; `off` walks every kept function, as before, the kill switch. |
| `LSC_REACHED_TASKS` | `off`, `verify`, `on` | on, verify in CI | How the reached-only cut walks the call graph: `on` in waves of parallel tasks; `off` one function at a time, as before; `verify` does both and fails on a difference. |
| `LSC_REACHED_WALK` | `on`, `off` | `on` | How the reached check finds which library bodies to check: `on` by a walk of the call graph; `off` by the older discovery pass, as before, the kill switch. |
| `LSC_REACH_CHECK` | `auto`, `on`, `off` | `auto` | The check that no kept function calls one the reached-only cut dropped: `on` always runs it and `off` never does; `auto` runs it in CI and under `LSC_REACHED_ONLY=verify`. |
| `LSC_REFUSAL_SCANS` | `fast`, `old`, `verify` | `fast` | The scans that refuse a program's camera, keychain and GPU use: `fast` uses the name index; `old` runs the earlier scans, the kill switch; `verify` runs both and fails on a difference. |
| `LSC_REST_REUSE` | `off`, `on`, `verify` | off, verify in CI and on our runners | Whether the checker keeps each module's rest-parameter lists between builds: `off` gathers every list again; `on` reuses them; `verify` reuses them, gathers them too and fails on a difference. |
| `LSC_REUSE_VALUES` | `on`, `off` | `on` | Whether lowering works a value out once where a block would work it out twice; `off` lowers each use apart, as before, the kill switch. |
| `LSC_RUNTIME_FIRST` | `on`, `off` | `off` | The text layout of an x86_64 Linux build: `on` lays the heap helpers, the functions lsc makes and the runtime units before the program, so an edit to the program moves none of them; unset or `off` lays the program first. |
| `LSC_RUN_CACHE` | `off`, `verify`, `on` | `on` | The run cache of built programs that `lsc run` and `lsc test` reuse: `off` builds every time without it, and `verify` keeps it but still loads and keys the sources on every run, so a stale entry shows. |
| `LSC_RUN_CACHE_LOG` | `1`, `2`, `0` | `0` | The run cache's log on standard error: `1` prints each hit, miss or off and each prune that drops programs; `2` also prints what the manifest did; `0` prints none of it. |
| `LSC_SERVER` | `off`, `verify`, `on` | on in a git checkout on Linux; off in CI, on our runners and PR hosts, under LSC_FIX=off and on macOS | The resident build server that serves builds in a git checkout: `on` asks for one even where it would not start by default, `off` never starts one, and `verify` asks for one and also checks every build it serves against a plain build. |
| `LSC_START_SIGNATURES` | `off`, `verify`, `on` | on; verify in CI until Dec 11, 2026 | Whether the checker's start step checks signatures in parallel tasks: `off` checks them one after another, and `verify` does both and fails on a difference. |
| `LSC_START_TASKS` | `off`, `verify`, `on` | `on` | Whether the checker's start step runs its per-item checks (functions, structs, aliases and the rest) in parallel tasks: `off` runs them one after another, and `verify` does both and fails on a difference. |
| `LSC_TEST_FILES` | `parallel`, `serial` | parallel where a folder asks | Whether `lsc test` runs the test files of a folder whose package.lsc or deps.lsc has the `lsc test: parallel` line at once, each in its own TMPDIR; `serial` runs every test build as without that line, the kill switch. |
| `LSC_SOURCES_CACHE` | `off`, `verify`, `on` | `on` | The tree cache of parsed modules that a build reads rather than parsing again: `off` reads and writes no entries, and `verify` parses every module and fails unless each kept tree matches byte for byte. |
| `LSC_TREE_STORE` | `on`, `off` | `on` | Whether the tree cache also keeps the trees of modules the loader parsed itself, so the next program that imports them reads a kept tree; `off` keeps only the trees the imports memo supplied. |
| `LSC_TREE_MOVE` | `tasks`, `serial`, `verify` | `tasks` | Where each kept tree is re-keyed to its module's first line: `tasks` in the task that read it; `serial` on the build's thread, one module at a time, the kill switch; `verify` does both and fails on a difference. |
| `LSC_ZERO_AREAS` | `on`, `off` | `off` | Whether lowering zeroes every frame area first: unset or `off` skips an area the ops after it write whole; `on` zeroes every area, as before, the kill switch. |

<!-- /switch-docs: table -->

## Refactoring: `lsc refactor` (`lsc doc refactoring`)

Rename with `lsc refactor rename`, never with `sed`, `awk` or a search
and replace: a text edit can rename another `x` that still checks.

```sh
lsc refactor rename geometry.dot dotProduct .     # a function, every module
lsc refactor rename geometry.Point.x left .       # a field
lsc refactor rename Counter.add bump main.lsc     # a method
lsc refactor rename main.lsc:12:5 total .         # by a place, any use
lsc refactor rename main.lsc:30:7 limit .         # a local or parameter, by place
lsc refactor rename --check --json Point Vec2 .   # plan and prove; write nothing
```

```text
geometry/point.lsc: renamed
geometry/point.lsc:8: `pub fn dot(a: Point, b: Point) -> int:` -> `pub fn dotProduct(a: Point, b: Point) -> int:`
main.lsc: renamed
main.lsc:6: `_ <= log.out(geometry.dot(p, p))` -> `_ <= log.out(geometry.dotProduct(p, p))`
lsc refactor: renamed function `geometry.dot` to `dotProduct`: made 2 edits in 2 files
```

1. It renames the program's own functions and constants, structs, type
   aliases, interfaces and services, struct fields, the cases of a type
   that is only cases (`type Code = .one | .two`), at `.one` and
   `Code.one` uses, and the methods of structs and services, with every use in every module of the program:
   calls, method calls, field reads, `now x.f =` paths, struct literal
   labels, type names, `is`, `fits`, pipe cases, `impl` lists and
   `import m.{name}` lists. Only those identifier tokens change; comments
   and strings do not. It also renames a local binding (a `let` or plain
   local, a parameter, a loop or pattern name, a closure's parameter),
   named by a place at its binding or a use: only that binding and its
   uses change, never another function's local of the same name, and a
   new name that another binding in scope would take over (a closure's
   parameter that shadows it, say) is refused.
2. The symbol is `name`, `module.name` (`http/router.Route`),
   `Type.member` for a field or a method, or a place, `file:line:col`, at
   its declaration or any use. A local has no path: name it by a place. A name that matches two symbols is an
   error that lists each with its line.
3. The program must check before the rename. After it, the program must
   check with no new warning, every use must name the same declaration
   under its new name, every local binding must keep its own uses, and every call, method and expression must
   resolve as before and keep its type. Otherwise the error names the
   line that would change, and nothing is written.
4. It refuses a rename that could change what the program does while it
   still checks: a field or method that a `fits` test or bound could see;
   a field that `json.encode` or `json.decode` reads, since its JSON key
   would change; a case that `json.encode` or `json.decode` reads or
   writes, since its JSON string would change; a method lsc calls by name (`text`, `compare`, `next`);
   and a name used in a closure that nothing calls, which lsc never
   type-checks. It refuses a new name that is a built-in's, a reserved
   word, or not a name.
5. Not yet: an interface's methods and fields, a service's fields, a
   case of a union with other members (`type Reading = Level | .none`),
   modules, and a field that a pattern such as
   `{x} := p` binds. Nor `move`, `signature` and `extract`, which are
   planned.
6. It reads the files and folders given (`.` by default), each folder's
   test files with it as `lsc build --tests` reads them, and what they
   import, and writes only the program's own files, never a `--dep`'s.
   So a rename reaches the tests that use the name, and those tests must
   check before and after it too. Each file is
   read again before it is written; a file that changed since the rename
   was planned stops it, and nothing is written. A `pub` name's report
   notes that packages that import it must rename their uses too.
7. `--check` prints the edits as "would rename" and writes nothing. It
   exits 0 when the rename would work and 1 when it is refused.
   `--json` prints one object instead: `symbol`, `kind`, `new`,
   `declared`, `written`, `notes`, and `files`, each with its `sha256`
   and its `edits` (`line`, `column`, byte `start` and `end` in the file
   as read, `old`, `new`, and the line `before` and `after`). A refusal
   is `{"command": "rename", "error": {...}}`, with exit status 1.

## Testing

Tests go in test files, `x.test.lsc`, beside the code they test, as
`describe` and `it` blocks (docs/l10-test-tool.md):

```lsc-fragment
// counter.test.lsc, beside counter.lsc
import lsc/testing.{expect, expectEqual}

describe "Counter":
  mut c = Counter(count: 0)
  it "starts at zero":
    expectEqual(c.count, 0)!

  it "counts up" {
    now c.bump()
    expectEqual(c.count, 1)!
  }

it "reads its fixture" [fs.read]:
  text <= fs.readTextStrict("testdata/one.txt")!
  expect(text.trim() == "1", "the fixture holds 1")!
```

1. `lsc test <dir>` builds the folder's `.lsc` files with its test files,
   into one dev build, and runs each `it`. Every build without `--tests`
   leaves `*.test.lsc` out of a folder.
2. A test's name is its blocks' texts joined with spaces:
   `Counter counts up`. Names are unique in a folder.
3. A `describe` block's lines above its first `it` or `describe` are
   setup: each `it` runs alone, with the setup above it run afresh, so no
   test sees another's changes. Lines go above the first test, and there
   is no teardown.
4. `!` passes up any error, and the test fails with it: a test declares
   no return type. A block names the capabilities its tests use after its
   text, as `[fs.read]`.
5. Anywhere but the top level of a test file or a `describe` block,
   `describe` and `it` are ordinary names. A test file has no `fn main`.
6. A pass prints nothing. A failure prints one block, then the counts.
   Had `counts up` expected 2:

   ```text
   FAIL counter.test.lsc:9 Counter counts up
     counter.test.lsc:11: expected 2, actual 1
     rerun: lsc test . --name 'Counter counts up'
   2 passed, 1 failed
   ```

7. `lsc test --list` prints each test's `file:line name`;
   `--name <name>` runs that test (repeatable), `--filter <text>` the
   tests whose path or name holds the text, and `counter.test.lsc:9` the
   innermost block at line 9. `--shard <k>/<n>` keeps only the k-th of n
   shares of the tests found: each entry whose place in discovery order,
   from 0, mod n is k, a folder of `it` blocks staying whole (but see
   `--shard-times`). Before
   sharding, `--filter` narrows the discovered entries and cases and
   refuses an empty result, and `--name` then narrows that result and
   refuses a name absent from it; a share they or a large n leave empty
   runs nothing and passes. `--list --shard k/n` lists the program paths
   and parsed cases of the share's entries: a folder with no parsed
   cases lists none, but a run still builds it. `--shard-times <file>`,
   with `--shard`, deals the shares by the file's `<ms><tab><entry>`
   lines instead: longest first, each to the share with the least time
   so far, an entry the file doesn't name at their median after them; a
   folder of `it` blocks some of whose test files the file names goes as
   those files, each share running the folder's build with only the
   tests of its own files, so each test is still in exactly one share; a
   file that names none of the entries keeps index mod n, and a file
   that can't be read or a malformed line fails the run.
   the tools-programs test passes a part-times TSV file,
   which CI's `part-times` writes, with a row for each `  file` line
   of a `--file-times` run. `--file-times` runs a
   folder's build once for each of its test files, one after another
   under the one `--timeout`, and prints each file's own time under the
   build's line, as `  file counter.test.lsc: 1.2 s`, until a run meets
   the limit (no file after it runs). CI's steps mode is to read
   those lines to deal a split step's files by time.
8. `lsc build --tests <dir> -o <file>` writes the dev program that `lsc
   test` runs, for a build system to run: it takes `--name <name>` and
   exits 0, 1 when a test failed, or 2. `lsc check --tests <dir>` checks
   it. Bazel's `lsc_test`, in bazel/lightscript.bzl, builds and runs it
   (docs/l10-test-tool.md, "Bazel").

A test program, the older form, is a program whose `main` returns `null`
or `0` when it passes. `lsc/testing` holds the checks: each gives `null`
when it holds, and an error when it does not, so `!` after a check ends
`main` (or fails an `it`) with that error.

```lsc
import lsc/testing

fn main[log]() -> null | testing.Failure:
  testing.expect("a,b".split(",").length() == 2, "split makes two parts")!
  testing.expectEqual("abc".slice(0, 2) ?: "", "ab")!
  testing.expectEqual([3, 1, 2].sorted(), [1, 2, 3])!
  log("ok")
```

```output
ok
```

`main` prints the error's name and message, then each other field, and
exits with 1. Had the last check been `[3, 1, 2]` against `[1, 2, 3]`:

```text
lsc::testing::NotEqual: expected [1, 2, 3], actual [3, 1, 2]
  at: test_sort.lsc:6
  expected: [1, 2, 3]
  actual: [3, 1, 2]
```

1. `testing.expect(ok, message)` gives `null | TestFailure`, and
   `testing.expectEqual(actual, expected)` gives `null | NotEqual`.
   `testing.Failure` is either. Each error has `message`, and `at`: the
   file and line of the call, from `callerLocation()`
   (`lsc doc functions`).
2. `expectEqual` compares with `==`. Its two values have one type that
   fits `Equal` (`lsc doc generics`): numbers, Strings, Lists, Maps,
   tuples, unions and structs of them. `NotEqual`'s `expected` and
   `actual` are the values as `debugText` writes them, with a str in
   quotes, so `"1"` and `1` differ. When either is over 40 bytes, the
   message is the text around the first difference, with `…` where it
   goes on, and where the difference starts: for two Strings, the
   character of the str, counted from 1, and for any other value the
   character of its printed text: `expected …160, 170, 180…, actual
   …160, 7, 180… (from printed character 76)`.
3. A helper that checks for its caller passes the caller's place on, as
   one more argument, so the failure names the line that called the
   helper, as `expectSorted` does below.
4. A program with a `package.lsc` imports `lsc/testing` as any program
   does, unless it names a dependency named `lsc`; one with a registry
   row whose `pkg` is `lsc/testing` takes that row's version instead
   (`lsc doc libraries`).
5. A test that cannot run where it is, as one that needs a tool the host
   lacks, ends with `testing.skip("needs git on PATH")!`: a `TestSkipped`, whose `message` says why and
   whose `at` is the call's place. `lsc test` counts it as skipped, never
   as passed or failed (items 7 and 9 below).

```lsc-check
import lsc/testing

fn expectSorted(xs: List<int>) -> null | testing.NotEqual:
  testing.expectEqual(xs, xs.sorted(), callerLocation())

fn main() -> null | testing.Failure:
  expectSorted([1, 2, 3])!
```

```sh
lsc test                         # every test under this folder
lsc test app lib/json/tests      # the tests under app, and one test
lsc test app/store.test.lsc:12   # the `it` or `describe` block at line 12
lsc test app --name 'Store saves a row'   # one test, by its name
lsc test --filter store --timeout 30s
lsc test --target node           # build and run each test with node
lsc test --list                  # the tests it finds, without running them
lsc test --shard 0/4 tools       # the first of 4 shares of the tests under tools
```

1. A test is an `it` block of a test file, and each folder whose test
   files hold one is a test build. A test program is a file named
   `test_*.lsc` that declares `fn main`, or a folder named `tests` that is
   one program: a package's `tests/` (it has
   a `package.lsc`, and builds as `lsc run tests/` builds it), or a folder
   in which exactly one file declares `fn main`, built with the files
   beside it. In a `tests` folder where more files declare `fn main`, each
   `test_*.lsc` file is a test of its own. A `test_*.lsc` file without
   `fn main` is a module file, not a test. A `.lsc` file named on the
   command line is a test whatever its name.
2. `lsc test` searches each folder it is given, and the current one when
   given none, through every subfolder except hidden ones, `vendor`,
   `node_modules`, `fixtures`, `testdata`, `harness` (programs that
   another test runner drives, with what it sets up) and any folder with
   a `CACHEDIR.TAG` file, such as cargo's `target/`. It searches such a
   folder when it is named on the command line. It does not follow a
   symbolic link to a folder. A subfolder it cannot read prints as
   `SKIP` with the reason, and the other tests still run.
3. Each test is a dev build (`print` works), kept in the `lsc run` cache:
   an unchanged test is not built again. A program test (`main` and no
   `it` blocks) keys as `lsc run --dev` of it does, so `lsc run --dev` of
   it reuses its build; a folder with `it` blocks keys as a `--tests`
   build, which `lsc run` does not make. One lsc process
   builds every test, so the runtime is compiled once for all of them.
4. `--jobs <n>` tests build and run at once; the default is `LSC_JOBS`
   where it is a whole number from 1 to 1,024, else `LSC_RESERVED_JOBS`
   (or the older `PICK_JOBS`) where a host reservation sets it to one, at most the CPUs lsc may use,
   else half the CPUs lsc may use, as `env.cpuCount()` counts them
   (a CPU affinity or a cgroup's CPU quota lowers it: "Host facts", item
   6), and at least 1. Where `LSC_JOBS` is set, it also sets the cores
   that `lsc check` and `lsc check --each` size their jobs from, no more
   tests (or `--each` checks) than its cores build at once, a given
   `--jobs` too, and each build's and check's compiler runs with
   `LSC_CPU_WORKERS` set to its share of the cores, at least 1, unless
   `LSC_CPU_WORKERS` is already set. A host reservation's ssh wrapper sets `LSC_JOBS`
   to the run's reserved cores, never the host's idle count, and leaves it
   unset for a run of every core of the host; a build host's sandbox sets it to
   a job's leased cores where nothing else does.
   `--verbose` says on standard error how many run at once, and whether
   `--jobs` gave the count or it is the default. Each test runs from the
   folder `lsc test` runs in, with no arguments and standard input from
   `/dev/null`, so a read gets end of file at once; `args.script()` is
   its path.
5. Each test runs in a process group of its own, with a limit that starts
   once it is built: `--timeout 30s` (or `500ms`, `5m`, `1h`; default
   `5m`). At the limit lsc kills the group, and the test fails. When a
   test ends, lsc kills whatever it left running in its group. On Linux,
   where the system gives lsc a cgroup it can write (as `proc.start`'s
   `contain: true` needs), each test also runs in a cgroup of its own,
   and both kills reach everything it started, by any route: a process
   it starts in a group or session of its own (`group: true`,
   `session: true` or `detach: true`, `setsid` or a double fork) ends
   with it too. Elsewhere (no such cgroup, or macOS) such a process is
   not in the test's group, so it outlives both kills: the test must stop
   it. If it holds the test's output open, lsc stops reading 2 s after
   the test ends and says so under its output. A contained test that
   reads its own cgroup (`/proc/self/cgroup`, `cpu.max`, `memory.*`,
   `cgroup.procs`) sees a cgroup of its own, `lsc-<pid>-<n>`, with no
   controller files, not the cgroup `lsc test` runs in.
   `LSC_TEST_CONTAIN=off` runs every test in its process group alone, as
   where no cgroup is given.
6. A test's standard output and error are kept together, in order: their
   first and last 512 KB. lsc prints them only for a failed test, or for
   every test with `--verbose`.
7. A test whose `// targets:` lines leave out the target it would run on
   (`native`, or `node` with `--target node`) is skipped. So is a test
   that ends with lsc/testing's `TestSkipped` (`testing.skip(why)`): a
   test program whose `main` returns it, and each `it` block that does.
   No other ending is a skip: a struct of a program's own named
   `TestSkipped` is its error, and fails.
8. A test program that starts another program with `lsc run` names it
   on a line `# lsc runs: <path> ...` (or `// lsc runs:`), each path from
   the test's folder. Before the test's clock starts, `lsc test` builds
   each one into the run cache (`LSC_RUN_BUILD_ONLY=1`, through the build
   pool like the test's own build), so the test's `lsc run` of it is a hit
   and a cold build never counts against the test's time limits. One that
   doesn't build fails the test, with its errors. With the run cache off,
   nothing is built ahead. A folder's `*.test.lsc` build reads no such line.
   A test program whose text opens a list `["run", <program>, "--"`, as in
   `proc.output("lsc", args: ["run", path, "--", ...])`, or one that opens
   `["lsc", "run", <program>, "--"` as the arguments of `/usr/bin/env` (a
   run that gives flags such as `--dep` before its program is not read:
   they are in its run key, so no pre-build helps it), and has no such
   line gets one warning line, ``starts `lsc run` but has no ...``; it
   still runs and passes or fails as before. A test that runs only programs it writes
   itself, which can't be built ahead, says so with `# lsc runs: -`.
9. A test's dependencies come from a `deps.lsc` in its folder, as
   `lsc run` reads them ("A package outside lib/", in `lsc doc
   libraries`), so tests that import their module as a dependency and
   tests beside the module, which find it as a folder, run in one
   `lsc test`. A `--dep` given to `lsc test` is every test's.
   A folder of `*.test.lsc` files whose package.lsc, else deps.lsc, has
   the line `// lsc test: parallel` runs its build once for each test
   file, up to `--jobs` of them at once (at most 16; under LSC_JOBS at
   most its cores; tests and file runs together never pass that count),
   each with what is left of the one `--timeout` and a `TMPDIR` of its
   own, which lsc removes after, so two files that write one path under
   TMPDIR do not collide; a fixed path outside TMPDIR is still shared.
   Each file's output is kept until all have ended and printed in file
   order, so the build's line, its failures (each with its file and
   test) and its counts read as one run of the build would; with
   `--file-times` they read as that flag's runs do. Without the line,
   the build runs once. `--jobs 1`, or `LSC_TEST_FILES=serial` in `lsc
   test`'s environment, runs every build as it runs without the line;
   lsc refuses any other value of it but `parallel`. package.lsc's
   `test_parallel: true` and deps.lsc's `Tests(parallel: true)` are
   accepted but not yet read; don't write them until a release that
   accepts them is the one in use, since older releases refuse them.
   Then `lsc test` reads them in place of the line.
10. One line prints as each test ends: `PASS app/test_store.lsc (40 ms)`,
   `FAIL test_bad.lsc (exit 1, 12 ms)` or `SKIP ...`, with `built in` when
   it was built; a test program that skipped prints `SKIP test_x.lsc
   (needs git on PATH, 12 ms)`. Under a test build's line, each of its `it`
   blocks that skipped prints `  SKIP <name>: <why>`, without `--verbose`. A test whose `main` returned an error gets a second
   line: the error's `at` field and message, as
   `  test_sort.lsc:6: expected [1, 2, 3], actual [3, 1, 2]`, when `at`
   is a place, a `.lsc` file and a line as `callerLocation()` gives them;
   else its name and message, then an `at` that is no place, as a
   `DecodeError`'s or `ParseError`'s byte offset:
   `  DecodeError: $.xs[2]: expected an int, found a string (at: 14)`. An
   `at` of `null` is left out. lsc reads that line from the end of
   the test's output, where `main` writes its error, so a test that exits
   1 after writing a line of that shape itself gets it too. Then each
   failure prints its output
   under a `--- FAIL` line, and the last line counts them:
   `12 passed, 1 failed (3.4 s)`, with `, 2 skipped` when tests skipped.
   The exit status is 1 when any test failed, and 0 otherwise: a skip is
   no failure.

## Keywords and reserved names

```lsc-error
fn render(task: str) -> str: task
fn main(): pass
// error: `task` is a keyword, not a name: rename it, as in `job`
// fix: `fn render(job: str) -> str: job`; a field may keep the word, as `s.task`.
```

1. The keywords: `and`, `break`, `continue`, `elif`, `else`, `End`,
   `enum`, `error`, `false`, `fits`, `fn`, `for`, `if`, `impl`, `in`,
   `interface`, `is`, `let`, `match`, `mut`, `None`, `not`, `now`,
   `null`, `or`, `pass`, `return`, `service`, `struct`, `task`, `true`,
   `type`, `while` and `yield`.
2. No binding, parameter, loop variable, closure parameter or service
   state may take a keyword. A field may, where it is declared and where
   a struct literal or a read names it (`now: int`,
   `Timer(now: 3)`, `t.now`), and so may a method (`fn type(self)`,
   called as `x.type()`). A keyword where a name goes is an error that
   names the keyword and a name to use instead: `now_ms` for `now`,
   `job` for `task`, `failure` for `error`, `kind` for `type`, `input`
   for `in`.
3. Some keywords read as names because of what they do: `now` marks a
   change (`now x = 1`), `task` starts a task, `error` declares an
   `error struct`, `type` an alias, and `in` belongs to `for x in xs`.
   `match` and `enum` are old spellings, each refused with the form that replaced
   it.
4. These words are names everywhere but in one place, so a program may
   bind them: `import` and `pub` at the start of a line, `as` after an
   import's path or a value (`x as Shape`), `await` before a call (and
   before `:`, `for` or `while` in the old task blocks, which are
   refused with `tasks.all:` or `tasks.settle:`), `then` after
   a task's handle, `asm` before a name,
   and `scopes:` in an annotation.
5. Built-in names are no keywords; `lsc doc modules`, "Built-in names",
   gives their rules. A program's own struct, alias or interface may not
   take a built-in type's name, such as `int`, `uint8`, `bool`, `unit`,
   `never`, `str`, `List`, `Map`, `Task`, `Channel`, `Seq`,
   `Iterator` or `End` ("`str` is defined twice: the other definition
   is built in"), and a function may not take most of them (`fn int()`,
   `fn List()`: "`int` is a type and cannot name a function") or
   `ed25519`. The capabilities (`fs`, `log`, `clock`, `random`, `proc`,
   `net`, `listen`, `args`, `env`, `stdio`, `signals`, `mem`, `gpu`,
   `camera`, `arch`, `keychain`, `dom`, `storage`) and `math` are no
   types: a program's own function, struct or service may take one, as
   `fn fs()`, and a capability list still means the capability, as
   `math.pi` still means the namespace.

## Common errors

Each block fails `lsc check` with the message on its `// error:` line. Its
`// fix:` line says what to write instead.

```lsc-error
// error: cannot prove that `b[i]` is in bounds
// fix: guard it (`if i >= 0 and i < b.length(): b[i]`), loop with `while i < b.length():`, or write `int(b.get(i) ?: 0)`. The same holds for `xs[i]` and for `xs[0]`. The list must be a local name: for a field, bind it first, `xs = self.xs`.
fn first(b: Bytes, i: int) -> int: b[i]
fn main(): pass
```

```lsc-error
// error: cannot prove that `*` does not overflow `int`
// fix: give the inputs range types (`w: int in 0..10_000`), or write `w.mul(h, saturate)`.
fn area(w: int, h: int) -> int: w * h
fn main(): pass
```

```lsc-error
// error: cannot prove that `+` does not overflow `int`
// fix: bound the value (`while n < 1000:`). With no bound, as here, `lsc fix` writes `n.add(1, saturate)`: `n` is a local that counts up by one from a literal. Elsewhere, name the mode yourself: `a.add(b, saturate)`, `wrap` or `checked`; for `-`, `a.sub(b, saturate)`.
fn main():
  let n = 0
  while true: now n = n + 1
```

```lsc-error
// error: this loop never ends once it starts: nothing in it changes `job`, and nothing leaves it
// fix: change the binding in the loop (`now job = next(job)`), leave it (`if job.done: break`), or, for a loop that runs until the program stops, write `while true:` inside `if not job.done:`.
struct Job:
  done: bool

fn run[log](job: Job):
  while not job.done:
    log("working")

fn main[log]():
  await run(Job(done: true))
```

```lsc-error
// error: this loop goes round again after an error
// fix: `while chunk <:= s.read(max: 4096)!:` returns the error, `if chunk is IoError: break` in the body stops at it, and `if chunk is IoError: continue` goes on. Testing only `chunk is Bytes` does not handle the error. lsc-89a37e35's `lsc migrate` wrote the loop as it was: `while true:`, then `chunk <= s.read(max: 4096)` and `if chunk is null: break`.
fn main[proc]() -> null | IoError:
  p <= proc.start("/bin/echo", args: ["hi"])
  child = p!
  let n = 0
  while chunk <:= child.stdout.read(max: 4096):
    now n = n.add(1, saturate)
  null
```

```lsc-error
// error: nothing to wait for: `twice` does not do I/O
// fix: `x = twice(2)`, a plain call; `lsc fix` drops the wait.
fn twice(n: int in 0..9) -> int: n * 2
fn main():
  x <= twice(2)
```

```lsc-error
// error: `mut` is for a struct, List, Map, Set or Bytes changed in place, and `s` has type `str`: declare it with `let`
// fix: `let s = "a"`.
fn main():
  mut s = "a"
  now s = s + "b"
```

```lsc-error
// error: `fill` takes `items` as `mut`; write `mut xs`
// fix: `fill(mut xs)`.
fn fill(mut items: List<int in 0..9>): now items.push(1)
fn main():
  mut xs: List<int in 0..9> = []
  fill(xs)
```

```lsc-error
// error: `set` is only for `GpuBuffer` in a `gpu` function
// fix: `if i < xs.length(): now xs[i] = 3`.
fn main():
  mut xs = [1, 2]
  now xs.set(0, 3)
```

```lsc-error
// error: unknown method `text` for `List<int>`
// fix: `xs.map(x => x.text()).join(", ")` gives one str. A dev build can `print(xs)`.
fn main[log]():
  print([1, 2].text())
```

```lsc-error
// error: unknown capability operation `args.get`
// fix: `args.list().get(0) ?: ""`.
fn main[log, args]():
  print(args.get(0))
```

```lsc-error
// error: unknown capability operation `clock.now`
// fix: `clock.nowMs()`, or `clock.monoMs()` to measure time.
fn main[log, clock]():
  print(clock.now())
```

```lsc-error
// error: `\u` needs one to six hex digits in braces
// fix: write the code point in braces, as `"\u{41}"`.
fn main[log]():
  print("\u0041")
```

```lsc-error
// error: no `fn main()` found
// fix: add `fn main():`. In a directory of sources, one file holds it. A library has no `main`: check it with `lsc check --lib <source>`.
fn helper() -> int: 1
```

```lsc-error
// error: expected `bool`, found `bool | lsc/crdt.CrdtError`
// fix: bind the result, then `if r is crdt.CrdtError: return r`, or use `!` in a function that returns `crdt.CrdtError`.
import lsc/crdt

fn main[log]():
  mut seq = crdt.Fugue()
  ok: bool = now seq.insert(crdt.Id(counter: 1, replica: "a"), null, null, "x")
```

```lsc-error
// error: `match` was removed; use a pipe-case `if`
// fix: `if x:` with `| == 3:` arms, as in "Control flow".
fn main[log]():
  x = 3
  match x:
    | 3: print("three")
```

```lsc-error
// error: `log.out` needs `log`; `main` does not hold it
// fix: `fn main[log]():`. A helper that calls `log.out` needs `[log]` too, as in `fn show[log](x: int)`.
fn main():
  _ <= log.out(1)
```

```lsc-error
// error: `print` is for dev builds
// fix: run a dev build, `lsc run --dev main.lsc` (`--dev` before the first source), or write `log(x)` in `fn main[log]()`.
// build: prod
fn main():
  print(1)
```

```lsc-error
// error: `fs.readTextStrict` waits for I/O; write `x <= fs.readTextStrict(...)`
// fix: `text <= fs.readTextStrict(path)`, then `text!` or `if text is IoError:`.
fn main[fs]():
  text = fs.readTextStrict("/tmp/x")
```

```lsc-error
// error: the task is never waited: wait for it with `<=`, or start it inside a `tasks.all:` or `tasks.settle:` block
// fix: `x <= handle`.
fn one() -> int: 1
fn main[task]():
  handle = task one()
```

```lsc-error
// error: `push` changes `xs`; write `now xs.push(...)`
fn main():
  mut xs = [1]
  xs.push(2)
```

```lsc-error
// error: `count` is already declared; use `now count = ...` to reassign it
fn main():
  let count = 1
  count = 2
```

```lsc-error
// error: expected `int`, found `int | null`
// fix: `(x ?: 0) + 1`, or narrow first: `if x is int:`.
fn main[log]():
  x: int | null = 3
  print(x + 1)
```

```lsc-error
// error: `xs.get(...)` is `List<int>`'s built-in method `get`, not your function `get`, which takes this receiver too
// fix: call yours as `get(xs, 0)`, or rename it, for example to `fetch`.
fn get(xs: List<int>, i: int) -> int: i
fn main[log]():
  xs = [1, 2]
  print(xs.get(0) ?: 0)
```
