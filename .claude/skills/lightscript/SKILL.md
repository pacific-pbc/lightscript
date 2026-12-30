---
name: lightscript
description: "Use when you read, write, fix or review LightScript (.lsc files) or run lsc (run, check, fix, test, doc). It lists the reserved words and the core rules agents most often get wrong. These keywords can't name a binding, parameter, function or type: fn if elif else while for return yield break continue pass let now true false and or not in struct interface impl fits enum match type mut error is null None End task service. Capabilities, which a local or parameter of the same name hides: fs log clock random task proc net listen args env stdio signals mem gpu camera arch keychain dom storage. Your top-level types and functions can't reuse a built-in name (lsc doc names lists them all), such as: bool int str List Map Task Channel Iterator Set TimedOutError Watch Writer print."
---

# LightScript

The compiler your project pins is the source of truth. Ask it:

1. `lsc doc guide` prints the whole language on one page. Read it before
   you write more than a few lines.
2. `lsc doc <topic>` prints one part of the reference, as
   `lsc doc integers` or `lsc doc tasks`; `lsc doc` lists the topics.
3. `lsc check main.lsc` type-checks. Most errors have a `help:` line
   with the fix, and a last line that names the `lsc doc` topic that
   explains it. To check many scripts, each a program of its own, use
   one `lsc check --each tools/*.lsc`, never a shell loop of `lsc
   check`: it checks them side by side and names each that failed
   (`lsc check --help`).
4. `lsc fix main.lsc` rewrites old spellings, adds missing imports, and
   makes the edits some errors ask for, such as the binding keyword
   (`let`, `mut`, `let mut`, or `now` for a second declaration) that a
   binding error names, a needless wait, and `saturate` on a plain
   counter's step. Each error whose edit it makes says "`lsc fix <file>`
   makes this edit"; for those, run `lsc fix` rather than editing each
   place by hand with `sed`. Read `lsc check`'s whole output: piping it
   through `head` cuts off the help lines that say so. Run it after a pin
   bump too, then `lsc migrate` for rewrites that keep what older code
   meant.
5. `lsc refactor rename Point Vec2 .` renames a function, type, field or
   method with every use, and the checker proves each use still means
   what it meant. Read its notes: a printed name can change.
   Rename with it, never with `sed` or search and replace.
   `lsc doc refactoring` says more.
6. `lsc fmt` and `lsc check` are quick: run them where you are, with
   the installed or pinned lsc. The one exception is the service Mac,
   where `lsc check` goes to a build host, as builds and test runs do
   everywhere.
7. `lsc fmt <file>` only prints the formatted file.
   `lsc fmt --write <file or folder>` rewrites every finding at once.
8. An import can name a directory beside the sources without a
   dependency declaration. To map another folder to a dependency name,
   use `--dep name=dir` or a `Dep` entry in the program root's
   `deps.lsc`; for a program with `package.lsc`, use its `deps:`
   instead. "names no module" means the import did not resolve: read
   its help to correct the import or supply the missing module or
   dependency.
9. A program or library split across several .lsc files in one folder
   is checked with its folder: `lsc check <dir>/` (naming one file does
   not load its siblings). When a one-file check fails because a name
   lives in a sibling, its help line may give that command, adding
   `--lib` for a library or `--tests` for a test file; keep your other
   check flags. A file that is a program on its own is checked
   alone.
10. `lsc stats` gives how long `fmt`, `check`, `build`, `run` and `test`
    take (p50, p90, p99, max), over the fleet's records or `--local`ly:
    read it rather than timing lsc by hand.

This skill follows lightscript main; where your pinned lsc differs, it
wins. Breaking changes are in the lightscript repo's docs/upgrading/.

## Waiting

A call that waits (a file, socket, process, task, channel, Stream write
or random draw, `clock.sleepMs`, or your own function that waits or
holds `fs` or `signals`) shows its wait where it is called:

1. On its own line: `x <= f()` binds the result, `await f()` drops it
   and `return await f()` returns it. A line `name <= ...` waits; to
   compare, write `(a <= b)`.
2. In a head: `if x <:= f():` waits, binds and runs the body when the
   value is not `null`. `while x <:= f():` stops only at `null`, not at
   an error; `while x <:= f()!:` returns the error.
3. Anywhere in an expression, `.await` right after the call:
   `return f().await`, `if f().await is str:`, `xs.map(x => load(x).await)`.
4. A `parallelMap` closure waits only with `limit:`:
   `xs.parallelMap(x => load(x).await, limit: 4)`. Without it, start a
   task for each: `texts <= paths.map(p => task load(p))`.
5. Wait for every task before a `!` or `return` can leave the function,
   or start it inside a `tasks.all:` or `tasks.settle:` block.

```lsc
fn load[fs](path: str) -> str | IoError:
  return fs.readTextStrict(path).await

fn main[log, fs, task]() -> null | IoError:
  made <= fs.makeTempDir("skill-")
  dir = made!
  path = dir + "/a.txt"
  await fs.writeText(path, "hello")!
  if load(path).await is str: log("read")
  log(load(path).await!.length())
  texts <= [path, path].map(p => task load(p))
  log(texts.length())
  await fs.remove(path)!
  await fs.removeDir(dir)!
  null
```

```output
read
5
2
```

## Arithmetic

The checker proves that each integer `+`, `-`, `*` and `/` fits. Nothing
traps and nothing wraps silently. Write plain `+` first: the checker
bounds the variable of `while i < limit:` stepped by `now i = i + 1`, a
counter that a `for x in xs:` body steps by a constant, a value after a
guard (`if n < 1000: return n + 1`), and `clock.monoMs() - start`. When
it can't prove a line:

1. Guard a local: `if d > 0: a / d` (`d != 0` leaves `-1`, and the
   least `int` over `-1` overflows). A comparison narrows a field path
   when its root binding and every field on the path are not `mut`;
   otherwise bind the value to a local and check that local.
2. Give a parameter or field a range type: `side: int in 0..1000`.
3. Where no bound exists, name what happens: `n.add(1, saturate)` for
   counts and durations, `x.mul(10, checked)` (an `int | null`) for
   numbers from input, `x.add(y, wrap)` only for hashes. `lsc fix`
   writes the first, with a note, for a `let` local `int` that starts
   at a literal and only ever steps by `now n = n + 1`.
4. For unitless integer names, a comparison can prove a subtraction
   lower bound; its upper bound still needs proof. For units or money it
   proves no subtraction bound yet: bound each operand separately.
5. "Cannot prove that the value fits in `T`": bind the value to a local
   and check it (`v = ...`, then `if v >= 0 and v <= 255:`; a `str`'s
   check is on `v.length()`; narrow a union value to its member first,
   as `v is str`), or convert with a mode (`x.to(int32, saturate)`).

Overflow errors for binary `+`, `-`, `*`, `abs`, `pow` and unary minus
include repair guidance on the error line. Concrete operands are shown
when every operand is a name, a field path rooted in a name, or a
unitless nonnegative integer literal no larger than `int.max`; constants
may appear as substituted values. Other forms use placeholders for all
operands. Unary minus suggests checking its operand when that is a name,
or binding a local first otherwise. Operand-call and range-guard examples
use code for unitless integers and `str` lengths, and prose for units,
money and union members. Width-conversion help also emits `.to` examples
for non-money integers with units, preserving the unit. Units and money
have no `pow`; money's modes are `checked` and `saturate` only. Apply it,
don't guess.

Integer division is `/`; there is no `div`. `lsc doc integers common`
says more.

```lsc
fn width(lo: int in 0..1000, hi: int in 0..1000) -> int in 0..1000:
  span = hi - lo
  if span >= 0: return span
  0

fn main[log]():
  let big = 0
  for x in [1, 20, 30]:
    if x > 10: now big = big + 1
  let runs = 0
  while true:
    now runs = runs.add(1, saturate)
    if runs > 2: break
  log(f'${width(2, 9)} ${big} ${runs} ${7 / 2}')
```

```output
7 2 3 3
```

## Names the language owns

1. These keywords can't name a binding, parameter, function or type:
   `fn` `if` `elif` `else` `while` `for` `return` `yield` `break`
   `continue` `pass` `let` `now` `true` `false` `and` `or` `not` `in`
   `struct` `interface` `impl` `fits` `enum` `match` `type` `mut` `error`
   `is` `null` `None` `End` `task` `service`.
   A method or a field may take most of them, as `fn task(self)` or
   `type: str`.
2. Capabilities, which a local or parameter of the same name hides:
   `fs` `log` `clock` `random` `task` `proc` `net` `listen` `args` `env`
   `stdio` `signals` `mem` `gpu` `camera` `arch` `keychain` `dom`
   `storage`. Don't shadow one: after `fs = 3`, `fs.readTextStrict(p)`
   no longer reaches `fs`.
3. No top-level type or function, in any module, may reuse one of
   these built-in names:
   `AddressInUseError` `Affine` `bool` `Budget` `BufferTooLong` `Bytes`
   `callerLocation` `Camera` `CameraBudget` `CameraError`
   `CameraFormat` `CameraFrame` `CameraInfo` `CancelledError`
   `Channel` `ChannelClosed` `Cleanup` `ClosedError`
   `CrossDeviceError` `crypto` `debugText` `DirEntry` `DirHandle` `DiskSpace` `ed25519`
   `Ed25519Error` `Ed25519Key` `End` `Equal` `ExistsError` `FileHandle`
   `FileInfo` `FileLock` `float32` `float64` `FsAclEntry` `GpuBudget` `GpuBuffer`
   `GpuError` `GpuFault` `GpuFaultKind` `hash` `Hasher` `hkdf` `hmac`
   `HostLimits` `HostMemory` `HostNotFoundError` `int` `int128` `int16` `int32` `int64` `int8`
   `InvalidDataError` `InvalidError` `IoError` `IsDirError`
   `IsLinkError` `Iterator` `Key` `List` `Listener` `LoadAverages` `Map` `math`
   `Money` `never` `None` `NotDirError` `NotEmptyError` `NotFinite`
   `NotFoundError` `null` `Order` `Ordering` `OtherIoError` `OutOfMemory`
   `OutOfRange` `ParseError` `PermissionError` `Port` `print`
   `Process` `ProcessIds` `ProcessOutput` `ProcFile` `ProcInfo` `Reader` `RefusedError`
   `ResidentMemory` `Rng`
   `SandboxError` `ScalarOutOfRange` `Secret` `SecretInOutputError`
   `Semaphore` `Seq` `Set`
   `str` `Stream` `StreamPeer` `String` `Task` `TcpPeer` `Text` `Ticker` `TimedOutError`
   `TooLargeError` `TreeError` `uint128` `uint16` `uint32` `uint64`
   `uint8` `UncertainError` `unit` `UnreachableError` `UnsupportedError` `Utf8Error`
   `uuid` `Watch` `WatchEvent` `within` `WritePastEnd` `Writer`.
   A local or parameter may take one, except item 1's keywords and
   item 4's names. A method may take one except `End`. `lsc fix`
   renames your top-level declarations and their uses (`MyWatch`).
4. No variable or parameter may be called `print` or `debugText`.
5. Words with a meaning only in their place: `await` (`await x`,
   `x.await`), `.then`, `import`, `pub`, `as`, and `catch` after a value
   (`v catch d`).
6. `str` is the one string type: write `str`. `String` is its old
   spelling, an error since the str flag day; `lsc fix` rewrites
   it. Where a project's lsc is older and says `str` is unknown, write
   `String`.

A built-in method beats your function of that name: call your
`fn join` as `join(words, ",")`.

## Constants

A constant is `const limit = 64`, and it goes wherever a literal does,
as a range bound or a channel's capacity.

## Struct fields

A field may have a default such as `theme: Theme = .dark`. Outside
generic structs, a default may also be an expression such as
`message: str = usageText()` that uses no capability, waits for nothing
and cannot fail. The same extension applies to parameter defaults outside
generic functions. Defaults in generic declarations must be known when
the program builds. A default runs in each literal that leaves the
field out, never where the field is given; a parameter's default is the
same. A struct literal names every field without one, or copies the rest
from any value: `Point(...p, x: 5)` or `Point(...origin(), x: 5)`.
`json.decode` fills an absent field from its default.

A struct guards what it is built from with `fn new`, which takes no
`self`. Outside the struct, `Usage(...)` calls it (and `json.decode`
does too); inside, `Self(field: value)` is the field-by-field literal. A
`new` may fail, `-> Usage | TooLong`, and then every `Usage(...)` gives
the union. Other functions with no `self` are called as
`Usage.parse(text)`. So write

```lsc
fn usageText() -> str: "usage: tool <file>"

struct Usage:
  message: str

  fn new(message: str = "") -> Usage:
    Self(message: if message == "": usageText() else: message)

fn main[log]():
  log(Usage().message)
  log(Usage(message: "no such file").message)
```

```output
usage: tool <file>
no such file
```

and call `Usage()` or `Usage(message: why)`, not a helper such as
`fn usage(why: str) -> Usage: Usage(message: if why == "": usageText() else: why)`.
For this non-generic `Usage` struct, where only a default is needed,
`message: str = usageText()` is enough.

## lsc fix

A failed `lsc check`, `build` or `run` whose errors `lsc fix` repairs
says so on the line above its errors, with the command to run, as "`lsc
fix main.lsc` repairs 2 of these 3 errors": run it before editing by
hand.

Outside CI, a failed `lsc build`, `check` or `run` runs that
`lsc fix --errors-only` itself when its errors have repairs, lists each
edit and tries again. `lsc test` never fixes.

The copy default for `lsc run` is in release `lsc-e4594da0` (Nov 29,
2026) and later. An older pin may still fix sources in place; check
which compiler your project pins before relying on a scratch copy.

1. `lsc build` and `lsc check` fix in place and log each edit whole to
   `.lightscript/fix.log`. A command that passes only after its fix
   edited the source exits 3, not 0; the next run of the edited source
   exits 0 if it passes as written. A repaired build still writes its
   binary. Read the edits before running the command again.
2. `lsc run` fixes a scratch copy, runs from it and removes it when the
   program ends. It keeps the program's exit status and leaves the
   sources unchanged, with no fix log, lock or one-time note in the
   checkout. It says "fixed in a copy" and names the `lsc fix` command
   to keep the edits. `LSC_FIX_RUN_WRITES=on` makes `lsc run` fix in place
   instead, logging the edits as a build does; it still keeps the
   program's exit status.

The automatic fix makes only the edits an error asked for, in the
named program's own sources: `--automatic` implies `--root-only`, so it
never writes a `--dep` or `deps.lsc` dependency source. Where one of its
edits falls in a folder of another Git checkout (an own module whose folder
holds its own `.git`), it refuses them all before writing any file. It does
not refuse a read-only file in a writable folder: it renames a new file over
it, keeping the file's mode.
In a tree with a `.lsc-no-autofix` marker it edits nothing and prints the
`lsc fix` command to run instead. Manifest `package.lsc` dependencies and the stdlib remain
read-only. It writes nothing where `CI` is set, under a CI or build-host
runner, or with `LSC_FIX=off` or `--no-fix`;
`LSC_FIX=on` turns it on there.

Ordinary manual `lsc fix` deliberately repairs loaded declared local
`--dep` and initiating-root `deps.lsc` sources with the named program,
including a dependency in another checkout. Use `--root-only` to leave
those dependency files unwritten. Manifest `package.lsc` path dependencies
and registry packages are still read-only. `--deps` was removed, not kept
as an alias; choose the local default or `--root-only` explicitly.

1. `lsc fix <the same sources>` rewrites the old spellings, adds the
   missing imports, renames your built-in-named items, and makes the
   edits some errors ask for, among them `let mut` for a `mut` binding
   that is reassigned (that error's help says so), a wait for a function
   that does no I/O, `saturate` on a plain `int` counter's step, a
   `let`'s type where its help names one, lsc/json's repairs, a
   capability a function needs ("`f` needs `clock`; `g` does not hold
   it"), listed in its declaration and in each caller's up to `main`,
   with a note at `main`, and a missing wait in some places (where it
   cannot, it says it stands aside). `--prod` also rewrites `print` to
   `log(x)` (`log.info(x)` where the program has a `log` of its own);
   `--fmt` formats. These optional transforms affect only
   the named/root sources; ordinary repairs still include declared local
   dependencies unless `--root-only` is given. The old `--deps --fmt`
   could format dependency files too: use `lsc fmt --write <folder>` for
   that. For production conversion of a dependency, run `lsc fix --prod`
   explicitly in its own checkout instead of relying on the removed
   `--prod --deps` combination.
2. It exits 0 when nothing is left to fix, changed or not, and 1 when
   an error is left (fix it, then run it again) or a form that only
   `lsc migrate` rewrites.
3. It prints a summary and logs each edit to `.lightscript/fix.log`.
   `--check` writes no source, log, lock or other metadata, and exits 3
   if it would change a source.
4. `lsc fix --saturate <file>` writes `saturate` only at widened
   counters (steps 1 to 8, literal resets), deadline sums (a
   `clock.nowMs()`/`monoMs()`/`monoNs()` reading + a duration) and
   whole-`actual` `expectEqual` sums in `*.test.lsc`, with a note at
   each; it makes no other fix, so run plain `lsc fix` first.

## lsc fmt

`<file>: not formatted` (from `lsc fmt --check`) is fixed by
`lsc fmt --write <file>`; the lines under it show each place the file
differs (the first 20; for a file far from formatted, the first place and a
line saying there are more), so fix them all in one go.
Plain `lsc fmt <file>` only prints the formatted text; with several
paths or a folder it checks them as `--check` does.

## Core rules

```lsc
error struct TooBig:
  limit: int

fn half(n: int in 0..100) -> int in 0..50 | TooBig:
  if n > 50: return TooBig(limit: 50)
  n / 2

fn save[fs.write](path: str, text: str) -> null | IoError:
  await fs.writeText(path, text)!
  null

fn main[log, fs]() -> null | TooBig | IoError:
  let total = 0
  ns: List<int in 0..100> = [10, 40]
  for n in ns:
    now total = total.add(half(n)!, saturate)
  log(f'total ${total}')
  made <= fs.makeTempDir("skill-")
  dir = made!
  path = dir + "/note.txt"
  r <= save[fs.under(dir)](path, "hi")
  r!
  text <= fs.readTextStrict(path)
  log(text!)
  await fs.remove(path)!
  await fs.removeDir(dir)!
  null
```

```output
total 25
hi
```

1. Blocks are indented two spaces after a `:`. The last expression of a
   block is its value. A file holds only declarations: `fn`, `struct`,
   `const`, `type`, `interface`, `service`, `import`. Inside brackets,
   a block is one statement on its line: `(q.f(): n => n.x).join(",")`.
2. `x = e` is a binding that never changes. `let x = e` can change, and
   every change says `now`: `now x = x + 1`, `now xs.push(3)`. There is
   no `+=` or `++`.
   `mut xs = [...]` is a list, map or struct that changes in place.
3. Functions are camelCase; parameters, fields and bindings are
   snake_case. A call may leave out a parameter with a default:
   `fn box(w: int, h: int = 1)` takes `box(3)`.
4. A function lists the capabilities it uses: `fn save[fs.write](...)`.
   `main` gets them from the OS. A caller may pass less:
   `save[fs.under(dir)](path, text)`. `fs?` is optional: check `if fs !=
   null:` before use, or write `fs?.op(...)`.
5. A call that does I/O or waits, your own function's too, takes `<=`
   or `await`: `text <= fs.readTextStrict(path)`,
   `await fs.remove(path)!`. A log line does not (item 10). `task f(x)`
   starts a task; every task is waited for.
6. Errors are values. `error struct E` declares one; a function returns
   `T | E`. `e!` returns `e`'s errors from the function and gives the
   rest, and `e catch d` gives `d` in place of an error:
   `b.text() catch ""`. `?:` replaces only `null`, never an error. There
   are no exceptions, no `assert` and no `panic`. A statement that drops
   an error does not compile: pass it up with `f()!`, handle it, or drop
   it on purpose with `_ = f()` or `_ <= f()`.
7. `T | null` is optional: `a ?: b`, `a?.f()`, `if x is int:`, and
   `if (k := xs.get(0)) and k > 1:`. There is no `Option` and no `T?`.
8. Each index is proven in bounds by Arithmetic's range types and
   guards. Widths do not mix: `int(b)`, `x.to(uint8, wrap)`. A `while`
   loop whose body changes nothing its condition reads, and never
   leaves, is an error: a loop meant to run forever is `while true:`.
   `xs.each(): x =>` is `for x in xs:` without `break` or `continue`.
9. `"..."` does not interpolate; `f'...${x}...'` does, and `{x}` there is
   an error: write `${x}`, or `\{x}` for braces. `raw'...'` keeps
   backslashes and `char'x'` is a code point. A bare `'...'` is an error.
10. `log(x)` by default writes a line to standard output (it needs
    `log`), and `log.warn(x)`, `log.error(x)` and `log.debug(x)` to
    standard error; `log(x)` is `log.info(x)`. A log line is a statement:
    it never fails or waits at the call, and a line lost on standard
    output or standard error fails the run (exit status 141 for a broken
    pipe, else 1).
    `print(x)` works only in a dev build: `lsc run --dev main.lsc`.
11. A union of structs replaces an enum: `if shape:` then `| is Circle:`
    arms. A list's `if:` takes `| c: a` arms.
12. `...xs` spreads, `pass` is the empty statement, and `=> e` is a
    closure with no parameters. Bit operations are methods:
    `a.bitXor(b)`, `n.shiftLeft(2, wrap)`.
13. An import binds only in the file that writes it: `import lsc/json`.
    `lsc fix` adds the imports a file is missing.
14. A Map with entries is `Map("ana": 31, "bo": 40)`; a key that is a
    binding takes parentheses, `Map((name): 1)`. `Map<str, int>()` is
    empty, and `Map(xs)` takes a List of tuples that code builds.
15. Tests: `x.test.lsc` files of `describe "..."` and `it "..."` blocks
    beside the code; `!` on a check from `lsc/testing`, as
    `expectEqual(a, b)!`, fails the test. `lsc test <dir>` runs them, and
    prints a `rerun:` line for each failure. A folder's build without
    `--tests` leaves them out; a file named on the command line is read.
16. A command-line program reads all of standard input with
    `text <= stdio.input.reader().readText()`, or line by line with
    `for line in stdio.input.reader().lines():` (it needs `stdio`),
    each line a `str | IoError` that `line!` passes up. `stdio`, `fs`
    and `args` are capabilities, never imported. `!` passes up an
    error; a `T | null`, as `xs.get(0)`, takes `?:`, never `!`.
    `args.list()` is the arguments after the program's path, a
    `List<str>` (it needs `args`). `log.error(x)` writes a line to
    standard error. There is no `exit`: `main` returns the exit status,
    as in `fn main[args, log]() -> int in 0..255 | ParseError:`. Text to a
    number is `int.parse(s)`, an `int | ParseError`; lengths are
    `xs.length()` and `s.length()`.
17. A program with flags or subcommands declares them with `lsc/flags`
    and reads them with `flags.read`, not a loop over `args.list()`:
    `--help`, did-you-mean and the exit codes come with it (`lsc doc
    flags`), and its values with one `flags.values` struct, never a
    getter's `catch` or `flags.values(...) catch G()` with the struct's
    defaults (the flag-catch check): a FlagError of kind `"spec"` from
    either is the program's own bug, so report it as an internal error,
    and one of kind `"invalidValue"` is the user's, so give
    `flags.refusal(e)`.
    `flags.read` is in lsc from release lsc-6a696670 (Nov 24 2026) on;
    under an older `lightscript.pin`, use `flags.parse`.

```lsc-check
import lsc/flags
import lsc/json

struct MainGiven:
  verbose: bool = false

fn main[args, log]() -> int in 0..255:
  cli = flags.command("tool", "What it does.").flag(flags.boolFlag("verbose", false, "say more"))
  read = flags.read(cli, args.list())
  if read is flags.Exit:
    if read.stdout != "": log(read.stdout)
    if read.stderr != "": log.error(read.stderr)
    return read.code
  // MainGiven's fields are plain kinds, so its only FlagError is "spec",
  // this program's own bug: say so, never run with defaults.
  given = flags.values(read, json.codec<MainGiven>())
  if given is flags.FlagError:
    log.error("tool: internal: " + given.message)
    return 1
  if given.verbose: log("say more")
  0
```

18. A value that is one of a few names, with no fields, is a case, not a
    string or a number: `type Effect = .read | .write`, a field
    `effect: Effect = .read`, a test `if op.effect:` with an arm
    `| == .read:` for each case or an `| else:`, and `x.text()` for its
    name. `.read` alone works where the type is expected; elsewhere write
    `Effect.read`. For a closed case-only type `T`, `T.values()` returns
    all cases in declaration order (`List<T>`) and `T.parse(s)` parses a
    canonical case name (`x.text()`, ignoring `@wire`) to
    `T | ParseError` (`catch null` for optionality) (`lsc doc cases`).

When the compiler refuses something, fix the code, not the rule: read
the `help:` line, run `lsc fix`, or read the `lsc doc` topic it names.

## Frontends

A new browser frontend is LightScript with `lsc/ui`, never React, JSX,
TypeScript or npm. It is a model, a `Msg` union and two pure functions
with no capability, which `lsc test` runs natively:

1. `update(model, msg)` gives the next model; `view(model)` gives a
   `ui.Node<Msg>`. A builder takes its text, then labels for its
   attributes in `lsc doc ui`'s order (others in `attrs: [...]`), then a
   block of `.tag(...)`, `.text(s)` and `.add(node)` items. A control's
   name is its `label:`.
2. A message label, as `on_click: Add(by: 1)`, takes the `Msg` of its
   block or of the `ui.Node<Msg>` its place expects: a return, a typed
   binding or an argument. A local with no type expects none, so its
   node is a `ui.Node<Add>` that a `ui.Node<Msg>` refuses: give it its
   type, `b: ui.Node<Msg> = ui.button(...)`.
3. A page's `main`, in a `.dom.lsc` file built with `lsc build --target
   dom`, holds `dom` and runs `lsc/page`'s loop (`lsc doc page`):
   `s: page.Screen<Msg> = page.screen(64)`; in `tasks.all:`,
   `task page.listen(s)`, then each turn `now shown = page.render(s,
   shown, view(m))` and `e <= page.next(s, mut shown)`: a `ui.Event`
   whose `msg` goes to `update`, a component's `ui.Request` (run it
   with `page.run`) or `ui.Stop`, a `ui.Broken`, or null at the end.
   `ui.html` writes a server's first paint, less what only the page
   draws.
4. `ui.component(c, attrs, kids)` places a component with its own
   state, which `page.next` runs. Keep state the app needs in the
   model, and costly derived values (React's `useMemo`): `update` sets
   one when its input changes.

```lsc
import lsc/ui

struct Add:
  by: int

struct Reset {}

type Msg = Add | Reset

fn update(count: int, msg: Msg) -> int:
  if msg:
    | is Add: count.add(msg.by, saturate)
    | is Reset: 0

fn view(count: int) -> ui.Node<Msg>:
  ui.div():
    .p(f'${count} & more', id: "count")
    .button("+1", on_click: Add(by: 1))

fn main[log]() -> null | ui.RenderError:
  log(ui.html(view(update(2, Add(by: 1))), ui.noGrants("app"))!)
  null
```

```output
<div><p id="lsc-app-count">3 &amp; more</p><button type="button">+1</button></div>
```
