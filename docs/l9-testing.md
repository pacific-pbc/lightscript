# L9: the `lsc/testing` package

Checks for test programs, written in LightScript in `lib/testing/` and the
same on native and on node (stdlib roadmap S1-27: `lsc test`
runs `test_*.lsc`). Until now each test wrote its own `TestFailure` and
`expect` (lib/path/tests, reference.md's old example); a failure said what
failed but not where, and showed a compared value only if the test built
the `str` by hand. This adds the package and the three language pieces
it needs, each usable on its own:

1. `debugText(x)`: the line `log.debug(x)` writes, as a `str`.
2. The `Equal` bound: a generic function may compare and show a `T`.
3. `callerLocation()`: the `file:line` of the call to the function it is
   written in.
4. `main` prints every field of the error it returns, not only its
   `message`.

`lsc test` then prints the place and message of a failed check under the
test's verdict.

## The package

`lib/testing/package.lsc`: name `lsc/testing`, version `0.2.0`, the
optional capabilities `env?`, `listen?` and `random?` (for `onCi` and the
free ports, items 9 and 8; an importer that grants none still has every
check), no dependencies. lsc carries it: `import lsc/testing`.

1. `expect(ok: bool, message: str) -> null | TestFailure`.
2. `expectEqual<T: Equal>(actual: T, expected: T) -> null | NotEqual`.
3. `error struct TestFailure { message: str, at: str }` and
   `error struct NotEqual { message: str, at: str, expected:
   str, actual: str }`; `type Failure = TestFailure | NotEqual`.
4. A check gives `null` when it holds, so `testing.expect(...)!` returns
   the failure from `main`, which prints it and exits 1.
5. `at` is `callerLocation()`: the line of the test that called the check.
   A helper passes its own caller's place as one more argument:
   `testing.expectEqual(xs, xs.sorted(), callerLocation())`.
6. `NotEqual.expected` and `.actual` are `debugText([x])` without the
   brackets, so a `str` is in quotes there and `"1"` reads apart from `1`.
   When both are 40 bytes or less, the message is
   `expected <e>, actual <a>`. Otherwise it is the text from 20 characters
   before the first difference to 20 after the last one, at most 80
   characters, with `…` where the value goes on, and where the difference
   starts: `expected …160, 170, 180…, actual …160, 7, 180… (from printed
   character 76)`. The diff is of the printed text, so it serves a
   `str`, a List and a struct alike. For two `str` values the place is a
   character of the `str`, counted from 1, not of its printed text: the
   opening quote is not counted, and an escape such as `\n` or `\u{1b}`
   counts as the one character it stands for, so `(from character 42)`
   is `s.chars()`'s 42nd. Any other value's place is a character of its
   printed text, which the message says.
7. Values that print the same but are not `==` (a NaN) say so.
8. Free ports for tests that listen (lib/testing/ports.lsc):
   `listenFree[listen, random]() -> (Listener, Port) | IoError` listens on
   127.0.0.1 at a port drawn from 20000 to 25999, under Linux's ephemeral
   range (32768-60999) and macOS's (49152 up), under the band from 26000
   that the port-lock users take (tests/port_lock/mod.rs and the
   mail and package servers' end-to-end runs lock a port before a server binds
   it, and a `listenFree` there could take it in between), and
   above every loopback port the PR and CI hosts' nft guards reset (13000
   and 18089 the highest), and draws again when the port is
   taken (`AddressInUseError`), at most 50 times; keep the listener open
   while the test uses the port. `freePort[listen, random]() -> Port | IoError` is that port with its listener closed, for
   a child process to listen on (another process may take it in between,
   rarely, since the system never hands out ports below the ephemeral
   range on its own). Imported as the carried `lsc/testing`, the caller
   must hold both, and so must the program that calls them
   (docs/reference.md, capabilities item 7.10). Only a path dependency
   on a copy of lib/testing takes a grant,
   `Dep(name: "testing", ..., grant: [listen, random])`: there every
   other package in the same build that imports that copy must grant
   them too, and where any importer leaves them out, the copy never
   holds them and a call of `listenFree` is a compile error that names
   that importer (item 7.9). A build that never calls them needs neither
   (the jobs tool's command line grants none). lib/jobs's tests import
   lib/testing as a path dependency, and so do lib/jobs and lib/store,
   which they reach through lib/jobs's path dependencies
   (lib/jobs/tests/package.lsc and theirs), so lib/jobs and lib/store
   must declare `listen?` and `random?` to pass them on. They replace the
   bind-and-retry helpers tests carried, many drawing up to 59,999,
   inside the ephemeral range, where the bind failed now and then.
   lib/testing/ports.test.lsc tests the range, the draw again on a taken
   port and the stop after 50, the last two through `listenFreeFrom`, the
   loop with its draws from a seeded `Rng` (`listenFree` seeds one from
   `random` for each call), so the test takes the ports it will draw.
9. CI environment detection (lib/testing/ci.lsc): `onCi[env]() -> bool`
   returns `true` when either `CI` or `LSC_CI_HOME` is set and
   non-empty, reading raw environment bytes so a non-UTF-8 value never
   fails. It uses the optional `env` capability under the same carried
   and path-dependency rules as `listenFree`. `lib/testing/ci.test.lsc`
   tests the pure predicate and `env.with` overrides.

## `debugText(x)`

A builtin function, as `print` is: `debugText(x) -> str`. It takes any
value `print` takes (a value that holds data) and gives the line `print`
and `log.debug` write, without the line feed. It needs no capability and
works in prod builds. Native lowers it through `print`'s show machinery
(`src/codegen/show.rs`, `shown_text`), node through `show_line`
(`src/jsgen/show.rs`). A program may not define or bind the name, as
for `print`. A refusal says `` `debugText` cannot show a value of type
`T` `` with the help line that names what it takes.

## The `Equal` bound

`==` and `print` were refused on a value of a type parameter, so a
generic `expectEqual` could not be written. `Equal` is a builtin interface
with no methods, which a type fits by what it is: data that `==` compares
and `print` shows (numbers, bools, Strings, Bytes, and Lists, Maps, tuples,
unions and structs of them). Under `<T: Equal>` the checker allows `==`,
`!=`, `xs.contains`, `xs.indexOf`, `print`, `log.debug` and `debugText` on
a `T`, and on a type that holds one, by checking them as if `T` were `int`
(`Checker::data_stand_in`). `a == b` takes the operands concrete code
takes: a `T` and a `T | null` compare in either order, `opt == x` and
`x == opt`, as `int == int | null` does (tests/l9_testing/equal-bound.lsc,
`found`). Each instance is
monomorphized on both backends, so lowering is unchanged. At a call, the type argument must fit:
`` `Job` does not fit `Equal`: it holds a `Channel<int>`, which `print`
cannot show ``, with a help line that names the fix. `Equal` joins the
builtin names a program cannot define (`Data` was the other candidate;
downstream projects and bench use `struct Data`).

## `callerLocation()`

The caller's file and line is the smallest feature that lets a check
report its caller. `src/modules.rs` (`caller_locations`, at link time)
gives each free function whose body calls `callerLocation()` a hidden
last parameter, `caller$location: str`, a name no source can spell, and
`callerLocation()` reads it. Each call that passes the visible arguments
gets one more, a string literal of the call's `file:line`. A call that
passes one more argument itself passes its own place, as a helper passes
on its caller's. So no runtime stack walk is needed, and both backends get
the same text.

1. The file is the source's name as lsc was given it (as diagnostics show
   it: `app/main.lsc`, `test_sum.lsc`). `main.rs` and `test_runner.rs`
   hold a `SourceFiles` guard for each build, as `with_old_spellings`
   covers lexing; with no files known the place is `line N`.
2. `callerLocation()` is an error in `main` (no caller), in a method or a
   service's method (a method call is not known to be one until the
   types are), and in a function with a rest parameter (no place after
   it). Each error says what to write instead.
3. Not a function value: it is replaced at link time, so it cannot be
   passed or bound.
4. A node library build exports such a function with its visible
   parameters only, in the wrapper and in the `.d.ts`; the wrapper passes
   `(JavaScript)` as the place (`modules::JS_CALLER_LOCATION`).
5. A call's place is part of the program, so moving a call's line changes
   its IR. `lsc fix --fmt` compiles the program before and after
   formatting and refuses to write if the IR differs; it holds
   `SourceFiles::unplaced()`, under which every place is `(unplaced)`, so
   formatting a test that uses lsc/testing still writes (tests/fmt.rs).
   `lsc fmt --write` compares each file's syntax tree, with positions set
   aside (friction log, toolchain 12). A plain `lsc fix` formats nothing and moves no line.

## `main` prints every field

A returned error's report was one line, `Name: message`. It now goes on
with each other field, in declaration order, on a line of its own:
`  name: value`, the value as `log.debug` writes it. Control bytes are
escaped as in the message (docs/m12-exit-status.md, rule 1.3). Native calls
`lsc_main_error` once more for each field with the label and the shown
text (`src/codegen/entry.rs`, `main_field_text`), so the runtimes are
unchanged. A `str` field is passed as it is, and an integer's or a
bool's text is made on the stack, so such a report needs no heap, as M12
requires of a report without a `str` (tests/m12_shutdown.rs); any other
field's text is a new `str`. Node passes `$mainError` the fields
(`src/jsgen/entry.rs`, `src/jsgen-runtime-host.js`). A field whose text
is empty is written `  name:`, with no space after the colon.

The checker takes any struct as `main`'s error, so a field may hold a
value that `print` cannot show: a channel, a handle, an `Ed25519Key`, or
a struct that holds one. Such a field is left out of the report on both
backends (`printing::main_error_fields`): it holds no data to show, and a
key is a secret. A field that native shows and node's `print` does not
yet (a union of two list types, or of an integer and a float) is a
compile error on node, as `print` of it is, and `lsc run` warns of it.
Built-in errors gain lines too: an `IoError` prints its `kind` and `path`,
a `ParseError` its `at`.

## `lsc test`

A test that exits 1, whose output ends with an error report, gets a second
line under its verdict: `at: message` when the error's `at` field is a
place, a `.lsc` file and a line as `callerLocation()` writes them (or
`(JavaScript)`); else `Name: message` with the package dropped from the
name, then an `at` that is no place, as `(at: 14)`. A `JsonError`'s and a
`ParseError`'s `at` is a byte offset and a `FlagError`'s an argument
index, which read like a line number after a file name, so they follow
the message; a `FlagError`'s `at: null` is left out. Its whole
output still prints under `--- FAIL`. The line is read from the end of
the output, where `main` writes its error, so it is a reading of the
output's shape: a test that writes `Error: the thing failed` itself and
then exits 1 gets that line too.

```text
FAIL test_sort.lsc (exit 1, 57 ms, built in 4.4 s)
  test_sort.lsc:6: expected [1, 2, 3], actual [3, 1, 2]
```

### Dependencies

A test that imports its module as a dependency, as a project's
`app/messages/view/tests/` imports `messages`, needed `--dep
messages=app/messages`, and a test beside the module, which finds
`messages/` as a folder, refused that flag: no one `lsc test` ran both.
A `deps.lsc` in the test's folder lists the dependencies that `--dep`
gave (docs/p0-modules.md, item 4.2), so `lsc test app` runs every test,
and `lsc run --dev` of any one needs no flag (friction log, toolchain 5).

## lsc

lsc checks `debugText` and the `Equal` bound as the Rust lsc does, with the Rust lsc's
errors and help lines (compiler/lsc/typer.lsc, `equalConforms`,
`dataStandIn` and the `debugText` call), and builds them natively
(lower_show.lsc, `lowerDebugText`) and on node (js_gen.lsc) as the Rust lsc does.

lsc links `callerLocation()` as the Rust lsc does (compiler/lsc/modules.lsc,
`callerLocations`): each function that calls it takes the hidden last
parameter, each call passes its own `file:line`, natively and on node,
and a node export passes `(JavaScript)`; it refuses each misuse with
the Rust lsc's error. A file that calls it links even alone, as one whose item
takes a built-in's name does (compiler/lsc/main.lsc, `linksAlone`).
It refuses the new builtin names as the Rust lsc does.

`main`'s error prints its other fields from lsc's programs too. On node,
every field, through the same `$mainError` and with the same show helpers
after `main` (compiler/lsc/js.lsc), so the module is the Rust lsc's byte for
byte; lsc's `IoError` has `kind` and `path` (compiler/lsc/types.lsc),
so their entries come from its fields as any struct's do. On native, a
`str`, integer, bool or `str | null` field (an `IoError`'s `path`),
through the `mainError` helper, as the Rust lsc's runtime writes them
(compiler/lsc/heap.lsc, `mainFieldOps`); any other field that `print`
shows (a float, Bytes, a list, a map, a tuple, another union or a struct)
lsc refuses to build, rather than leave its line out. Both leave
out a field that `print` cannot show, as the Rust lsc does (typer.lsc,
`unprintable`). tests/compiler_lsc_n9/main-error.lsc compares the lines
with the Rust lsc's.

## Tests

1. tests/l9_testing.rs, natively and on node, plain and poisoned: the
   package's own tests (lib/testing/tests), a failed check's report byte
   for byte, every field of an error, the fields left out (a channel, a
   key, a struct that holds a channel) and an empty one, locations across
   files, a node export's hidden parameter, and `debugText` in a prod
   build.
2. tests/programs/debug-text.lsc and equal-bound.lsc, which golden.rs and
   golden_node.rs run, and which the lsc compare suites build natively
   and on node; and tests/l9_testing/caller-location.lsc, which
   tests/l9_testing.rs runs as those run tests/programs.
3. tests/compiler_lsc_n7.rs, `lsc_gives_each_call_its_place_as_lsc_does`:
   lsc's native and node programs print the places the Rust `lsc run` prints, for
   one file and for a program of modules; tests/compiler_lsc_n13.rs held
   lsc's node modules, and a library export's, to the Rust lsc's byte for byte;
   that test is gone.
4. tests/errors/ and tests/help/: each misuse, and each help line's fix.
5. tests/lsc_test.rs and tests/node_lsc_test.rs: the line under a failed
   check's verdict; src/test_runner.rs's unit test of its parsing.
6. tests/m12.rs, tests/l8_time.rs, tests/node_packages.rs: the field lines
   of `Plain`, `IoError`, `ParseError` and `JsonError`; tests/m12_shutdown.rs:
   an integer's and a bool's lines need no heap.
7. tests/fmt.rs: `lsc fmt --write` and `lsc fix --fmt` rewrite a test
   whose checks move lines.
8. tests/compiler_lsc_n9.rs: lsc's field lines (main-error.lsc), and its
   refusal of a field it cannot write yet; tests/compiler_lsc_n13.rs and
   n13_tools.rs checked lsc's node modules, `IoError`'s fields among them
   (tests/programs/node-capability-forms.lsc, and the packages whose
   `main` can return one); both are gone, and no test in compiler/lsc
   checks that today.
