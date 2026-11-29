# lsc

LightScript v2: a new compiled language. `lsc` is lsc2, the self-hosted
compiler, written in LightScript (compiler/lsc2). It writes native code
for x86_64 and arm64 itself, with no LLVM and no clang, and JavaScript
for node and the browser. The Rust compiler that bootstrapped it is
gone from main; git history keeps it, and its last release is named in
docs/upgrading/next/the-rust-lsc-is-gone.md.

Start with [docs/reference.md](docs/reference.md): the language, capabilities, library and commands on one page.

New to LightScript, or a coding agent? Read [docs/lightscript.md](docs/lightscript.md) first: the language by example, under 10,000 tokens.

Note, which lived here until Oct 7 2026, is now its own repository on the forge,
`mirror/note`.

## Use

1. Get a release: `lsc update` from any lsc, or the release the
   promoted pointer names (`lsc-<target>`), checked against its
   line in the release hash list.
2. `lsc run examples/fib.lsc`

To build lsc from this checkout, lsc builds itself from a seed: the
release the bootstrap pin names, which must build
compiler/lsc2; a recent lsc usually
does too.

```
<seed> build compiler/lsc2 -o stage1
./stage1 --write-home --commit $(git rev-parse HEAD) -o home
./stage1 build --home home compiler/lsc2 -o lsc
./lsc --version     # lsc <the commit>
```

`--write-home` packs lib/, runtime/ and the other files lsc carries into
the binary, so it prints `lsc <commit>`, which a project pin checks. A
release builds the same chain with `LSC_BUILD_CACHE=off` and `--target
<target>` for each target, and stage 2 must build stage 3 byte for byte
(the release tool). Upgrading from an older lsc:
[docs/upgrading/2026-11.md](docs/upgrading/2026-11.md).

Commands: `lsc check`, `lsc build [-o out]`, `lsc run`, and
`lsc test`, which finds the `test_*.lsc` programs and `tests/` folders under
a folder and runs them in parallel (`lsc doc testing`). `lsc --help` lists
them all.

A `.lsc` file whose line 1 is `#!/usr/bin/env -S lsc run` runs directly once
it is executable. `lsc run` caches the native build in
`${XDG_CACHE_HOME:-$HOME/.cache}/lsc/run/`, so a second run of an unchanged
script skips the compile (docs/script-mode.md).

## Moving a consumer's pin

The repository has an internal tool that moves one consumer project to a new
lsc commit. It works in the consumer's checkout and leaves the result
uncommitted: the project's pin files and their sha256s, its vendored lib/
copies and their digests, downstream compiler manifests, `lsc migrate` across
its LightScript sources, the re-locks that follow, and `lsc check`. It can
also check each source with the lsc pinned now, and list each one that passed
then and fails now. It needs the commit's release binaries built first
(docs/install.md). Its report lists anything only the consumer's owner can
decide, and the owner commits the change. This tool is not part of the public
copy.

## The language today (milestones M1 to M26)

A short tour. Each milestone's doc in [docs/](docs/) has the full rules. Save the program as
`main.lsc`; `lsc run main.lsc` prints the lines below it.

```lsc
fn fib(n: int in 0..90) -> int:
  if n < 2:
    return n
  fib(n - 1).add(fib(n - 2), saturate)

fn main[log]():
  limit = 10          // a constant
  let i = 0           // a mutable binding
  while i < limit:    // inside the loop, i is in 0..9
    _ <= log.out(fib(i))
    now i = i + 1
```

```output
0
1
1
2
3
5
8
13
21
34
```

1. Types: `bool`; `int8` to `int64` and `uint8` to `uint64`; `int` is
   `int64`. A range type narrows an integer type: `int in 0..90`
   (inclusive) or `int in 0..<90`.
2. `x = e` declares a constant. `let x = e` declares a mutable binding.
   `now x = e` reassigns it. A name cannot be declared twice in one
   function.
3. A block is `{ ... }`, or `:` and then one statement on the same line,
   or `:` and an indented block on the lines below.
4. `if` / `elif` / `else` is an expression. A block's value is its last
   expression.
5. `while`, `break`, `continue`, `return`.
6. `and`, `or`, `not`. Comparisons do not chain.
7. The language has no traps and no panics. An integer operation compiles
   only if the compiler proves that it cannot overflow or divide by zero.
   The proof follows ranges through conditions and loops:
   `if b != 0: a / b` compiles when `a` cannot be the minimum.
   Otherwise the code names the behavior: `a.add(b, wrap)`,
   `a.mul(b, saturate)`, `x.to(uint8, wrap)`. Checked operations such as
   `a.add(b, checked)` return the integer or `null` on overflow. The rules are in
   [docs/m2-integers.md](docs/m2-integers.md).
8. Any function takes method syntax: `x.f(y)` calls `f(x, y)`. Any keyword
   is a name after `.` or `?.`: `result.error()`, `clock.now`. A method in
   a struct, interface or service may take a keyword's name
   (`fn error(self)`), and so may a field where it is declared and in a
   struct literal (`now: int`, `Clock(now: 1)`). Elsewhere keywords stay
   reserved.
9. Structs are values with immutable fields by default; `mut` marks a
   field, a binding, or a parameter; `now` marks every write. Methods sit
   in the struct body. `type` names an alias. See
   [docs/m3-structs.md](docs/m3-structs.md).
10. A union `A | B` holds either type. `type Shape = Circle | Square | Empty`
    names a union of structs; `struct Empty {}` and `Empty()` need no fields.
    Optional values use `T | null`; `None` aliases `null` in values and types.
    `x is T`, `x is not T`, `x == null`, and `x != null` narrow local names.
11. A pipe-case `if` selects and narrows a subject. Cases must cover every
    union member, or include `| else`:

    ```lsc-fragment
    fn label(value: int | null) -> String:
      if value:
        | is null: "missing"
        | > 5: "large"
        | else: "small"
    ```

    A subjectless `if:` uses complete conditions after each `|`.
12. `error struct ParseError:` declares an error type. A return type such as
    `int | ParseError` permits either a value or an error. `result!` returns
    an error member from the current function, or yields the non-error value.
    The function's return type must include each error that can bubble.
13. `value ?: fallback` supplies a value for `null`. `value?.field` and
    `value?.method()` propagate `null`. `now cached ?= value` assigns only
    when a `let` binding is `null`. `return`, `break`, and `continue` are
    expressions, so a fallback can use `value ?: return error`.
14. Generics use angle brackets: `struct Pair<A, B>:`, `List<int>`, and
    `fn first<T>(xs: List<T>) -> T | null:`. Calls infer type arguments;
    explicit type arguments appear only in types, and in the empty map
    `Map<K, V>()` and `Channel<T>(capacity: n)`. See [M3c](docs/m3c-unions.md).
15. `name := expression` binds in an `if`, `while`, or pipe-case head. A
    nullable expression succeeds when non-null and narrows the binding.
    `{a, b} := value` takes struct fields; `[x, y] := values` takes list
    elements and fails when the list is too short. `pass` is the empty
    statement; `lsc fix` rewrites its old spellings `...` and `…`.
    `...` is spread and rest, as in TypeScript (a design choice of Oct 11 2026):
    `[a, ...xs]`, `fn f(...xs: List<int>)` called as `f(1, ...ys)`,
    `Point(...p, x: 1)`, and `[first, ...rest] := xs`. See
    [spread and rest](docs/spread-and-rest.md).
16. `String` holds UTF-8 bytes. `List<T>` holds copy-on-write values:
    `mut xs: List<int> = []`, `now xs.push(1)`, and `for x in xs: _ <= log.out(x)`.
    An index requires a bounds proof; `xs.get(i)` returns `T | null`.
    Strings and lists use the process memory budget. See [M4](docs/m4-strings-lists.md).
    `<`, `<=`, `>` and `>=` order two strings by code point, as
    `a.compare(b)` does.
17. `lsc fmt` prints canonical syntax; `--write` preserves comments and
    validates identical LLVM IR before replacement. A library with no
    `fn main` validates as a library. See [M6](docs/m6-formatter.md).
18. `print` is a builtin for dev code. It prints any value that holds
    data (`Point(x: 1, y: -2)`, `["a", "b"]`, `{"k": 1}`) and needs no
    capability. Prod output goes through `log.out` and `log.outBytes`,
    which need `log`. `build` is prod unless `--dev` is given (a design choice of Oct
    11 2026), and `check` and `ir` follow it. `run` is prod unless
    `--dev` is given too: that is a maintainer's proposal, not yet a
    ruling. `lsc fix --prod`
    rewrites `print` to `log.out`. A prod build refuses `print`
    ([M5](docs/m5-capabilities.md)).
19. Literals. `"..."` is a string, with escapes and no interpolation.
    `f'...'` is a string with the same escapes and `${...}`
    interpolation; `\'` escapes its quote. `char'x'` is the integer code
    point of one character. `raw'...'` is a raw string, with no escapes
    and no interpolation; add `#` signs to hold a `'`. A plain `'...'` is
    reserved.

    ```lsc-fragment
    greeting = f'hello ${name}, it\'s ${count} "items"'
    if c == char'(':                  // char'(' is 40
      now depth = depth + 1
    replacement = raw'\${name}'        // the text \${name}, as written
    program = raw#'.items[] | select(.name == 'x')'#
    ```

    The old spellings `c'x'`, `r'...'` and an interpolating `"..."` are
    compile errors; `lsc fmt` rewrites them. See [M2](docs/m2-integers.md)
    for `char'x'` and [M23](docs/m23-strings.md) for `f'...'` and raw
    strings.

    A string whose opening quote ends its line is multiline. It runs to a
    line of only indentation and the closing quote. Its lines lose their
    smallest indentation, and join with `\n`, with none after the last:

    ```lsc-fragment
    my_string = "
      hello world
        this is my text
      i hope you like it!
    "
    // "hello world\n  this is my text\ni hope you like it!"
    ```

    `f'...'`, `raw'...'` and `raw#'...'#` work the same way. See
    [M23](docs/m23-strings.md), item 17 of the string operations.

## Tests

The suites in `tests/*.rs` are a Rust test harness for now (a
tests-only Cargo package, still named `lsc`); moving them to LightScript
is planned. `cargo nextest run` compiles and runs every program in
`tests/programs/`, and compares its output with its `// expect:` lines.
Every program in `tests/errors/` must fail with its `// error:` message.
No generated program may contain a trap.

Every test that runs the `lsc` binary runs the lsc under test
(`tests/support/lsc_test_compiler.rs`): the file `LSC_TEST_COMPILER`
names, else lsc2's stage 2 built from this checkout by
`tests/support/lsc2_build.rs`,
whose stage 1 is built by the seed `LSC_TEST_SEED` names, else by the
`lsc` on `PATH`. CI sets both: stage 2 of the run's commit, and the
release the bootstrap pin names. Name the file `lsc`, since
the script-mode tests put its folder on `PATH` for
`#!/usr/bin/env -S lsc run`. An empty value counts as unset, a relative
path is taken from the repository root, where cargo runs the tests, and
a path that names no file stops each test that runs `lsc`.
