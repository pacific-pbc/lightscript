# J1: the node target

The node target has two build kinds (see "Slice T1", design item 7):

1. `lsc build --target node <source> -o <out>` compiles a library to
   `<out>.mjs` (plus `<out>.d.mts`, the TypeScript declarations of its
   `pub fn`s). A library never runs `main` and has no path that kills its
   host. `lsc build --target js` writes the same two files for any JS
   host, such as a page or a worker; see "`--target js` and `.d.mts`"
   below. Until Nov 5 2026 the declarations were `<out>.d.ts`, the name
   the sections below still use for them.
2. `lsc build --target node --main <source> -o <out>` compiles a program:
   it runs `main`, has the abort and deadlock paths, and has no exports.
   Its `main` runs only when the module is the entry file on the main
   thread, which needs node 22.18 on the 22 line, or 24.2 or later, for
   `import.meta.main`. A program must never be bundled or imported into
   a host; only a library is for hosts.

`lsc run --target node` compiles a program to a temp file and runs it
with `node`. Native stays the default target and its behavior is
unchanged. This is the first slice: a pure
subset, no capabilities, no tasks.

## Coverage

- Integers, per operation, as a JS `number` or `bigint` (see below);
  arithmetic (`add`/`sub`/`mul`), conversion (`to`), and bit operations
  (`and`/`or`/`xor`/`not`/`shiftLeft`/`shiftRight`) in `wrap`, `saturate`
  and `checked` modes.
- `bool`, `print`, functions, `if`/`while`/`for`, `let`/`mut`/`now`.
- Structs: objects whose prototype chain ends in `null`, branded through
  a `WeakSet` for struct-typed pattern-matching (section 5.3). Generated
  code never writes a field outside the struct's factory. A library
  build's factory freezes each struct, since its exports hand values to
  host code; a program or a page has no exports and no other route out,
  so its factories skip the freeze (`exports_to_host`; it was 12 to 15% of
  a downstream app's gallery flip). An
  exported function's struct argument is re-validated and rebuilt fresh
  through `$check_<Name>` (not the older, now-unused `$checkStruct`):
  freezing the struct object
  stops a direct field write, but not a mutation of a value *held by* a
  field after it has already crossed one export boundary, such as a `List`
  field's backing `Array`, which the caller keeps its own reference to.
  `$check_<Name>` walks every list element defensively (never invoking a
  hostile getter installed at an index) and copies it into a fresh array,
  so a checked struct can never alias any array the caller can still reach.
- Lists: a plain `Array`, copied eagerly on an aliasing bind (section 3.7).
- Strings, with byte-length `.length()` (section 3.9).
- The `.d.ts` boundary for exported (`pub fn`) top-level functions:
  argument checks that throw `TypeError` on a malformed value, before the
  function body runs (section 5.4). The check enforces the parameter's
  *declared* range (`int in a..b`), not just its named width's full range,
  and the same declared-range check applies wherever a range reaches a
  storage boundary: a struct field and a list element, re-checked on every
  export-boundary crossing, not just the width `$checkInt` used to accept
  (`int_range_literals` in `src/jsgen.rs`). A function that calls
  `callerLocation()` (stdlib S1-27) is exported with its visible
  parameters only: its hidden last one is in neither the wrapper nor the
  `.d.ts`, and the wrapper passes `(JavaScript)` for it.

- Closures (`(x, y) => expr`, and `[a, b].map(closure)`): a value-capturing
  JS arrow function; see "Slice 2" below.
- Floats (`float32`/`float64`): literals, arithmetic, comparisons,
  `.text()`/interpolation/`print`, the exact or correctly rounded instance
  methods, `math.pi`/`math.e`, and exported float parameters, returns and
  list elements; see "Slice 2" below.

- Unions, type tests, pipe-case `if`, `:=`, `?`, tuples, maps, list
  collection clauses, generic functions and `mut` parameters; see "Slice 3"
  below.

- Interface values and dispatch, `Bytes`, the `Hasher`, struct and `Bytes`
  map keys, `sortBy`, M26 structural `==`, float and int conversions,
  `float.fromBits`/`float.parse`, and the byte-offset `str` methods; see
  "Slice 4" below.

- Packages and modules, `main`'s exit status and error line, float
  `.bits()`, and `Bytes + Bytes`; see "Slice 5" below.
- Tasks: `task`, `<=` and `.await` on handles, lists of handles and calls,
  grouped waits, `await:`/`await for`/`await while`, owned-task joins,
  waiting closures and interface methods, and the deadlock and abort paths
  of `lsc run`, on the runtime's own FIFO scheduler; see "Slice T1" below.

- Channels and services: `Channel<T>(capacity: n)`, `send`, `receive`,
  `receive(timeout_ms:)`, `trySend`, `tryReceive` (S1-12), `close`,
  services with fields and waiting methods, each as a wait or a task, and
  the channel deadlock; see "Slice T2" below.

- `.then`: `h.then.map(f)`, `h.then!.m()`, `h.then.m()` and chains, as a
  new task on the same scheduler, and `xs.parallelMap(f)`; see "Slice T3"
  below.

- Generators: `yield`, `Seq<T>`, `End`, `for`, `next` and `collect`,
  struct iterators and `as Iterator<T>`, with waits inside a generator
  body; see "Slice T4" below.

- Waiting exports: an exported function that waits returns a `Promise`
  that settles with that call's own result, rejects on a bad argument, a
  deadlock or an abort, and never ends or hangs its host; list
  parameters; see "Slice T5" below.

- Capabilities in a program: `clock` (`nowMs`, `monoNs`, `sleepMs`), `random.int`,
  `random.bytes`, `random.token`, `random.hex`,
  `env.get`, `env.list`, `env.cwd`, `env.homeDir`, `env.tempDir`,
  `env.configDir`, `env.hostname`, the constants `env.platform` and
  `env.machine`, `args.list`/`args.executable`, `log`/`log.info`, `log.warn`,
  `log.error`, `log.debug` (the earlier `log.out`/`log.err`/`log.outBytes`/
  `log.errBytes` writes are now compile errors; raw byte writes live on
  `stdio.output`/`stdio.error`), `stdio.readSecret`, and `stdio.input`/
  `stdio.output`/`stdio.error` (S2-06) as `Stream`s with `read`, `write`,
  `isTerminal` and `close`; `lsc caps --target node`; see "J2 slice C1", "S1-15:
  terminals" and "S1-17: host facts" below.

- `fs` in a program: `readText`, `readTextLossy` (S1-02), `writeText`,
  `makeDir`, `info`, `remove`, `removeDir` and `list`, with `fs.read`, `fs.write` and the `fs.under`
  narrowing as values passed to each function that lists them; see "J2
  slice C2" below.

- `net` and `listen` in a program: `net.connect` (with or without
  `timeout_ms:`, S1-12), `net.unix` (with or without `timeout_ms:`),
  `listen.tcp`, `listen.unix`, socket
  `Stream`s, `Listener` with `accept`, `accept(timeout_ms:)` and `close`,
  the `net.only`, `net.onlyPath` and `listen.onlyPath` narrowings, and an
  `IoError(message: ...)` literal; see "J2 slice C3" below.

- `proc` in a program: `proc.start(path, args:, env:, detach:, inherit:,
  unset:, cwd:)`, its labels in any order, their values computed as
  written (`written_operands`), and `inherit:` as a bool or a list of
  names (S1-11), with a bare name looked up on the child's `PATH`,
  a `Process` with `stdin`, `stdout` and `stderr` `Stream`s, its `pid`
  (node's `child.pid`), `wait`, `tryWait` (S1-12), `kill`,
  `kill(force: true)` and `close`,
  `proc.selfPid()`, and the `proc.only` narrowing; see "J2 slice C4"
  below.

- Unions and `null` across a library export: `str | null`, a union of
  members JS can tell apart, nullable struct fields and list elements, and
  an interface beside other members; see "Unions and `null` across a
  library export" below.

- A library in a browser: a library build has no `node:` import and loads
  with no `process`; lib/ot's scenario vectors run in headless Chrome and
  match native byte for byte; see "A library in a browser" below.
  `--target js` names that build, and TypeScript reads its
  `<out>.d.mts` for `import "./out.mjs"`.

- `signals`: `signals.next()`, `signals.next(timeout_ms: t)` and
  `signals.stop()`, through node's signal listeners; see "signals" below.
- A generator with a `mut` parameter: the call copies the argument into
  the generator's frame, as native does; see "signals" below. lsc
  refuses a generator's `mut` parameter when it
  checks, so no program reaches that code.

Not yet covered (a clean "not yet on the node target" build error, never
wrong output; `tests/node_blockers.rs` lists each program's blockers):
`print` or `==` of a union with both an integer and a float member; a
service method that takes a runtime capability; `fs.watch`; `task` on
`signals.next()`; and an `is` type test on a `Channel<int> | null`
value. Float `compare` and
the `math.*` functions build since S1-10 (see "Floats" below). On
Nov 5 2026, 317 of the 318 programs under `tests/programs/` without
`// targets: native` (below) build (`node_blockers`: "317 of 318
programs build"), and all 317 pass runtime parity, including the
poisoned-prelude rerun (`golden_node`). The one left,
channel-methods-without-channel (added that day), hits the `is`
test on a channel. `cargo test --test node_blockers -- --nocapture`
prints the current count and each program's blockers.

## signals, and generators with a `mut` parameter (Nov 5 2026)

**Scope.** The last blockers of `tests/programs`: the `signals`
capability (docs/m13-signals.md) in a program build, and a generator
with a `mut` parameter. Enums and `match`, once listed here, left the
language.

**signals** (`jsgen-runtime-caps.js`, "signals").

1. `main`'s grant of `signals` installs one `process.on` listener each for
   SIGHUP, SIGINT and SIGTERM, at the program's start, as native's
   `lsc_signals_init` does. A listener takes the place of node's default
   action, as native's handler does.
2. An event joins a queue, merged with one of its kind that nobody has
   read (docs/m13-signals.md, item 4). A task waiting in `signals.next()`
   takes the queue's events from a `setImmediate` callback, after node has
   called every listener for the signals that came together. Signals that
   come while the scheduler blocks until a timer's deadline reach node
   only after it, and native's delivery thread would have merged them
   first. While any of the signals has a listener, the scheduler cuts
   such a wait into slices of at most 100 ms (`$signalSliceMs`) and,
   after each, goes on only once node's loop has polled
   (`$afterWaitTurn`, then `$afterWaitPoll`: two immediates, since one
   set in an I/O callback's turn would run before any poll), so a signal
   reaches its listeners within a slice of its coming. Before, a sleep
   that ended `main` ended the program with them unheard (a
   follow-up fix). A waiting `signals.next()` already kept the scheduler on
   node's loop (item 3). Under a host that broke node's own dispatch
   (`$nodeTurnsBroken`) the scheduler goes on at once, as before. One
   difference from native follows: two signals of one kind
   that reach node in the same event-loop turn while a task already
   waits merge into one, where native could hand the first to the task
   and keep the second.
3. A waiting `signals.next()` counts as an event-loop wait
   (`$hostStart(t, true)`), so the scheduler goes back to node's loop
   rather than block, and a program whose only task waits for a signal is
   not a deadlock. A signal listener does not keep node's loop alive, so a
   host timer does while a task waits.
4. `signals.next(timeout_ms: t)` arms the same timer as a read's deadline:
   `IoError("timed out")`, of kind `timedOut`, when no event comes in
   time. A later event is kept for the next call.
5. `signals.stop()` drops the unread events, removes the listeners, so the
   default actions come back, and ends every wait with `null`. A task
   asked to stop while it waits (S1-13) wakes with `null`.
6. `lsc caps --target node` prints `signals: runs on node`.
7. Not covered: `task signals.next()` (write `h = task watch()` around a
   function that waits instead). Node's permission model needs no flag for
   signals.

**A generator with a `mut` parameter.** Native copies the argument into
the generator's frame when it is called, so the body changes its own
copy and the caller sees no write (M25). A JS generator's
body runs only at its first read, so `<name>` is a plain function that
copies each `mut` argument out of its box (`$listCopy` and the rest, as
`copy_value` picks) and returns the generator object of `<name>$frame`,
the body. The box is never written back with the generator's changes.
lsc's node target writes the same text (compiler/lsc/js_gen.lsc,
`jsGenerator`). lsc's checker refuses a
generator's `mut` parameter, whose writes no caller ever saw, so this
copy is reached by no program that checks.

**Tests.** `tests/node_signals.rs` runs tests/m13.rs's programs and
tests/bounded_waits/signals.lsc on node: the events in order and an exit
by choice, merged unread events, the deadline, `stop()` with a blocked
watcher, a lone wait that is not a deadlock, and the default action
after `stop()`. `mut-bytes-generator` builds and matches native in
`golden_node`. `golden_node`'s blocker test keeps two programs that still
hit a blocker (`STILL_BLOCKED`), since nearly every program in
`tests/programs` builds.

## Small modules (Nov 6 2026)

**Scope.** Frontend M2-size: a library of two
small functions was 250 KB raw and 74 KB gzipped, because every build
carried the whole runtime with its comments. Now each node build, library
or program, carries only the runtime its code uses, without the
runtime's comments, and needs no bundler.

**Takeaways.**

1. tests/node_library_size.rs holds a library to 15 KB gzipped and prints
   its sizes. On Nov 6 (main 809365690) the `add`/`shout` library was
   8,416 bytes raw and 2,422 gzipped, and tests/browser_library.rs's
   library (a service, a waiting export and the scheduler) 36,491 raw and
   8,692 gzipped.
2. A program shrinks less: a few root statements keep the process and
   print code in every program.
3. A kept runtime function reads as it does in its file in src/, with its
   indentation; only comments, blank lines and trailing spaces go.
4. In lsc the pass costs about 10 ms. On Nov 6, on a build host (busy, at a
   load of about 30 of its 48 cores), lsc's node build of a small
   program that uses `math.sin`, `exp`, `pow`, `upper` and graphemes took
   a median 84 ms with it and 74 ms without it (15 runs each), and the
   pass took the module from 844,087 bytes to 173,649. `shakeLex` is
   about 40% of the pass; the rest, the statements and the reach, was
   not timed apart. Making the reach cheaper is tracked separately.

**Design** (the lsc pass, `compiler/lsc/js_shake.lsc`; its behavioral rows
are in `compiler/lsc/js_shake.test.lsc`, with source guards in
`tests/script_target.rs`).

1. The pass runs last, on the finished module: after the hash, `ed25519`,
   `crypto`, Unicode and `math` parts are added at the marker. A page
   whose shaken code makes a `ui.Drag` then gets the drag runtime
   (jsgen-runtime-drag.js) at the marker too, and one whose shaken code makes a
   `ui.Scrolled`, `ui.AnchorEnd` or `ui.ScrollTo` gets the scroll runtime
   (jsgen-runtime-scroll.js, part `"scroll"` of `jsLazyPageRuntimes()`) there, and the pass runs again. lsc runs it at the end of `nodeModule` and
   `nodeModuleFor`. A program's header goes on after it.
2. The runtime is the text before the newline before
   `// --- runtime ready ---`. The pass lexes it once (strings, template
   literals, `//` comments, bracket depth) and splits it into top-level
   statements: a line at depth 0 that starts at column 0 starts one.
3. A statement that starts `function NAME`, `async function NAME`,
   `class NAME`, or `const`/`let`/`var NAME =` (one name) declares NAME.
   Every other statement (`import`, a freeze, a `try`) stays, and its
   words are roots, unless it has a subject (below), as are all the words
   of the generated code outside the declarations item 9 may leave out. A
   declaration stays when a root or a kept declaration names it. A
   statement that declares nothing but has a subject is no root: it stays
   with its subject, and goes when the subject goes. The subject is X in
   `$X.prototype = $Y;`, or the names on the `// shake: with $a $b` lines
   of the comment run directly above the statement
   (the small-modules decision's subject rule). If any one subject is
   declared by no statement (a typo), the statement is a root. Kept
   statements keep their order, so every built-in is still captured at
   load, before the marker.
4. Each kept line loses its `//` comment and trailing spaces, and a blank
   line goes. A run of top-level comment lines that names `Copyright` is
   a licence notice and stays as it is (the `math` runtime's). The
   generated code, from the marker on, changes only by item 9.
5. `tests/script_target.rs` holds every marker-bearing carried JS file
   to a reviewed subject-write and ownership audit (`SUBJECT_AUDIT`). Its
   per-file entries cover all twelve marked statements: prototype edits,
   the float slot, the base64 tables, the promise's constructor property
   and hash-seed initialization. The pins cover entire files, so changing
   a statement, alias, helper or captured built-in in them requires a new
   read of the audit; a new marker-bearing file fails too. This is an
   explicit audit snapshot, not a general JS write prover. In particular,
   `$hasherNew` owns private seed state, rather than receiving a write to
   its function object: `$readSeed` writes `$seedWords`, `$seedK0`,
   `$seedK1` and `$seeded`, and calls the captured host RNG. The audit
   records that indirect effect and the lazy retry, not a claim of purity.
   Negative tests change a subject to an undeclared name, add an unrelated
   write, change a helper, capture or alias, and remove or add markers.
   The Rust shaker's older general runtime-layout, initializer and
   pure-callee audits were deleted with it in 14f0e75ac95 and remain
   unported. These subject checks do not replace those broader audits.
6. A test that adds its own JS calling the runtime's internals must add
   it before the pass, so the pass keeps what it calls. The Rust helpers
   that did this went with the Rust lsc, and lsc has no counterpart yet.
7. The pass shakes these small modules,
   tests/js_shake/<name>.mjs, to the same text, <name>.shaken.mjs:
   nested templates, an empty module, modules without the marker or
   with it first, licence notices, a top-level comma declaration, text
   that is not ASCII, and generated functions, pure vtable helpers and bare
   caches left out and kept (item 9), plus subject-marked statements kept
   and dropped. Helper fixtures cover dependency edges, escaped markers
   and conservative refusals, including raw control bytes.
   `compiler/lsc/js_shake.test.lsc` runs lsc's pass on literal copies of
   them (`tests/compiler_lsc_unit.rs`). The source guard in
   `tests/script_target.rs` checks the entire literal row inventory
   against both files of every fixture pair, byte for byte, including
   whitespace, non-ASCII text and escaped interpolation. Missing, extra
   and orphan fixtures fail, as does a changed input or output. The table
   stays literal because giving a test's `describe` `fs.read` gives its
   `main` all of `fs`, beyond this package's capability list.
8. A page keeps what its code
   reaches, as a node build does. Every page keeps the root checks
   `$domOpen` runs before `main`, and the grant readers of the parts
   `main` lists (below). One that only writes text keeps
   none of the membrane's patching code; one that runs lsc/page's loop
   reaches `$domPatch`, which reaches every check, table, listener and
   layer of the membrane, and keeps all of it but `$domTake`, which only
   tests' drivers call (tests/dom_app.rs). tests/dom_membrane.rs's
   `a_page_that_can_patch_keeps_the_whole_membrane` holds the membrane to
   that, all or nothing, with its roots listed (`MEMBRANE_ROOTS`). The
   page form of the Ed25519 refusal reads the shaken module, so a page
   that only tests `is Ed25519Key` or makes an `Ed25519Error`, which
   reach no `node:crypto` code, now builds. On Nov 7 (main cf510e93,
   with U4), a page that writes one text went from 480,968 bytes raw and
   139,486 gzipped to 63,650 and 15,771, and tests/dom_app's page from
   686,712 and 184,312 to 367,642 and 83,706; tests/node_library_size.rs
   holds a page that writes text or waits to 20 KB gzipped. The
   page tail grant readers, which every page kept, took the plain page
   to 20,411 bytes and the budget to 22 KB for a while. Since then the
   entry names only the readers of the parts `main` lists
   (`$pageOpeners`), and the plain
   page is 17,675 bytes (71,915 raw) and the waiting page 18,860
   (76,759 raw). lsc/page's
   reply to a `net.get` (`$pageReply`) is a root of the membrane too: it
   reaches the scan of an outbound link source's reply.
9. The generated declarations.
   The pass lexes the generated code too and splits it into statements
   as in item 2. A statement that is exactly one function declaration
   (its first line `function NAME(PARAMS) {`, `function*` and `async`
   allowed, PARAMS only words, `,`, `.` and spaces; every later line at
   depth 1 or deeper, outside a template literal's text, and indented
   where it has code; its last line `}` alone at column 0) joins the
   graph of item 3 as a declaration, whose names are all its words.
   So do these exact compiler-generated declarations:
   - A single-line `const $hN = $vtable({ __proto__: null, ... });`,
     where N is one or more digits. Entries may only be `$c` with a
     double-quoted marker (escaped bytes accepted, raw control bytes
     refused), `m_` methods naming a `$f_...` function or `$hN` helper,
     and `g_` getters in the emitted forms `(p) => p.field`,
     `(p) => $BigInt(p.field)` or `(p) => p.t.g_field(p.v)`.
     `$vtable` only freezes the fresh literal through the runtime's
     captured `Object.freeze`; `tests/script_target.rs` pins and audits
     that implementation and its capture.
   - Bare, single-name, uninitialized `var $hNv;` literal-byte caches
     and `var $f_...$kept;` computed-constant caches.

   These functions, helpers and caches form one dependency graph; a
   kept item keeps the declarations its words name. Unknown forms stay
   roots, including multiline vtables, method calls, spreads, computed
   keys, `get` accessors, arbitrary getter arrows, initialized or
   multiple-name caches and extra statements. `main`'s run, exports and
   the trace table also stay roots. No general initializer purity is
   inferred. When the generated code's lex ends inside a bracket or a
   template literal, which only a misread form can make, no generated
   item goes. An item no kept code names goes whole; the lines it took
   go from the source map's mappings too (`jsShakeLines`, `jsDropLines`). On
   Nov 7 (main 26b4a63c) the page that draws one `lsc/icons`
   icon went from 379,006 bytes raw and 85,519 gzipped to 331,999 and
   76,133, one icon costing 657 bytes gzipped over its `svg` written by
   hand where it cost 8,097; tests/dom_app's page from 379,249 and
   85,621 to 366,159 and 83,732 (178 of its 219 generated functions
   kept). tests/lib_icons.rs holds a page to shipping only the icons and
   the `lsc/ui` and `lsc/page` functions it reaches.

## A library in a browser

**Scope.** The first part of a downstream app's UI, slice 1: a library
build of lib/ot that loads and runs in a browser.

**Takeaways.**

1. A library build (`lsc build --target node`, no `--main`) imports no
   `node:` module. The `node:` imports live only in the program files
   (`jsgen-runtime-host.js`, `-caps.js`, `-fs.js`, `-net.js`, `-proc.js`).
2. The library runtime no longer needs `process` to load. Under node its
   behavior and its bytes of output are unchanged.
3. `tests/ot_lsc.rs`,
   `the_scenario_vectors_library_runs_in_headless_chrome_as_natively`, runs
   lib/ot's scenario vectors in headless Chrome. The output matches the
   native output of the same subset byte for byte.

**Design** (`src/jsgen-runtime.js`, "Standard output").

1. Standard output is chosen once, at load, as every other built-in is:
   1. If `globalThis.process.stdout` is an object with a `write` function,
      the runtime captures it and its bound `write`, as before.
   2. Otherwise `$stdout` is `null`, and the runtime captures
      `globalThis.console` and its `log`.
   3. With neither, a library's `print` drops its line.
2. A library's `print` writes `line + "\n"` to the captured stream. With no
   stream it makes one `console.log(line)` call per `print`, without the
   `\n`. A program build still writes descriptor 1 itself (`$printLine`).
3. Nothing reads `process` or `console` after load. A host that patches
   `console.log` after import changes nothing, as for every other
   built-in (section 5.2).
4. With `$stdout` `null`, `$findGetter` finds no `writableLength` getter,
   and `$afterStdout` runs its callback at once. Only a program uses
   either, and a program always runs under node.

**Decisions.**

1. Capture at load, not a lazy lookup of `process.stdout` at the first
   `print`. A lazy lookup would let code that runs after import replace
   the stream, which the poisoned prelude forbids.
2. No injectable sink, for now. Until a later change a library export
   could not reach `print`, since it cannot take `log` (J2 slice C1,
   decision 10). Now `print` needs no capability, so an export can print
   to the host's `process.stdout`, or to `console.log` in a browser. A
   host whose own standard output carries a protocol would want a sink;
   that is a question for a task, with the exports that take
   `nodeCaps(...)` (section 6.2 item 2).

**The test.**

1. The test runs only the scenario vectors (`lib/ot/tests/vectors/`), to
   save CI time. `the_vectors_run_on_node_or_name_their_blockers` runs the
   full set on the same runtime text. `RUN_SCENARIOS` runs each scenario
   through `runScenario` and `Tally.report`, as `runAll` does, and then
   prints the tally.
2. The subset is built twice from the vectors program, cut before its
   `main`:
   1. `native_scenarios_source` is a native program whose `main[log]`
      runs the subset.
   2. `library_scenarios_source` is a library. Each `print` appends to a
      `printed` field of `Tally`, and each function that listed `log`
      loses it. One export, `vectors() -> str`, returns what the native
      program prints.
3. The test builds the library with `lsc build --target node`, checks that it
   imports no `node:` module (the hash runtime may still name
   `"node:crypto"` for `process.getBuiltinModule`), and writes a page that
   imports it with a static `import`.
   The page writes the hex of the UTF-8 bytes of `vectors()` into the DOM,
   so the HTML serialization of `--dump-dom` cannot change a byte.
4. Chrome runs headless (`--headless=new --dump-dom`), with its own
   profile in the test's directory and `--allow-file-access-from-files`
   for the `file://` import. If a Linux kernel refuses Chrome's sandbox
   ("No usable sandbox"), the test runs once more with `--no-sandbox`: the
   page is the test's own file and loads nothing from the network.
5. Once Chrome has written `</html>`, it gets 5 s to exit, and is then
   killed (`dump_then_stop`). In one run on a loaded Mac, Chrome wrote the
   DOM and then did not exit for over 290 s.
6. The native subset program builds and runs on a second thread
   meanwhile. The two outputs must be equal byte for byte. A second check
   guards that the output is one `pass` line per scenario file, in file
   order, then the tally.
7. The Chrome helpers are in `tests/support/chrome.rs`. Chrome is
   `LSC_CHROME` if set, else `/Applications/Google Chrome.app` on macOS,
   else Chrome for Testing at `/opt/chrome-for-testing/chrome-linux64/chrome`
   (every build host has it, installed by
   `tools/chrome-for-testing/install.lsc`), else the same build in the
   user's cache (`LSC_CHROME_CACHE`, default `~/.cache/chrome-for-testing`,
   or `/var/tmp/chrome-for-testing-<user>` when the home isn't writable
   or a folder above it is one others can write), else `google-chrome`,
   `google-chrome-stable`, `chromium` or `chromium-browser`. Chrome for
   Testing in /opt or the cache counts only when it is the installer's
   pinned version, looked for first in the pin's own folder
   (`<root>/<pin>/chrome-linux64`), then at the link. A cache is used only
   when it is the user's own, and it and each folder above it can be
   written by no one else (unless sticky, as /var/tmp is). With none, or
   another version, on x86_64 Linux the test fetches the pinned Chrome
   for Testing into that cache with the installer, which checks its
   sha256.
   If none can be found or fetched, the test fails, naming the host: a
   missing Chrome never skips the page-membrane tests.
   `LSC_SKIP_CHROME=1` skips them on purpose, and is refused on CI (`CI`
   or `LSC_CI_HOME` set and non-empty). Each test prints the Chrome it used and the
   host it ran on.
   Chrome gets a home in the test's directory: a runner's home is not
   writable, and Chrome's crash handler stops without one.
8. The limit is 300 s (`CHROME_LIMIT`).
9. On an 18-core Mac at a load average of about 30, Chrome ran the page in
   6.5 s. The whole test took 69 s, most of it the native build of the
   subset program.

**Differences from node.**

1. A waiting export whose work passes one slice (1,000 steps or 5 ms)
   goes on through the `setImmediate` captured at load under node, and
   through a `MessageChannel` in a browser (below).
2. The poisoned prelude is node code (`process.getBuiltinModule`), so the
   browser run is plain only. The browser loads the same runtime text,
   which captures every built-in at load in both hosts.

**Slices without `setImmediate`** (frontend milestone M1, Nov 5 2026).

1. A host with no `setImmediate` (a browser page, a Worker, a Service
   Worker) runs each slice after the first as a message on a
   `MessageChannel`, as React's scheduler does. A message is a task of
   its own, so the page's input and rendering run between slices, and it
   has no 4 ms clamp, as a nested `setTimeout` has.
2. A host with neither runs the next slice from `setTimeout(…, 0)`.
3. A channel is open only while slices are due. The first slice scheduled
   after an idle spell opens one, and `$sliceIdle` closes both its ports
   at the end of any entry from the host (a slice, an export call, a
   deferred first slice) that leaves no slice due. An open, listening
   port keeps node alive (and Deno, even after `onmessage = null`), so a
   host with no `setImmediate` that imports a library still ends by
   itself once its calls settle. Deno 2.9 has `setImmediate`, so it takes
   node's path and opens no channel.
4. Every built-in is taken at load, and no channel is made at load: the
   constructor; `MessageChannel.prototype`'s port getters (under node the
   ports are own data properties, read from each new channel); and
   `MessagePort.prototype`'s `postMessage`, `close` and `onmessage`
   setter. A page that patches `MessagePort.prototype` or
   `MessageChannel` after import changes nothing the runtime calls. A
   throw while a channel opens closes it and reaches the caller, as a
   throw from `setImmediate` does, and a throw from `close` is caught.
   A throw from the post stops the runtime, as any throw from a slice's
   scheduling does ("Slice T5", design item 4.3): the call rejects with `<export>: runtime error on the node
   target: <message>` (`lsc: ...` when the post came from the wake of a
   host's promise), later calls reject at once, and the channel closes.
   Under node, which has `setImmediate`, the runtime makes no channel, and
   its output and behaviour are unchanged.
5. Limit: a host's own channel machinery can still look things up as it
   runs. Node's does (its `onmessage` setter calls `ref` and its listener
   methods on the port, and a closed port dispatches a `close` event
   later). A node host that deletes `setImmediate` and then breaks those
   can break the channel, as a host that breaks node's own `setImmediate`
   dispatch can (the poisoned-prelude runs of "Slice T5", deviation 1).
   Before this fallback such a host could not run a waiting export past
   one slice at all.
6. Tests, in `tests/browser_library.rs`: an export of 100,000 awaits, a
   second one of 20,000 that must open a new channel and post again, and a
   sync call, through the channel and then, with `MessageChannel` removed,
   through `setTimeout`. Each host counts the
   runtime's posts through a `postMessage` wrapped before the import, and
   poisons `postMessage`, the `onmessage` setter and `MessageChannel`
   after it.
   1. `a_waiting_export_runs_past_one_slice_under_node_without_set_immediate`:
      under node with `setImmediate` deleted. Node must end by itself.
   2. `a_waiting_export_runs_past_one_slice_in_headless_chrome`: in
      headless Chrome with no shim, where a timer the page set must run
      between slices. `--dump-dom` dumps at the load event, before a
      page's top-level awaits end, so the page runs under
      `--virtual-time-budget=100000000`: Chrome dumps once the page is
      idle (`run_page`). The page's clock and timers are then virtual, so
      this checks that slices run and yield, not how long they take.
   3. `tests/slice_channel.rs`, under node and Deno with
      `setImmediate` deleted: each busy spell opens one channel and
      closes both its ports (`MessageChannel` and `close` wrapped before
      the import), and a `postMessage` that throws on the first or a
      later post, from an inline call, a deferred first slice or the wake
      of a host's promise, rejects the call, stops the runtime and closes
      the channel; the host ends by itself. Deno runs where `LSC_DENO`,
      `deno` on `PATH` or `~/.deno/bin/deno` is found, and
      `LSC_REQUIRE_DENO=1` fails the test without one.
   4. `tests/browser_real_time.rs`: headless Chrome on the real
      clock, driven over `--remote-debugging-pipe` and waiting for the
      page's own completion promise under a 120 s deadline. A long call's
      median slice is 4 to 25 ms, at least 20 slices are timed, and the
      page's own `setTimeout(0)` chain runs at least 10 times during the
      call.

### `--target js` and `.d.mts`

**Scope.** Frontend milestone M2, for a downstream app's TypeScript
frontend.

**Takeaways.**

1. A library build writes its declarations to `<out>.d.mts`, beside
   `<out>.mjs`. TypeScript reads `x.d.mts` for `import "./x.mjs"` in every
   module resolution mode (node10, node16, nodenext, bundler), and never
   `x.d.ts`: with the old name, `tsc` failed with TS7016 ("Could not find
   a declaration file") until the file was renamed. `-o x.js`, `-o x` and
   `-o x.mjs` all write `x.mjs` and `x.d.mts`; a library with no export
   writes `export {};` there, so no older declarations outlive their
   exports. A program (`--main`, or node's `--tests`) has none. A
   library build fails, before it writes anything, while an older lsc's
   `x.d.ts` is beside it, so that no step that copies it can hide the new
   declarations; delete it. A program build fails while an `x.d.mts` is
   beside it, since TypeScript would read a library's exports for the
   program; delete it, or build the program to another `-o`.
2. `lsc build --target js <source> [-o <out>]` writes the bytes that `lsc
   build --target node <source>` writes. `js` is the host-neutral flavor:
   a page (`<script type="module">`), a Web Worker (`new
   Worker(url, { type: "module" })`) and a Service Worker load it. Its
   capabilities, when they come (J3, M3), are the WinterTC common ones;
   today no host capability crosses a library export. The `dom` flavor
   builds a page's entry ("The `dom` target", below); `worker` comes with
   its own capabilities later. `--target worker`, `browser`, `web` and
   `page` are unknown targets whose message names `--target dom` and
   `--target js`.
3. What it refuses, each with a message that says what to write instead:
   1. `--main` and `--tests`, which build a node program that imports
      `node:` modules;
   2. every command but `build`: `lsc run --target js` says to run with
      `--target node`, `lsc test --target js` to test with `--target
      node` (the same library code), and `lsc check --target js` to check
      with `lsc check --lib`;
   3. `--memory`, `--stack` and `--opt-level`, as `--target node` does;
   4. Ed25519: its library runtime asks node's `node:crypto` for the key
      operations, and WebCrypto's Ed25519 is asynchronous, so outside node
      a call would throw. Build such a library with `--target node`. Only
      a call in the code carries that runtime: a string that holds one of
      its names, such as `"$ed25519Verify("`, does not (`shake::calls`);
   5. a module whose runtime part (the text before `// --- runtime ready
      ---`, which holds no user code) imports a `node:` module, as an
      internal error that names it. No source construct gives a library
      one: no host capability crosses an export, and `ProcessOutput(...)`
      is a compile error. The guard (`nodeImport` in
      compiler/lsc/node_build.lsc, which every JS-target build calls)
      keeps a later runtime change from adding one unnoticed.
4. The module still reads `globalThis.process` at load, three times,
   each guarded: for standard output, `env.platform` and `env.machine`.
   When the code hashes, the hash runtime calls
   `getBuiltinModule("node:crypto")` on it, a call with a string that no
   bundler takes for an import. In a browser each finds nothing: `print`
   goes to `console.log`, and SHA-2 and HMAC run src/hash.lsc's
   LightScript. So there is no separate
   browser runtime.
5. A waiting export whose work passes one slice runs in a browser through
   M1's browser scheduler ("Slices without `setImmediate`", above).
6. lsc takes `lsc --target js <source> -o <out>` (compiler/lsc/node_build.lsc
   builds it). It wrote the same bytes, with the same refusals, when
   tests/compiler_lsc_n13_tools.rs compared them; that test is gone, and
   no test compares them today.

**The tests** (`tests/js_target.rs`): both names write `lib.mjs` and
`lib.d.mts` with the same bytes and no `lib.d.ts`; a library that loses
its exports declares `export {};`, and a program writes no declarations;
a hashing library builds;
an older `lib.d.ts` fails a library build, and a `lib.d.mts` a program
build; each refusal's message; and,
where there is a `tsc`, `tsc --strict`
checks `import { greet } from "./lib.mjs"` under `--module nodenext` and
under `--moduleResolution bundler`, and refuses `greet(10)` with TS2345.
The `tsc` tests share `tests/support/tsc.rs`: `LSC_TSC` if set, else on
a CI runner TypeScript at `$LSC_CI_HOME/typescript/bin/tsc` (if
one is installed; the runners' installs were removed on Nov 7, as they
unpack the repo's copy), else `/opt/typescript/bin/tsc` (the same
tarball), else the
repo's own copy, `tests/support/typescript-5.9.3.tgz`, unpacked by the
test under `CARGO_TARGET_TMPDIR`, else `tsc` on PATH. The repo's copy is
npm's `typescript-5.9.3.tgz` byte for byte, kept in the repo since Nov 7
so that no test or host fetches it from npm.
The test checks its sha256 each time it reaches it and fails on a
mismatch, wherever it runs. It unpacks the copy only where `node` runs;
each unpack keeps a marker of the whole sha256 (`.tarball-sha256`), and
the unpacks of another pin that no test used for a day are removed.
Without one that runs (each needs `node` on PATH) a test prints a skip
line, except with `LSC_REQUIRE_TSC=1` or on a CI runner
(`LSC_CI_HOME` set and non-empty, while `RUNNERS_HAVE_TSC` is true), where it fails and
says to put `node` on PATH. A set `LSC_TSC` that does not run
always fails.

### The `dom` target

**Scope.** M6 U1: `--target dom`, the `.dom.lsc` and `.js.lsc` suffixes with
the sibling check, `targets` in package.lsc, the `dom` root in the
checker, and a stub membrane that writes text. The membrane's patches
and events came in U2 (the next section); `dom.links`, `storage` and
`net.page()` came in U4 ("The app loop", below).

**Takeaways.**

1. `lsc build --target dom main.dom.lsc` writes `main.dom.mjs` (`-o x`
   writes `x.mjs`): a page's entry, which runs `main` and has no exports
   and no declarations. It is the library runtime with a page tail
   (src/jsgen-runtime-dom.js), so it holds none of a process's words
   (`exitCode`, `stderr`, `writeSync`) and no HTML sink. Unlike a node
   build, it carries only the runtime and page tail its code reaches,
   without comments ("Small modules", item 8), and its source map
   ("Source maps"). A page loads it
   from `<script type="module" src="..." data-lsc-root="app">`: the
   module finds its own script by `import.meta.url`, and when `main`
   lists `dom`, the element whose id `data-lsc-root` names is the root,
   the one element it may write under: an HTML element that shows its
   text, not a `<script>`, `<style>`, `<template>` or `<title>`, nor an
   SVG or MathML element. `data-lsc-host` on the root (on
   the script for a `main` without `dom`) says `running`, `ended` or
   `failed`; a failure writes one line to the console. With no script or
   no root, `main` does not run.
2. `dom.writeText(text)` (needs `dom.tree`) replaces what the root holds
   with one text node, through `createTextNode`: no markup is parsed, so
   the page runs under a downstream app's CSP with `require-trusted-types-for
   'script'` and `trusted-types 'none'`.
3. A target is a set of capability roots. `dom` has `dom`, `task`,
   `log` (the console), `clock`, `random`, `cpu` (`cpu.noYield:` is a
   plain block on every JS target), a page's `net` and `storage`
   (U4); every other root is refused for good, with the fix (a
   `.node.lsc` or `.native.lsc` file, or `--target node`; a
   `.native.lsc` file for `keychain`, `camera` and `gpu`, which node lacks
   too, and `--target aarch64-none` for `arch` and `irq`). A refusal of
   `dom` on another target names the file to rename, `x.dom.lsc` for
   `x.lsc`. Every other target lacks `dom` and `storage`.
4. A file's suffix marks its target: `x.lsc` builds for every target,
   `x.js.lsc` for every JS target (`js`, `node`, `dom`), `x.dom.lsc`,
   `x.node.lsc` and `x.native.lsc` for one. A folder brings the files of
   the build's target; a root file named for another target is an error
   that names the `--target` to build it with. `lsc check main.dom.lsc`
   checks for the target the name marks, and `lsc fix main.dom.lsc` fixes
   for it. A `.js.lsc` file may not list `dom`, even in a `dom` build.
5. Siblings, files of one folder that share a base name with a suffix
   (`store.node.lsc`, `store.dom.lsc`), never build for one target twice,
   and define the same `pub fn`s with the same parameters and result; the
   check holds for every target at once, in any build that reads the
   folder.
6. `targets: [node, dom]` in package.lsc bounds the package: a build for
   another target fails, and so does a root-package file whose suffix
   names a target the list leaves out, or no target (`x.nodee.lsc`). A
   dependency that lists `targets` must list the build's. Without
   `targets`, any target builds, as before. `lsc pkg` reads a package
   whose `targets` leave out native for the first target it lists. A
   build checks one target: checking each listed target in one `lsc
   build` comes later.
7. `--target dom` works with `build` and `check` only, and refuses
   `--main`, `--tests`, `--memory`, `--stack`, `--opt-level` and
   Ed25519, each with what to do instead. lsc checks a file for the
   target its name marks and builds a page's entry (parts 1 and 2), and stands aside at a folder that holds a file whose
   name marks a target, until it selects a folder's files by target.
8. A page shares its realm with the browser's other scripts, so it locks
   less than a program ("Node's own objects", item 4):
   once the runtime is ready,
   `$lockAppendChain()` makes `Array.prototype` and `Object.prototype`
   non-extensible, the two objects a list append (`arr[arr.length] = v`)
   walks. Their existing keys stay writable and configurable, and
   `Function.prototype` stays open, so a script on the page can still
   replace `Array.prototype.includes`; only a new key, or a new prototype
   for `Array.prototype`, now fails (a `TypeError` in strict code, an
   ignored write in sloppy code). A script that adds one must load before
   the page's module (docs/upgrading/next/a-page-locks-array-and-object-prototypes-against-new-keys.md).
   A program's lock runs the same step at its end; a `--page` library
   build ("Page builds", below) locks nothing.
   1. The step first checks that `Array.prototype`'s prototype is
      `Object.prototype` and that neither holds an own key that reads as
      a non-negative integer (every index, and `"4294967295"`, one past
      the last, and above). Only then is `$chainLocked` true, and
      `$listSet`'s append checks only `i === arr.length` (and a NaN);
      otherwise it keeps its prototype checks, so a setter planted before
      the lock still never runs (fail closed). golden_node's poisoned
      prelude plants index setters before a program's lock, so every
      poisoned run takes the checked path.
   2. `$listSet` drops its check of the list's own prototype on the
      invariant of section 5.2 ("Reading a list this runtime made"), not
      on the lock; a library keeps it.
9. A running `--target dom` page exposes a non-enumerable
   `globalThis.__lscIdle()` hook (installed in `$domOpen()` and shared across
   mounted islands via `Symbol.for("lsc.idle")`, with one registry node per
   mounted island and no waiter or promise allocations unless invoked).
   Calling `globalThis.__lscIdle()` returns a `Promise` that
   resolves at the first point where every mounted island on the page has an
   empty task queue, no slice scheduled or running, and pending DOM writes
   and `$flush` settled. Its scope is LightScript's task/slice scheduler and
   DOM flush only (not external `fetch` or `clock.sleepMs` timers); unmounted
   or failed islands leave the registry and drain any pending waiters.

**The tests** (`tests/dom_target.rs`; item 9's hook in `tests/dom_idle.rs`): each refusal on the command line,
file selection by suffix, the sibling check, a manifest's `targets`, the
page module's banned words, and, in headless Chrome under a downstream app's CSP, a
waiting and a plain `main` writing under their root with zero violations,
a page that names `Writer`, a page with no root or a `<style>` root, and
a canary page that shows the recorder sees a violation. tests/errors and
tests/help hold the checker's refusals.

### A callable for CDP (`--callable`)

**Scope.** PR A of the CDP callable (items 1 to 4 and the build-checked
parts of item 5 of "The callable's contract"): `lsc build --target dom --callable obs.dom.lsc -o
obs` writes a typed observer as one function for a browser-automation tool to send as CDP's
`Runtime.callFunctionOn` `functionDeclaration`. `dom.read` is PR B1's; PR B2 adds `dom.read`'s events and timers (`watch`, `unwatch`,
`after`, `cancel`, `dom.read.Event` and the source's `pub fn event`),
`dom.status`'s reads and the lifetime backstop (item 9): a callable lists
`clock`, `dom.read` and `dom.status` only.

**Takeaways.**

1. The build writes `obs.callable.js` and `obs.callable.sha256` (`-o x`,
   `-o x.js` and `-o x.callable.js` all name `x`; with no `-o`, the
   source's name less `.lsc`). No `.mjs` or source map is written, and
   the file's only comments are licence notices: the `//` notices of
   the `math` runtime (Sun, Arm and musl), which the shake keeps on
   purpose and a callable that calls `math` keeps, and the `/*!`
   `LICENSE` of each linked package, once, inside the function; the
   build's own marker lines go. The file is exactly `function (op, args,
   node) { ... }` (the bound node, item 10) and holds no `import`, `export`, `import.meta`, `import(`,
   `eval(` or `Function(` in code: each is refused where no identifier
   character comes before it, so a generated `$f_retrieval(` or
   `toFunction(` is no `eval(` or `Function(`, and a string literal
   that holds `eval(` is (`callableForbidden`). The digest file
   is the lowercase hex sha256 of the file's bytes and a newline. The
   bytes depend on the source and the lsc commit alone: the file has no
   path or time, and tests/callable_target.rs builds one source in two
   folders and by both command lines (`lsc build` and lsc's own
   `lsc --target dom --callable x.dom.lsc -o x`) and compares.
   `--callable` with any other target is refused, naming `--target dom`,
   and it builds one file (not a folder, a package or several files).
2. What it carries is the library runtime (`jsLibraryRuntimeFiles`,
   shaken as a library is) and the program, with no page tail: the
   page's `import.meta.url`, root and script lookup are not in it. The
   program is built as a library with no exports (`Program.callable`
   clears `public` for the generator), then `callableTail` adds the
   instance after the generated code, before the shake, so the shaker
   keeps what the instance reaches.
3. The frame (`callableFile`). The first statement, `const
   $callableKey = "<hex>";`, binds the slot key, the sha256 of the file
   less that statement. The second reads `globalThis[$callableKey]` and,
   when it holds the instance, returns `$callableSlot(op, args, node)` before
   any runtime statement runs. Otherwise a strict inner function holds
   the runtime and the program, runs them once, makes the instance and
   one `State`, stores the instance with the runtime's captured
   `Object.defineProperty` (non-enumerable, non-writable,
   non-configurable), and the first call goes through it. So two builds
   whose bytes differ never share a slot, and one build's later calls
   find the first call's State. A navigation destroys the isolated
   world and the instance with it; PR B2 adds the lifetime backstop (item 9).
4. The source (`callableModel`, checked on the file as parsed; each
   message names the fix):
   1. No `main` and no `service`.
   2. Exactly one `pub struct State`, every field with a default
      (`State()` is the first call's).
   3. Every other `pub fn` is an op, written `pub fn <op>[caps](mut s:
      State, a: A) -> R`, or `pub fn <op>[caps](mut s: State, node:
      dom.Node, a: A) -> R` for one that reads the bound node (item 10),
      with `A` and `R` structs declared in the file;
      `read` and `dispose` must exist. `event` is never an op: an `op`
      that names it is `unknown_op`, and a `pub fn event` must be written
      `pub fn event(mut s: State, e: dom.read.Event) -> null` (item 9).
      A helper is not `pub`.
   4. No function waits (`<=`, `await` and `.await` are refused) and
      none lists `task`; a function may list `clock` (`monoMs` and
      `monoNs`), `dom.read` and `dom.status` only. `clock.monoMs()` is
      `performance.now()` floored, as the library runtime already gives
      it. `dom.status` has `visible()`, `focused()` and `online()` (the
      document's `visibilityState` and `hasFocus`, and the navigator's
      `onLine`, captured at load: `$readStatusVisible` and the others in
      carried/jsgen-runtime-domread.js, for a callable has no page tail);
      `dom.status.next()` waits, so the no-wait rule refuses it.
      `dom.read.value(n)` (`dom.Text | null`) gives the live `.value` of an
      input, a textarea or a select, clipped like `text` (65,536 UTF-16
      code units, never through a surrogate pair, `clipped`), and null for
      any other node. The runtime captures the three prototypes' `value`
      getters and `Element`'s `localName` at load (`$readValueGetters`) and
      tells the kind by `localName`, never `instanceof`; it reads only. A
      control's `checked`, `disabled` and `readOnly` are `dom.read.matches`
      reads (`":checked"`, `":disabled"`, `"input:read-only"`); `:read-only`
      matches any element that cannot be edited, so name the control in the
      selector, and `:disabled` counts a disabled parent `fieldset`.
      `dom.read.visible(n)` (`str`: `"yes"`, `"no"` or `"unknown"`) is a CSS-visibility
      read, apart from `inView`'s geometry. `"yes"` only where the node is
      connected, has a client rect with positive width and height anywhere
      on the page (not only in the viewport), and the browser's own
      `Element.checkVisibility({opacityProperty: true, visibilityProperty:
      true})` is true: so `display: none`,
      `content-visibility: hidden`, an ancestor's `opacity: 0` and a
      `visibility: hidden` that no nearer element overrides with `visible`
      say `"no"`, and an element scrolled far off-screen says `"yes"`.
      `"no"` where any check fails (a detached node too). `"unknown"` where
      `checkVisibility` is missing from the browser, the node is not an
      Element (a text node: ask its parent) or a read throws; it is never
      `"yes"`, so a caller that tests `== "yes"` cannot read an unsupported
      check as visible. Compare with `== "yes"`; treat everything else,
      `"unknown"` included, as not shown; never test `!= "no"`. `checkVisibility` is captured as the file loads
      (`$readCheckVisibility`), so a page script that replaces or deletes it
      later changes nothing, and a world that had none at load answers
      `"unknown"`. It does not establish occlusion by another element,
      `clip` or `clip-path`, colour or contrast, an off-screen position
      (use `inView`), that a marker comes from the vendor it names, or which
      document or origin it belongs to. Tests: tests/callable_domread.rs, run
      as `cargo test --test callable_domread` (headless Chrome, fetched when
      missing, `LSC_SKIP_CHROME=1` skips it); its page loads the runtime file
      as it is, so a reader's own CSS cases are one more `<div>` and one
      more `name=value` check there.
   5. Every struct an `A` reaches, through a field, a `List`, a `| null`
      or a union alias, has `@wire(unknown: reject, absent: reject)`,
      none says `@wire(read: lenient)`, and no field of one says
      `nested: lenient`, `items: lenient`, `omit:`, `bad: absent` or
      `bad: null`. Fields of `A` and `R` are `str`, `int` (a range is
      fine), `bool`, floats, enums, `List`, a type `| null`, and structs
      and unions declared in the file; any other type is refused.
5. The dispatch (`callableDispatcher`). The build appends a small
   LightScript dispatcher to the source, on lines below the user's so
   that no diagnostic's line moves, and checks and builds the whole as
   one program: `lscCallableNew` makes the `State`, and `lscCallableCall`
   picks the op by name, decodes `args` with `json.decode<A>` (the typed
   decoder `lsc/json` links for every program) and encodes the receipt
   with `json.encode<R>`; `lscCallableEvent` hands an event to the
   source's `event`, or drops it where the source has none. A generated dispatcher, rather than JavaScript
   written by hand against the decoder's generated names, because the
   decoder and encoder of a type exist only where a `json.decode<T>`
   call links them, and the one place that call can sit, with the
   types in scope, is LightScript in the program. It costs the program
   the `lsc/json` code its types need (the test callable is 150 KB).
   Because the dispatcher is part of the program, its decode problems
   are never text: `decode` gives a `DecodeError` that the dispatcher
   turns into `bad_args`, and nothing it returns holds page text,
   argument text or a stack.
6. The answers, all a JSON string (`returnByValue: true,
   awaitPromise: false`): `{"ok": <receipt>}`, or `{"error": kind}`
   with kind `unknown_op` (an op that is no `pub fn`, `event` among
   them, or an `op` that is no string), `bad_args` (arguments that
   do not decode, or are no string; the op does not run), `busy` (a
   call while one runs), `bad_node` (item 10; the op does not run), `failed`, or `ended`. A throw out of an op, or
   a receipt that cannot be encoded (a non-finite float), answers
   `failed` and ends the instance (item 9): after it only `read` and
   `dispose` run, any other op answers `ended`, and a failure in `read` or
   `dispose` answers `failed` again and ends nothing more. A struct
   method is not an op. The `State` a failed op left half-updated stays
   readable through `read`. `busy` also answers a call that arrives while
   an `event` is being delivered. It is reachable only by re-entry: the
   callable is single-threaded, and the tool's calls cannot interleave, so
   only a synchronous event or a read that runs a page's code can bring a
   second call in (tests/callable_target.rs makes a read fire one).
7. Cost per call, measured on the test callable (`a_call_costs`, node
   26 in a `vm` world, 300 calls each, the function text compiled afresh
   for each, as `Runtime.callFunctionOn` does, with V8's in-isolate
   compilation cache warm): p50 0.03 ms and p99 0.7 ms; the same
   function object called again, p50 0.01 ms and p99 0.1 ms. The first
   call, which runs the runtime, is not in these.
8. `lsc check --target dom` of a callable's source, with no `--callable`,
   is the page's check and refuses it for having no `main`.
   `lsc check --target dom --callable x.dom.lsc` checks what the build
   builds: it runs the build's own code (`callableChecked`, then
   `callableOutput`), so the entry rules (one file, no folder or package,
   `callableModel`) and every refusal are the build's, in its words, and
   it writes no file (so it needs no `-o`). Its warnings print as the
   build's do. `--callable` with another target, or with none, is refused
   as in the build, naming `--target dom`; it is given once; and `--lib`,
   `--each`, `--dev` and `--timings` are refused with it (a callable is
   no library, is one file, is always checked as a prod build and has no
   phases to time). `lsc migrate --callable x.dom.lsc` migrates it: the same
   check (`callableOutput`, with the source's `--dep`s), then the file
   rules of any migrated source (a snake_case function, an old `#!`
   size); it takes no `--target` (dom's is implied), names exactly one file, records nothing as every named-source
   migrate does (the whole-project `lsc migrate`, with no source, finds a callable
   itself, `migrateIsCallable`: a `.dom.lsc` file with no `main` that holds
   `pub fn read` and `pub fn dispose`, outside a package, such as a downstream project's
   `*_callable/*.dom.lsc`, and checks it as the build does, so the run records
   the project with the callables covered), and refuses `--record` with it (`lsc migrate --record`
   records the project once each build is migrated, as before).
   `lsc sources --callable x.dom.lsc` lists every file the callable's build
   reads, as `<sha256>  <path>` lines (the callable's own file and the sibling
   modules it imports), loaded for `dom` as the build loads it, with the build's
   entry rule (`callableEntry`: one file, not a folder or a package); `--tests` and
   `--lib` are refused with it, and `--target`, if given, is `dom`.
9. Events, timers and the instance's life (PR B2).
   1. `dom.read.watch()` installs one `MutationObserver` (child lists,
      character data, attributes, under the document) and the window's
      `focus` and `blur` (only where the event's target is the window),
      the document's `visibilitychange` and the window's `pagehide`;
      a second `watch` changes nothing. `n = dom.read.unwatch()` disconnects
      the observer and removes each listener and says how many are still
      installed (the removals that threw; 0 normally). Nothing listens
      while unwatched. Every method used is captured at load.
   2. `dom.read.after(ms, tag)` sets a timer and `dom.read.cancel(tag)`
      clears it. `ms` is typed `int in 1..300000` (a source that cannot
      prove it does not build; the runtime refuses more too, as a failure of
      the call). At most 64 timers are live, because a source that sets
      them without end keeps the page's loop and the instance's memory busy
      after the tool stopped asking; the 65th `after` fails its call. A tag set
      again replaces its timer.
   3. `dom.read.Event` (a built-in struct like `dom.Found`) reaches the
      source's `pub fn event(mut s: State, e: dom.read.Event) -> null`, which
      may list `clock`, `dom.read` and `dom.status`: `kind` ("mutation",
      "focused", "unfocused", "visible", "hidden", "pagehide", "timer",
      "ended"), `at_ms` (the floor of `performance.now()` when the runtime
      received it), `tag` (a timer's, else ""), `reason` (an ending's,
      "idle" or "failed", else ""), `left` (an ending's count, else 0) and
      `trusted` (the event's own `isTrusted` getter, read off each event
      through the captured `Object.getOwnPropertyDescriptor`; false when it
      has none: false for a page script's own synthetic focus, blur,
      visibilitychange or `pagehide`, and for an event whose `isTrusted` is a
      plain value or a prototype's getter; true for the browser's, and for a
      mutation batch, a timer and an ending, which the browser or the runtime
      makes). A
      mutation item holds no node or text. Two items may share an `at_ms`.
      Every int the runtime hands the source (`at_ms` and `left`, `dom.Found`'s
      `dropped`, `unwatch()`'s count) is a `bigint`, the representation the
      compiler reads for a built-in struct's int field and a capability's `int`
      result ("Integer representation" below): a `number` there would throw in
      the source's own arithmetic, and the instance would end `failed`.
   4. Delivery goes through the instance's latches (`callableTail`): an
      event that arrives while a call or a delivery is running waits in a
      queue of at most 64 (one more is an ending with reason "failed"; the
      choice is to end, since a queue that drops events would make a
      source's "no match" a guess), and is delivered, in order, when that
      returns. No event is delivered after an ending.
   5. An ending happens once: an `event` throw, an op's throw or `failed`
      answer, a full queue, or the backstop: 300,000 ms after the last call
      (the harm it prevents: a forgotten observer's page work and held match
      text). It marks the instance ended, drops the queue, runs the
      runtime's cleanup (`$domReadCleanup`: unwatch, clear every timer,
      close the part to `watch` and `after`, count what is left) and then
      calls `event` once with kind "ended", its reason and the count in
      `left`, after any running call has returned. If that call throws too,
      `read` and `dispose` answer `ended` from then on. A failure in `read`
      or `dispose` after an ending answers `failed` and is no new ending.
   6. The backstop is a captured `setTimeout`, set again at the end of each
      call; its test (tests/callable_target.rs) advances a fake page's
      timers, with no hook in the callable. The real-Chrome test
      (tests/callable_chrome.rs) uses `dom.read.after` for the
      observation's own short lifetime.

**The tests** (`tests/callable_target.rs`, fixtures in
`tests/callable_target/`): the files a build writes and their digests;
the frame's key recomputed from the file; the same bytes in two folders
and from lsc's command line; the file as one function expression under
node, in a `vm` world that has no `process`; good calls, a State that
carries across calls, the clock and a float receipt; each kind of bad
arguments (an extra, an absent or a mistyped field, a nested one, an
out-of-range value, text that is no JSON, a non-string `args`), none of
which runs the op; unknown ops and `event`; a failing op, `ended`, and
`read` and `dispose` after it; a failure in `read`; a second build in the
same world sharing nothing with the first, and the slot's three
attributes; each source rule above with its message; `--callable` with
another target and for a folder; and a type error's line number, which the
appended dispatcher does not move. PR B2's (item 9): under node, with a
small fake page (tests/callable_target/fakedom.js) and the events fixture,
the order of the events and the four listeners and one observer that
`watch` installs and `unwatch` removes; timers, `cancel` and replacement;
an event during a call waiting for it, and `busy` through a read that
re-enters; the full queue; an `event` throw; a throw from the ended item;
a failure after an ending; the cleanup count where removal fails; the idle
backstop with an injected clock; the 64-timer cap; and `dom.status`'s
reads. tests/callable_chrome.rs runs the observer fixture
(tests/callable_target/observer.dom.lsc) in a real isolated world through
CDP: start, markSend, a page that appends bubbles and replaces the DOM's
methods in the main world, read, dispose and its cleanup, the lifetime
timer, and the instance out of the page's reach. tests/callable_domread.rs
runs the runtime's events and timers in a page, and
compiler/lsc/domread.test.lsc lists `dom.read`'s whole surface.
10. The bound node.
   An op may declare one `node: dom.Node`, second after the State and before
   its args struct. The tool resolves the control's `backendNodeId` with
   `DOM.resolveNode`, given the callable's `executionContextId`, and passes
   the `objectId` as the third `Runtime.callFunctionOn` argument; Chrome
   fails a call whose object belongs to another world before the callable
   runs. The frame (`callableTail`) then checks it with its own captured
   getters: an Element (`nodeType` 1), `isConnected`, and `ownerDocument`
   the world's own `document`; any other value is `bad_node`, as is a node
   given to an op that declares none and none given to one that does. The
   order of the answers is `busy`, `unknown_op`, `ended`, `bad_node`,
   `bad_args`; `bad_node` runs no op and ends nothing. The source may use
   the node only as the first argument of `dom.read.text`, `attr`,
   `value`, `matches`, `closest`, `has`, `inView` or `visible` (`callableNodeUse`): not
   assigned, stored, compared, interpolated, captured, returned or passed to
   a helper, and no `State` field's type reaches a `dom.Node` or a
   `dom.Found` (`callableReachesNode`); `event` takes none. The node is a
   local of one call, and the file is `function (op, args, node)` whether or
   not any op declares one, so every callable's bytes and digest changed
   once with this feature. Tests: tests/callable_target.rs (the refusals, the
   fake page), tests/callable_chrome.rs (the world, a detached node, a text
   node, another document, a world that is gone).

### The membrane

**Scope.** M6 U2:
the code at the end of src/jsgen-runtime-dom.js that applies `lsc/ui`'s
patch lists to the page and gives back its events as data. It is the
only code that touches the page under the root, and the security
boundary of a view. `lsc/ui`'s keyed diff (lib/ui/diff.lsc, whose table
is the one definition of the patch list) gives a list of records;
`$domPatch` applies one list, and `$domTake` hands out what the user
did. U4's `page.render`, `page.listen` and `page.next` reach it from
LightScript ("The app loop", below). Nodes are small integer ids, and
the root is 0. No operation takes or gives a node, an event or any
other host object: `$domPatch` gives `null` or a `str` that names the
patch it refused and why, and `$domTake` a frozen record of strings,
numbers and booleans, or `null`. The membrane's header comment held
these rules too, until the membrane neared its gzip budget
(tests/dom_membrane.rs), which then counted comments though no page
ships them. Since Nov 9 the budget counts the membrane as a page ships
it, without comments, so a comment in
the membrane costs no budget.

**Takeaways.**

1. The module's script grants URLs as well as the root, each a
   space-separated list of `lsc/ui` `Grants` patterns: same-origin
   paths in `data-lsc-reads`, `data-lsc-images`, `data-lsc-links` and
   `data-lsc-saves` (the links a `download` link may name, each also a
   link path), and `data-lsc-form-posts` (the paths a form's `action`
   may name for a native post before the page mounts, which grant no
   fetch or post);
   in `data-lsc-outbound`, the hosts an `https:` link may name (and `*`:
   another host, only for a URL that a reply from a
   `data-lsc-outbound-from` path held whole); and in
   `data-lsc-outbound-from`, paths as reads take (`*` needs it, and it
   needs `*`). They are read once, at load. A path's `*` stands for 1 to
   128 of `A-Z a-z 0-9 _ -`. A
   pattern that is not canonical (as `/a/../b`) fails `main` as a missing
   root does. The root's id is the root name, so ids are written
   `lsc-<root>-<id>`: in `id`, in each attribute that names an id, in a
   `#id` link and in a control's `name`, so a radio joins no group of the
   page's. A server's paint (`ui.html`) writes a control's or a submit
   button's `name` bare, since that is the field name its native POST
   sends, and a form's own `name`, which posts nothing, rooted. While the
   island runs, the rooted names never reach a server: its submit never
   navigates (item 4), and the page that mounts replaces the paint,
   carrying typed text by id, never by name (item 2). After a failure
   stops the island, its nodes stay without their listeners, so a submit
   there posts the rooted names natively, with none of the server-only
   hidden fields, such as a forgery token. An id is a view's, or one lsc/ui
   scoped to a component instance, `<mount>-<id>`, which no view's id can be (`$mIdOk`). A root
   whose id is not 1 to 64 of `A-Z a-z 0-9 _` takes no patch list.
   `main` also fails when the root sits in a `p`, `a`, `button`, `label`,
   `summary`, `form`, heading or `table`, which would act on a click or a
   submit the root never sees, or has a display whose box `contain:
   paint` does not clip (it clips a block, flex, grid, list item, table
   or table cell, or an inline block, flex, grid or table; not inline,
   `contents`, `none` or an internal table box), or an element outside it already uses the prefix in an
   id, a name or a reference, so a submit, a label or a popover target
   never reaches the page's own nodes; a list is refused while the page
   has since moved or restyled the root so. This holds for every page,
   also one that only calls `dom.writeText`.
2. A patch list (lib/ui/diff.lsc's table) is checked whole before any of
   it applies, with the allowlists of lib/ui/check.lsc (which the diff
   applies first) ported to JS: tags, attributes per tag, ids, URLs held
   to the page's grants, style properties and values (each up to 1024
   bytes, as an SVG attribute's is), SVG sizes, SVG geometry (a path's `d` and a
   polygon's or polyline's `points`, up to 262144 bytes of path commands,
   digits, `. , + - e E`, space, tab and newline; the check is in the lazy jsgen-runtime-geometry.js, carried only by a page that names `ui.svgAttr`, so any other page holds a `d` or `points` to 1024 bytes), events
   and key bindings, against a plan of
   the tree the list builds, patch by patch (a removed node's subtree is
   gone and its ids are free again, a node
   never goes into itself, `before` is a child of the same parent). A
   refused list changes nothing (but that the first one stops the root's
   transitions) and its reason is returned; a DOM error while applying
   stops the list there. The first list replaces the
   server's first paint. A server-rendered text field that holds text the
   server did not write (typed before mount) keeps it: the new field with
   the same id gets it, with a waiting input record where it listens for
   input (where it listens for change only, its next change carries it;
   where it listens for neither, it shows until a `value` patch replaces
   it). A date, month, time, date-and-time or number field
   keeps a value typed before mount the same way, with a waiting input
   record where it listens for input and a change record where it
   listens for change only. A password field, a field whose
   autocomplete asks for a card, a password, a one-time code or a passkey
   or is outside the autofill grammar, a hidden, file or box field, and
   a range or color field, which shows a value nobody typed, never keep
   one, nor does a field whose type differs from the app's field of the
   same id (but a text field's for a text field) or whose value that field
   would clean to another. A field with no autocomplete is not a
   credential field to the membrane, whatever a password manager fills
   into it: draw a card, code or password field with its autocomplete. A field in a component instance's view (`lsc-<root>-<mount>-<id>`)
   keeps it only when the paint's print of its instances, in its
   `<!--lsc-parts <print>-->` comment, is the print `lsc/page`'s first
   list gives (a `parts` patch, its first, on the root with only a value;
   the membrane refuses one anywhere else, and in any later list, after
   `dom.reset()` too): where they differ, the server
   mounted other instances, and such a field keeps neither its text nor
   its focus, showing what the first list writes. The app's own fields keep both either way.
   The field the user was in keeps the focus, and a text field its
   selection, typed into or not.
   The root gets `contain: paint`, so nothing the view draws (a negative
   margin, a large size, a page class that positions, an inset the view
   sets on what that class positions) covers the page or
   takes a click outside the root; a dialog or popover, but a popover in
   the flow, is in the top layer, above it all. Before the paint goes, the root's display is
   set as it is then, its `filter` and reflection to none, anything else
   it paints (a shadow, an outline, a border image), which
   `contain: paint` leaves unclipped, clipped to its border box, and its
   transitions to none, inline and `!important`, so no page rule the
   view's nodes or the root's emptiness match (`:has()`, `:empty`) takes
   its box away or paints outside it. After mount the page cannot hide
   or re-lay-out the root itself with a class, `hidden` or a media
   query, nor give it a shadow, an outline or a `clip-path` of its own:
   it styles a child, or a wrapper. Rules on the elements around the
   root stay the page's: one that `:has()` keys on the view's nodes (as
   Tailwind's `has-*`) still moves the root with its wrapper, or, as the
   wrapper's `filter` or reflection, paints the view's shape or pixels
   outside the root, so a page that hosts a view keys no such rule on it.
   The pins have side effects: a view's `backdrop-filter` blurs only what
   the root paints (its `clip-path` makes the root a backdrop root); a
   focusable root loses the browser's focus ring (it is clipped to the
   root's border box); and a transition running on the root when the first
   patch list stops the root's transitions ends with `transitioncancel`,
   not `transitionend`.
3. No markup is parsed and no string reaches a sink: elements come from
   `createElement`, styles from the CSSOM (`style.setProperty`, never a
   `style` attribute, so the page needs no `'unsafe-inline'`), an image
   path through a same-origin `fetch`
   (`redirect: "error"`, an `image/*` answer) shown from a `blob:` URL, so
   a declared path that redirects shows nothing and its target is never
   requested, and a failure is a `broken` record, never a silent drop.
   The one exception is a path the server's first paint loaded, or still loads:
   `ui.html` writes a path `data-lsc-images` grants as the image's `src`,
   so the browser loaded it before the membrane ran (following any
   same-origin redirect, which the page's `img-src 'self'` keeps on the
   origin). The membrane notes each such path whose paint image loaded,
   or still loads, as the root mounts (`$mPainted`), and an image the
   view shows there takes the path as its `src`, which the browser
   serves from the paint's image, with no second load. A path the paint
   could not show (a CSP without `'self'`, a 404) goes through `fetch` as
   above, and so, once, does one whose native load fails after (an
   `error`), its `blob:` URL replacing the refused `src`. A path link, a `#id` link and an
   image path are resolved against the document's URL and written whole,
   so a `<base>`, there or added later, sends none elsewhere. An outbound
   link gets `rel="noopener noreferrer"` and
   `referrerpolicy="no-referrer"`. A link's `target` is `_blank` only
   (`ui.newTab()`), and a same-origin one with it gets `rel="noopener"`;
   a link's `download` has no value (`ui.download()`), and its `href`
   must be a path the script's `data-lsc-saves` names, else the link
   loses its `href` and a `broken` record, which names no path, says
   why. The membrane checks the pair each time `href`, `target` or
   `download` is written, since they come in either order.
4. Events are records of strings, numbers and booleans, frozen, from one
   fixed set of listeners on the root, one per type, set once at mount:
   click, input, change, submit,
   keydown, animationend and animationcancel, and close, toggle, focus,
   blur, focusout and composition in capture. The `focus` and `blur`
   (`ui.onFocus`, `ui.onBlur`) of a control or another element that takes
   focus do not bubble, so the root hears them in capture and an element is
   heard for its own only; a control's record carries its value as it
   stands, or the text a composition holds, and any other element's carries
   "" and false; a blur the app takes sets the text a control is taken to
   know, as a change does, while a focus changes nothing. A scroller's own
   `scroll` is heard
   by a listener on that element, set when its first scroll listen arrives,
   only with the scroll runtime (`$sRun`), and sent at most once a frame. A
   node gets its events only once a `listen` patch names them. A
   plain primary click on a link that listens for it, or inside an element that
   does, stays in the page; a modified one, or one nothing listens for,
   is the browser's, as is any click on or inside a save or new-tab
   link, which gives no record. While the page runs, a submit with an app `submit` listener
   never navigates; without one, a form with `method=post` whose resolved
   `action` (and submitter overrides, if any) stays on a same-origin path
   declared in `data-lsc-form-posts` with no `target` or `enctype` navigates
   as a native POST, and every other submit is cancelled. `data-lsc-form-posts`
   still grants no `fetch` or `net.post`. Non-radio control names stay
   unprefixed when mounted, while `form[name]` and `<input type="radio">`
   names stay rooted (`lsc-<root>-<name>`) in the DOM; on `formdata`, the
   membrane rewrites checked mounted radios back to their unprefixed names so
   native POSTs and `FormData` send literal field names identical to SSR. A key binding matches the key, or
   for a letter or digit the physical key, when the key goes down, so its
   default is prevented at once, and skips IME composition and
   repeats. Before any binding is read, the app takes the records that
   wait, in the key's dispatch (`$pageCatchUp`, a document listener in
   capture): the page's listener and loop run their steps alone, ahead
   of every other task, until both wait again (the listener for a
   record, the loop for its inbox or what it asked for) or 50 ms have
   passed. So a key sees the bindings its earlier events' state gives:
   ArrowDown then Enter in one task picks the option ArrowDown made
   active, and Enter with none stays the browser's. Other tasks, such as
   background work the app started, take no step in a key's dispatch. A record from a node a later list removed is dropped, so an
   id reused for a new row never gets the old row's click.
   The email control builder is ui.emailInput(label: ...). Its
   input_mode: label takes InputMode (.none, .text, .decimal, .numeric,
   .tel, .search, .email or .url); the same optional hint is available on
   input, searchInput, urlInput, telInput and textarea. ui.inputMode(mode) makes the equivalent
   attribute. The type selects the native email control, autocomplete
   describes its data, and inputmode only hints at a keyboard. Existing
   input builders keep type=text. Native browser email constraint
   validation applies; applications still validate accepted data.
   See [HTML input modalities](https://html.spec.whatwg.org/multipage/interaction.html#attr-inputmode)
   and [email controls](https://html.spec.whatwg.org/multipage/input.html#e-mail-state-(type=email)).
5. A controlled `value` equal to what the app last knew (the text last
   written, or carried by an input record the app took) writes nothing.
   One that differs writes the app's text and replays the input and
   change records still waiting to be taken (and, for a
   field whose app listens for `change` only, the typing its next change
   will carry) mapped onto it, and rewrites those records, so a refused
   edit snaps back and
   text typed meanwhile (after Enter, in another script, over a
   selection) is kept. During an IME composition that text is held, not
   written: the composition's own edits are made to it, and to the
   records they queue, and it is written when the composition ends.
   Email inputs use the same text-edit and first-paint preservation path.
   Their model baseline uses the browser's single-email value sanitization
   (remove CR/LF, trim ASCII whitespace), so queued edits rebase against the
   value actually displayed.
   Browsers do not expose selection ranges on email controls, so a model
   write keeps the browser's own caret behavior instead of promising a
   restored selection. The membrane catches the unsupported selection call.
6. `showModal`, `close`, `showPopover` and `hidePopover` say what the view
   wants, and act only where the layer is not so already. Focus moves in on open, to the first control that takes it, and
   back to where it was on close, also when the browser opened the layer
   (a `popovertarget` button). A non-modal popover closes when focus
   leaves it. A layer the browser closed itself (Escape, light dismiss)
   is a record, so the next view either agrees or opens it again; it is
   given at once
   when an op comes before the browser's own event (a dialog's `close`
   waits for the next frame).
   Without the Popover API a closed popover is kept `hidden`, and opens
   in place, with no light dismiss. A popover in the flow
   (`ui.popover(flow: true)`) is
   shown that way with the Popover API too, never in the top layer, and
   the membrane places it `absolute` by its anchor, measured where it
   sits; a press outside it and its anchor closes it, as Escape and focus
   leaving it do. A manual popover (`ui.popover(manual: true)`) is
   shown in the top layer as the Popover API's manual popover, so its
   `position: fixed` escapes the root's `contain: paint`. The view opens
   and closes it, and it closes, with a record, when a layer or
   `details` element that holds it closes; no Escape, press outside it
   or focus leaving it closes it by itself. Focus stays where it is as
   it opens, and goes back to where it was when it opened only if it
   closes (`ui.open(false)`) with focus inside it; when the view instead
   clears `ui.popover(manual: true)` (and `ui.open`) from an open
   non-hidden kept element to drop it into normal inline flow, the
   membrane removes `popover` directly without calling `hidePopover()`
   or restoring focus to the opener, preserving DOM identity and focus
   on any active control inside it (dropping `popover` while
   simultaneously setting `hidden` still gives focus back to the
   opener).

**The tests** (`tests/dom_membrane.rs`): lib/ui/tests/membrane's patch
lists, made natively by `lsc/ui`, applied in headless Chrome under a downstream app's
CSP from a loopback HTTP server, with tests/dom_membrane/driver.js playing
the app and the user, on a page with the Popover API, one without it, one
whose grant is not canonical, one whose root sits in a form, one whose
radio's name uses the root's prefix, one whose user is in the server's
draft without typing, one whose root is a block only while a transition
runs, and a canary. Each U2 refusal, the
controlled-value races, layers and focus, the root's box against page
rules the view triggers, and no request beyond the pages' own; and a
grep of the membrane's source for HTML and code sinks.

### The app loop

**Scope.** M6 U4's first PR:
`lsc/page`, the loop that runs a view on a page; a page's `net`,
`dom.links` and `storage`; `main`'s grants from the page's script; and
U2's follow-ups. Islands, `mount` and `unmount` from a `dom`
library, are the second PR. Several page entries can share one
server page, each from its own script with its own root, apart from
the others' (compiler/lsc/carried/jsgen-runtime-dom.js, header item
5). A page also ends an island with an `lsc-unmount` event on its
script (header item 6). An event dispatched before the module has
loaded reaches no listener, so a page that may end an island before it
loads also sets `data-lsc-unmount` on its script: an island whose script
carries it when `main` would start never starts, and its root keeps the
server's paint, marked `unmounted` (its script is marked when `main`
holds no `dom` or names no root that shows text, or one that is, holds or sits inside another island's root, whose mark stays). `mount` and `unmount` from a `dom`
library are still to come.

**Takeaways.**

1. `lsc/page` (lib/page, `targets: [dom]`) holds `dom`; `lsc/ui` stays
   pure and builds for every target, with what the loop carries
   (lib/ui/app.lsc: `ui.Item`, `ui.got`, `ui.Broken`), so an app's
   `update` and its effects stay testable natively. The app's `main`
   writes the loop (lib/page/page.lsc's head has the whole shape):
   `page.screen(capacity)` makes the inbox, `task page.listen(s)` feeds
   it, and each turn `page.render(s, shown, view(m))` applies one patch
   list and `e <= page.next(s, mut shown)` gives the next `ui.Event`, a
   component's `ui.Request` or `ui.Stop`, a `ui.Broken`, or null when
   the loop is over. An effect sends its outcome into `s.inbox` with
   `ui.got(msg)`, and `task page.run[net.page(), clock](s, request,
   stop)` a component's reply with `ui.replied(reply)`.
2. The listener sends one token per record the membrane queued, by its
   place, so records and outcomes reach `update` in the order they came,
   and `page.next` takes a record only when the loop has it: every later
   one still waits, where U2's replay rebases it, so "hi", Enter, "x"
   with a send that clears the draft ends with "x" in the field and the
   model. A text field's record takes its message from the tree shown
   now; any other from the tree shown when the user acted, which `Shown`
   keeps while a waiting record names it, so a fast second click on an
   unkeyed row names the row the user clicked.
3. A list the membrane refuses changes nothing, and `shown.error` says
   why; one a DOM error stops in the middle is mounted again from
   nothing in the same `render`, keeping what was typed. `page.focus(s,
   id)` focuses after the next list, and only when focus is on the body,
   nowhere, or in the root.
4. `page.next` runs to its end in a task asked to stop
   (`runs_to_its_end`, src/modules.rs), and gives back through the
   screen's `back` an item it was handed as the stop came, so no click
   is lost. A failed root ends the loop: an escaped error, a stale
   `Shown`, two loops on one page, or 16,384 waiting records. The root
   keeps its last DOM, takes no more lists, and says `failed`; `next`
   gives null and an effect's send `ChannelClosed`. Past 1,024 waiting
   records the membrane drops all but text edits, with a console line.
5. `main`'s list is checked against the page's script before `main`
   runs, as the root is: `net` needs `data-lsc-reads`,
   `data-lsc-posts`, `data-lsc-patches` or `data-lsc-deletes`;
   `storage` needs `data-lsc-storage`; without them
   `main` does not start, the root says `failed`, and one console line
   names the attribute. `log`, `clock`, `random` and `task` need
   nothing.
6. A page's `net` is `net.get(path)` and `net.post(path, body)`, waits,
   on canonical same-origin paths its script declares (reads and posts
   apart): `mode` and `credentials` `same-origin`, `redirect: "manual"`
   (a redirect is a `SandboxError`, never followed), `no-store`, a
   same-origin referrer, a post as `application/json`; the body as
   strict UTF-8, at most 16 MiB. A status is the `IoError` member that
   says what to do (`PermissionError`, `NotFoundError`, `TooLargeError`,
   `OtherIoError`); a stop aborts the request. `net.page()` narrows to
   it and, while a page's `net` reaches nothing else, narrows nothing.
   `net.connect`, `net.unix` and `listen` are compile errors on `dom`,
   and `net.get` and `net.post` on every other target.
   `r <= page.send(page.Request(...))` is the long form, for a request whose status, form
   body or headers matter. `page.Request` has `method` (`"GET"`, on a
   path in `data-lsc-reads`, `"POST"`, in `data-lsc-posts`, and, since a later addition, `"PATCH"`, in `data-lsc-patches`, and `"DELETE"`, in
   `data-lsc-deletes`; a path one attribute declares is never sent by
   the page with another's method (a server that honours a JSON body's
   `_method`, as Laravel does, can still take a `POST` as a `DELETE`), and any other name, `"patch"` included, is a
   `SandboxError`), `path`, `body` (`page.Json(text:)`, sent as
   `application/json`, `page.Form(fields:)`, sent as exactly
   `application/x-www-form-urlencoded` in the fields' order, each line
   break in a name or value as CRLF, as a browser's form submission
   writes it, or null) and `headers`, each a
   `page.Field(name:, value:)` whose name the
   script's `data-lsc-headers` lists. Every HTTP answer is a
   `page.Reply` with its `status`, its `body` (16 MiB of strict UTF-8,
   whatever the status) and each reply header that
   `data-lsc-reply-headers` lists and the answer carries; `r.ok()` is a
   2xx and `r.header(name)` reads one without case. So check the status:
   a 500's body is a `Reply` too. An `IoError` is what is not an
   answer: no answer, a redirect, a body over 16 MiB or not UTF-8, a
   declared reply header whose value is not printable ASCII, and,
   with no request made, a method, path or header the page does not
   declare or a form field named `_method` (`SandboxError`), a body on
   a `GET` or `DELETE`, a header named twice, or a value that is not
   printable ASCII, space and tab, at most 4,096, or that starts or ends
   with a space or tab, which fetch would strip (`InvalidError`). A
   reply header the answer gives twice arrives as one value joined with
   `, `. A script that lists a header no page may set (one
   the browser sets itself, `Content-Type`, a method, path or proxy
   override such as `X-HTTP-Method-Override` or `X-Forwarded-Host`) or
   read (`Set-Cookie`) does not start `main`, with one console line. A
   deadline is the app's `within`, whose stop aborts the request.
   `net.request`, under it, is lsc/page's alone.
   `r <= page.sendBytes(page.Request(...))` is the same request for a
   body that is not text, such as a map's protobuf tiles: it goes
   through the same membrane code (`$pageRequest` with its `raw` flag),
   under every grant, check and bound above, and every HTTP answer is a
   `page.BytesReply`, whose `body` is the reply's `Bytes` as they came,
   at most 16 MiB, never decoded, with `status`, `headers`, `ok()` and
   `header(name)` as on `page.Reply`. Its `IoError`s are `page.send`'s,
   but for the UTF-8 check of the body, which it has none of.
   `net.requestBytes`, under it, is lsc/page's alone.
   The attributes bound what a page may send, not why. A `PATCH` or
   `DELETE` whose path the page builds from the URL
   (`dom.links.path()`, `dom.links.query(...)`) lets another site that
   links the user there pick which declared item changes, and the
   request is same-origin, with the user's cookies, `Origin` and
   `Sec-Fetch-Site: same-origin`, so the server's own checks pass it.
   So send a `PATCH` or `DELETE` on the user's own action, or with a
   token the server checks, never from URL input alone, and declare the
   narrowest `data-lsc-patches` and `data-lsc-deletes` patterns the app
   needs.
   `s <= page.stream(page.Request(...))` sends a request under the
   same rules and gives a `page.OpenReply` (`status`, declared `headers`,
   `content_type`) once the head arrives, its body unread.
   `page.events(s)` gives `page.Events | IoError`, an `InvalidDataError`
   for a reply that is not a 2xx `text/event-stream`; `e <= now
   events.next()` reads the body in pieces of at most 64 KiB only as
   asked, decodes it as strict UTF-8 across pieces and parses it with
   `lsc/sse` (WHATWG rules; a line, an event's data and one piece's
   events at most 1 MiB each), giving an `sse.Event`, `End`, or an
   `IoError` that ends the body. `events.resume()` is the
   `Last-Event-ID` field to open again with, or null for an id no
   header can carry. `page.text(s)` reads a body that is not events
   whole (16 MiB, strict UTF-8), and `page.close(s)` cancels one and
   says whether it was open. A body has one reader, and only code that
   was handed its reply reaches it: the membrane names it with 128
   random bits and reads only for the reader that `page.events` or
   `page.text` let in. It ends with the
   task that opened it, when a task reading it is stopped, when the
   root fails, and on `page.close`; a read after any of those is an
   `IoError`, never `End`, and so is every read after an `IoError`.
   A body the server ends by closing the connection, with no
   `Content-Length` and no chunked encoding, cannot tell a cut from its
   end, so there a cut still reads as `End`. "Never `End`" relies on
   the reply's framing (a `Content-Length`, chunked encoding, HTTP/2 or
   HTTP/3); an app whose server never ends its stream treats `End` as a
   cut and opens it again. A `within` around `next` stops
   that read at its deadline and so ends the body, as any stopped read
   does: a heartbeat timeout ends the stream, and the app opens it
   again.
   A page holds at most 16 bodies open: a 17th
   `page.stream` is a `SandboxError` and makes no request. `net.open`,
   `net.chunk`, `net.take` and `net.close`, under them, are lsc/page's
   alone.
7. `dom.links.push(path)` and `replace(path)` move the URL through
   `history`, to a path `data-lsc-links` declares, and rewrite each
   `#id` link against the new URL; `dom.links.path()` and `query(name)`
   read it, and `p <= dom.links.next()` gives the declared path Back or
   Forward moved to (16 wait at most), for the app's own subscription
   task to send in with `ui.got`. Back to any other path is the page's.
   `dom.links.load` and `dom.links.leave` leave the
   page with a full load ("Full loads", below).
8. `storage` is a capability only a page has: keys under
   `lsc:<prefix>:`, where `data-lsc-storage` names the prefix, kept in
   the origin's IndexedDB database `lsc-storage`. `storage.get`, `set`
   and `remove` wait and give an `IoError`, never a silent drop, for a
   key that is not 1 to 128 of
   `A-Z a-z 0-9 _ . : -`, a value over 4,194,304 UTF-16 units, a
   4,097th key, more than 67,108,864 units under the prefix, a browser
   without IndexedDB, or one that refuses. The caps keep one program
   from filling the origin's quota, which the browser would answer by
   evicting all of the origin's stored data. Keys a page kept in
   `localStorage` before are moved on its first call in each page load:
   each key whose value changed since it was last moved is copied, a
   key it moved before that `localStorage` no longer holds is removed
   from `storage` too, and nothing is removed from `localStorage` in
   this release except by a sign-out's clear; after a sign-out (below)
   the move stops for good. The page opens the database as `main`
   starts and holds it until its island ends; another page that deletes or upgrades it makes
   this one let go and fail its root. `storage.under(name)`
   narrows to the keys under `name:`.
9. The membrane's own calls (`dom.patch`, `dom.wait`, `dom.take`,
   `dom.known`, `dom.oldest`, `dom.lists`, `dom.reset`, `dom.grants`,
   `dom.failed`, `dom.fail`, `dom.focus`, `dom.stopping`) are lsc/page's
   alone: from any other module each is a compile error. On `dom`, only
   the lsc/page lsc carries is `lsc/page`: a root's own `lsc/page/`, or
   the `page/` of `--dep lsc=<dir>`, is refused as the build loads.
10. U2's follow-ups: a record wakes the listener only through the run
    queue, and `$domPatch` refuses a list while one applies and after
    `main` failed; unmounting forgets nodes never inserted; a radio's
    `checked` patch compares with the radio's own state unless a record
    from its group still waits, so a refused pick checks the old radio
    again; a checkbox's `indeterminate` patch (`ui.indeterminate`, a
    property with no attribute, which a click clears) compares with the
    element's own value unless a record from that box still waits, so a
    model that keeps the dash after a click sets it again; a popover's
    first focus, like `page.focus`, never moves focus
    from outside the root, and since `showModal` moves it itself, a
    dialog the view opens then stays shut and is a close record, as when
    the browser closes it; a failed root aborts the page's requests in
    flight, and its `net`, `dom.links.push` and `replace`, and `storage`
    then refuse; and Back or Forward rewrites the `#id` links as a push
    does.
11. Typed text. A field's value reaches the app's loop through
    `page.next`, and the loop holds `net` and may hold `storage` and
    `log`, so the boundary is the page's grants, not which code sees the
    text: it can go only to the page's declared read, post, image and
    link paths, its storage prefix, its console, and, on a click, an
    outbound link to a host the page names. That was ruled enough for an
    app written by the page's own team (item 7.5), with `*` refused
    until link scanning landed. Since then (item 7.6), `*` admits
    another host only for a URL that a reply from one of the
    page's `data-lsc-outbound-from` paths held whole; else the link has
    no `href`, and a `broken` record names the host. An `autocomplete`
    token that asks for a card, a password, a one-time code or a
    passkey is refused in a mounted page, with a password field; a
    server's page (`ui.html`) draws them, and its form posts such a
    field natively, never through the app's loop. A mounted page takes
    month fields and the `min`, `max`, `pattern` and `enterkeyhint`
    attributes, which hold no credential. The title and desktop
    notifications are not among the places typed text can go: a ruling
    of Nov 7 holds that typed text must not reach them, and the same
    rule holds `dom.title.set` and `dom.notify.show` to text from the
    page's own server or its HTML, as it holds links ("The page's
    title, status and notifications", below).

**The tests** (`tests/dom_app.rs`): tests/dom_app/main.dom.lsc and
composer.dom.lsc in headless Chrome under a downstream app's CSP, with
tests/dom_app/driver.js playing the user: a counter, one patch list a
click, kept in `storage`; a read whose stale reply is dropped,
`dom.links.push`, and Back; an escaped error; a page that grants `net`
nothing; the composer's "hi", Enter, "x" with a post; two fast clicks on
an unkeyed row; and a refused radio pick. src/check/targets.rs and
tests/errors hold the refusals.

### The page's title, status and notifications

**Scope.** The page operations a downstream app's `/live` has from browser host v2 today, as parts
of `dom` beside `dom.links`. `lsc/page` needs no new function: an app's
loop calls them, and its subscription tasks wait on them.

**Takeaways.**

1. `dom.title.get()` reads the title and `r = dom.title.set(text)` sets
   it, clipped at 1,024 UTF-16 units with an ellipsis, as v2 clips it.
   Setting needs the script's `data-lsc-title`, empty or templates.
2. `dom.status.visible()` and `dom.status.online()` read whether the
   page is shown and whether the browser says it is online, and
   `dom.status.focused()` whether its document has the focus
   (`document.hasFocus()`; Nov 26 2026, for a browser-automation tool's owned-browser
   observer). `c <= dom.status.next()` gives each change (`"visible"`,
   `"hidden"`, `"online"`, `"offline"`, and `"focused"` and
   `"unfocused"` for the window's own focus and blur, never an
   element's), 16 waiting at most, for the app's subscription task.
   They need no grant: they reach nothing outside the page. A page
   cannot tell that a DevTools client turned on focus emulation, under
   which `hasFocus()` says true; the client that turned it on knows,
   and says so itself.
3. `dom.notify` needs the script's `data-lsc-notify`, empty or templates.
   `permission()` reads the browser's answer. `p <= dom.notify.ask()`
   prompts only within 5 s of a click the loop took, once a click, as a
   browser's transient activation goes; any other ask is a
   `SandboxError` and asks nothing. `r = dom.notify.show(title, body,
   tag)` shows text only, with no icon, image or badge, which the
   browser would fetch, at most 10 in 60 s (the 11th is a
   `TooLargeError`), and only with the user's leave (else a
   `PermissionError`). `t <= dom.notify.next()` gives the tag of each
   notification the user clicked, after the page is focused and the
   notification closed; the app opens a path with `dom.links.push`,
   which takes declared paths only. A failed root closes what it showed.
4. A `main` that names `dom.title` or `dom.notify` does not start on a
   page whose script lacks the attribute, and the console names it; a
   `main` that holds `dom` whole starts, and each `set`, `ask` and `show`
   is then a `SandboxError`.
5. What leaves the page, for the security review: the title (browser
   history, which a browser may sync, and the OS's window list) and a
   notification's title and body (the OS's notification centre, which
   may show them on a locked screen or mirror them to another device).
   On v2 only the server's text reaches them, since no field's value
   reaches v2's module. A ruling of Nov 7 holds that typed text must
   not reach them either, so `set` and `show` take only `""`, a JSON
   string that a `net.get` reply (up to 1 MiB) from one of the
   script's `data-lsc-text-from` paths held whole (the newest 2,048,
   each up to 4,096 UTF-16 units), or a template that `data-lsc-title`
   or `data-lsc-notify` holds (between `|`, where `#` stands for 1 to
   9 digits, as `(#) App`); any other is a `SandboxError` that names
   the rule and not the text, as links are held to replies. Neither
   fetches a URL. Since Nov 9 2026, a successful `net.post` reply from
   one of the script's `data-lsc-text-from-posts` paths holds text
   too, in the same ring: each such path is one `data-lsc-posts`
   names, as written there, or the page does not start, and its server
   builds those replies from what it holds, never from the request's
   text (another downstream app's claim link).

**The tests** (`tests/dom_app.rs`, the `status` and `statusnogrant`
pages): tests/dom_app/status.dom.lsc in headless Chrome, with
tests/dom_app/driver.js standing in for the browser's `Notification`,
`visibilityState`, `onLine` and `hasFocus`: no prompt before a click,
one ask a click, a show refused before the user's leave, text only, the
11th in a minute refused, a click that closes the notification and
brings its tag to the app, a title set and clipped, visibility, online
and focus changes (an element's bubbled focus is none), and
a `main` naming `dom.notify` on a page without `data-lsc-notify`.
tests/errors holds a call without its part and a wait without `<=`.

### Browser WebRTC, microphone and remote audio (`dom.rtc`)

**Scope.** A minimal, fail-closed, single-session-per-island WebRTC capability
for `--target dom` pages (microphone capture, non-trickle SDP offer/answer
exchange, an optional data channel, and detached `<audio>` remote playback).

**Takeaways.**

1. Grant & peer pinning: `<script type="module" ... data-lsc-posts="<paths>" data-lsc-rtc="<post paths>">`.
   `data-lsc-rtc` names one or more same-origin paths, each listed in
   `data-lsc-posts` as written there; an empty value or any path not in
   `data-lsc-posts` refuses startup. A `main` that names `dom.rtc` does not
   start without `data-lsc-rtc`; a `main` that holds `dom` whole starts, and
   each `openMic`, `setMicMuted`, `createOffer`, `setAnswer`, `send`,
   `setVolume` and `setAudioMuted` is then a `SandboxError`; `state()` is
   `"closed"`, `next()` is `null`, and `stopMic()` and `close()` do nothing.
2. What leaves the page, for the security review: live microphone audio and
   UTF-8 text sent through `dom.rtc.send(text)` leave the page over WebRTC
   (SRTP/SCTP) to the peer named in the answer SDP. To keep WebRTC within the
   page's same-origin `net` boundary, `dom.rtc.setAnswer(sdp)` accepts only an
   answer SDP string returned whole by a successful `net.post` reply from one
   of the script's `data-lsc-rtc` paths (either the raw reply body, such as
   `application/sdp`, or a string value inside a JSON reply, ring of the 64
   most recent strings up to 256 KiB each); any other answer (including typed
   or forged SDP, or a reply from an unpinned `data-lsc-posts` path) is refused
   with a `SandboxError`.
3. Lazy runtime on non-RTC pages: the implementation sits in the lazy carried
   runtime `compiler/lsc/carried/jsgen-runtime-rtc.js` (registered in
   `jsLazyPageRuntimes()`, part `"rtc"`). Pages that do not call `dom.rtc.*`
   ship none of `jsgen-runtime-rtc.js`; only the grant check, the shared ring /
   feed helpers, and the `net.post` reply hook ride in `jsgen-runtime-dom.js`,
   outside the membrane, keeping view-size and membrane budgets green.
4. Membrane isolation: all browser built-ins (`navigator.mediaDevices.getUserMedia`,
   `MediaStream`, `MediaStreamTrack`, `RTCPeerConnection`, `RTCDataChannel`,
   `HTMLMediaElement` getters/setters/methods) are captured at load and invoked
   through `$apply`. No raw JS object crosses into LightScript.
5. Microphone: `r <= dom.rtc.openMic()` is gesture-gated via `$pageClickAt`
   (within 5 s of a click the loop took, once a click), `dom.rtc.setMicMuted(muted)`
   toggles `track.enabled`, and `dom.rtc.stopMic()` stops and releases tracks.
6. Non-trickle SDP & ICE gathering: `sdp <= dom.rtc.createOffer(dc_label)`
   attaches any open mic track (or calls `addTransceiver("audio", { direction: "recvonly" })`
   so the offer always carries an `m=audio` line), creates a data channel when
   `dc_label != ""`, runs `createOffer` + `setLocalDescription`, waits for
   `iceGatheringState === "complete"` (or null `icecandidate`) with a bounded
   2,000 ms fallback timeout (cleared on completion, `close()`, or teardown),
   and returns `pc.localDescription.sdp`. `r <= dom.rtc.setAnswer(sdp)` applies
   `{ type: "answer", sdp }` only when `sdp` came whole from a `data-lsc-rtc`
   `net.post` reply.
7. Remote audio, bounded event queue & lifecycle: incoming `ontrack` binds the
   remote stream to a detached `<audio>` element (`autoplay = true`,
   `playsInline = true`, CSP/Trusted-Types safe) via captured `srcObject` +
   `play()` (ignoring benign `AbortError`). `dom.rtc.setVolume(pct)` (0..100)
   and `dom.rtc.setAudioMuted(muted)` control playback. `ev <= dom.rtc.next()`
   reads from a shared `$PageFeed` bounded at 256 events and delivers `"state:<s>"`,
   `"remote:ready"`, `"dc:open"`, `"dc:msg:<text>"`, `"dc:binary:<byte_len>"`
   (for non-string binary data-channel messages; never dropped silently),
   `"dc:dropped:<n>"` (overflow past 256 is reported as `"dc:dropped:<n>"` before
   queued events; `close()` and a new `createOffer()` discard events not yet taken),
   `"dc:close"`, and `null` on close. `dom.rtc.close()` and `$islandOnEnd`
   tear down PC/DC, mic tracks, remote `<audio>` `srcObject`, any pending ICE
   timer, and the queue.

**The tests** (`tests/dom_app.rs`, pages `rtc`, `rtcnogrant`, `rtcbadgrant`,
`rtcunposted`, `rtcdomwhole`, and real-Chrome `rtcreal`, plus
`tests/errors/dom-rtc-needs-part.dom.lsc` and `tests/errors/dom-rtc-waits.dom.lsc`):
1. `rtcreal` (`a_dom_rtc_page_connects_a_real_peer_connection_in_chrome`): real
   headless Chrome with `--use-fake-device-for-media-stream`,
   `--use-fake-ui-for-media-stream` and ZERO JS stand-ins, exercising Chrome's
   native `RTCPeerConnection` offerer/answerer over a pinned `data-lsc-rtc`
   loopback `net.post` exchange: `recvonly` offer with gathered host ICE
   candidates, `openMic()`, forged `setAnswer` refusal, pinned `setAnswer`,
   `remote:ready` via real `ontrack`, `dc:open` + `"connected"`, data-channel
   text round trip and binary notice (`"dc:binary:4"`), volume/mute controls,
   and `close()` teardown.
2. `rtc`, `rtcnogrant`, `rtcbadgrant`, `rtcunposted`, and `rtcdomwhole`:
   headless Chrome against stand-ins covering missing/empty/unposted
   `data-lsc-rtc`, `main[dom]` whole without grant, `getUserMedia` error-kind
   mappings, pre-session / pre-open / forged / unpinned-post refusals, raw and
   JSON pinned SDP replies, 260-message burst overflow (`"dc:dropped:4"`),
   binary message notices, ICE timeout fallback, and `lsc-unmount` teardown.

### Offline: a page module is its scope's service worker

An app that loaded once opens again with
no network:

```html
<script type="module" src="/static/thread.dom.mjs" data-lsc-root="app"
  data-lsc-offline="/" data-lsc-offline-worker="/static/thread.dom.mjs"
  data-lsc-offline-shell="/static/thread.dom.mjs /static/compose.dom.mjs /static/app.css"
  data-lsc-offline-pages="/threads /threads/* /compose"></script>
```

1. **The grant.** `data-lsc-offline` names the scope, a same-origin
   path that ends in `/`. `data-lsc-offline-worker` names the page
   module that serves as the scope's worker (by default the page's own
   module); every page module carries the worker's code.
   `data-lsc-offline-shell` lists the exact paths the worker saves at
   install, all or nothing: every page module of the app, its styles,
   fonts and icons (the worker adds its own script).
   `data-lsc-offline-pages` lists the page paths, with `*` patterns,
   whose server paint the worker keeps (by default the page's own path).
2. **One grant for every page.** Write the four attributes in the app's
   one layout, the same on every page under the scope: a scope holds one
   worker, so a page that declares differently replaces it, and the
   console says "pages under one scope must declare the same offline
   grant". Two modules on one page with the same grant register once:
   the first registers, and the second leaves it to the first, so a CSP
   that names `lsc-offline` once still serves both. A second module
   with another grant registers none, and the console says "a page's
   modules must declare the same offline grant".
3. **What the worker answers.** A GET to its own origin for a shell
   path, or a navigation to a declared page path, as below; any other
   navigation in its scope gets the browser's navigation preload of it,
   untouched and unsaved, so it reaches the server once, its request
   started while the worker starts. A preload that fails (a reset
   connection, the network gone) is not fetched again, since the server
   may have taken it: a declared page then opens from its copy, and any
   other navigation fails as it would with no worker. Every other request (a `net` call,
   a post, another origin) goes to the network as if there were no
   worker. Each answer is network first: a 200 that is no redirect, without `Cache-Control: no-store` and at most 4 MiB,
   refreshes the saved copy; when the network fails, answers 502, 503 or
   504, or takes more than 4 s for a page (2 s for a shell file), the
   saved copy answers. At most 32 pages are kept, oldest out. The
   worker reads a copy only up to 4 MiB: a body with no Content-Length
   that passes it is dropped there, with one line. A
   declared page that comes back `no-store` is never saved: the worker
   logs one line.
4. **The server's part.** Send `Service-Worker-Allowed: <scope>` with
   the worker's module when the scope is wider than its folder (the
   browser's rule; the console names the header when it refuses). Leave
   `no-store` off the pages meant to open offline. A page's CSP allows
   the worker (`worker-src 'self'`, or a `script-src` that does) and,
   under `require-trusted-types-for 'script'`, names the runtime's one
   policy: `trusted-types lsc-offline` in place of `'none'`. That
   policy passes only the worker URL the runtime computed from the
   page's own grant.
5. **Sign-out.** A sign-out by a plain form or link sends
   `Clear-Site-Data: "storage"` on its reply: the browser then deletes
   the origin's workers, caches and stored values, in every tab. A
   sign-out by a `net` call may send `LSC-Signed-Out: 1` on its reply
   instead: before the program sees the reply, the runtime deletes the
   saved pages and the page's `storage` (the `lsc-storage` database,
   and every `lsc:` key of `localStorage`), every later `storage` call on that page gives an
   `IoError` until it loads again, and every other page of the origin
   (told on the `BroadcastChannel` `lsc-signed-out`) clears too and
   fails its root. Send the marker for an explicit sign-out only, never
   for an expired session, so a person's own queued sends survive a
   re-sign-in.
6. **Turning it off.** `data-lsc-offline="off"` in the layout removes
   the worker whose scope covers the page, with its caches, on the next
   online load of any page under the scope, and logs one line. A page
   with no grant leaves every worker alone. `Clear-Site-Data:
   "storage"` removes it too.
7. **Another worker.** A page does not replace a worker that is not a
   LightScript one (its script URL lacks the `lsc-offline=` parameter),
   such as project N's sw.mjs: it logs one line and runs online.

tests/dom_offline.rs runs two page modules under one worker, offline,
through a sign-out sent as a post with a second page open, and through
a page with no grant and one with `data-lsc-offline="off"`.

### Attributes of `<html>` and keys outside the page's storage

**Scope.** The reach outside the page's own space that one downstream
app's `/you` and another's `/live` need, each named in the page's grant.
The first app's theme and text
size are attributes of `<html>`, which its CSS reads, kept in
`localStorage` under keys its React routes read; the second app's outbox is host
v2's, in `sessionStorage`.

**Takeaways.**

1. `r = dom.html.set(name, value)` and `r = dom.html.remove(name)` set
   and remove an attribute of `<html>`. The script's `data-lsc-html`
   names each attribute and its values, as
   `data-lsc-html="data-theme=light,dark data-text-size=sm,md,lg,xl,xxl"`:
   a name is `data-` and 1 to 58 of `a-z 0-9 -`, not `data-lsc-`, and a
   value 1 to 32 of `A-Z a-z 0-9 _ . -`, at most 8 names and 16 values
   each. Any other name or value is a `SandboxError`, so only the
   grant's own values reach `<html>`.
2. `text <= storage.local.get(key)`, `r <= storage.local.set(key,
   value)` and `r <= storage.local.remove(key)`, and the same on
   `storage.session`, reach a key of `localStorage` or `sessionStorage`
   by its own name, outside `lsc:<prefix>:`. The script's
   `data-lsc-storage-keys` names each, as `local:rg.theme` or
   `session:lsc-outbox`, or a prefix, as `local:rg.you.*` (2 or more
   characters ending in `.`, `:`, `-` or `_`, covering only longer
   keys); at most 32, none under `lsc:`, every page's own storage, no
   prefix under `lsc-`, host v2's, and none under another granted
   prefix.
   A value is at most 1,048,576 UTF-16 units, and a prefix holds at most
   256 keys and 1,048,576 units. A key the grant does not name is a
   `SandboxError`, and a `storage.under` narrowing reaches none, nor
   does a `main`'s `storage.local` reach `sessionStorage`.
3. A `main` that names `dom.html`, `storage.local` or `storage.session`
   does not start on a page whose script lacks the attribute, nor on one
   whose grant breaks a rule, and the console says which; a `main` that
   holds `dom` or `storage` whole starts, and each call is then a
   `SandboxError`.
4. What leaves the page, for the security review: the grant's own
   values of two attributes, which the page's CSS reads, and the values
   of the named keys, which every script of the origin reads and which
   `localStorage` keeps past the session. A key can hold typed text, as
   the page's `storage` prefix can (item 11), and only the keys the
   grant names; the origin's other code acts on them (the first app applies
   `rg.theme` to `<html>`; host v2 posts `lsc-outbox`'s entries to their
   declared paths on Retry). Neither operation fetches a URL itself.

**The tests** (`tests/dom_app.rs`, the `keys` and four `parts` pages):
tests/dom_app/keys.dom.lsc in headless Chrome sets two attributes and
removes one, is refused a value and a name the grant does not list,
sets, reads and removes an exact key and a key under a prefix in
`localStorage` and a key in `sessionStorage`, is refused keys the grant
does not name (one never named, the prefix's own, a page's own under
`lsc:`, one of the other area) and a malformed one, is refused through
a `storage.under` narrowing, and stops at a prefix's 257th key; the
driver reads `<html>` and the browser's storage back. parts.dom.lsc's
`main` names the three parts: it runs on a page that grants them, and
does not start on pages without `data-lsc-html`, without
`data-lsc-storage-keys`, or with a key under `lsc:`. tests/errors holds
a call without its part, one without the other area's part, and a wait
without `<=`.

### A Copy button's clipboard write

**Scope.** A downstream app's Copy buttons (`/you`'s forwarding address, the calendar feed's
link). A page's slices run through a `MessageChannel`, and WebKit
carries a user gesture through timers and promise jobs but not a message
port, so a write made after `update` would fail in Safari. The membrane
writes inside the click instead.

**Takeaways.**

1. `ui.onCopy(text, msg)` is an event attribute, `lsc-copy`, on a button
   only (elsewhere a `RenderError`), whose `listen` patch carries the
   text, at most 65,536 UTF-16 units, and is sent again when it changes.
2. On the user's click on the button, the membrane's click listener
   calls the captured `navigator.clipboard.writeText(text)` before it
   returns, inside the click's dispatch. When the write settles, `update`
   gets the `ui.onCopy` message with `value` `"copied"`, `"refused"`
   (the browser rejected it), `"unsupported"` (no async clipboard) or
   `"sandbox"` (nothing written). The button's `ui.onClick` message
   comes first, as before.
3. The grant is the script's `data-lsc-clipboard`, empty or templates as
   `data-lsc-title` holds them; a page without it writes nothing. The
   text is held to the same rule: `""`, a JSON string a reply from a
   `data-lsc-text-from` path (or a `net.post` reply from a
   `data-lsc-text-from-posts` path) held whole, or one of the grant's templates
   (`#` for 1 to 9 digits), since a clipboard can sync to the user's
   other devices. A sandbox writes one console line that says why, never
   the text.
4. What leaves the page, for the security review: the copied text, into
   the OS clipboard, which every app reads and the OS may sync or keep
   in a history; only on a click on a button the view drew, with the
   browser's activation rule on top. Nothing reads the clipboard, and
   only text is written. No new capability part: as for a link's href,
   the authority is the page's grant.
5. Real WebKit is not tested (the build hosts have none): the design
   rests on the write being inside the click's dispatch, which the
   Chrome test proves with a stand-in clipboard.

**The tests** (`tests/dom_app.rs`, the `copy`, `copynogrant` and
`copybare` pages): tests/dom_app/copy.dom.lsc in headless Chrome, with
tests/dom_app/driver.js standing in for `navigator.clipboard`: a text a
reply held is written inside the click's dispatch and comes back
"copied", with the button's `ui.onClick` too; a write the stand-in
rejects is "refused"; typed text is "sandbox", writes nothing, and the
console says why without the text; a template is written; a page
without `data-lsc-clipboard` is "sandbox", and a browser with no async
clipboard "unsupported". lib/ui/tests/main.lsc checks the attribute,
the button-only and length refusals, and the `listen` patches.

### Full loads

**Scope.** A downstream app's `/you` leaves its page twice, sending a signed-out user to its
sign-in page on a 401, and its reconnect to the identity provider's page
whose URL a post's reply returned. `dom.links.push` keeps the page; these
two calls on `dom.links`, beside it, leave it.

**Takeaways.**

1. `r = dom.links.load(path)` loads a same-origin path the script's
   `data-lsc-loads` names. Each is named whole, a query included
   (`data-lsc-loads="/signin /signin?next=/you"`): a `*` stops the page
   from starting, so a load carries no text of the app's.
2. `r = dom.links.leave(url)` loads an `https:` URL with a plain host
   that the script's `data-lsc-leave-to` names (host names, no `*`), and
   that a reply to a `net.post` of one of its `data-lsc-leave-from`
   paths held whole: the newest 64 URLs such replies held, found as
   the link scan finds a link source's (each also less up to three trailing
   `.,:;!?)]}`), and kept apart from them, so a URL that a read or
   another post held never leaves. Each of the two grants needs the
   other, each leave-from path must be one `data-lsc-posts` names as
   written, and naming a host there grants no link to it.
3. Anything else is a `SandboxError` that names the rule, never the path
   or the URL, and nothing loads; a page whose script grants none refuses
   each call and starts as before. When `main` names `dom.links` or
   holds `dom` whole, a grant that breaks a rule stops the page from
   starting, with a console line; otherwise the three are never read,
   and a broken one is ignored.
4. The load is `Location`'s own `assign`, captured at load: unforgeable,
   so no script of the page can replace it. Once the browser has the URL
   the call gives null; the page runs on until the browser unloads it, so
   the app stops its own work. From then on each `load`, `leave`, `push`
   and `replace` is a `SandboxError` ("the page is already leaving"), so
   a loop of calls cannot signal which held URL it chose, one request a
   call. A `pageshow` from the back/forward cache, or the Navigation
   API's `navigateerror` for a load the browser dropped after the call,
   clears that latch.
5. What leaves the page, for the security review: a load's named path, to
   the app's own server and the browser's history; a leave's URL, to a
   named host, carrying only what the page's own server put in a URL of
   its reply, so a leave-from route must never build one from request
   text it does not check. That app's reconnect echoes the post's
   `login_hint` and `next`, so `/you` must not grant
   `data-lsc-leave-from="/api/grants"` until that route takes them only
   from the account's own grants and an allowlist of its own paths. The
   `Referer` is the page's own policy's (`unsafe-url` and
   `no-referrer-when-downgrade` send the full URL to another `https:`
   host, so `/you` is served with `strict-origin-when-cross-origin` or
   `same-origin`); where a URL's host sends the user next is that
   host's.

**The tests** (`tests/dom_app.rs`, the `loads`, `loadsbare`,
`loadsstar`, `loadshalf`, `loadsstarto` and `loadsunposted` pages):
tests/dom_app/leave.dom.lsc in headless Chrome. `Location`'s `assign`
cannot be replaced, so tests/dom_app/driver.js stops and records each
load in the Navigation API's `navigate` event. The page shows the URLs
it holds, and the driver checks them before it leaves with them, so an
empty URL cannot pass for a refusal. An undeclared path and another
origin's are refused; that reconnect URL with typed text added, a held
URL on an unnamed host, one with a user name before another host, one
with port `0443`, an `http:` one, and URLs only a read (which the
store holds for a link) or another post held are refused, and the
console says why without the URL. A named path loads; the next load,
and a push, are then refused; a `pageshow` that is not from the cache
keeps the latch and one that is clears it, so the path with its query
loads; a `navigateerror` clears it, so a push goes, and then the URL a
reconnect post's reply held, on a named host, leaves; the loop runs on.
A page without the grants refuses both calls, and pages with a `*` in
`data-lsc-loads` or `data-lsc-leave-to`, `data-lsc-leave-to` alone, or a
leave-from path its posts do not name, do not start. The server sees no
request for a loaded path. tests/errors holds each call without
`dom.links`, and tests/dom_membrane.rs allows `location` on the
capture's one line.

## The `script` target

A page that cannot take a module can take a classic script. `lsc build --target script drafts.script.lsc -o drafts` compiles one `.script.lsc` file (and the modules it imports) to `drafts.js`, one self-contained classic script for a page's `<script src="drafts.js" defer>`, and `drafts.script.sha256`. The callable (`--callable`, above) is the pattern it follows, and the design notes for the classic script build target say why.

**Files.** `-o x` and `-o x.js` write `x.js` and `x.script.sha256`; with no `-o`, `drafts.script.lsc` writes `drafts.js` and `drafts.script.sha256` (the source's name less `.lsc` and a trailing `.script`, plus `.js`). `-o x.mjs` is refused: a classic script is `x.js`. `x.script.sha256` is the lowercase hex sha256 of the script's bytes and a newline. The bytes depend on the source alone: the same source gives the same file from two folders.

**Output shape.** The first line is the comment `// generated by lsc build --target script`, so a host that prefixes its own `// path` line leaves valid JavaScript. The rest is one immediately-invoked function in strict mode: no `import`, `export` or `import.meta`, no `eval(` or `Function(`, and no global but the function's own scope. The build checks the finished text for those words and refuses the file if one is there (a string in the source that holds one is written another way).

**Start.** `main` runs when the script evaluates. While `document.readyState` is `"loading"` (a script with no `defer` and no `async`), the start waits for `DOMContentLoaded`; a `defer` script evaluates before it and starts at once. When `main` ends and nothing listens, the script is finished.

**Evaluated twice.** The function starts with a marker keyed by the sha256 of the script's text without the marker's own lines (not the digest `x.script.sha256` holds), set on `document`: a second evaluation of the same bytes (the page includes the file twice) does nothing. A different build of the script has a different key and runs.

**No page lock.** The `dom` target locks `Array.prototype` and `Object.prototype` against new keys at the end of its start-up (item 8 of "The `dom` target"). A classic script shares the page with other scripts, so this one runs no lock and the page's prototypes stay extensible; the cost is that list appends keep their prototype checks.

**What a script has.** `main` may hold `log`, `clock`, `random` and `cpu`, and the two page capabilities, `dom.page` and `storage.local`, below. Any other capability (`net`, `task`, `fs` and the rest) is a compile error naming the target. A script has no `<=`, `await` or `task`, in `main` and `event` alike; code that needs them is built with `--target dom`. A throw in `main` (or in `event`, below) ends the script: `ScriptError: <message>` goes to `console.error`, and the page keeps working.

**What it refuses.** Each refusal names what to do instead:

- `--main`, `--tests`, `--callable`, `--each`, `--grant` and `--lib`: a script runs its `main` already, is not a test program or a callable, and takes no native grants;
- a program with no `fn main()`;
- any `pub fn` but `event`, and any `pub service`: a script has no exports;
- a wait (`<=`, `await`);
- Ed25519, whose runtime asks node's `node:crypto` for the key operations (the build looks for it before it reports the wait that Ed25519's library has);
- a `node:` import (an internal-error guard: no source reaches it);
- `lsc run`, `lsc test` and the rest of the commands: only `build`, `check` and `sources` take `--target script`;
- a `.script.lsc` file built for another target, and `dom.page` or `script.Event` anywhere but a `.script.lsc` file built for `script`, with a help line naming `x.script.lsc`.

`lsc check` takes the target (`--target script`, or the file name's suffix) and gives the build's own refusals for the same input; `--grant`, `--tests`, `--callable` and `--each` are refused with it as with the build. A `package.lsc` whose `targets` lists `script` builds for it; one that does not list it refuses the build.

**Not here.** `--map` (a source map for a script) is not built yet.

### `dom.page`

`dom.page` is a script's reach into its page. An element is an `int` the membrane hands out, never the element, and every selector, attribute, style property, tag and event kind is a string written in the source and named in the script's grants:

```
const page_grants: List<str> = [
  "select [data-draft-slot]"
  "within textarea.composer"
  "listen input"
  "read attr href"
  "read value"
  "write attr data-draft-mark"
  "write style flex"
  "make strong"
  "storage app.draft."
]
```

`page_grants` is one constant in the entry file, typed `List<str>`, a list of strings written in the source. The compiler parses it and bakes it into the script, where the membrane holds it as a second check.

| Grant | Lets the script |
|---|---|
| `select <selector>` | query the document: `dom.page.select("...")` |
| `within <selector>` | query below an element (`within(n, "...")`) and take its `closest` |
| `listen input` or `listen submit` | `listen(n, kind)`: its `event` gets that event on that element |
| `dispatch input` | `dispatch(n, "input")`: an input event, which its own `event` is not given |
| `observe <attribute>` | `observe(n, name)`: an attribute change on that element reaches `event` |
| `read attr <name>`, `read value`, `read text` | `attr(n, name)`, `value(n)`, `text(n)` |
| `write attr <name>`, `write style <property>`, `write value`, `write text`, `write hidden` | `setAttr`, `setStyle`, `setValue`, `setText` (`textContent` only), `setHidden` |
| `make <tag>` | `make(tag, text)` for `strong`, `span`, `em`, `b`, `i`, `code`, `small` or `#text`, and `append(parent, child)` |
| `storage <key prefix>` | `storage.local` keys under the prefix |

That is 16 operations: `select`, `within`, `closest`, `attr`, `setAttr`, `value`, `text`, `setValue`, `setText`, `setHidden`, `setStyle`, `make`, `append`, `listen`, `observe` and `dispatch`. (The drafts stand-in that sized the build, `tests/script_target/drafts.script.lsc`, uses five of them: `select`, `within`, `listen`, `value` and `setValue`, with `storage.local`; a bigger real script gets its own size budget when it is built.)

**Refused in the compiler.** A computed selector, name, tag or kind (anything but a string written in the call) is a compile error with a help line: a computed value could reach any element. So is a string that `page_grants` does not name, a call whose own grant is not held (`dom.page.value` needs `read value`), and a grant itself that is bad: a selector over 128 characters or with a space at either end, a bare `*`, and for `select` a selector that ends in a tag alone in any of its comma-separated parts (`textarea`, `body form`, `div.a + p`), or narrows its last compound only inside a pseudo-class (`a:not(.x)`, `div:has(.y)`), which reaches every such element (reach it with `within` an element the script holds), an empty part (`a.b,`), an unclosed bracket, parenthesis or quote, and a CSS comment, which the query skips (`a/*.x*/`). A small tokenizer (`pageSelectReach`) reads the parts: white space, `>`, `+`, `~` and `,` count only outside `[...]`, `(...)` and quotes, so `[title='a b']` and `[class~=x]` build. `write attr` takes only an allow-list: `class`, `title`, `lang`, `dir`, `role`, `tabindex`, `alt`, `placeholder`, `disabled`, `readonly`, `required`, `open`, `aria-*` and `data-*` but `data-lsc-*` and the names htmx, Turbo, Rails UJS, Stimulus, Unpoly, Knockout and Bootstrap 5 load a URL or run code for (`data-hx-*`, `data-turbo*`, `data-method`, `data-remote`, `data-url`, `data-params`, `data-confirm`, `data-disable-with`, `data-controller`, `data-action`, `data-<identifier>-target`, `data-<identifier>-<name>-value`, `-param` or `-outlet`, `data-up-*`, `data-bind`, `data-bs-*`; these are the frameworks we know of, not a proof: a page running another framework that acts on `data-*`, such as Datastar, is not covered); any other attribute, a URL (`href`, `src`, SVG's `fill` or `filter`), a frame's document or an `on*` handler included, is never writable, and the membrane refuses the same names at run time. And `make` never grants `script`, `style`, `template`, `iframe` or anything not listed above. A storage prefix is 3 or more of `A-Z a-z 0-9 _ . : -` and ends with `.`, `:`, `-` or `_`.

**Checked again at run time.** Each operation checks its argument against the baked grants and throws a `SandboxError` when it is not named: this is a seatbelt and an honest list for a reviewer, not isolation from code that already runs with the page's origin. A `select` or `within` that matches more than 512 elements is a `SandboxError`. `setText` on a `<style>` or `<script>` element, or on a text node in one, and `append` into one, are a `SandboxError`, since the browser runs that text as CSS or code. So is a `setStyle` value that could load something: one holding `url(`, `image(`, `image-set(`, `cross-fade(`, `element(`, `src(` or `paint(`, in any case, or a backslash, which CSS reads as an escape. `storage.local.get`, `set` and `remove` take a key that starts with a granted prefix and is longer than it (else a `SandboxError`) and is 1 to 128 of `A-Z a-z 0-9 _ . : -` (else an `IoError`), values of at most 1,048,576 UTF-16 units, and are synchronous on this target, where on `dom` they wait.

### Events

`main` returns the script's `State`, and the program declares one `pub fn event(mut s: State, e: script.Event)`. The membrane calls it for each granted event, one at a time and in order: a `listen` event inside the browser's dispatch, and an `observe` event, one for each mutation record, from the observer's microtask after the change (so N changes of an attribute in one task give N calls):

```
pub fn event[dom.page, storage.local](mut s: State, e: script.Event):
  if e.kind == "input" and e.id == s.box: ...
```

`script.Event` has `kind` (`"input"`, `"submit"` or `"attribute"`), `id` (the element), `name` (the attribute's name, else `""`) and `trusted` (the event's own `isTrusted`, and true for an attribute change). Every granted event is delivered, and the source decides from `e.trusted`. `event` may hold `dom.page` and `storage.local`, nothing else, and not one that `main` lacks.

An event that arrives while `main` or `event` runs waits in a FIFO queue and runs after the call returns; the queue holds 64, and one more ends the script as failed with `ScriptError: the event queue is over 64`, since a queue that drops events makes a source's view a guess. An event the script causes with `dispatch` is not delivered to `event`, and neither is an attribute change that the script's own `setAttr`, `setHidden` or `setStyle` makes, so a script that writes what it observes does not call itself again. A throw ends the instance: the membrane removes its listeners and observers, reports `ScriptError: <message>` with `console.error`, and the page works on without the script until it reloads.

**The tests** (`tests/script_target.rs`, `tests/script_page.rs`, `tests/script_chrome.rs`): the two-folder byte test, the size budgets, every refusal on the command line, and, in headless Chrome under a page's CSP, both load orders (`defer`, and no `defer` while the page loads), `main` running once, the extensible prototypes, a throw, the queue's overflow and the drafts stand-in's behaviour (type then submit leaves storage empty; type then navigate restores the draft).

## Source maps

**Scope.** Frontend M5's first half: a stack trace in node or Chrome
names the `.lsc` file and line.

**Takeaways.**

1. `lsc build --target node`, `--target js` and `--target dom`, library,
   program or page, write `<out>.mjs.map` beside `<out>.mjs`, an
   ECMA-426 (version 3) map, and end the module with `//# sourceMappingURL=<name>.mjs.map`,
   `<name>` being the last part of `<out>`, URL-encoded.
   `lsc run` and `lsc test` write one beside their
   temporary module, which nothing reads. A build whose map would be a
   file it read fails before it writes; one two of whose outputs are
   links to one file fails after, when the module or map does not read
   back as written. An output it cannot read back at all (a write-only
   one, say) fails with `cannot read back <path>: <error>` instead,
   the error being lsc's own I/O text.
2. Each generated line from `// --- runtime ready ---` on has one
   segment, at column 0: the statement whose code it is, with that
   statement's line and column. The column counts UTF-16 code units, as
   ECMA-426, Chrome and node count one: the lexer counts chars, so each
   char past U+FFFF before the statement on its line adds 1. A
   function's `function` line, its closing `}` and the lines added around
   its body (a `mut` box, a task join, a permit's `try`) map to its `fn`
   line; an export wrapper's, its `}` included, to the `pub fn` line; a
   closure's to the statement that holds it, but where a statement of its
   own says otherwise.
   Struct factories, boundary checks, helpers and `main`'s entry are
   unmapped (a one-field segment). The runtime's lines before the
   marker have no segment.
3. The hidden modules of the builtin package are unmapped, and so are the
   JSON codecs, which link parses from their own generated text: it
   records their linked names (`Program::codec_functions`, lsc's
   `Program.codec_functions`), and `mapped_function` (`jsMappedFunction`)
   leaves them out.
4. `sources` lists each file with a mapping, as the path from the map's
   directory to the file, both made absolute against the working
   directory and normalised without reading links, and URL-encoded:
   every byte but ASCII letters and digits, `-._~!$&'()*+,;=@/` is
   `%XX`, so a space, `#`, `?`, `%` or `:` stays part of the path. There
   is no `sourceRoot` and no `sourcesContent`: DevTools fetches the
   `.lsc` file from wherever the page's server serves it.
5. Node applies the map to `Error.stack` under `--enable-source-maps`;
   Chrome applies it in DevTools (its console and Sources panel), not to
   `Error.stack` itself.
6. lsc wrote the same bytes when tests/compiler_lsc_n13.rs compared each
   map; that test is gone, and compiler/lsc/js_map.test.lsc checks only the
   maps lsc writes. lsc does not write the map over a file the build
   read.

**Design.**

1. While it compiles a statement, the generator (`FnGen`, lsc's
   `JsGen`) writes a marker line, `//@lsc <line>:<col>`, before each
   line it emits, and restores the enclosing statement's place when a
   nested block ends. So a hoist that moves a line moves its marker too.
   The four sites that add lines outside `emit` write their own:
   `emit_function`, `emit_generator` and `emit_method` (the `fn` line,
   before the `function` line, after the body and before the `}`),
   `write_export`, `FnGen::operand`'s copies of earlier operands, and
   `closure_expr`.
2. At the end of generation one pass (`source_map::strip`, lsc's
   `jsStrip`) removes the markers after the ready marker and records each
   line's place: the last marker before it, until a line at column 0
   that has no marker right before it. The module's text is then exactly
   what it was before source maps.
3. The CLI writes the map of the finished module, counting the lines
   before its ready marker, so M2-size's shake and the program header,
   which change only text before the marker, change no mapping. A file's
   lines are found by a binary search over the files' first lines. The
   last segment is followed by `;`, which opens the comment line: node
   22's `SourceMap` reads a one-field segment at the very end of
   `mappings` as mapped to the segment before it.

**The tests** (`tests/js_source_maps.rs`): a library built from
`src dir#1:x/` into `out/`, whose map names `../src%20dir%231%3Ax/lib.lsc`;
node's own `SourceMap` (`node:module`) maps each kind of line above to
its `.lsc` line; under `node --enable-source-maps` a stack taken in a JS
object's method that LightScript calls names `lib.lsc` at the calling
statements; in headless Chrome the same stack's `lib.mjs` frames, looked
up in the map, give the calling statements and the export's `pub fn`
line; and lsc's `build` and its `--target node` form refuse a map
path that is a source; and after `é` and `😀𝔸` on its line, node reads a
statement at its UTF-16 column, in a one-file and a two-file build, from
maps that lsc's two build forms write; and every line of a
JSON codec is unmapped while the library's own function maps. A
`--target dom` page writes its map in both lsc forms,
byte for byte, refuses a map over a source or linked to its module, and
in headless Chrome a stack taken inside `dom.writeText`, by a script
that wrapped `Document.prototype.createTextNode` before the page
captured it, maps its `page.mjs` frames to the `.dom.lsc` lines of the
call and its caller.
`src/jsgen/source_map.rs` has unit tests of the strip, the VLQ encoding,
the UTF-16 columns and the paths.

## Page builds

**Scope.** Frontend M5's second half: several libraries on one page share
one runtime, and a struct one library's export gives is a value another
library's export takes.

**Takeaways.**

1. `lsc build --target js --page <dir> <lib>...` (also `--target node`)
   builds the libraries as one program into `<dir>`, which it makes if
   it is missing:
   1. `lsc-page.mjs`, its map and `lsc-page.d.mts`: the runtime once,
      shaken once over every library's code, then every library's code.
      It exports each library's `pub fn`s and the constructors of the
      `pub struct`s they reach as `$<lib>$<name>`, one `caps` where any
      export takes capabilities, and `$build`: the first 16 hex digits
      of the SHA-256 of the module's text without that line, which comes
      just before the map's comment. It exports no runtime internal.
   2. For each library, a facade, `<lib>.mjs` and `<lib>.d.mts`. The
      facade throws at load unless `lsc-page.mjs`'s `$build` is its own
      build's ("`ot.mjs` and lsc-page.mjs are from different builds:
      build them together"), then re-exports its library's exports under
      their lone-build names. A host imports `./out/ot.mjs` as it imports
      a lone build; its `.d.mts` aliases the shared types of
      `lsc-page.d.mts` (`export type Point = $page.Point;`), so
      TypeScript takes one library's `Point` where another's export
      takes one.
2. A library's name, `<lib>`, is the last part of its package name, else
   its file's or directory's stem: letters, digits and `_`, and no two
   alike without case. `-o` is refused: the files' names are fixed.
3. The libraries link as packages of one program: each root module under
   its key, its package name, or its name for a library without a
   package.lsc (`draw::point`), and each package two libraries reach
   once. So a struct of a package both import (`shapes::Point`) is one
   declaration with one brand, and crosses from one library's export to
   the other's. A package two libraries reach must be one directory or
   release; two fail the build and name both. `lsc/` imports name the
   package `lsc`, so a library named `lsc` without a package.lsc fails
   the build beside one ("rename the file or directory"). A page never
   runs a library's `main`: as in a lone library build, it is left out
   unless other code calls it.
4. Every type an export names shows by its name in its package (`Point`
   for `shapes::Point`) in `$type`, the boundary's messages and the
   `.d.mts` files, so two exported structs of one shown name fail the
   build: "rename one, or move it to a package both libraries import".
   A library's `pub fn Point` beside the constructor of a `pub struct
   Point` its exports reach, from a package or another module, fails the
   build too: both would be `$<lib>$Point` in the page module and
   `Point` in the facade, and a module that exports a name twice does not
   load ("rename the function").
5. The brand is today's: a struct of another declaration, a plain object,
   one with a `$type`, a `Proxy` or an heir of a real struct is refused
   where an export takes a struct, in a page build as in a lone one.
6. Two runtimes on one page (two page builds, or one beside a library
   built alone) keep their own brands. A struct, interface handle or
   capability object of one is refused by the other's exports, and the
   refusal ends with "; if this value came from another LightScript
   build, build the libraries that share values together with
   `lsc build --page`" (`$otherBuild`, jsgen-runtime-values.js). A lone
   build's messages carry the hint too, since a brand miss cannot tell
   another build's value from any other wrong object. A union's refusal
   (`expected a Point value or null`) does not. Primitives, lists of them
   and JS objects still cross.
7. A small page stays within M2-size's budget for a small library
   (15 KB gzipped), and is smaller than its libraries built alone.
8. Each library's files are read for the target, as a lone build reads
   them (`here.js.lsc`, not `here.native.lsc`), and checked as a lone
   build checks them: a `.js.lsc` file that lists `dom` is refused for
   every JS target, and a package.lsc's `targets` bound the build
   (`targets: [js]` builds into a `--target js` page, not a `node` one).
   An export of a hidden module's struct (`Rng`) is refused, as in a
   lone build. Each library's read overrides are checked as its lone
   build checks them: against the
   `catalog-read-overrides.toml` in its root directory, over its own
   program, named and worded as there. So an override in a package that
   two libraries reach is on both lists. A library that has a list or
   reaches an override, and whose own program fails the catalog's
   checks, fails the page, though the page's program, whose libraries
   share their scopes, passes them.
9. lsc writes the same bytes, libraries with a package.lsc among them:
   each library's lock is checked before the page links, and the
   libraries' manifest rules, each package's once, on the page's program
   after the read overrides. It stands aside at a file whose
   name marks a target, until it selects files by target.

**Design.**

1. `sources::load_page` loads each library as a lone build does, renames
   its root package `""` to its key, compares what each key names
   (`Loaded::package_sources`, only packages with a module in the
   program), and joins the modules, each `(package, path)` once, after
   an empty root module whose dependencies are the libraries. lsc's
   `pageMerged` (page.lsc) does the same with its `ModuleUnit`s and
   renumbers their lines.
2. `jsgen::generate_page_build` runs the library generator with the
   libraries (`Ctx::page`). `Ctx::exported` gives each root `pub fn` of
   a library its library and shown name; `Ctx::foreign` lets the page's
   exports name any package's struct; `write_export` writes
   `export { $e_x as $<lib>$x }` and the page's declaration, and keeps
   the lone-build declaration for the facade (`Exports`).
   `page_facades` writes each facade's re-exports and `.d.mts`, and the
   constructors each library's exports reach through fields.
3. The CLI (`page_build`; lsc's `pageBuild`) writes the module with its
   `$build` line and map comment, the map, the facades, then the
   declarations, and reads back the modules, the map and the
   declarations: a link from one output to another fails the build, and
   an output it cannot read back fails with `cannot read back <path>: <error>`.

**The tests** (`tests/js_page_build.rs`): two libraries that share
`shapes` pass a `Point`, a `Greeter` handle and a capability object
under node, for `--target js` and `node`, and in headless Chrome; the
forgeries above are refused; a second page build's struct, handle and
capability object are refused with the hint; a facade beside another
build's page module throws at load; the page module's exports and
`$build`; libraries `123` and `lsc`; the build failures of items 2 to 4
and 8, and the files read for the target; `tsc --strict` takes a host
of the page and refuses a `Pair` for a `Point`; the size; and the
follow-ups: each library's `main` left out, `lsc` beside an `lsc/`
import, a linked declaration file and a write-only one,
and `dom` and `targets` per library. tests/compiler_lsc_n13.rs, which compared every file lsc writes for the
pages with the Rust lsc's, is gone, and no test in compiler/lsc compares
them today.

## Interface values across a library export

**Scope.** A downstream app's first boundary task. A `pub fn` of a library build returns a
value of an interface type to JS as an opaque handle, and takes such a
handle back as a parameter. That app keeps lsc/ot state in JS this way between
export calls. A JS object that implements the interface is the second
task, below.

**Takeaways.**

1. JS gets an opaque handle: a frozen object with a `null` prototype and
   no own properties. The lsc value lives in a private field.
2. JS can only keep a handle and pass it back to an export of the copy of
   the library that made it. JS cannot read the value or call its methods.
3. An export refuses a handle of another interface, a handle from another
   copy of the library, and any other value, with a `TypeError` that names
   the parameter. Amended by the next section: where the interface takes a JS
   object (the next section), any other value goes to that object check,
   and where it does not, the `TypeError` says why.
4. The `.d.ts` gives each interface a nominal type, so TypeScript also
   refuses a hand-made object, except for a parameter that takes a JS
   object (the next section).
5. Each return is a new handle. JS compares two values through an export,
   never with `===`.
6. A handle cannot carry a channel, a service, a task, a sequence, a
   closure or a capability: the build fails when a type that the program
   converts to the interface can hold one.
7. A handle is the way to keep library state that an export cannot check
   across calls, such as a struct with a `Map` field: the
   build refuses such a struct as an export's parameter or result.
   1. Wrap the state in a struct that implements an interface. Export a
      function that makes it (`pub fn open() -> Session`), and functions
      that take the handle and return a new one when they change it.
   2. The old handle keeps its value, as any lsc value does.
   3. A change copies each `Map` field that it writes through a binding
      (`mut counts = self.counts`, section 3.7). On a 600-entry
      `Map<str, int>`, one such call took about 80 µs and a read about
      2 µs (node 26).
   4. `tests/node_interface_handles.rs`,
      `a_handle_keeps_a_struct_with_map_fields_across_calls`, runs one.

**Design** (`src/jsgen.rs` `write_export` and `write_boundary_interfaces`;
`Ctx::handle_refusal` in `src/jsgen/interfaces.rs`; `$HandleStamp` in
`src/jsgen-runtime-values.js`; `$rootDone` in
`src/jsgen-runtime-library.js`; `tests/node_interface_handles.rs`).

1. Today an interface value is the frozen `{ v, t }` of `$iface`: a payload
   and its vtable (Slice 4, "Features" item 1). Each `t.m_<method>` is an
   internal function that does not check its arguments. If JS got
   `{ v, t }`, it could call `t.m_greet(anything)` and run lsc code on
   values that no check saw. So the value never leaves as it is.
2. A handle is an empty object with a `null` prototype. `$handle`
   (`src/jsgen-runtime-tasks.js`, which also makes channel and service
   handles) stamps it, then freezes it:
   1. `$HandleStamp` extends `$StampBase`, whose constructor returns its
      argument, as `$TupleStamp` does. The module does not export the
      class.
   2. Its one private field, `#value`, holds the interface value
      `{ v, t }`. No method writes `#value` after the constructor.
   3. The value's own `$IfaceStamp` names its interface by the linked name,
      such as `Greeter`, or `pets::Animal` for another module's.
3. Out: an export whose declared result type is an interface returns
   `$handleOut(r)`. A waiting export passes a `handle` flag to
   `$runExport`, which keeps it on the call's `$Root`, and `$rootDone`
   makes the handle before the promise resolves. A handle has no
   prototype and no `then`, so resolving the promise reads nothing.
4. In: a parameter of interface type `I` is checked first, as a struct
   parameter is: `g = $handleIn(g, "<linked name>", "I", label, adopt)`.
   1. If `g` is not an object, or `#value in g` is false, `$handleIn`
      throws `TypeError("hello: g: expected a Greeter handle; a handle
      works only in the copy of the library that made it")`. Since
      the next section, `adopt` is either the JS object check of the next
      section, which runs instead, or the reason that `I` takes no JS
      object, which the error adds: ", and Greeter takes no JS object:
      `Greeter.setPrefix` takes `mut self`".
   2. If the value's linked interface name is not `I`'s, it throws
      `TypeError("hello: g: expected a Greeter handle, not a Named
      handle")`. The check uses the linked name, so no `.d.ts` name can
      weaken it. The message names `I` by its `.d.ts` name and the held
      value's interface by its linked name, such as
      `pacific/shapes::Shape`, so two interfaces named alike in two
      packages still differ in it.
   3. `#value in g` runs no getter and no Proxy trap. A Proxy around a
      handle fails it, as do an object whose prototype is a handle and a
      `structuredClone` of a handle (a plain `{}`). Where the interface
      takes a JS object, the object check then reads such a value, and a
      Proxy's traps run (the next section, design item 10).
5. Another copy of the library: each module instance evaluates its own
   `$HandleStamp` class. So a handle from another build fails
   `#value in g`, even for an interface of the same name. The same build
   loaded twice (two copies in `node_modules`, a second URL, a module
   reloaded by a dev server, a Worker) counts as two copies. The two copies
   share one `.d.ts`, so TypeScript accepts a handle that the runtime then
   refuses.
6. Lifetime: the handle holds the value through `#value`. The value lives
   as long as JS keeps the handle, and the garbage collector frees both
   after that. No call frees a handle, and none is needed.
7. Identity: each return makes a fresh handle. lsc values have no
   identity, so `===` on two handles carries no lsc meaning. Two equal
   values give two handles, and a handle passed in and returned unchanged
   gives a new handle. A JS `Map`, `WeakMap` or `Set` keyed by handles, or
   a React `memo` dependency, sees each return as a new key.
8. The value cannot change. An export refuses a `mut` parameter. A
   `mut self` call on an interface value copies the payload into a fresh
   box, runs the method on the box, and rebinds the local to a new
   `$iface` (`FnGen::interface_call`). The value that the handle holds
   stays as it was, also when two handles share one `{ v, t }`. For the
   same reason, two waiting calls that hold one handle at once can share
   its `{ v, t }`: neither call can change it.
9. The `.d.ts`, for `pub fn make(prefix: str) -> Greeter`, where
   `Greeter` has a `mut self` method:
   ```ts
   export declare function make(prefix: string): Greeter;
   declare const $Greeter: unique symbol;
   /** An opaque lsc value. Each return is a new handle: compare two through an export, never with `===`, and do not key a cache on one across calls. A parameter of this type takes no object: `Greeter.setPrefix` takes `mut self`. */
   export declare interface Greeter { readonly [$Greeter]: true }
   export {};
   ```
   1. The `unique symbol` makes the type nominal.
   2. Every non-empty `.d.ts` ends with `export {};`. Without an `export`
      statement, TypeScript exports every top-level `declare`, so
      `import { $Greeter }` would type-check and then fail when node links
      the module.
   3. The JSDoc sits directly above the interface, so a hover shows it.
      Since the change in "A JS object as an interface value" it also says whether a parameter takes a JS
      object, and that task widens such a parameter's type to
      `Greeter | { greet(name: string): string }` (the next section,
      design item 11).
10. Names: an interface of another module, such as lsc/ot's
    `StatementVerifier`, keeps its last name segment in the `.d.ts`. The
    build fails, and names both types, when:
    1. two exported interfaces, or an interface and a struct, have one
       `.d.ts` name. The fix is to rename one, and the error for an
       interface and a struct says "(rename the struct)"; two
       dependencies' interfaces cannot be renamed yet;
    2. an exported interface or struct is named `Promise` and an export
       waits: the `.d.ts` would name it in `Promise<T>`, in place of the
       global.
11. The payload walk (`Ctx::handle_refusal`). A handle hides its
    payload's type from the export checks, which read declared types. A
    `struct Slot impl Mailbox` with a `Channel<int>` field is valid lsc,
    and `pub fn open() -> Mailbox` would carry the channel out. So the
    build walks every type the program converts to the interface
    (`Ctx::vtable` records each conversion), at any depth: struct fields,
    enum variant fields, list and map elements, union and tuple members,
    and the types converted to each interface it meets. Each plain type
    is listed by name, and a type parameter fails closed, so a new kind
    of type cannot pass unchecked. It fails, as "not yet", and names the
    path, when it finds:
    1. a `Channel`, a service or a `Task`: only the call that made it can
       use it. A service also closes
       when that call ends;
    2. a `Seq` or an `Iterator`;
    3. a closure: its captures are not in its type;
    4. a capability or I/O handle (`Stream`, `Process`, `Listener`,
       `Camera`, `GpuBuffer`): no capability crosses an export (J2 section
       6.2 item 2).
    The error reads, for example: "a `Mailbox` handle, whose payload can
    hold a `Channel<int>` (`Slot` as `Mailbox`, field `Slot.ch`): not yet
    on the node target". The `Seq` check at the signature is
    `generators::check_export`.

**Decisions.**

1. An opaque handle, not a JS view with methods. Method calls from JS
   would need a checked wrapper per method, for its arguments and its
   result. That app's two uses pass a value back to an export, so no method
   call is needed now. A view with methods can come later, on top of the
   same handle.
2. A fresh handle per return, not one handle per value through a
   `WeakMap` (both reviewers agreed).
   1. A `WeakMap` would key on the `{ v, t }` object, whose identity is a
      code generation detail: each `mut self` call rebinds its local to a
      new `$iface`. So `pick(a, b) === a` would depend on which internal
      calls ran, and a later code change could flip it.
   2. Weak-table brands cost half of the CPU of lib/ot's vectors program on
      node (`$StampBase`'s comment in `src/jsgen-runtime.js`). A table per
      crossing would add that cost for an `===` that lsc does not define.
   3. JS value objects already work this way: `Temporal.PlainDate.from`
      called twice gives two objects, compared with `equals`.
3. A private-field stamp, not a `WeakSet` brand: the same mechanism as
   `$StructStamp` and `$IfaceStamp`. The stamp goes on before the freeze.
   Node adds a private field to a frozen object today, but the TC39
   proposal "Nonextensible Applies to Private" would make that throw.
4. The last name segment in the `.d.ts`, not a qualified name: a file
   move would rename a qualified TypeScript type. A clash fails the build,
   so a new dependency never renames a public type without notice.

**The test** (`tests/node_interface_handles.rs`).

1. The library is project N's repro, plus a `mut self` method, a second
   interface, an export that returns its parameter, and two waiting
   exports, built with `lsc build --target node`. One host runs plain and
   under the poisoned prelude. It checks:
   1. the handle's shape, a round trip, and a `mut self` call inside an
      export that leaves the caller's handle as it was;
   2. a fresh handle per call, and two handles of one `{ v, t }`;
   3. a refusal of a Proxy around a handle (with no trap run), an object
      made with the handle as its prototype, another interface's handle
      (named in the error), a forged `{ v, t }`, `{}`, `null`, a string,
      a number, `undefined` and a `structuredClone` of a handle;
   4. a waiting export's handle, and its rejected promise for `{}`.
2. A second host imports the library twice, and a second build with its
   own `Greeter`. Each refuses the other's handle.
3. The `.d.ts` test checks the brands, their note, the signatures and the
   closing `export {};`. A type named `Promise` fails the build beside a
   waiting export, and builds alone.
4. A package with a `pets` module: `pets.Greeter` alone builds as
   `Greeter` in the `.d.ts`. With a root `Greeter` interface, or a root
   `Greeter` struct, beside it, the build fails.
5. `tests/node_boundary.rs`:
   1. an interface in a list and in a struct field stays refused;
   2. `channels_and_services_cannot_cross_an_export` refuses a channel and
      a service inside an interface payload, also when the conversion is
      in a function that is not exported, and a channel two interfaces
      deep;
   3. since the change in "A JS object as an interface value", the same test runs each step of the walk
      through a generic `Wrap<T>`: a union member, a list element, a map
      value, a generic inside a generic, a `Stream`, a `Process`, a
      `Listener`, a closure, and a struct that holds itself through a
      list. A control of plain data, a struct that holds itself and one
      that holds its own interface must build. A task, a `Seq` or an
      `Iterator` cannot be stored in a field, list, map or union, and the
      checker's refusal is pinned for each.
6. Scratch reverts: without the interface-name check, the "Named" case
   fails; without the two name-clash checks, both clash tests fail.

**Not in this task.** Each of these stays a "not yet" build error:

1. an interface inside another type at the boundary: `List<I>` or a
   struct field of type `I`. `I | null` as a parameter or result crosses
   since M2-types ("Unions and `null` across a library export");
2. two exported interfaces from two dependencies with one last name
   segment;
3. a JS object that implements the interface: done in the next section.

## A JS object as an interface value

**Scope.** A downstream app's second boundary task. An export parameter of interface type `I` also takes a JS object
that has `I`'s fields and methods. That app supplies lsc/ot's
`StatementVerifier` this way:

```
pub interface StatementVerifier:
  fn verify(self, server_key: str, bytes: str, sig: str) -> bool
```

**Takeaways.**

1. `pub fn hello(g: Greeter)` takes a handle (the section above), or a JS
   object with `Greeter`'s fields and methods. lsc code calls the
   object's methods as it calls any implementation.
2. The export reads each field, then each method, once, in declaration
   order, when the call starts. The value keeps that snapshot as long as
   it lives.
3. Each call from lsc code checks the method's result as an export checks
   an argument.
4. Only an interface that meets design item 1 takes a JS object. Any other
   interface takes a handle only, and its `TypeError` and `.d.ts` say why.
5. A JS method must return and never wait. A throw, or a result that
   fails its check, fails only the export call that called the method.
   1. In a plain export, a throw leaves the export call to the host's
      `try`.
   2. In a waiting export, the call's promise rejects with the thrown
      value, and the call's tasks are dropped. Other calls run on (since
      the change in "A JS method's throw fails only its call" below).
   3. A throw ends the whole call, so a verifier that should let the call
      go on still catches its own errors and returns `false`. That app's
      exports are all plain (checked on its main, Oct 9).
6. The host owns what its methods mean. lsc checks the type of each
   result, not its truth: a verifier that returns `true` for a bad
   signature passes.

**Design** (`src/jsgen/objects.rs`; `emit_value_check` and
`write_boundary_interfaces` in `src/jsgen.rs`; `$handleIn`,
`$looksLikeHandle`, `$jsObject`, `$jsMethod`, `$jsOwnMember`,
`$jsPlainResult`, `$jsVoidResult`, `$isPromise` and `$dropRefused` in
`src/jsgen-runtime-values.js`; `tests/node_interface_objects.rs`).

1. Which interfaces (`Ctx::adopt_refusal`). An interface `I` takes a JS
   object when each method requirement:
   1. has no `mut self` and no `mut` parameter: lsc copies a value, and a
      method that changes the shared JS object would change every copy;
   2. takes no capability other than `task`. `task` has no value at run
      time and grants no host authority (`capabilities::check_export`);
   3. has no type parameter other than its own `Self`, no bound, and is
      not a `gpu fn`. Every requirement has `Self` first
      (`check::signatures`);
   4. names `Self` only as its receiver. A JS `Key.equals(self, other:
      Self)` would get a handle, and could answer differently each call;
   5. has parameter and result types that cross (`Ctx::crosses`): `int`,
      `float`, `bool`, `str`, an interface value (as a handle), a
      struct of this module with no type arguments whose fields cross and
      are not interfaces, or a `List` of a scalar or of such a struct.
   `I`'s fields must cross too.
2. The adapter. `$handleIn(v, "<linked name>", "I", label, adopt)` checks
   for a handle first. A value with a handle's shape (item 9) is refused
   next, and so is an object whose adapter for the same interface is
   already running, deeper in the same call (item 12). Any other value
   goes to `adopt(v, label)`,
   one generated helper per interface:
   1. `$jsObject` requires an object: not `null`, not a function, and not
      a promise of any realm. An lsc value has no pending state, so
      nothing would wait for a promise, and an interface with no fields
      and no methods would take one, as a parameter or as a field, with
      its rejection unhandled. The refusal gives the rejection a handler
      that ignores it (`$isPromise`);
   2. it reads each field once, `o.name`, and checks it as an export
      parameter of the field's type (`emit_value_check`), with the label
      `hello: g.name`. A field whose type admits `null` (`sub: str |
      null`) reads as `null` when it is absent or `undefined`, so a React
      props object that leaves out an optional prop is taken. A field whose type has no `null`
      is still refused when absent, and an export's own parameters and
      struct fields keep the earlier refusal of
      `undefined`;
   3. it reads each method once, `o.greet`, and requires a function
      (`$jsMethod`);
   4. after each field's check and each method's read, `$jsOwnMember`
      finds the member's owner on `o`'s prototype chain, from descriptors
      only, and refuses the member when the owner is the realm's
      `Object.prototype` or `Function.prototype`: a built-in such as
      `toString`, or a data member or an accessor planted there. `{}` has
      a `toString`, but not one the host wrote. An own `toString`, or one
      on a class prototype, passes. The read comes first, so a getter
      planted there runs once before the refusal, and could define the
      member on `o` to pass the walk. That takes hostile code in the
      host's realm: same-realm host code, which section 3.14.9 leaves
      out of scope until J4;
   5. it builds a frozen, null-prototype record
      `{ o, g_<field>, m_<method> }` and returns
      `$iface(record, <JS vtable>, "<linked name>")`. The prefixes keep a
      field or method name from overwriting another slot.
   A getter or a Proxy trap on `o` runs during these reads. That is the
   host's own code, on the host's own object. A throw there, or a failed
   check, comes from the export's checks, so it rejects only that call,
   also in a waiting export. Besides these reads, the export reads only
   `o`'s shape before them (item 9) and the descriptors along its chain
   (item 2.4), and nothing after.
3. The JS vtable, one per interface:
   1. `g_<field>: (p) => p.g_<field>` returns the checked snapshot;
   2. `m_<method>` is the JS entry. It calls
      `$apply(p.m_<method>, p.o, args)`, so `this` is the object. Each
      argument goes out as an export's result does: a primitive or a
      struct of scalars as it is, a `List` copied and frozen (`$copyOut`),
      and an interface value as a handle (`$handleOut`). lsc still holds
      the argument after the call, and `Object.freeze` is shallow, so a
      struct that holds a `List`, at any depth, goes out as a fresh struct
      whose lists are frozen copies (`Ctx::value_out`), and so does each
      such struct in a list;
   3. the result is checked as an export argument is, with the label
      `Greeter.greet: result`. Where lsc expects a primitive, an object is
      refused first (`$jsPlainResult`): a promise or a thenable fails with
      "a JS method must not wait, so it cannot return a promise", and no
      `then` is read. Where lsc expects an interface value, a promise of
      any realm is refused before the adapter reads it (`$jsNotPromise`),
      and its rejection gets a handler. An interface with no fields and no
      methods, such as `interface Tag {}`, would otherwise take an `async`
      method's promise as its value, and the rejection would be unhandled.
     The test is the captured `Promise.prototype.then`,
      which refuses any other value before it reads anything, so a
      thenable still goes to the adapter. A method with no result must
      return `undefined` (`$jsVoidResult`).
4. Re-entry. The entry sets `$current` to `null` around the call and the
   result's checks, which can run the host's getters, then restores it,
   so an export that the host's code calls runs as a host call does
   (`$serviceNew` reads `$current`). A method may call any export of
   the same library: a plain export runs inline, and a waiting export
   joins the running slice's queue. The restore is tested: without it, a
   waiting export that calls a JS method fails once its task goes on
   ("Cannot read properties of null"). The reset itself changed no test
   output in a scratch revert; it keeps a later reader of
   `$current` from taking host code for the calling task.
5. Waiting: if the dispatch set of `I.greet` waits (section 3.14.3 item
   4), every entry in it is a generator. The JS entry is then a
   `function*` that never yields. A JS method itself never waits.
6. Errors: a throw from the method, or a failed result check, is a JS
   exception in lsc code. It fails only the export call that called the
   method ("A JS method's throw fails only its call" below).
   1. In a plain export, it leaves the export call as it is.
   2. In a waiting export, the call's promise rejects with the same value,
      and the call's tasks are dropped. The scheduler goes on.
   3. A refused result that is a promise of any realm, most often an
      `async` method's, gets a handler that ignores its rejection
      (`$dropRefused`): the refusal already reports the error, and node
      would also report an unhandled rejection, or stop the process. The
      JS entry's `catch` does this for a result of any type: a primitive,
      a struct, a `List`, an interface value, or none. The handler goes on
      through the captured `Promise.prototype.then`, which refuses any
      other value before it reads anything, so a thenable's own `then`
      never runs. On a promise, `then` reads `constructor`, so a
      subclass's getter can run there; no lsc task is current then
      (item 4).
   4. The `.d.ts` JSDoc says so: "Each method must return a value of its
      result type, and never wait. A throw or a refused result fails only
      that call: a plain export throws it, and a waiting export rejects
      with it."
7. Values: lsc copies an interface value freely. Every copy of a
   JS-backed value shares one JS object and one snapshot. lsc does not
   cache a result: each call from lsc code calls the method again.
8. A JS-backed value can leave as a handle and come back. The handle
   rules are unchanged.
9. A value that looks like a handle (a frozen, null-prototype object with
   no own keys: `$looksLikeHandle`), such as a handle from another copy of
   the library, is refused before the adapter runs, with the section
   above's error: "expected a Greeter handle; a handle works only in the
   copy of the library that made it". The adapter of an interface with
   no fields and no methods would take it otherwise. Such an interface
   takes any other object, so a frozen, null-prototype object with no
   own keys is the one object it refuses.
10. A Proxy around a handle is now a JS object: `$looksLikeHandle` runs
    its `getPrototypeOf`, `isExtensible` and `ownKeys` traps. A Proxy
    whose traps forward to the handle looks like one, and gets item 9's
    hint. Otherwise the adapter runs its traps when it reads the fields
    and methods. A handle has none, so such a Proxy is still refused,
    with the adapter's error.
11. The `.d.ts`. A parameter of an interface that takes a JS object gets
    the handle type or an object type:
    ```ts
    export declare function hello(g: Greeter | { readonly name: string; greet(who: string): string; count(xs: readonly number[]): number }): string;
    ```
    1. A method's `List` parameter is `readonly T[]`: the list goes out
       frozen, so `xs.sort()` would throw.
    2. A method's interface parameter is the handle type only, since lsc
       sends a handle.
    3. A field or a method result of interface type gets the same
       either-or type. An interface whose object type is being written
       names only its handle type inside it.
    4. An interface with no fields and no methods gives `Greeter | object`.
    5. An export's result stays the handle type.
    6. The JSDoc on each interface says whether a parameter takes an
       object, and if not, why: "A parameter of this type takes no object:
       `Counter.bump` takes `mut self`."
    7. A field whose type admits `null` is optional in the object type,
       `readonly sub?: string | null`, since the adapter reads an absent
       one as `null` (item 2, step 2).
12. Cycles. An lsc value is finite, but a JS object can hold itself
    through an interface field (`interface Loop: next: Loop`). `$handleIn`
    keeps the objects whose adapters are running in `$adopting`, each with
    the interface it is adopted as, in a chain of null-prototype links. It
    refuses an object already there as the same interface: "loopN:
    l.next: the object holds itself; an lsc value cannot". Without this,
    the adapter would recurse until the stack overflows.
    1. Each pair of object and interface can appear once on a path, so a
       fixed object graph ends.
    2. One object reached as another interface is no cycle and passes:
       `root.owner = root`, where `Owned.owner` is a `Named`, gives
       `Named`'s adapter `root`, which reads only `name`.
    3. One object reached on two paths, as two fields, is no cycle and
       passes.
    4. A getter that returns a new object on each read is not caught.
       The adapter recurses until a `RangeError`, which rejects the call
       as any throw during the reads does (item 2).
    5. Each export call starts its own chain: the export's wrapper saves
       `$adopting`, clears it, and puts it back in a `finally`. So a host
       getter that calls an export with its own object, while an adapter
       of another call reads that object, gets the object adopted afresh,
       and the outer call's adoption is no cycle of the inner one.

**Decisions.**

1. Read each field and method once, at the export's entry, not at each
   call. lsc code then calls one fixed function per method, and a host
   that swaps `o.greet` during a call changes nothing. Both design reads
   on the PR agreed.
2. An interface that cannot take a JS object still builds, with a
   handle-only parameter, and the `TypeError` and the JSDoc name the
   reason. The code reviewer ruled this way. The reviewer
   preferred an opt-in, which needs a new annotation on interfaces, a
   language change; it can come later if the maintainers want it.

**The test** (`tests/node_interface_objects.rs`).

1. One host runs plain and under the poisoned prelude, against a library
   with `StatementVerifier`, a `Greeter` with a field and a list method, a
   `Fetcher` whose dispatch set waits, a `mut self` `Counter`, a `Logger`
   with no result, an interface result, a struct both ways, a struct
   with a list field as an argument, and a `toString` method. It checks:
   1. The app's verifier, each field and method read once, and each call
      made again (no cache);
   2. a method swapped during a call, and a frozen object;
   3. refusals: a built-in `toString` from `Object.prototype` and from
      `Function.prototype`, a `verify` planted on `Object.prototype` as a
      data member and as a getter, a `name` field planted the same two
      ways and one from `Function.prototype`, a function, a Proxy (its
      traps counted), a missing method, a bad field, `null`, a number,
      and an object that holds itself;
   4. result checks: a wrong type, a value out of the declared range, `1`
      and `new Boolean(false)` for a `bool`, a promise and a thenable (no
      `then` read), a value or a promise from a method with no result,
      and an `async` method that rejects, for no result, a `bool`, a
      struct and an interface value, which leaves no unhandled
      rejection;
   5. a throw through a plain export, and a `mut self` interface refused
      with its reason;
   6. re-entry into a plain and a waiting export, and a service made
      inside a method;
   7. a waiting export with a JS object and with an lsc implementation,
      and a throwing getter that rejects only its own call;
   8. a struct argument whose list field the host tries to write into
      and push onto, alone, in a list, and in a struct inside a struct:
      both are refused, and lsc's own list is unchanged after the calls;
   9. a waiting export's struct result whose lists are frozen copies, and
      a service made after a JS method returns, in the same step;
   10. one object reached as two fields, one object reached again as
       another interface (`root.owner = root`), field and method names
       that look like the record's keys (`o`, `g_x`, `m_x`), and an
       interface with no fields and no methods;
   11. a recursive struct result from a waiting export
       (`Node: kids: List<Node>`), whose lists are frozen copies at each
       level. A result 200,000 levels deep rejects only its own call, and
       the next call works.
2. `a_throwing_method_in_a_waiting_export_stops_the_scheduler` pinned the
   stop, for a throw and for a refused result. Since the change in "A JS method's throw fails only its call" it is
   `a_throwing_method_in_a_waiting_export_rejects_only_that_call` ("A JS
   method's throw fails only its call", Tests item 1).
3. A handle from a second copy of the library keeps the section above's
   hint, also for an interface with no fields and no methods.
4. `a_dependency_interface_keeps_its_names`: a dependency package's
   interface takes a JS object, and the wrong-interface message names the
   held value's interface as `pacific/shapes::Shape`.
5. The `.d.ts` test checks each parameter's object type, `readonly`
   lists, the handle-only types, and both JSDoc sentences. A second test
   compiles one interface per refusal reason and checks the reason in
   its JSDoc: a field, a `mut` parameter, a capability, a parameter type
   (`Bytes`, a union, a list of lists, a struct with a `Bytes` field) and
   a result type. No program reaches the other three reasons: "has no
   signature"; "has a type parameter", which the checker refuses in an
   interface; and "takes or returns `Self`", since the checker refuses
   such an interface as a value type.
6. `tests/node_interface_handles.rs`: its `Greeter` has a `mut self`
   method, so its 12 refusals now end "and Greeter takes no JS object:
   `Greeter.setPrefix` takes `mut self`".
7. `tests/golden_node.rs`: the poisoned prelude traps the record key `o`.
8. Scratch reverts, each of which fails the host test of item 1:
   1. struct arguments sent out as they are: the host's write and push
      both take, and lsc's `b.items` reads `1002399`, not `123`;
   2. no chain walk (`$jsOwnMember`): the built-in `toString` and each
      planted member pass;
   3. no `$dropRefused`: node stops the process on the rejection. With
      only the void and scalar calls kept, the struct result's case
      stops it;
   4. no cycle check: "Maximum call stack size exceeded". Without the
      interface in each link, `root.owner = root` is refused as a cycle;
   5. no handle probe before the adapter: a handle of another copy gets
      the adapter's error, and the empty interface takes it;
   6. no `$current` restore: `helloLater` rejects;
   7. a waiting export's struct result sent as it is: its list is not
      frozen;
   8. no `catch` around the result's copy in `$rootDone`: the deep result
      stops the library, and the next call rejects with "the runtime
      stopped after an earlier runtime error".
9. Without the `$current` reset (a scratch revert), the host test
   of item 1 printed the same lines, the service made inside a method
   included.

**Not in this task.**

1. A `mut self` method on a JS object.
2. A JS method that waits: a promise that lsc awaits. Since M3, a
   requirement that lists `task` takes one ("A JS method that returns a
   promise" below).
3. A JS object inside another type: `List<I>` or a struct field.
   `I | null` as a parameter takes one since M2-types ("Unions and `null`
   across a library export").
4. A per-call rejection for a JS method's throw in a waiting export was
   the first item here. It is done in the next section.

## A JS method's throw fails only its call

Task of Oct 10 2026. The reviewer ruled for it in the
design read of the PR.

**Scope.** Until this task, a JS object's method that threw inside a
waiting export stopped the library's scheduler. That call rejected, and so
did every pending and later waiting call, until the host loaded the library
again. The failure case: a host passes a verifier that throws on a
malformed key, and one bad input from a peer breaks every later call. A
throw from host code is neither a runtime bug nor a stack overflow in the
scheduler, which are what the stop is for.

**Takeaways.**

1. A JS object's method that throws, or returns a value that fails its
   check, inside a waiting export fails only the export call whose task
   called it. The promise rejects with the thrown value itself, as a plain
   export throws it, and that call's tasks are dropped. Every other call,
   pending or later, runs on.
2. Every other exception in a step still stops the runtime ("Slice T5",
   design item 4.3).
3. A host's promise hook that runs inside a waiting export's resolve call
   now runs with no lsc task current, as a JS method does.

**Design** (`$Fault`, `$jsFault`, `$failing`, `$join`, `$unqueueRoot` and
`$runSlice` in `src/jsgen-runtime-tasks.js`; `$rootFault` and `$rootDone`
in `src/jsgen-runtime-library.js`; `js_entry` in `src/jsgen/objects.rs`).

1. The JS entry's `catch` throws `$jsFault(c, e)`. `c` is the task that
   was current when lsc code called the method (the entry saved it before
   it cleared `$current`).
   1. With no task (`c` is `null`: a plain export, or an export that host
      code called), `e` leaves as it is, so a plain export's caller still
      gets its own value back.
   2. Inside a task, `e` leaves inside a `$Fault`: a record with a private
      brand, whose class prototype has a `null` prototype and is frozen,
      as `$Task`'s is. It reads nothing from `e`, and it never reaches the
      host.
2. Only the host's method and the result's checks run inside the entry's
   `try`, and neither touches the scheduler. The checks read the result
   and build fresh lsc values, and `$adopting` is put back by its own
   `finally`. So a `$Fault` does not mean torn scheduler state, which is
   the reason for the stop.
   1. A stack overflow inside the `try` fails only that call too, as an
      overflow in a result's copy already does ("Slice T5", design item 5).
   2. An overflow in the `catch` itself (in `$dropRefused` or `$jsFault`)
      leaves unwrapped and takes the abort path, which fails closed.
3. The throw unwinds the task's frames as any exception does. A frame's
   `catch` calls `$failing`, which now marks only the frame's root call as
   failing (`$Root.failed`). Each join in the frame's `finally` then
   returns at once for that root (`$join`, `$joinWait`).
   1. Before, `$failing` set the runtime-wide `$failed`, so every later
      join of every call returned at once. A call that survived would then
      end a task with unjoined children, and `$finish` takes the abort
      path for that.
   2. `$failed` is now set only when the runtime stops: `$runSlice`'s
      abort path, a library's `$stopNow`, a program's `$dieWith`, and the
      walk's failed return in jsgen-runtime-fs.js.
4. `$runSlice` catches a `$Fault` around each step. Any other exception
   goes on to the `catch` around the slice, which stops the runtime as
   before. For a `$Fault`, it resets `$current` and `$stepArgs`, then
   `$rootFault(t.root, value)`:
   1. `$unqueueRoot` takes the call's tasks out of the run queue and keeps
      the others in order;
   2. the call's live tasks are dropped, as `$rootStuck` drops a
      deadlocked call's;
   3. the call's promise rejects with the thrown value, one microtask
      later, as every rejection does (`$deliver`).
   Then the slice goes on with the next task.
5. Why one call is enough (the reviewer's point 1.6.3). No value
   that could wake a task crosses from one root call to another (the payload walk of "Interface values
   across a library export"), and each service belongs to
   one root. So everything the throw leaves half-done belongs to the
   failing call:
   1. `$waitTask`'s fast path runs a plain task inline, with `$current` set
      to that task. A throw there leaves that task counted live and
      `$current` on it. Both belong to the failing call, and the drop
      resets both.
   2. A service runner that calls the method runs in the service's root,
      which is the root of the task that called the service.
6. A program has no export, so it adopts no JS object, and no `$Fault`
   reaches its scheduler. Its `$rootFault` (`src/jsgen-runtime-host.js`)
   throws the value on, so one would take the abort path.
7. `$rootDone` clears `$current` before it settles a call. The resolve
   call can run a host's promise hook (`async_hooks`), and the root task's
   step is still running then. Without the reset, an export that the hook
   called saw that task as current, and a JS method it reached threw a
   `$Fault` to the hook instead of the hook's own error.

**Decision.**

1. The call rejects with the thrown value itself, not with a new
   `Error` that names the export and keeps the value as its `cause`.
   1. A plain export throws the value as it is ("throw passes through"),
      and a throwing getter in a waiting export's argument checks rejects
      that call with its own error (`$rejected`). So one rule covers all
      three: what the host's code threw for a call comes back to that
      call's caller.
   2. Nothing is read from the value, so no getter or `Proxy` trap runs in
      the scheduler's path.
   3. The cost: the rejection does not name the export. A refused
      result's `TypeError` names the method ("Greeter.greet: result:
      expected a string").
   4. The reviewer's sketch put the brand on an `Error` with the
      value as its `cause`. Here the brand is on the record that carries
      the value through the scheduler, and `$runSlice` takes the value out
      before the rejection.

**Tests** (`tests/node_interface_objects.rs`).

1. `a_throwing_method_in_a_waiting_export_rejects_only_that_call`, plain
   and under the poisoned prelude, once for a method that throws and once
   for a result that fails its check:
   1. a JS method that `spinGreet` calls starts the failing call from
      inside `spinGreet`'s first step, so the two calls share one slice.
      The poisoned run needs that: node runs no `setImmediate` callback
      under it. The host pins the `performance.now` that the library
      captures, so that slice (89 steps) ends at its 1,000-step cap. With
      the real clock, a loaded host passed 5 ms by step 64, the slice
      ended there, and node's own `processImmediate` threw on stderr.
     The failing call rejects with the thrown value itself
      (`===`). `spinGreet`'s tasks were queued when the throw came, and its
      `await:` block joins its two tasks after it, so it resolves;
   2. a later call resolves;
   3. `greetTask` calls the method in a plain task that its wait runs at
      once (`$waitTask`'s fast path). A later `await:` block still joins
      its tasks;
   4. `greetBoth` calls the method beside a queued task that would call it
      again. The queued task never runs, so the host sees one call;
   5. `fetchBoth` reaches a throwing method through a waiting dispatch
      set, whose JS entry is a generator; the next call works;
   6. a plain export still runs.
2. `a_promise_hook_inside_a_step_calls_an_export_as_a_host_call`, plain
   only: under the poisoned prelude, node's own `createHook().enable()`
   pushes onto an array through the poisoned `Array.prototype`. A
   `promiseResolve` hook runs inside the resolve of `helloLater`'s promise
   and calls the plain `hello` with a throwing object. The hook gets the
   thrown value.
3. The `.d.ts` test checks the new JSDoc sentence.
4. Scratch reverts, each of which fails one of these tests:
   1. `$failing` sets the runtime-wide `$failed` again: `spinGreet` rejects
      with "a task ended with an unjoined child task", and every later
      call rejects as stopped;
   2. the entry throws the value as it is: the old stop;
   3. no `$unqueueRoot`: the host sees `greetBoth`'s queued call too
      ("second;first;");
   4. no `$current` reset in `$rootDone`: the hook gets another value.
5. No test sees the drop of the live count alone: the stuck check right
   after the step makes the same drop. It stays, so `$rootFault` does not
   depend on that check.

## Capabilities across a library export

Frontend milestone M3.

**Scope.** Until now a library export could take no capability but `task`
(J2 slice C1, decision 10), so library code could not sleep, time out,
read the clock, draw a random number or log. A browser frontend needs all
of these.

**Takeaways.**

1. A `pub fn` that lists `clock`, `random`, `log`, `log.stdout` or
   `log.stderr` takes one more parameter, first: a capability object. Any
   other capability but `task` stays a compile error that names it.
2. The library then exports `caps(grant)`, which makes the object:
   `stamp(caps({ clock: true, random: true }), "a")`. Its `.d.ts` declares
   `Caps<K>` nominally, and each export's parameter names what it needs:
   `stamp(caps: Caps<"clock" | "random">, label: string): string`. A
   larger grant fits a smaller parameter; a smaller one is a type error.
3. The export checks the object before anything else. A plain export
   throws a `TypeError` for one this copy of the library did not make, or
   one that grants too little ("stamp: caps: the capability object does
   not grant `random`"); a waiting export rejects with it.

**Design** (`src/jsgen-runtime-timers.js`; "Capabilities across a library
export" in `src/jsgen-runtime-library.js`; `capabilities::check_export`
and `write_caps` in `src/jsgen/capabilities.rs` and `src/jsgen.rs`).

1. `caps(grant)` reads `grant`'s own keys by descriptor, so it runs no
   getter (a `Proxy`'s traps run, before any call). Each value must be
   `true`. `task` is refused as needing no grant; `fs`, `net` and the
   rest as not crossing yet; any other name as unknown. `log` grants
   `log.stdout` and `log.stderr` too. The object is frozen, has a `null`
   prototype and no own property, and holds its grant in a private field
   of a stamp class, as a handle does, so another copy of the library
   cannot read it and `#grant in c` runs no trap.
2. Authority stays per call. A program's operations check the root that
   `main` was granted (`$clockHeld`, `$randomHeld` in
   `jsgen-runtime-caps.js`). A library's check is the export's
   (`$capsIn`), and its hooks do nothing: the checker lets a function use
   a capability only when its callers up to the export list it.
3. The clock, random and timer operations, and the host-operation
   counting, moved from `jsgen-runtime-caps.js` to
   `jsgen-runtime-timers.js`, which both builds carry. Each build defines
   four hooks: `$clockHeld`, `$randomHeld`, `$randomSource` (a program's
   captured `randomFillSync`; a library's captured
   `crypto.getRandomValues`, at most 65,536 bytes a call) and
   `$timersArm`.
4. A program arms its one timeout only when it has nothing else to run
   (`$hostIdle`). A library returns to its host after every slice, so
   `$timersArm` arms one captured `setTimeout` for the head of the timer
   list whenever the head may have changed, and its callback fires the due
   timers and runs a slice. A timer that leaves the list takes a timeout
   armed for it along. A timed receive (`ch.receive(timeout_ms:)`) arms
   its own timeout, which sits on a list while armed (`$recvTimers`). A
   call that fails (`$rootFault`) drops its timers and stops its
   receives' timeouts (`$timersDrop`), and a runtime that stopped
   (`$unusable`) stops them all (`$timersStop`, from `$flush`), so no
   timeout outlives its call and a node host exits once its own work is
   done.
5. `clock.nowMs` is the captured `Date.now`. A library's `monoMs` and
   `monoNs` read the scheduler's clock, the captured `performance.now`, in
   milliseconds with a fraction: `monoMs` cuts it to whole milliseconds,
   `monoNs` is it times 10^6, cut. A browser coarsens it (High Resolution
   Time allows 100 µs or coarser without cross-origin isolation, 5 µs or
   coarser with it).
6. `log`/`log.info` make one call of the captured `console.log` per line, and
   `log.warn`, `log.error` and `log.debug` one of `console.error`: the text
   through `%s`, so a `%` in it is no directive, as plain non-waiting
   statements (never returning `IoError`). On node too: node's console absorbs
   each write's error, a later `EPIPE` from a closed pipe included, so a write
   never ends the host, where a write of `process.stdout` (a library's `print`,
   dev builds only) would. A console that throws at the call fails that call.
   The remaining gap: an error the console absorbs does not reach the host's
   exit status (unlike a program's lost log line, which fails the run); a host
   sink for `log` would close that. (Historical note:
   when this slice shipped, it also covered `log.out`, `log.err`, `log.outBytes`
   and `log.errBytes`, passing bytes as a `Uint8Array` copy with an `IoError`
   gap against L3.2 and a newline/array-display gap on console; those old names
   are now compile errors, log lines no longer return `IoError`, and raw byte
   writes moved to `stdio.output.write`/`stdio.error.write`, which are program
   `Stream`s rather than library exports — see
   `docs/upgrading/next/old-log-writes-and-waited-log-lines-are-errors.md`.)
7. `caps`'s `.d.ts` infers the grant from the argument's own `true` keys,
   and `NoInfer` keeps a call's expected type from widening it:
   `caps<const K extends $CapsName>(grant: { readonly [P in K]: true }):
   Caps<NoInfer<K> | ("log" extends NoInfer<K> ? "log.stdout" |
   "log.stderr" : never)>`. So `stamp(caps({ clock: true }), "a")` is a
   type error when `stamp` needs `random` too, inline or stored, and an
   optional key grants nothing. It needs TypeScript 5.4 (`NoInfer`).

**Decisions.**

1. A capability object made by the library, not the host's own
   implementations and not ambient authority: least
   authority, per call, with no authority the host lacks.
2. A library's `getRandomValues` that throws (node's does under a host
   that patched `Array.prototype[Symbol.iterator]`, as the poisoned
   prelude does) fails only the call whose task drew the bytes, as a JS
   method's throw does; a plain export throws it. A console that throws
   (node's does under the poisoned prelude, on `Function.prototype.call`)
   fails a `log` write's call the same way. L3.2 (errors work)
   types each `T | IoError` and gives a program's failure as its
   `IoError`; a library's still fails the call as here, until the
   library build has an `IoError` of its own (a follow-up).
3. `log` goes to the console, not `process.stdout`, on node too,
   so a write never ends the host. The
   console is text, so bytes show as a `Uint8Array`. A host sink, such as
   a grant of `log: { out, err }`, can come later without a break: `log:
   true` keeps its meaning.

**Limits.**

1. Under node's poisoned prelude node runs no timer callback, and a
   library cannot block in `Atomics.wait` as a program does, so a
   library's sleep never ends there.
2. An export named `caps`, or an exported type named `Caps`, beside an
   export that takes a capability object is a compile error that says to
   rename it. A parameter named `caps` keeps its name; the object's is
   `$caps` in the `.d.ts`.

**The tests.** `tests/node_library_caps.rs` runs a library under a node
host, plain and under the poisoned prelude: the object's shape, each
refusal of `caps` and of an export, another copy's object, `log` to
standard output and standard error, a sleep, a `within` that stops a 60 s
sleep, and a call whose JS method throws while another of its tasks
sleeps 60 s, which must not keep node alive. It also checks the `.d.ts`
and the compile errors. `tests/compiler_lsc_n13/libraries/caps-*.lsc`
held lsc to the same module and `.d.ts` while tests/compiler_lsc_n13.rs ran
them; that test is gone.

## A JS method that returns a promise

Frontend milestone M3. Until now a
JS object's method had to return at once (item 5 of "A JS object as an
interface value"): a promise failed the call. A browser host's `fetch`, or
any `async` method, could not meet a requirement.

**Takeaways.**

1. A requirement that lists `task`, as `fn fetch[task](self, path:
   str) -> str | IoError`, may be met by a JS method that returns a
   promise. The `.d.ts` offers both: `fetch(path: string): string |
   Promise<string>`.
2. lsc code calls such a requirement with `<=`, through an interface or a
   generic bound, as it calls any operation that waits.
   Without it the call is a compile error: "`Host.fetch` waits for the
   host; write `x <= host.fetch(...)`".
3. In an interface that takes a JS object, such a requirement's result
   must have an `IoError` member, since a host's promise can fail: `T | IoError`, or `null | IoError` for no value. Without it
   `lsc build --target node` of a library is a compile error at the
   requirement, with the line to write. Programs and other targets build
   as before.
4. A rejection, or a throw from the method, comes back as that
   `IoError`. Its message is the reason itself when that is a string, or
   the reason's own data `message` when that is a string, else a fixed
   one ("the host's promise rejected", "the host's method threw").
5. The calling task waits for the promise as for a host operation: no deadlock check takes it as stuck, a stop (`within`,
   `cancel`) ends the wait at once, and a call that fails drops it. The
   host's work goes on, and its result is ignored.

**Design** ("Awaiting a host's promise" in
`src/jsgen-runtime-library.js`; `host_entry`, `host_wait_error` and
`host_result` in `src/jsgen/objects.rs`; `requirement_call` in
`src/check.rs`; lsc's `jsHostEntryBody` and `jsHostWaitError` in
`compiler/lsc/js.lsc`).

1. The JS entry of a requirement that lists `task` is a generator that
   calls the method through `$hostCall`, with no lsc task current, as
   every JS entry calls one. Its dispatch set waits (`fact_direct`), so
   every function that calls it is a generator too.
2. `$hostPromise` takes the result as a promise to wait for
   only when its prototype is the captured `Promise.prototype`, it has no
   own `constructor` or `then`, and `Promise.prototype.constructor` is a
   data property that holds the captured `Promise`. Then `await r`, in the
   runtime's own `async` function `$hostAwait`, attaches its reactions
   inside the engine and, for a real promise, reads no `then` and no
   species. An object that passes the checks but is no promise (a `Proxy`
   of one, or `Object.create(Promise.prototype)`) is awaited as any value
   is: `await` reads its `then`, host code that runs with no lsc task
   current, and its outcome is the wait's. A promise of a subclass or of
   another realm (the captured `then`'s brand check), or one that fails a
   check, fails the call with a `TypeError`; the first two say to return
   `Promise.resolve(p)`. Any other value is a plain result.
3. The wait is a `$HostWait` on the `$hostWaits` list, counted by
   `$hostStart` and `$hostEnd` as a timer is. A stop runs
   `$hostWaitCancel`; `$rootFault` runs `$hostWaitsDrop`. A settlement
   that comes after either finds the wait's task `null` and is ignored.
4. The settlement runs in the promise's own microtask, outside any slice.
   It sets the task's input and `$enqueue`s it, which schedules the next
   slice (`setImmediate`, or M1's `MessageChannel`). The task never
   resumes inside that microtask, so a loop over promises that are
   already fulfilled still lets the host's timers and events run between
   its steps. If scheduling throws (too little stack, or a host broke the
   `postMessage` the runtime took at load), the runtime stops as an abort
   does: every pending call rejects at once, and a channel opened for the
   slice closes (before, the call stayed pending and the open port
   kept the host alive).
5. The value, plain or fulfilled, is checked against the success type as
   a plain JS method's result is, with no lsc task current; an object
   where lsc takes a primitive fails with "expected a string or a promise
   of one, not an object". A requirement with no value takes `undefined`
   or `null`.

**Decisions.** The design's answers are tentative (Nov 5); each
holds until it is confirmed or reversed.

**Limits.**

1. Under node's poisoned prelude node runs no `setImmediate` callback, so
   only calls whose methods return at once run there.
2. `lsc fix` writes the `<=` and the `IoError` member (M3's third PR,
   after the errors work's S9), but not what handles the `IoError`
   where the code calls the requirement, nor a dependency's requirement.
   A call of the requirement takes its `<=` (the `missing-wait` fix,
   `add_missing_waits`), and so do the calls of each function that then
   waits. In a program built for node or js (a `.node.lsc` or `.js.lsc`
   source, or `// targets:` lines that name one), the requirement gains
   its `IoError` member, and an implementation with no result declares
   `-> null` (the `host-io-error` fix, src/fix/host_results.rs):
   `tests/m3_fix_host_waits.rs`.
3. A `DOMException` reason gives the fixed message: its `message` is a
   getter on its prototype, which the runtime does not run.

**The tests.** `tests/node_host_promises.rs` runs a library under a node
host, plain, under the poisoned prelude, and with only node's callback
dispatch put back: a promise that fulfils, rejects, or never settles; a
throw; a thenable, a subclass's promise, another realm's and one with its
own `constructor` or `then`; a value that fails its check; two waits in one call and
twenty calls at once; a `within` that stops a wait, before and after the
promise rejects; a failed call whose wait settles later; and a loop over
fulfilled promises that a host timer interrupts. No run sees an unhandled
rejection. It also checks the `.d.ts` and both compile errors.
`tests/compiler_lsc_n13/libraries/host-promise*.lsc` held lsc to the
same module, `.d.ts` and errors while tests/compiler_lsc_n13.rs ran them;
that test is gone.

## Unions and `null` across a library export

Unit frontend M2-types, in
two PRs: unions and `null`, then `$type`, struct constructors and
unions of structs (items 9 to 12).

**Scope.** A downstream app's TS and React frontend imports libraries built with
`lsc build --target node`. Until this change, every union at an export
was a "not yet" build error, `str | null` included, so a lookup that
can miss could not be exported. A union now crosses as a parameter, a
result (plain or waiting), a struct field, a list element, and a JS
object's method parameter or result.

**Takeaways.**

1. A union crosses untagged, as lsc holds it. `null` is JS `null` both
   ways, and `undefined` is refused, except in one place: a field of an
   interface read from a JS object reads an absent or `undefined` value
   as `null` when its type admits `null` ("A JS object as an interface value", item 2). Each other member crosses as it does
   alone, with its own checks and copies: a ranged `int` member is checked
   against its range, a struct member is brand-checked and rebuilt by
   `$check_<Name>`, a list member is copied in (and sent out frozen from
   a waiting export or to a JS method, as a list alone is), and an
   interface member goes out as a handle and comes in as a handle or a JS
   object.
2. One test of each member's JS class picks the member of an incoming
   value: `typeof` for a number, a bigint, a boolean and a string,
   `=== null`, `$isArray` for a list, the struct's brand, and, last,
   `typeof v === "object"` for the interface member. So a union has at
   most one member of each class. A `float64 | int32` (both numbers),
   two lists and two interfaces are build errors that name both members
   and say what to write instead (`wrap one in a struct`, or `return one
   from another export`). Each struct is a class of its own, told apart
   by its brand, so a union may have several struct members (item 10).
3. An interface member may stand beside any other members, but only at
   the top of a parameter or result: not in a struct field or a list
   element. A value that is an object and no other member's class
   goes to the interface's handle and JS-object checks, so `either(3)`
   lists every member, and `either({})` names the missing method. So a
   hand-made object, or a struct from another copy of the library, meant
   as a struct member, goes to the interface too: it is refused, unless
   it has the interface's methods.
4. A value of no member's class throws `TypeError: pick: x: expected a
   string, a boolean, an integer number or null`. A value of a member's
   class that fails that member's own check gets that member's message,
   such as `out of range` or `expected an integer number`.
5. A built-in error struct (`TimedOut`, `IoError` and the rest) is not the
   library's own, so it cannot cross. The message says to declare the
   library's own struct or `error struct` with the fields the host needs.
6. An error is a value. `pub fn open(ok: bool) -> Greeter |
   OpenFailed` returns the `OpenFailed` struct, and a waiting export
   resolves with it. Neither throws or rejects.
7. The `.d.ts` spells each union as TS does: `string | null`,
   `(string | null)[]`, `Promise<bigint[] | null>`, and `Greeter | {
   greet(who: string): string } | null` where a JS object may stand for
   the interface. `tsc --strict` accepts it, and refuses `half(undefined)`
   and a call with an un-narrowed `Greeter | OpenFailed`.
8. An interface whose methods take or return such a union, or whose
   fields hold one, now takes a JS object. Before, it refused one and its
   JSDoc said why.
9. `$type`. Every struct's prototype has one getter, `$type`, which
   gives the type's name as the `.d.ts` spells it, as `"Point"`. The
   `.d.ts` gives each struct `readonly $type: "Point";`, so TS narrows a
   union of structs with `switch (r.$type)` or `r.$type === "BadPoint"`.
   It is for narrowing only: the boundary admits a struct by its brand.
   A struct's own keys stay its fields, so `JSON.stringify`,
   `Object.keys` and spread are as they were, and a spread copy has no
   `$type` (and is no struct: an export refuses it). Beside a handle,
   which has no `$type`, TS narrows with `"$type" in r` or `"message" in
   r`. The getter gives `undefined` on any object that is not a struct,
   and on a primitive, `null` or `undefined` receiver.
10. Unions of structs. `Circle | Square` and `Point | BadPoint` cross: the
    brand picks the member, and `$type` tells TS which it is.
11. Constructors. Each `pub struct` the boundary reaches (from an
    export's signature, a struct field, a list element, a union member
    or a JS object's interface) is also exported as a function of its
    own name that takes one object of fields by their `.d.ts` names:
    `Point({ x: 1n, y: 2n })`. It refuses a non-object and a promise
    (`$jsObject`); reads each field once, in declaration order, as the
    host's code would (a getter runs once, an inherited field is found);
    checks it as an export's parameter is checked (`Point.y: expected a
    bigint`, `Point.y: out of range`, `Line.from: expected a Point
    value`); refuses a field the object gets from `Object.prototype` or
    `Function.prototype` (`$jsOwnMember`); ignores other keys; and makes
    the struct with `$make_<Name>`, so lists are copied. A field that
    `js_field` renames is `$constructor`, `$then` and so on, in the
    constructor as in the interface. A struct that is not `pub` crosses
    but has no constructor: only the library makes it.
12. The `.d.ts` gives each struct field `readonly`, since a struct is
    frozen, and each constructor as `export declare function
    Point(fields: { readonly x: bigint; readonly y: bigint }): Point;`,
    beside the interface of the same name. `tsc --strict` refuses
    `p.x = 3n`, a missing field, a plain `{ x: 1n, y: 2n }` where a
    `Point` is due, and `L.MySecret` for a struct that is not `pub`. The
    build refuses `pub struct then`, whose constructor would make the
    module a thenable. No function can share a constructor's name: the
    checker refuses a function named as a type.
13. Names TypeScript reserves. A struct the boundary reaches,
    `pub` or not, fails the build when its name is in `TS_UNNAMABLE`,
    measured with `tsc --strict` 5.9.3: a word JS reserves outside strict
    mode (`delete`, `default`, `class` and the rest), one of TS's own type
    names (`string`, `number`, `any` and the rest: `interface string` is
    TS2427), or a type operator (`keyof`, `readonly`, `unique`, `infer`).
    A word reserved only in strict mode, such as `static` or `eval`, is a
    name a declaration file may use, so it builds. The message: "struct
    `delete` cannot cross a node export: TypeScript reserves the name
    `delete`, so the library's `.d.mts` could not declare its type; rename
    the struct". A `pub fn delete` is exported through an alias. A struct
    could be too (`L.delete` is a type a host can write), but each such
    struct would need a second, hidden name in the declarations; renaming
    the struct is simpler.
14. List parameters are `readonly T[]`. An export's `List`
    parameter, alone or as a union member, and a list field in a
    constructor's object, are `readonly string[]` and `readonly (number |
    null)[]`, since the boundary copies each list and never changes the
    caller's array; a TS caller may pass a `readonly string[]` or a
    `ReadonlyArray<string>`. Results and a struct's interface keep `T[]`.

**Code.** src/jsgen.rs: `union_problem`, `union_interface`, `union_ts`
and `emit_union_check`, which `emit_value_check`, `emit_list_check` and
`emit_struct_check` call; `ts_type`; `write_export`, whose result goes
out through `result_out`; and `write_boundary_structs`, which writes
`$type` and calls `write_struct_constructor`. src/jsgen/objects.rs:
`crosses`, `holds_list`, the union arm of `value_out`'s helper,
`result_out`, `param_in_ts`, `value_in_ts` and `interface_in_ts`; and in
src/jsgen.rs `ts_param_type` and `ts_unnamable_struct`.
src/jsgen-runtime.js: `$Struct`'s `$type`. lsc has the same in
compiler/lsc/js.lsc (`jsUnionProblem`, `jsUnionInterface`,
`jsUnionCheck`, `jsResultOut`, `jsStructConstructor`, `jsParamInTs`,
`jsTsParamType`, `jsTsUnnamableStruct`).

**Tests.**

1. `tests/node_export_unions.rs`:
   1. `unions_cross_from_js` calls the library
      tests/compiler_lsc_n13/libraries/unions-library.lsc from JS with
      good and bad values: parameters, results, struct fields, list
      elements, an interface member beside `null`, a struct and a string,
      a JS object whose methods take and return unions, and waiting
      exports. It pins 64 lines of output.
   2. `the_dts_spells_each_union` checks the `.d.ts` lines.
   3. `the_dts_type_checks_under_tsc_strict` type-checks a TS host against
      the `.d.ts` under `tsc --strict`, with `@ts-expect-error` on the
      calls TS must refuse. It takes its `tsc` from
      `tests/support/tsc.rs`, and skips with a line when there is none.
   4. `structs_cross_from_js`, `the_dts_gives_constructors_and_type` and
      `the_structs_dts_type_checks_under_tsc_strict` do the same for
      tests/compiler_lsc_n13/libraries/structs-library.lsc: constructors
      with good and bad fields (a getter read once, an inherited field, a
      field planted on `Object.prototype`, a list the caller changes
      after), `$type` on results, spread copies, two-struct unions,
      waiting results, and a JS object that returns a struct. It pins 49
      lines.
   5. `refusals` builds each tests/compiler_lsc_n13/libraries/
      refuse-union-*.lsc, refuse-struct-then.lsc and the
      refuse-struct-reserved, -default and -ts-type libraries and
      checks its message; `pub struct static` builds.
2. `tests/compiler_lsc_n13.rs` (gone from main; no test in compiler/lsc
   names these libraries today): lsc wrote the same `.mjs` and `.d.ts`
   for unions-library, structs-library and the four libraries that were
   refusals (union-param, union-return, nullable-field and
   union-two-structs), and the same first error line for each refusal.
3. `tests/node_boundary.rs`: the struct prototype's one key is the `$type`
   getter.

**Not in this task.**

1. An interface member in a struct field or a list element.
2. A nested list in a parameter, alone or in a union, as before.
3. `readonly` on a list that goes out frozen (a waiting export's result),
   and the "must not wait" hint for a JS method that returns a union: the
   review of the unions-and-`null` change, items 3 and 4.
4. A `null` parameter (`pub fn f(x: null)`), which is refused while a
   `null` result crosses.

## Foreign values: `js.Value` and JS function fields

Unit R2, lsc only.

**Scope.** A JS host hands a LightScript library values it has no type
for: DOM nodes, events, the host's own objects, and the host's callbacks.
`js.Value` holds any such value unchanged, and an interface read from JS
may now have a field that holds a JS function, which LightScript calls.
Neither needs npm: they serve any JS host, a page's own DOM code among
them.

**Takeaways.**

1. `js.Value` is a built-in type: no import, and a module bound as `js`
   does not change it. It is any JS value but `null` and `undefined`;
   `js.Value | null` reads both as `null`. It is the raw value in the
   output, never boxed, so it keeps its identity: an export, a struct
   field, a list element and a JS method's result all give back the same
   object (`===`).
2. Only a program checked or built for a JS target holds one (`js`,
   `node` or `dom`: a `.js.lsc`, `.node.lsc` or `.dom.lsc` file, or a
   build with `--target`). Elsewhere naming it is an error: "`js.Value` is
   a JS value, and target `native` has none: name the file
   `<name>.js.lsc`, or build with `--target js`".
3. LightScript passes a `js.Value` on, binds it, holds it in a struct, a
   `List` or a `Map` value, and tests it with `== null`, `!= null`, `is`,
   `:=` and `?:`. `==` against anything but `null`, ordering, `print`,
   `debugText`, `log`, `${}`, a field read, a method call, a map key
   and a set element are compile errors, each with a `help:` line that
   says what to write instead.
4. Beside `js.Value` a union holds only `null`, structs and interfaces,
   whose JS values carry LightScript's own stamp. A string, a number, a
   boolean, an array or a function could be the `js.Value` too, and a
   union with a tuple, `Map`, `Set` or `Bytes` is copied as a container
   where it is bound, which would copy a JS array that is the `js.Value`.
   So `js.Value | str` is an error, and `js.Value | IoError` is fine.
   Coming in, `null` and `undefined` go first, then each stamped member's
   test (an interface member takes a handle only), and anything left is
   the `js.Value`. A struct this program sent out that comes back as a
   `js.Value` is still that struct: a union with it reads it as one.
5. The `.d.mts` type is `NonNullable<unknown>`, TypeScript's `{}`, not
   `unknown`: the boundary refuses `null` and `undefined`, so the type
   says so.
6. A field of an interface may be a function type, `on_change: (bool) ->
   null`, or one beside `null`, `on_name: ((str) -> str) | null`,
   only in a JS-target program. The field holds the host's function as it
   is, checked to be a function when the object is adopted; as R1 reads
   any field that admits `null`, an absent or `undefined` `| null`
   function field reads as `null`. The earlier rule
   stands everywhere else: a function type is still only a block
   parameter.
7. `p.on_change(true)`, `f = p.on_change` then `f(true)`, and `if g :=
   p.on_name: g(x)` call it. The call needs no capability: holding the
   function is the authority to call it. Its arguments go out
   as a JS method's do, its result is checked as a JS method's is, and a
   throw fails the call as a JS method's throw does (`$jsFault`). `this`
   is `undefined`. A `-> null` function's result is ignored, as
   TypeScript's `void` lets a function return anything: a promise an
   `async` callback returns is dropped, and its rejection is the host's
   to handle.
8. A JS function fits `js.Value`, so it passes on unchanged: an export
   that returns `p.on_change` returns the host's own function.
9. R2 names no UI framework's type. A framework's node type, such
   as a LightScript renderer's, can be `pub type Node = js.Value` in its
   own module, as the test's `view` module is, or a type of its own.

**Design** (compiler/lsc: `Env.jsValue`, `jsValueUnion`,
`interfaceFieldType` and `fits` in types.lsc; `foreignClosure` and
`foreignCall` in blocks.lsc; `foreignFieldType` and the refusals in
typer.lsc; `jsForeignUnionCheck`, `jsForeignCall` and `jsFunctionInTs` in
js.lsc; `foreignCall` and `memberTest` in js_gen.lsc).

1. A `js.Value` is kind `JsValue`, interned on first use. Its JS class is
   `jsvalue`, which has no test of its own: `memberTest` tests the other
   members and negates, and refuses a union where another member is a
   class a JS value can have (an inferred union the checker did not see).
2. A function type in an interface field resolves to a closure type
   whose literal is `foreignClosure()` (-4), apart from a block's (-2)
   and a receiver block's (-3). The checker types a call of one as a
   block parameter's call (`foreignCall`), and records
   `ForeignField|<interface>|<field>` or `ForeignCall` for js_gen.
3. js_gen calls one helper per function type, `helper(f, what, a0, ...)`:
   `$apply(f, undefined, [...])` with `$current` saved and cleared, each
   argument through `jsValueOut`, an interface argument as a handle, and
   the result through `$jsPlainResult` and `jsValueCheck`, as a JS
   method's entry does.
4. The `.d.mts` writes a function field as `(a0: A) => R`, `=> void` for
   `null`, its parameters as a JS method's.

**Tests.** `tests/node_js_values.rs`, against lsc: identity through an
export, a struct, a list and a JS method; a props callback called and
passed on; `null` and `undefined`; the `.d.mts` under `tsc --strict`; and
the compile errors (a native file, `==`, `print`, `log`, `${}`, a
field read, a method call, a map key, a union with `str`).

**Not in this unit.** A LightScript closure or block given to JS as a
JS function; a function type that takes or gives a function; camelCase
field names.

## `Bytes.text`

1. `b.text()` returns `str | Utf8Error`, as on native. Native's source
   of truth is `@lsc.bytes.valid_utf8` (`runtime/bytes.lsc`) and the
   `Method::BytesText` arm of `src/codegen/processes.rs`.
   1. Valid UTF-8 gives the string with those exact bytes.
   2. Any invalid input gives `Utf8Error(message: "invalid UTF-8",
      validUpTo: n)`, where `n` is the offset of the first byte of the
      sequence that is not valid (`$utf8Error`, native's
      `@lsc.bytes.valid_up_to`). `b.text()` never replaces a bad byte
      with U+FFFD; `b.textLossy()` does, one per maximal invalid subpart
      (`$bytesTextLossy`, native's `@lsc.bytes.lossy_text`).
   3. Invalid means: a stray continuation byte, a lead byte outside
      C2..F4, an overlong form (C0, C1, E0 80..9F, F0 80..8F), a surrogate
      (ED A0..BF), a value above U+10FFFF (F4 90..BF, F5..FF), a bad
      continuation, or a sequence cut off by the end.
2. `$bytesText` (`src/jsgen-runtime-bytes.js`) decodes by hand with the
   same automaton. It uses no `TextDecoder`. It builds the string with the
   `String.fromCharCode` captured at load, through `$apply`. `$utf8Error`
   builds a frozen null-prototype struct, branded `Utf8Error`.
3. Tests.
   1. `tests/programs/node-bytes-text.lsc` covers each class above, with
      native's output as its expected lines.
   2. A scratch sweep of 1,482,752 inputs gave byte-identical output on
      native and node: every 2-byte input, every 3-byte input with an E0..F4
      lead, and 4-byte inputs on each F0..F4 path with a last byte of BF
      or 40.
   3. The poisoned prelude now patches `String.fromCharCode`,
      `String.fromCodePoint`, `TextDecoder.prototype.decode` and the
      `TextDecoder` global. It also squats `Object.prototype.message`.
   4. The prelude now keeps the real `String` and `DataView` before it
      replaces those globals. Before, its `String.prototype` and
      slice-4 `DataView.prototype` patches reached the poisoned stand-in's
      own prototype, so they patched nothing the runtime uses.

## Unicode `str` methods

Task of Oct 9 2026.

1. `lower`, `upper`, `nfc`, `nfd` and `graphemes` give native's bytes on
   node. They do not use V8's `toLowerCase`, `normalize` or
   `Intl.Segmenter`: those read node's ICU, whose Unicode version need not
   be native's 17.0.0.
   1. The exception: `lower` and `upper` of all-ASCII text call the
      `toLowerCase` and `toUpperCase` captured at load. Every Unicode
      version maps only `A`-`Z` and `a`-`z` there, as native's byte fold
      does.
2. `src/jsgen-runtime-unicode.js` ports native's `change_case` (with
   Final_Sigma), `normalize` (Hangul, canonical ordering, composition)
   and `next_grapheme` from `src/runtime-strings.c`, step for step (now
   `runtime/strings.lsc`).
3. The data is native's own, now `runtime/unicode-tables.lsc` (it was
   `vendor/unicode/tables.h`). build.rs encodes it
   as base-32 varint strings (`$uniRangeData` and the rest), so the tables
   have one checked-in source. Each method decodes only the tables it reads
   at its first call (`$uniLoadCase` for `lower` and `upper`,
   `$uniLoadNormal` for `nfc` and `nfd`, `$uniLoadClasses` for the
   property ranges and `graphemes`).
4. Only a build whose code calls one of the three entry points
   (`$uniCase(`, `$uniNormalize(`, `$uniGraphemes(`) carries this text
   (`entry::add_unicode`). It goes before the runtime-ready marker, so the
   poisoned prelude runs after it loads.
   The last pass ships only the tables that the methods a build reaches
   read.
5. `tests/node_unicode.rs` compares native, node and poisoned node byte
   for byte on every scalar that the tables map, every scalar in runs of
   256, Final_Sigma, Hangul, reordering and composition cases, 6,000
   random strings over a pool of such scalars, and all 766 cases of
   `GraphemeBreakTest-17.0.0.txt`.

## Integer fast paths

**Scope.** Item 4.1 of the T2 recommendation ("Slice T2", performance):
the integer code of `spawn.lsc` cost about 17 ms of its 60 ms net of
startup. Item 4.2's argument passing is also done; its record split is
not (see "Not done").

**Semantics kept.** Every LightScript integer keeps native's exact
semantics and printed output. A plain `+`, `-`, `*`, `/` or `%` never
overflows at run time: the checker rejects one whose range it cannot
prove inside the type ("cannot prove that `+` does not overflow"). So a
plain operator needs no run-time check on either target. Only the
explicit modes (`add`, `sub`, `mul` and `to` with `wrap`, `saturate` or
`checked`) check at run time.

**Lowering** (`src/jsgen/ints.rs`).

1. A fresh value is rendered straight in the representation its user
   needs (`FnGen::int_expr_as`). A fresh value is an integer literal, a
   plain operation or a negation. The users are a storage site
   (`FnGen::committed`: `let`, `now`, `return`, an argument, a field, an
   element), an integer conversion call such as `int64(x)`, and the
   operands of an operation that runs in `bigint`.
   1. `now i = i + 1` on an `int` was `$BigInt($Number(($v_i +
      $BigInt(1))))`. It is `($v_i + 1n)`.
   2. The operation still runs in `number` only when both operands and the
      result fit one (review item 1). A `number` is asked for only where
      the value's range fits one, so no path rounds.
2. `coerce` converts an integer literal at compile time: `$BigInt(0)` is
   `0n`. A literal that a `number` cannot hold keeps its `$Number` call.
3. A comparison converts an integer literal to the other side's
   representation: `$v_i < 100000` on a `bigint` is `$v_i < 100000n`.
   JS compares a `number` with a `bigint` exactly, so this changes only
   the speed. A non-literal mixed pair is left as it was.
4. `x.add(y, mode)`, `sub`, `mul` and `x.to(T, mode)` are inline, with no
   runtime helper call. The exact result is computed first, then the mode
   is applied against the type's bounds as literals:
   1. `wrap` on a `bigint`: `$bigAsIntN(bits, v)` or `$bigAsUintN(bits, v)`
      (`BigInt.asIntN`/`asUintN`, captured at load).
   2. `wrap` on a `number`: `v | 0` (int32), `v >>> 0` (uint32),
      `(v << 24) >> 24` (int8), `(v << 16) >> 16` (int16), `v & 255`
      (uint8), `v & 65535` (uint16). Each JS operator takes an exact
      integer below 2^53 modulo 2^32 first, so the low bits are exact.
   3. `saturate`: `$clamp(v, lo, hi)`, or `$clampLo`/`$clampHi` when the
      range can pass only one bound.
   4. `checked`: `$inRange(v, lo, hi)`, or `$inRangeNumber`/`$inRangeBig`
      when the result's representation differs. `coerce` never sees a
      `null`.
   5. The operation runs on `number`s only when both operands are
      `number`s, every exact result is below 2^53 by the operands' ranges,
      and the type is 32 bits or narrower (so its bounds are `number`s).
      Otherwise it runs on `bigint`s. An int32 or uint32 `mul` of two full
      ranges can pass 2^53, so it runs on `bigint`s.
   6. No `number` path makes a JS `-0`, which a float conversion would
      keep (`1.0 / x` would print `-inf` where native prints `inf`).
      The operators that make one from operands that are not `-0` are the
      only sources, and each is normalized there: a `number` `*` and `%`
      (plain or `.mul`) get `+ 0` (`0 * -5`, `-4 % 2`), a `number`
      negation is `0 - x`, and a division already had `|| 0`. `+` and `-`
      of values that are never `-0` never make one, and neither do `| 0`,
      `>>> 0`, the shifts and the masks. The clamps, `$inRange` and a
      proven form return one of their inputs or a bound, so they pass on
      no `-0` either. An export parameter was already normalized
      (`$checkInt`). A `bigint` has no `-0`. Before this change, main
      leaked a `-0` from a plain `*`, `%` or negation whose range fit a
      `number` (`(a * b).to(float64)` printed `-0.0`).
5. The runtime's `$bitsEncode`, `$bitsDecode` and `$wrapInt` (the bit
   operations, shifts, `Bytes` codecs) use the captured `asUintN` and
   `asIntN` in place of `%` and shifts. `$add`, `$sub`, `$mul` and
   `$convert` are gone: no generated code calls them.
6. `bitAnd`, `bitOr`, `bitXor`, `bitNot` and the shifts on a type 32
   bits wide or narrower are inline when the result and every operand
   are `number`s (`FnGen::int_bit`). That is the runtime helper's own
   fast path (`$bitsFastable`, then `$bitsFast`), so the values are the
   same:
   1. `and`/`or`/`xor`/`not`: the JS operator, then the `wrap` form of
      item 4.2 (`(a ^ b) >>> 0` on a `uint32`, `(~a & 255)` on a `uint8`).
   2. `shiftLeft(n, wrap)`: `a << n`, then the same `wrap` form, only when
      the checker's range puts `n` in [0, bits). An out-of-range count,
      `checked` and `saturate` call `$shiftLeft`.
   3. `shiftRight(n)`: `(a >>> n)` (`>>` when signed), only when `n` is
      in [0, bits). For every `a` of the type, the operator is the floor
      of `a / 2**n` that `$shiftRight` returns: `0 >>> n` is `0`, and no
      integer is `-0` (item 4.6). Anything else calls `$shiftRight`.
      Formerly the form was `(a === 0 ? a : a >>> n)`, only for locals,
      temps and literals: a select on the shifted value, which put a
      data-dependent branch into constant-time code on node (src/hash.lsc's
      `compress256`). It gave the same values, so dropping it changes no
      output, and tests/l8_tls.rs's `the_node_key_schedule_has_no_select`
      holds lsc's node output of that code to no select.
   4. The helpers pick by the type, the representation, the mode and the
      count, never by a value. `$bitsFast` sign-extends a narrow
      signed type with `(r << s) >> s`, as the inline form does, where it
      selected on `m >= 2**(bits-1)`. `$shiftRight(a, n, bits, signed,
      safe)` takes the type's `signed` and uses `>>` or `>>>` on a
      `number` of a type 32 bits wide or narrower, `Math.floor(a / 2**n)`
      on a wider one, and shifts a `bigint` by `n`, or by `bits` for an
      out-of-range count, which leaves the sign's fill. It tested
      `a > 0 && a <= 0xffffffff` for its fast path and selected the fill
      on `a < 0`. tests/node_bits_parity.rs's
      `the_bit_helpers_pick_by_no_value` holds the runtime file and a
      module's copy to that. A `bigint`'s own operations still take time
      that can follow its value: the runtime keeps `int`, `int64`
      and `uint64` as `bigint`s and documents that limit (docs/l8-tls.md,
      "On node", item 2.6; a planned change would run SHA-512 on 32-bit halves).
   5. A `Bytes` write or read of a value 32 bits wide or narrower makes no
      `bigint`: `$intBits` gives a `number`
      pattern made with the host's 32-bit operators, `$bytesPut` stores it
      with `& 0xff` and `>>>= 8`, `$bytesReadInt` sign-extends a signed
      read of up to 4 bytes with shifts where it had an `if` on the value,
      and float32's pattern is a `number` both ways (`$floatToBits`,
      `$floatFromBits`, `$bytesReadFloat`). The 64-bit read path still
      branches on a word's top half, under the documented limit, and a
      read into a result type wider than 32 bits would make the `bigint`
      that type asks for (neither backend asks today). Each
      byte pushed made four
      `bigint`s before. tests/node_bits_parity.rs's
      `a_narrow_value_makes_no_bigint_and_no_pick` runs those helpers
      with every `bigint` helper made to throw.

**Skipped checks, and the proof for each.**

1. An explicit mode applies no check when the checker's ranges of the
   operands put the exact result inside the type: `a.add(1, saturate)` on
   `a: int8 in 0..10` is `($v_a + 1)`. The range of the result is the
   range sum (or difference, or product) of the operands' recorded ranges
   (`RangeSet::add`/`sub`/`mul`), each the checker's sound range at that
   point, so no run-time value is outside it.
2. A clamp or range test drops a bound that the same range cannot pass:
   `u.sub(v, saturate)` on `uint8` operands is `$clampLo((u - v), 0)`,
   since the difference of two values in 0..255 is at most 255.
3. A plain operator has no check, as before: the checker proved its
   result inside the type.

**Plain task arguments** (item 4.2, first half). A plain call started as
a task passes up to two arguments directly: `$spawnCall0(f)`,
`$spawnCall1(f, a)`, `$spawnCall2(f, a, b)`, with no argument list, and
`$runPlain` calls `f(a)` directly (a generated function or arrow reads no
`this`, and a direct call makes no property lookup). Three or more
arguments still go as a list through `$spawnCall` and `$apply`. The task
record's `plainArgs` field is now `plainN`, `plainA` and `plainB`, and the
poisoned prelude squats all three. The prelude also replaces
`BigInt.asIntN` and `asUintN` on the real constructor, which the runtime
captured at load.

**Not done: the record split** (item 4.2, second half). A split of the
task record into a hot part and a lazy part for owner and waiter links
is not small: every `spawn` writes the owner links (`owner`, `seq`,
`nextOwned`, `prevOwned`), and every wait reads or writes the waiter
links, so a lazy part would be made for almost every task in
`spawn.lsc`. It would change each of the record's readers in
`jsgen-runtime-tasks.js` (the scheduler, `$spawn`, `$disown`, `$parkOn`,
`$waitTask`, `$finish`, `$join`) and the channel and service runners, and
it needs a profile first to show which fields are cold.

**Tests.**

1. `tests/programs/node-int-mode-edges.lsc`: `add`, `sub` and `mul` in
   each mode at the edges of int8, uint8, int16, uint16, int32, uint32,
   int64 and uint64 (the maximum plus one, the minimum minus one, the
   minimum times -1, the maximum squared, `0 * -5`, the 2^53 boundary);
   `to` from `int` to each width in each mode, from int8 to uint8, and
   from uint64 to `int`; the proven forms; `i + 1` across 2^53; and a
   zero from `*`, `%`, negation, division and subtraction through each
   mode into a float, on `number` and `bigint` paths. Its
   expected lines are native's output. It runs on both targets, plain and
   poisoned.
2. `tests/programs/node-spawn-arity.lsc`: plain calls started as tasks
   with zero to three arguments, and a closure with two.

**Benchmark.** CPU time (user plus system) of the whole process, from
`process.cpuUsage()` in a `process.on("exit")` listener that a `--import`
preload adds, median of 5 runs, node 26.4, Mac mini. Load average 5.49
(1 minute), 16.90 (5 minutes) at the start. "Before" is the build of
c0839b4; "after" is this change. `sum.lsc` is new: 10^7 saturating adds
and increments.

| Program | Before | After | Before, net of startup | After, net of startup |
|---|---|---|---|---|
| `empty.lsc` (startup) | 33.5 ms | 34.1 ms | | |
| `spawn.lsc` | 64.7 ms | 54.4 ms | 31.2 ms | 20.3 ms |
| `pingpong.lsc` | 63.0 ms | 59.7 ms | 29.5 ms | 25.6 ms |
| `sum.lsc` | 257.8 ms | 70.8 ms | 224.3 ms | 36.7 ms |

1. `sum.lsc`: 6.1 times faster net of startup.
2. `spawn.lsc`: 35% less net CPU time, from both the integer code and the
   direct arguments.
3. `pingpong.lsc`: its loop has one increment and one comparison per round
   trip, so the gain is small.
4. The `-0` normalization (`+ 0`, `0 - x`) was measured in one run of all
   three builds, under a load average of 37.26 (1 minute):
   1. `spawn.lsc`: 126.0 ms before, 113.9 ms without the normalization,
      109.0 ms with it;
   2. `sum.lsc`: 490.5 ms, 135.1 ms and 134.5 ms;
   3. startup: 62.2 ms.
   Neither program has a `number` `*`, `%` or negation, so the difference
   is noise.

## Slice 5: packages, modules and `main`'s exit status

**Scope.** Programs of several modules and packages, and `main`'s result.
Before this slice, a dependency's `pub fn` became a JS export of the
program, so lib/json's `jcs.lsc:163` failed with "exporting a `String |
lsc/json::JsonError` value", and a linked name reached the output as is
(`function $make_lsc/json::Doc(...)`, invalid JS). A `main` that returned an
error or a status exited 0 and printed nothing.

**Exports.** Only the root module's own `pub fn`s are JS exports, with
boundary checks and a `.d.ts` entry (`is_exported` in `src/jsgen.rs`).
Linking prefixes every other module's items with `<package>::<path>::`
(`src/modules.rs`), so a name with `::` (or a method's `.`) is never an
export: a dependency's `pub fn`, and a root submodule's, are internal
functions with no checks. A root export whose signature names another
module's struct is a compile error that names the type ("exporting a
`greet.Box` value from another module"). Diagnostics from the node target
now show linked names as their import path (`modules::shown`), as the
checker's do.

**No user name at module scope.** An export's wrapper is
`function $e_<js_name>(...)`, and a separate `export { $e_<js_name> as <name> };`
gives it its LightScript name. Every other module-scope binding is
`$`-prefixed too: `$f_`, `$make_`, `$check_`, `$h<n>` helpers, the
runtime's own captures. So `pub fn Math`, `process`, `Object`, `Reflect`,
`globalThis`, `Array`, `DataView`, `Uint8Array` or `undefined` cannot
shadow a global that the runtime reads (a function declaration is hoisted
over the whole module, and would replace `Math` before the runtime
captured `Math.floor`). `String` cannot name a function on either target:
it is a built-in name, the old spelling of `str`. A JS reserved word works as an export name
(`export { $e_delete as delete }`, and the same alias form in the
`.d.ts`); `default` becomes the module's default export.

**`then` is refused.** A module namespace object with a `then` export is a
thenable, so `await import()` would call `then(resolve, reject)` and never
settle with the module. `pub fn then` in the root module is a compile
error ("`pub fn then` cannot be a node export: `await import()` would call
it; rename the function"). A rename, as `js_field` does for fields, would
give the host a name that is not in the source, so the build refuses it
instead.

**Name mangling.** Every linked name goes through one injective encoding,
`js_name`, at each definition and use (`$f_`, `$make_`, `$check_`, `$e_`,
generic instances). An ASCII letter or digit stands for itself; every other
character starts with `_`, which never stands for itself: `_` is `__`, `.`
is `_d`, `::` is `_m`, `/` is `_s`, `-` is `_h`, and any other character is
`_u<hex>_`. The character after each `_` decides its escape, so no two names
share an encoding: `a::b_c` is `$f_a_mb__c`, `a_b::c` is `$f_a__b_mc`, and
lib/json's `Doc.kind` is `$f_lsc_sjson_mDoc_dkind`. The old spelling, `.` to
`_`, gave `P.q_r`, `P_q.r` and `P_q_r` one JS name
(`tests/programs/node-name-mangling.lsc`). `src/jsgen/name_tests.rs` checks
every name of up to four characters over each escape class for collisions.

**String literals.** Every string the generator writes into the module
(program literals, struct names, boundary labels) goes through `js_str`,
not Rust's `{:?}`. `{:?}` writes NUL as `\0`, so a NUL before a digit
became the legacy octal escape `\01`, a SyntaxError in a module. `js_str`
writes every control character as `\n`, `\r`, `\t` or `\xHH`, U+2028 and
U+2029 as `\u2028` and `\u2029`, and escapes `"` and `\`
(`tests/programs/node-string-escapes.lsc` holds a NUL before a digit,
and U+2028 and U+2029, as escapes since source text refuses them raw).

**The identifier check.** After generation, `invalid_identifier`
(`src/jsgen/entry.rs`, with `emit_main`) scans the
emitted module's code (skipping strings, template text, comments and
regular expressions; a `//` comment ends at LF, CR, U+2028 or U+2029). It
fails the build on a `::`, a non-ASCII character, or a `function`, `const`
or `let` whose name is not one whole `[A-Za-z0-9_$]` identifier. It is a
last guard, reported as an internal error with about 20 bytes of context
either side, cut at character boundaries: every name already goes through
`js_name`.

**`main`'s result**, as native's `lsc.root` (`src/codegen/entry.rs`) and
`io_main_error` (`src/runtime-io.c`), docs/m12-exit-status.md:

1. No return type, or `null`: status 0.
2. `int in 0..255`: the value is the status.
3. An error struct: its report on standard error, then status 1. The
   first line is `Name: message` when the struct has a `message: str`
   field, and `Name` otherwise (a `message` of another type does not
   count). `Name` is the struct's linked name, as native's `adt.name`: a
   dependency's error prints as `pacific/greet_kit::Oops`, lib/json's as
   `lsc/json::JsonError`. Each other field follows on a line of its own,
   `  name: value`, with the value as `log.debug` writes it (stdlib S1-27):
   `emit_main` passes `$mainError` a `[name, text]` pair for each, made by
   the same show helpers as `print`, and leaves out a field that `print`
   cannot show (`printing::main_error_fields`), as native does. An empty
   text is written `  name:`, with no space. A field whose type native
   shows and node's `print` does not yet is a compile error on node, as
   `print` of it is. Each control byte of the message and
   of each value (below 32, or 127) is written `\n`, `\t` or `\xHH` in
   lowercase hex; every other byte, UTF-8 included, is written unchanged.
   Then the error's trace, `  at function (file:line)` per place, escaped
   the same way (L3.3, "L3.3: error traces" below): `emit_main` passes
   `$traceOf($r)` as `$mainError`'s fourth argument, and none when there
   is no trace.
4. A union of these is tested member by member, the last member being the
   default, as native's exhaustive switch.

The generated `$mainResult` does the test; `$mainError` and `$mainStatus`
write the line and set the status. The line goes out with the captured
`fs.writeSync(2, ...)`. The status goes through Slice T1's captured
`process.exitCode` setter (`$exitCodeSetter`; `process.exitCode` is a
non-configurable accessor), never `process.exit`, so pending standard
output still drains, as native flushes it first. The line waits for that
drain too (`$afterStdout`, as the deadlock path): native writes it after
every line of standard output, and node may still hold output for a full
pipe when `main` returns. The first version wrote the line at once, so
with both streams on one slow pipe it came before the held output
(`main_results_with_live_services_keep_natives_order`). A waiting `main`
returns while its services still run; Slice T2 closes them when
`$mainFrame` ends, after `$mainResult`. That test pins the order against
native for an error and an int result.

**Program builds only.** All three exist only in a program build
(`lsc build --target node --main`, and `lsc run`): `$mainStatus` and
`$mainError` are in `src/jsgen-runtime-host.js`, and `emit_main`
(`src/jsgen/entry.rs`) writes `$mainResult` only for `Kind::Program`. A
library build (the default) never runs `main`, never sets
`process.exitCode` and never writes standard error, whatever `main`
returns. In a program, `main` runs through Slice T1's entry paths:
`$runMainPlain($mainPlain)`, where `$mainPlain` calls
`$mainResult($f_main())`, or, for a waiting `main`, `$runMain($mainFrame())`,
where the `$mainFrame` generator yields `$f_main()` (the scheduler pushes
it as a frame) and passes the result to `$mainResult`. A `main` with no
result keeps Slice T1's lines. `$mainStatus` and `$mainError` also return
at once unless `$armed`, so a program in a worker thread never reaches
them: the worker ends with Slice T1's refusal line and status 1, and the
host keeps its own status. A program build is never imported or bundled
into a host.

**Float `.bits()`** is native's `bitcast`: `$floatToBits`, the same helper
the `Bytes` float codecs use, committed to the `uint32` or `uint64`
result's representation. It matches native for every value except these
NaNs (native keeps every NaN payload; `tests/node_packages.rs`,
`signaling_nan_bits_differ_from_native_only_where_documented`, pins each
case on both targets, node 26.4 on arm64 macOS; x86-64 is not checked):

1. A float32 signaling NaN comes back quiet on node: `float32.fromBits(0x7f800001).bits()`
   is `0x7f800001` natively and `0x7fc00001` on node. A JS number is a
   float64, and V8 sets the quiet bit when it widens a float32 to one. No
   path keeps it, since the value must be a JS number.
2. Every other NaN payload survives `fromBits`, `.bits()`, a call, a
   struct field and the `Bytes` codecs, cold and after V8 optimizes the
   code: a float64 signaling NaN (`0x7ff0000000000001`), and float32
   quiet NaNs such as `0x7fc00001`, `0x7fc0beef` and `0xffffffff`.
   `$floatToBits` and `$floatFromBits` store and load the value through a
   private `Float64Array` or `Float32Array` that shares its buffer with a
   `Uint32Array`, never through an argument array. V8 canonicalizes a NaN
   in a JS array of doubles once the code is optimized. The earlier
   `DataView` calls through `$apply` passed the value in one, so a warm
   `pushF32Le(float32.fromBits(0x7fc0beef))` wrote `0000c07f` and the
   float64 sNaN came back as `0x7ff8000000000001`. The `_warm` variant of
   the test above runs each path 200,000 times first.
3. A float64 NaN stored in a `List` reads back as V8's canonical NaN,
   `0x7ff8000000000000`, for the same reason: a `List` is a JS array.
4. A NaN from arithmetic (`0.0 - x`, `x / x` at zero) and a float64 to
   float32 conversion match native.

**`Bytes + Bytes`** concatenates (`$bytesAppend`), as native's
`concat_values`. It used to fall through to integer arithmetic and emit a
JS `+` on two wrapper objects, which threw at run time. Integer arithmetic
now rejects any other operand type by name.

**Targets.**

1. lib/json's tests (`lib/json/tests`) build as a program and print `json
   cases passed` with exit 0 on node, plain and poisoned
   (`tests/node_packages.rs::lib_json_tests_on_node`), now that
   `Bytes.text` is on main.
2. A capability-free program that imports lib/json and bubbles a
   `json.JsonError` out of `main` matches native: `lsc/json::JsonError:
   expected a JSON value` and status 1
   (`a_capability_free_program_imports_lib_json`). Both fail on any build
   error.
3. The `.bits()` at `lib/json/tests/main.lsc:175` builds and matches.

**Tests.** `tests/node_packages.rs`:

1. It builds a root package with two root modules (`a`, `a_b`) and a
   dependency `pacific/greet_kit` with a module of its own, as a program.
   It runs the package natively and on node, and compares standard
   output, standard error and the status byte for byte, plain and under
   `tests/golden_node.rs`'s poisoned prelude (read from that file).
2. It checks that `double` is the library's only export (`export {
   $e_double as double };`) and `.d.ts` entry.
3. It runs nine `main` results the same way: a message with control
   bytes, no message, a non-`str` message, statuses 42 and 0, `null`, a
   union, and a waiting `main` that returns an error or a status.
4. A host that sets `process.exitCode = 3` and then runs `await import()`
   on a library whose `main` returns an error, `null`, `0` or `42` sees no
   standard error and keeps status 3; the library has no `$mainResult`,
   `exitCode` or `stderr` in it.
5. A host that sets `process.exitCode = 3` and starts a worker on the
   program build of each of those `main`s sees only the refusal line; the
   worker ends with status 1 and the host with 3. As the process entry,
   each program matches native's status and standard error.
6. A host imports a library with exports named `Math`, `process`,
   `Object`, `Reflect`, `globalThis`, `Array`, `DataView`, `Uint8Array`
   and `undefined`, and a `probe` that uses float math, strings, `Bytes`,
   lists and `.bits()`; its lines match a native `main` that makes the
   same calls. `pub fn String` is the checker's error.
7. `pub fn then` is refused; `pub fn delete` is an alias export.
8. The signaling NaN cases above.

`tests/node_boundary.rs`, `a_library_build_carries_no_kill_path`, also
checks that no library build contains `$mainResult`, `$mainStatus`,
`$mainError`, `$exitCodeSetter`, `exitCode`, `stderr` or `writeSync`, and
that a program build of an error-returning `main` has the first four.

Four new golden programs: `node-name-mangling.lsc`, `node-main-error.lsc`
(a raw ESC and DEL in the message), `node-main-status.lsc` and
`node-string-escapes.lsc`. The poisoned prelude now also patches
`process.exit`.

**Deviations and gaps.**

1. Native prints a dependency's error by its linked name
   (`lsc/json::JsonError`), not its import path (`json.JsonError`); node
   matches native, and the native behavior is left as is.
2. Another module's struct cannot cross an export yet.
3. `.bits()` of a float32 signaling NaN, and of any NaN stored in a
   `List`, differs from native (the float `.bits()` list above).
4. The emitted module holds every function of every linked module, used or
   not, so any unsupported construct anywhere in a dependency blocks the
   build.
. A channel or service cannot cross a library export (Slice T2), also when
   it comes from another package: a root `pub fn` that returns a
   dependency's `Channel` or `kit.Counter` service is refused by name. A
   dependency's own `pub service` is not an export of the root, so it no
   longer blocks a library or a `--main` build (`is_exported`;
   `tests/node_packages.rs`,
   `another_packages_channels_and_services_stay_behind_the_boundary`).

## J2 slice C4: `proc` and the `proc.only` narrowing

**Scope.** Milestone J2 slice C4: the `proc` capability in a program build. It covers every
native operation (docs/m8-processes-sockets.md): `proc.start(path, args:,
env:, detach:)`, a `Process` with `stdin`, `stdout` and `stderr` as
`Stream`s, `wait()`, `kill()`, `kill(force: true)`, `close()`, `task` on a
start and on a wait, and the narrowing `proc.only(path)`. `signals` stays a
clean "not yet on the node target" error.

**Takeaways.**

1. `processes`, `process-environment`, `process-force-kill` and
   `process-large-read` now build and match native, plain and under the
   poisoned prelude: 174 of 178 programs.
2. The child gets exactly native's inputs. `argv` is the path, then the
   arguments, each as one string; there is no shell and no `PATH` lookup.
   The environment is exactly `env:`'s entries, in order, duplicates kept,
   and empty by default; it is never this process's own.
3. The checks are native's, in its order and with its messages: a name
   in `inherit:` or `unset:` that is empty or holds `=` or NUL comes
   first, of kind `invalid`, ``unset: "A=B" is not a variable name``
   (`$procBadName`); a narrowing that does not hold the path's exact text
   is "permission denied"; a NUL in the path, an argument or an entry, a
   relative path, an entry with no name or no `=`, and a start that fails
   are "I/O failed".
4. The status is native's: the exit code, or 128 plus the signal number.
   `kill()` sends SIGTERM and `kill(force: true)` SIGKILL, only while the
   child is not reaped.
5. `proc` at a library export stays a compile error. A library build
   defines each operation as a stand-in that throws, as C1 does.
6. `lsc caps --target node` prints `--allow-child-process` for a program
   whose `main` lists `proc`, and a line that says the flag voids node's
   permission model for that program. Unless the program already reads
   everything (`fs`), it also prints `--allow-fs-read=/proc/self/fdinfo`,
   which design item 11 needs off macOS.
7. The child's environment fails closed: if the node in use no longer
   reads the undocumented `envPairs` option, every start is "I/O failed"
   rather than a child that inherits this process's environment (design
   item 10).

**Design** (`src/jsgen-runtime-proc.js`, program builds only;
`src/jsgen/capabilities.rs`).

1. Authority. `main`'s `proc` is one root (`$capProc`), passed as a hidden
   parameter as C2 passes `fs`. A narrowing is a new frozen, null-prototype
   object with no own property; a private stamp (`$ProcStamp`) holds its
   parent and its path. Each start walks the chain to the root
   (`$procChain`), and anything else throws, which takes the abort path.
2. Checks, in the order of native's `io_start_callback`
   (`src/runtime-io.c`):
   1. every narrowing in the chain must equal the path;
   2. the path has no NUL, is under 4,096 UTF-8 bytes, and starts with `/`;
   3. at most 1,048,576 arguments and entries, within native's byte bound;
   4. each argument has no NUL;
   5. each entry has no NUL and a nonempty name before `=`.
3. Start. The runtime makes a `ChildProcess` and calls
   `ChildProcess.prototype.spawn` itself, with `file`, `args` (the whole
   `argv`), `envPairs` and three `pipe`s. That is the last step of
   `child_process.spawn`, which the runtime never calls. So node never
   turns an options object into `envPairs`, never reads `process.env`, and
   has no `shell` option to honor. A nonzero result is "I/O failed".
4. Pipes. The three pipes are node `Socket`s, read and written as C3's
   socket `Stream`s (`$sockStream`). `stdin` only writes, and `stdout` and
   `stderr` only read; the other direction is "I/O failed", as native's
   pipe ends.
5. Exit. `wait()` gets node's `exit` event, which comes when libuv reaps
   the child: `(code, null)` gives the code, and `(null, name)` gives 128
   plus the number of that signal in `os.constants.signals`. A name that is
   not in that table gives "I/O failed", never a number native would not
   give. The status is a `bigint`, as every `int` whose range is the full
   64 bits.
6. `detach: true`. Standard input, output and error are `/dev/null`, the
   child starts a new session, and it is unref'd. Its `Stream`s give "I/O
   failed"; `wait()` on it is a compile error, as natively.
7. The end of `main`. Each child and its pipes are unref'd (`$procRelease`,
   then `$netRelease`), so node exits when `main` returns and the children
   run on, as natively.
8. Captured built-ins only. `ChildProcess`, its `spawn`, `kill` and
   `unref`, `EventEmitter.prototype.on`, and the signal table are captured
   at load and called through `$apply`. The pipes use C3's socket captures.
9. Waiting. A start runs through the C2 driver (`$fsRun`), and a wait
   parks its task until `exit`. A pending wait is a host operation, never a
   deadlock.
10. The environment fails closed. Node's C++ `spawn` passes libuv an
    environment only when `envPairs` is an array; otherwise the child
    inherits this process's whole environment. `envPairs` is not
    documented, so two checks must both pass, or every start is "I/O
    failed":
    1. at load, the captured `spawn`'s source, read with the captured
       `Function.prototype.toString`, names `envPairs`;
    2. once, when `main` gets `proc`, a probe calls the captured `spawn`
       with an `envPairs` getter that throws a private token. Node's
       `spawn` reads `envPairs` as an argument of its host call, so the
       token comes back before anything starts. A `spawn` that does not
       read it starts a path that does not exist instead, which fails, and
       the probe fails closed.
    Each start also passes `env: {}` with a null prototype, so a node that
    read `env` in place of `envPairs` would still pass no variable.
11. Inherited descriptors (`$procCloseInherited`). Only 0 to 2 reach the
    child, as natively.
    1. On macOS libuv starts the child with `POSIX_SPAWN_CLOEXEC_DEFAULT`.
    2. On Linux libuv forks and closes nothing, so the child gets every
       descriptor that is not close-on-exec.
    3. Node marks 0 to 15 close-on-exec at startup, and those after 15 up
       to the first that is not open (`uv_disable_stdio_inheritance`).
       Every descriptor node and libuv open later is close-on-exec. So a
       descriptor that reaches a child is one node's parent passed above
       that run, such as the test runner's 142 and 145. The program can
       never use it.
    4. Node cannot act in the child. So off macOS, before each start, this
       process closes each descriptor above 2 whose `/proc/self/fdinfo`
       flags lack `O_CLOEXEC`.
    5. If the list or a flag cannot be read, the start is "I/O failed".
       That is the case under `--permission` without
       `--allow-fs-read=/proc/self/fdinfo`.

**Decisions.**

1. `ChildProcess.prototype.spawn`, not `child_process.spawn`: the
   public function copies its options through code that reads
   `Array[Symbol.species]` and `process.env`, and it builds `envPairs` from
   an object, which loses duplicate names and their order.
2. A failed start is "I/O failed" with no node error text, as native.
   Node's `error` event gets a listener, so it never ends the program.
3. No option other than native's: no `cwd`, `uid`, `gid`, `shell`,
   `timeout` or `signal`. The child runs in this process's working
   directory, as natively.
4. `kill` goes through the captured `ChildProcess.prototype.kill` with a
   signal number, never a name, and only while the child is not reaped. A
   reaped child's pid may belong to another process by then.
5. `lsc caps --target node` adds `--allow-child-process`. Node's flag is
   all or nothing, so `proc.only` exists only in the membrane. A child is
   not under node's permission model: a child such as `/bin/sh` can read,
   write and connect anywhere, so the flag voids the model for the whole
   program. `lsc caps` prints a line that says so; `proc.only` is the real
   limit.
6. The poisoned run of a `proc` program uses gates, not `NET_UNPOISON`.
   Node's own `ChildProcess` and stream code needs `Function.prototype.call`,
   the array iterator, `push`, `pop`, `shift`, `unshift`, `splice`, the
   array index setters, the typed-array `length` getter,
   `Array[Symbol.species]`, `EventEmitter.prototype.on` and a socket's
   `resume`. For a program whose `$grantRoots` lists `proc`,
   `PROC_GATES` (`tests/golden_node.rs`) replaces each of these with a gate:
   a call whose nearest caller with a file name is a `node:` module reaches
   the original, and any other call throws, as the poison does. So the
   runtime is still probed for every one of them, and node's own code runs.

**Threats and answers.**

1. A shell metacharacter, a space, a quote or unicode in an argument:
   there is no shell, and each argument reaches the child as one string.
2. A NUL in the path, an argument or an entry: refused before anything
   starts, as natively, so node never truncates or rejects it in its own
   way.
3. The parent's environment, secrets included: never passed. The child
   gets exactly `env:`. The test runs every parent with a sentinel
   variable, and no child sees it. Node's host call passes libuv an
   environment only when `envPairs` is an array, and without one the child
   inherits the whole parent environment. So a node release that stops
   reading `envPairs` would leak it. Design item 10 fails closed on that.
4. A `PATH` lookup or a relative path: refused, since the path must start
   with `/`. libuv searches `PATH` only for a `file` with no `/`, so it
   never searches for this one.
5. Another spelling of a granted path (`/bin//echo`, `/bin/echo/`,
   `/bin/../bin/echo`): the narrowing compares text, so each is
   "permission denied", as natively.
6. An inherited descriptor: only 0 to 2 reach the child. On macOS libuv
   starts it with `POSIX_SPAWN_CLOEXEC_DEFAULT`, as native does. On Linux
   native's child closes every descriptor from 3 up, and node closes the
   inheritable ones in this process before the start (design item 11).
7. A forged or look-alike capability: private stamps; the chain must end
   at `main`'s root.
8. A patched host function after load: `ChildProcess.prototype.spawn`,
   `kill`, `unref` and `ref`, `Function.prototype.toString`, and
   `child_process.spawn`, `spawnSync`,
   `exec`, `execSync`, `execFile`, `execFileSync` and `fork` are poisoned
   by the prelude, with every new record field name. The gates in decision
   6 probe the rest.
9. Residual risks:
   1. A gate trusts any caller in a `node:` module. A program cannot
      define such a frame, but node code that the runtime calls, and that
      calls back into the program, runs with the originals.
   2. `os.constants.signals` is frozen by node and read once at load; it is
      not probed.
   3. On Linux, node's closing of inherited descriptors (design item 11)
      runs before the start, not in the child. A descriptor opened without
      close-on-exec by another thread between the scan and the fork would
      reach the child. Node and libuv open none that way.
   4. Capture at load protects against patches made after the runtime
      loads, not before. A `--import` preload, or one named in
      `NODE_OPTIONS`, runs first, and can patch the node internals that
      `proc` relies on: the `on` that the `ChildProcess` and `Socket`
      constructors call, `Function.prototype.call`, a socket's `resume` and
      `write`, `Array[Symbol.species]`, and `ChildProcess.prototype.spawn`
      itself. The `envPairs` checks (design item 10) catch a `spawn` that
      stops reading `envPairs`, but not every such patch. Whoever controls
      node's startup flags or environment controls the program.
   5. `PROC_GATES` is a test prelude, not a production boundary. Its rule
      is the nearest caller with a file name. A gated built-in handed to
      `process.nextTick`, `setTimeout` or an `EventEmitter` listener is
      later called from node's own frames, and so passes the gate, even
      if the program queued it.

**Deviations.**

1. ❗ libuv makes each pipe a socket pair, not a `pipe(2)`. A child that
   calls `fstat` on descriptor 0, 1 or 2 sees a socket where native gives
   it a FIFO.
2. ❗ For a detached child, libuv opens `/dev/null` read-only as its
   standard input; native opens it read and write.
3. ❗ Node reads ahead from a pipe once a read resumes it, up to its own
   buffer size. A child's writes can finish sooner than natively; the
   bytes the program reads are the same.
4. ❗ Native closes a `Process`'s pipes when its last reference goes. On
   node they stay open until `close()` or the end of the program, so a
   child that waits for its input to end can run longer than natively.
5. ❗ `ChildProcess.prototype.spawn` and its `envPairs` option are not
   documented node API. They were tested on node 26.4 only, not on node
   22.18 or 24.2, which `lsc run` also accepts.
6. ❗ Under `--permission`, node prints a `SecurityWarning` for
   `--allow-child-process` on standard error. Without that flag, every
   start is "I/O failed".
7. ❗ Every program build now imports `node:child_process` and `node:os`
   at load. The start time was not measured.
8. ❗ If node reports a signal name that is not in `os.constants.signals`,
   `wait()` is "I/O failed". Native always has the signal's number and
   gives 128 plus it.
9. ❗ On a node whose `spawn` fails either `envPairs` check (design item
   10), every start is "I/O failed", where native starts the child.
10. ❗ Off macOS, node closes in this process each descriptor that its
    parent passed without close-on-exec above node's startup run (design
    item 11). Native keeps it open in the parent, and closes it only in the
    child. A parent that waits for this process to close such a descriptor,
    such as a pipe held as a lifeline, sees it close at the first start.
11. ❗ Off macOS and under `--permission`, a start without
    `--allow-fs-read=/proc/self/fdinfo` is "I/O failed".

**Tests** (`tests/node_proc.rs`). Each program runs natively and on node,
plain and poisoned (with `PROC_GATES`), with an empty environment plus a
sentinel variable, and must match byte for byte, unless the item says
otherwise:

1. arguments with spaces, single and double quotes, a tab, unicode, the
   empty string, `$HOME` and `*`, each printed back by the child as one
   argument;
2. "I/O failed" for `sh`, `./sh`, a missing executable, a NUL in an
   argument, in the path and in an entry, an entry with no name and one
   with no `=`; "the path is empty" for the empty path (S1-01);
3. the environment: empty by default, and exactly `env:` with a
   duplicate name kept in order;
4. exit codes 0, 7 and 300 (44); death by SIGTERM, SIGKILL, SIGHUP and
   SIGUSR1; `kill()`, then `kill(force: true)` and a second `wait` after
   the reap; SIGKILL of a stopped child; `close()` twice and a write after
   it; a detached child's write and read;
5. standard output and standard error as separate pipes, a read of `stdin`
   and a write of `stdout` ("I/O failed"), and a round trip through `cat`;
6. 4 MiB from a child's standard output, and 1 MiB written to `cat` by a
   task while `main` reads it back;
7. `proc.only`: the exact path, `/bin//echo`, `/bin/echo/`,
   `/bin/../bin/echo`, another file, a relative path, a relative grant,
   and nested narrowings that agree and disagree;
8. a child started while the parent holds descriptor 7, a TCP listener, a
   connected socket and its accepted end, and a running `cat` with three
   pipes: `/bin/ls /dev/fd` lists every descriptor the child has, which is
   0 to 2 and those `ls` opens itself: 3 and 4 on macOS, 3 on Linux
   (elsewhere the targets must agree);
9. the command `lsc caps --target node` prints (`--permission`,
   `--allow-fs-read` of the program and of `/proc/self/fdinfo`,
   `--allow-child-process`) runs a child
   with native's output; without `--allow-child-process` the start is "I/O
   failed". `lsc caps` also prints that the flag voids node's model;
10. the environment fails closed (node only, plain and poisoned): a
    `--import` preload replaces `ChildProcess.prototype.spawn` with one
    whose source never names `envPairs`, then with one that names it only in
    a comment. Each start is "I/O failed". A third preload that reads
    `envPairs` leaves the program's output as it was, and a plain script
    through the first preload shows that its child sees the parent's
    sentinel;
11. `proc` at a library export is a compile error.

`tests/programs/processes.lsc`, `process-environment.lsc`,
`process-force-kill.lsc` and `process-large-read.lsc` run through
`tests/golden_node.rs`. The `lsc caps` test now uses `signals` for the
"not yet" line and checks `--allow-child-process`.

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 170 of 178
programs built and matched native (C3). With it, 174 of 178 build and
match, plain and under the poisoned prelude. The 4 left: `m23-unicode`,
`m24-float-methods-math`, `m24-float-order`, and one program marked
`// targets: native`.

## J2 slice C3: `net`, `listen` and the `net.only` membrane

**Scope.** Milestone J2 slice C3: the `net` and `listen` capabilities in a program build.
It covers every native operation (docs/m8-processes-sockets.md):
`net.connect(host, port)`, `net.unix(path)`, `listen.tcp(port)`,
`listen.unix(path)`, a socket as a `Stream` (`read`, `write`, `close`), a
`Listener` (`accept`, `close`), `task` on each of them, and the narrowings
`net.only(host, port)`, `net.onlyPath(path)` and `listen.onlyPath(path)`.
The built-in `IoError(message: m)` literal now builds too. `proc` and
`signals` stay a clean "not yet on the node target" error.

**Takeaways.**

1. `unix-sockets`, `m25-unix-socket`, `net-only-path` and
   `listen-zero-port` now build and match native, plain and under the
   poisoned prelude: 170 of 178 programs.
2. Native has no HTTP client and no `fetch`. So this slice has no undici
   and no `fetch`: it uses `node:net` and `node:dns`, captured at load.
   The brief's HTTP items (redirects, a redirect chain over 10 hops,
   credentials, the http and https schemes, the WHATWG URL parse) have no
   native operation to match; they are listed under deviations.
3. `net.only(host, port)` is native's rule: the request's host text must
   equal the grant's byte for byte, and the port must be equal. Uppercase,
   a trailing dot, punycode against unicode, `x.api.example.com` against
   `api.example.com`, and the loopback spellings `127.0.0.1`, `[::1]`,
   `::1`, `2130706433` and `0x7f.1` under a name grant are all "permission
   denied", on native and on node.
4. On node, a name grant also refuses DNS rebinding at connect time: if any
   address the name resolves to is loopback, private, link-local,
   unspecified, multicast or reserved, the connection is "permission
   denied". Native connects wherever the name resolves (a deviation, in the
   stricter direction).
5. `net` and `listen` at a library export stay compile errors. A library
   build defines each operation as a stand-in that throws, as C1 does.
6. `lsc caps --target node` prints `--allow-net` for a program whose
   `main` lists `net` or `listen`.

**Design** (`src/jsgen-runtime-net.js`, program builds only;
`src/jsgen/capabilities.rs`).

1. Authority. `main`'s `net` and `listen` are two roots (`$capNet`,
   `$capListen`), passed as hidden parameters as C2 passes `fs`. A
   narrowing is a new frozen, null-prototype object with no own property;
   a private stamp (`$NetStamp`) holds its parent, its root, its text and
   its port. Each operation walks the chain to its root (`$netChain`), and
   anything else throws, which takes the abort path.
2. Checks, in native's order and with native's messages (`io_allowed`,
   `io_tcp_allowed`, `io_unix_callback` and `io_tcp_resolve` in
   `src/runtime-io.c`):
   1. every narrowing in the chain must hold the request's text and port
      exactly. A narrowing port outside 0..65535 is stored as -2, which no
      request matches. `net.onlyPath` and `listen.onlyPath` use port -1,
      and `listen.tcp` is checked with the text "" and its port;
   2. then the port range, then the host: not empty, no NUL, under 4,096
      bytes. A Unix path must be shorter than `sun_path` (104 bytes on
      macOS, 108 on Linux);
   3. the messages are "permission denied", "I/O failed" and "the socket
      path is a symbolic link" (the TCP listener's port-0 text went on
      Nov 24). A call that the host refuses names the error's code, as
      native names its errno (docs/m8-processes-sockets.md,
      "Sockets", item 6): `$ioErrorOf` maps node's `code`, such as
      `ECONNREFUSED`, to native's text.
3. Connect. The root `net` connects as native does: node resolves the
   name and tries each address. Under a narrowing whose host is a name
   (not `net.isIP`):
   1. the runtime resolves it with the captured `dns.lookup` (`all: true`,
      `family: 0`, `order: "verbatim"`), which is libc's `getaddrinfo`;
   2. it refuses the connection if any address is forbidden
      (`$netForbidden`): IPv4 0/8, 10/8, 100.64/10, 127/8, 169.254/16,
      172.16/12, 192.0.0/24, 192.168/16, 198.18/15, the documentation
      ranges 192.0.2/24, 198.51.100/24 and 203.0.113/24, and 224.0.0.0 and
      above; IPv6 `::`, `::1`, fc00::/7, fe80::/10, fec0::/10, ff00::/8,
      2001:db8::/32 (documentation), 2001::/32 (Teredo) and 64:ff9b:1::/48
      (local-use NAT64), each whole, and an embedded IPv4 address in a
      mapped, translated (`::ffff:0:a.b.c.d`), compatible, 64:ff9b::/96 or
      2002::/16 address, checked against the IPv4 list. An address that
      does not parse is refused;
   3. it then connects to those literal addresses in order, with a
      `lookup` option that refuses, so node never resolves the name a
      second time.
4. Streams. A socket is a C1 `Stream` with `sSock` set. The socket stays
   paused and resumes only while a read waits, so a read returns at most
   `max` bytes of what arrived. Sockets are half-open (`allowHalfOpen`). A
   write copies the bytes into a node `Buffer` (`Buffer.alloc`) and waits
   for node's callback.
5. Listeners. `listen.tcp` binds 127.0.0.1 with a backlog of 128.
   `listen.unix`:
   1. refuses a path that is a symbolic link;
   2. on `EADDRINUSE`, removes a stale socket only as native does: the
      path is a socket, a probe connection gets `ECONNREFUSED`, and the
      device and inode did not change;
   3. records the new socket's device and inode.
   Each connection is queued, or handed to the first waiting `accept`.
   At most 128 connections wait untaken, native's backlog; one over that
   bound is closed with a TCP reset on arrival (the captured
   `resetAndDestroy`), so a flood never exhausts the process's
   descriptors.
6. Close and exit. libuv removes a Unix server's path whenever it closes
   the server, whatever file the path names by then. Native removes it
   only while it is still the socket it made (`io_unlink_closed`). So:
   1. `close` checks the device and inode first. If the path now names
      another file, the server is unref'd instead of closed, and each later
      connection to it is closed at once;
   2. node's exit closes every handle still open, so once a Unix listener
      exists the process's `exit` event removes each open listener's path
      under the same rule (`$listenUnlinkOpen`), then ends the process
      through the captured `process.reallyExit`, the last step of
      `process.exit`, before node's cleanup runs;
   3. if the socket cannot be examined (under `--permission` with no
      `--allow-fs-read` for its directory, `lstat` is refused), its
      ownership can never be shown, so the listener fails closed: close
      leaves the server open and unref'd, and exit skips it, so the path is
      never removed.
7. The end of `main`. Each open socket and server is unref'd
   (`$netRelease`), so node exits as native does when `main` returns. A
   connection accepted after that is unref'd at once.
8. Waiting. Connect and listen run through the C2 driver (`$fsRun`), and
   reads, writes and accepts through callbacks, never a promise exposed to
   user code. A pending operation is a host operation, never a deadlock.
9. `IoError(message: m)` is a frozen, null-prototype struct of kind
   `IoError` (`$ioErrorMake`), with native's `kind` and `path` fields:
   `kind` is `"other"` and `path` `null` when the literal leaves them out
   (docs/reference.md, "Built-in errors").

**Decisions.**

1. `node:net` and `node:dns`, not undici: native's API is TCP and Unix
   sockets, with no HTTP. `process.binding('tcp_wrap')` is refused under
   `--permission`.
2. Host matching is exact, as native. No normalization happens before
   the check, so no spelling of a host can match a grant it does not equal.
3. The rebinding refusal (design item 3) exists on node only.
4. Under the full poisoned prelude, node's own `net` code fails: the
   `Socket` constructor calls `Function.prototype.call`; `nextTick` writes
   `Array.prototype[0..3]` and `Object.prototype[0]` and calls `push`,
   `pop`, `shift`, `unshift` and `splice`; `listen` iterates an array; a
   write reads `%TypedArray%.prototype.length`. So for a program whose
   `$grantRoots` lists `net` or `listen`, the poisoned run adds
   `NET_UNPOISON` (`tests/golden_node.rs`), which restores exactly those,
   as section 5.2 item 5.1 allows for node's own code. The runtime also
   loads `node:dns` and `node:cluster` at load, since their lazy loads
   read `process.env`.
5. `lsc caps --target node` adds `--allow-net`. Node's flag is all or
   nothing, so `net.only` and the rebinding check live in the membrane
   only. The flag was added in node 25.0.0, so a second line says that
   node 22.18 to 24 rejects it, and that the permission model there does
   not restrict the network (node 24's permissions documentation), so the
   flag is left out on those versions. For `listen`, a third line says to
   add `--allow-fs-read` for each socket's directory, so the listener can
   check its socket file (design item 6.3).

**Threats and answers.**

1. A host spelled another way (case, trailing dot, punycode, a subdomain,
   a numeric or hex IPv4 form, an IPv6 literal): exact match refuses it
   (takeaway 3).
2. A name grant that resolves to a local address, including by DNS
   rebinding: refused at connect time on node (design item 3). The
   runtime connects to the addresses it checked, never a second answer.
3. A forged or look-alike capability: private stamps; the chain must end
   at `main`'s root.
4. A patched host function after load: `net.connect`, `createServer`,
   `isIP`, `Socket.prototype` `write`, `pause`, `resume`, `unref` and
   `resetAndDestroy`,
   `Server.prototype` `listen`, `close` and `unref`, `Buffer.alloc` and
   `process.reallyExit` are captured before the runtime-ready marker and
   poisoned by the prelude, with every new record field name.
5. A symbolic link at a listen path: refused, as native.
6. A socket file replaced while the listener is open: close and exit leave
   the replacement alone (design item 6).
7. Residual risks:
   1. `dns.lookup`, the `on` of sockets and servers, and `Socket`
      `destroy` are not probed: node's own `net` looks them up on each use,
      so poisoning them breaks node itself. The runtime still calls its
      captured copies.
   2. Between the device and inode check and libuv's unlink at close, a
      process outside the program can swap the path. The window is one
      synchronous stretch.
   3. `NET_UNPOISON` means the poisoned run of a net program does not probe
      `Function.prototype.call`, those array methods, the array index
      setters, the array iterator or the typed-array `length` getter.

**Deviations.**

1. ❗ No HTTP: the redirect, redirect-chain, credentials, scheme and
   WHATWG items of the brief do not apply, because native has no `fetch`.
2. ❗ The rebinding refusal is stricter than native: under
   `net.only("localhost", p)`, native connects and node refuses.
3. ❗ Node accepts connections as they arrive and queues them, bounded at
   128 untaken connections; native leaves them in the kernel backlog of
   128 until `accept`. Over the bound, native's kernel refuses the
   connection and node resets it just after it is accepted. In the flood
   test on macOS both held 128 of 399. On Linux the kernel's queue takes
   one more than the backlog (`sk_acceptq_is_full` is
   `sk_ack_backlog > sk_max_ack_backlog`), so native holds 129 there, and
   node, whose bound is 128 on every platform, holds one fewer. When
   Linux's queue is full it drops the SYN or the handshake's last ACK and
   sends no reset (`tcp_abort_on_overflow` 0); node resets instead.
4. ❗ A socket error arrives on node's `error` event; every later read or
   write on that socket gives that error's message, such as "I/O failed:
   connection reset by peer (ECONNRESET)". Native reports each call's own
   result, so a later call can name another error.
5. ❗ Native releases a listener when its last reference goes. Node keeps
   it open until `close` or exit; only the exit case is tested.
6. ❗ Under node's `--permission` without `--allow-fs-read` for the
   socket's directory, a Unix listener cannot check its path, so it fails
   closed: close and exit leave the socket file in place, a later
   connection to it is closed at once, and a stale socket is not replaced
   ("I/O failed"). Native removes it.
7. ❗ Every program build now imports `node:net`, `node:dns`,
   `node:buffer` and `node:cluster` at load. Over 30 runs, the median start
   of an empty module was 38 to 52 ms with them and 40 to 41 ms without:
   within the noise of this machine.
8. ❗ `--allow-net` is a node 25 flag. On node 22.18 to 24, which `lsc run`
   also accepts, `--permission` leaves the network open, so the model is
   no second line of defense for `net` there; the membrane still is. CI's
   macOS runner has node 24.20.0, where the permission-model test skips.

**Tests** (`tests/node_net.rs`). Each program runs natively and on node,
plain and poisoned (with `NET_UNPOISON`), and must match byte for byte,
unless the item says otherwise. Every server is local:

1. a TCP echo through `listen.tcp`, `task` on `accept`, and `net.connect`
   under `net.only("127.0.0.1", port)`; then 15 grant and host pairs tried
   while the listener is open: the spellings in takeaway 3, `localhost`
   against `127.0.0.1`, `127.0.0.2`, and port 0. Only the literal grant
   connects. Then a closed port and an empty host (ports 70000 and -1
   were here until L7.4 made a port a `Port`, which cannot hold them);
2. rebinding (node only, plain and poisoned): a `--import` preload
   replaces `dns.lookup` and calls `syncBuiltinESMExports`. Twenty-two names
   (`localhost` and names answering 127.0.0.1, a public and a loopback
   address together, 10.1.2.3, a carrier-grade NAT address, 169.254.169.254, 0.0.0.0,
   192.0.2.1, 198.51.100.1, 203.0.113.1, `::ffff:127.0.0.1`,
   `::ffff:0:127.0.0.1`, `::1`, `::`, fd00::1, fe80::1, 64:ff9b::7f00:1,
   64:ff9b::a01:203, 64:ff9b:1::808:808, a Teredo address, 2001:db8::1 and
   2002:7f00:1::1) are each refused under their own grant, while the IP
   literal grant and the unnarrowed `net` connect to the same listener;
3. listeners: `accept` in a task, a second `close`, `accept` and a
   connection after close, listening again on the path, a TCP listener, a
   path longer than `sun_path`, `net.onlyPath` of a closed path, and
   `listen.onlyPath` against another path, a TCP port and its own path;
4. a stale socket is replaced; a symbolic link, a regular file and a live
   socket are not, and each stays as it was;
5. a regular file renamed over the socket survives `close`, and survives
   exit with the listener still open. Without the exit hook, node's exit
   removed it;
6. a listener still open when `main` returns has its socket removed at
   exit, as natively;
7. the command `lsc caps --target node` prints (`--permission`,
   `--allow-fs-read` of the program, `--allow-net`) runs a Unix and a TCP
   echo with native's output, with `--allow-fs-read` for the socket's
   directory, and removes the socket at close; without that flag the
   socket file stays (design item 6.3). On a node without `--allow-net`
   (probed with `node --permission --allow-net -e 0`) only these runs are
   skipped;
8. `net` and `listen` at a library export are compile errors;
9. a flood under `ulimit -n 256` (the reviewer's probe): the
   program accepts one connection and waits on `read(max: 1)` while 21
   dialers open 19 connections each, one after another, each with a
   one-second connect timeout (a timeout counts as not held). The program
   may hold at most 128 on macOS and 129 on Linux, the kernel's limit
   for a backlog of 128. On Linux the count is taken on the server side
   (`/proc/<pid>/fd` and `/proc/net/tcp`, where a listener's `rx_queue` is
   its accept queue), since a dropped ACK leaves a client that believes
   it is connected. Each socket counts once, by inode: one read of
   `/proc/net/tcp` is not a snapshot and can repeat a row while other
   sockets come and go. On macOS a full queue sends a reset, so the client
   side is exact. `fs.readText` then works, and standard error has no
   `kqueue`, `epoll`, `EMFILE` or "Too many open files" line. On macOS,
   native, node and poisoned each held 128. With the bound lifted, node
   held 242 and the test fails. A burst of all 399 connects at once did
   not catch that: it overflowed node's own kernel backlog first.

`tests/errors/listen-narrowing-cannot-dial.lsc`: passing a `listen`
narrowing to a function that dials names the mistake.

`tests/programs/unix-sockets.lsc`, `m25-unix-socket.lsc`,
`net-only-path.lsc` and `listen-zero-port.lsc` run through
`tests/golden_node.rs`. The `lsc caps` test now uses `proc` for the "not
yet" line and checks `--allow-net`.

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 166 of 178
programs built and matched native (C2). With it, 170 of 178 build and
match, plain and under the poisoned prelude. The 8 left: `proc`
(`processes`, `process-environment`, `process-force-kill`,
`process-large-read`), `m23-unicode`, `m24-float-methods-math`,
`m24-float-order`, and one program marked `// targets: native`.

## J2 slice C2: `fs` and the `fs.under` membrane

**Scope.** Milestone J2 slice C2: the `fs` capability in a program build. It covers every
native `fs` operation (`readText`, `writeText`, `makeDir`, `info`,
`remove`, `removeDir`, `removeTree`, `list`), `fs.read` and `fs.write`, and
the `fs.under(path)` narrowing. `net`, `listen`, `proc` and `signals` stay a
clean "not yet on the node target" error.

**Takeaways.**

1. `capabilities` and `files` now build and match native, plain and under
   the poisoned prelude: 166 of 178 programs.
2. Every `fs.under` escape in the test list is refused with native's
   error, byte for byte. A hard link is followed, as natively.
3. The membrane is stronger than native's in one place. Native checks a
   path, then opens it by name, so a directory swapped for a symbolic link
   in between is followed (native documents this race). On node a
   confined operation walks the checked path one directory at a time and
   verifies each one, so the swap is refused.
4. The walk is synchronous. The process's directory is inside a narrowing
   only within one synchronous stretch, never at an event-loop turn, and
   no open in the walk can wait (a FIFO is refused, not waited on).
5. `fs` at a library export stays a compile error. A library build defines
   each `fs` operation as a stand-in that throws, as C1 does.

**Design** (`src/jsgen-runtime-fs.js`, program builds only;
`src/jsgen/capabilities.rs`).

1. Capability values. A runtime capability (`fs`, `fs.*`, `proc`, `net`,
   `listen`) is a value, as on native:
   1. Each function that lists one takes a hidden parameter `$c<index>`
      after its own parameters, in its list's order.
   2. Each call passes the value the checker chose
      (`Typed::capability_passes`): the caller's own, or an explicit one
      from `f[fs.under(p), log](x)`.
   3. `main` gets the `fs` root. A closure sees its function's parameters.
      A task gets them as arguments, when it starts.
   4. An interface call passes the requirement's capabilities. A struct's
      method that lists others (fewer, narrower, or in another order) is
      reached through a small forwarding function that picks its own, as
      native's interface thunk does. An adapter between two interfaces
      does the same.
2. Unforgeable values. The root is C1's stamped root (`$CapStamp`). A
   narrowing is a new frozen object with a `null` prototype and no own
   property; a private field holds its parent and its prefix
   (`$FsStamp`). Each operation walks the chain up to the root
   (`$fsChain`). Anything else throws an internal error, which takes the
   abort path. `fs`, `fs.read` and `fs.write` are one runtime root, so
   the runtime checks only what `main` was granted: that a function given
   `fs.read` never writes is enforced by the checker alone.
3. Native's checks, in native's order, on strings
   (`runtime/io.lsc` on Linux; on macOS, `runtime/capabilities.lsc` for
   `readText` and `writeText` and `src/runtime-io.c` for the rest; until
   Oct 12 2026, `src/runtime-capabilities.ll` and `src/runtime-io.c`):
   1. A path is 1 to 4,095 UTF-8 bytes with no NUL.
   2. `readText` takes the `realpath` of the whole path. `writeText` takes
      it of the file, or of its parent plus the last name.
   3. The other operations drop trailing slashes, take the `realpath` of
      the parent, and keep the last name (`.` and `..` apply to the
      resolved parent). `list` then resolves the whole path again.
   4. Each prefix in the chain is checked for validity and resolved with
      `realpath`. The path must be under it component by component, so
      `/a` does not cover `/ab`.
   5. `removeDir` of a prefix's own directory is "permission denied".
   6. The messages and error mapping are native's: "permission denied",
      "file I/O failed", "I/O failed", "not found", "already exists", "is
      a directory", "not empty" and "not a directory".
   7. `realpath` is the captured `fs.realpath.native`, which is libc's
      `realpath`, as native calls. On macOS it also returns each name's
      stored case and normalization, so two spellings compare equal
      exactly when they do natively.
   8. Each real path comes back as bytes (`encoding: "buffer"`) and is
      decoded strictly. A real path that is not valid UTF-8 (possible on
      Linux) is an error, never compared after a lossy decode, where
      `jail-\xff` and `jail-\xfe` would both read as `jail-\u{fffd}`.
   9. A relative path is made absolute against the path of the working
      directory at load. LightScript code cannot change the directory. The
      runtime checks at load that this path names the directory itself
      (same device and inode); if not, it keeps none (design item 4.6).
4. Confinement. Node has no `openat`, and on macOS `/dev/fd/<n>/name`
   does not resolve through a directory descriptor. So an operation under
   a narrowing does not use the checked path string. After the checks,
   which use callbacks, it runs one synchronous stretch, with no event-loop
   turn inside it:
   1. It changes the process's directory to the real path of the
      outermost prefix.
   2. For each directory component of the checked path:
      1. `lstatSync` must show a directory, not a symbolic link;
      2. `chdir` enters it;
      3. `statSync(".")` must show the same device and inode.
   3. The last component is used relative to the directory it reached:
      1. `readText` and `writeText` call `openSync` with `O_NOFOLLOW` and
         `O_NONBLOCK`, so the open never waits, then `fstatSync`. Only a
         regular file is kept; anything else is closed and gives "file
         I/O failed".
      2. `list` enters the directory too, then lists `.` with
         `readdirSync`, because `readdir` follows a link.
      3. `info` (`lstatSync`), `remove` (`lstatSync`, `unlinkSync`),
         `removeDir` (`rmdirSync`) and `makeDir` (item 5) do not follow a
         last link.
   4. A `finally` changes back to the starting directory. If that fails,
      the process writes one line to standard error and kills itself at
      once, without waiting for standard output: it never runs on inside
      a narrowing.
   5. `readText` and `writeText` then return to the scheduler, and read or
      write the descriptor with callbacks, which needs no directory.
   6. A failed check in the walk is "permission denied", which native
      would give for a link that leaves the prefix. With no starting
      directory (item 3.9), every confined operation is "permission
      denied".
   7. Every other path the runtime gives node is absolute. An operation
      on the root `fs` uses the checked absolute path with callbacks
      throughout, as native runs it on its I/O thread, so a `readText` of
      a FIFO waits in its own task only.
5. `makeDir` creates the directory with mode `0o700`, opens it with
   `O_DIRECTORY | O_NOFOLLOW`, and sets the mode through the descriptor
   (`fchmod`). It never changes the process's umask, which other tasks
   share. `lchmod` is not used: on macOS it fails on a directory.
6. Waiting. Each operation is a runtime generator driven by callbacks of
   the `fs` functions captured at load (`open`, `close`, `read`, `write`,
   `lstat`, `mkdir`, `fchmod`, `unlink`, `rmdir`, `readdir`,
   `realpath.native`, and for the walk `openSync`, `lstatSync`,
   `statSync`, `fstatSync`, `mkdirSync`, `fchmodSync`, `unlinkSync`,
   `rmdirSync`, `readdirSync`, `closeSync`), never a promise. A pending
   operation is a host operation (`$hostStart`), so it is never taken for
   a deadlock. `task fs.readText(p)` (and each other operation) runs the
   operation as the new task's one frame.
7. Results. `FileInfo` is a frozen, `null`-prototype struct: `kind`
   (`file`, `dir`, `link`, `socket`, `pipe`, `other`) and `mine` from `lstat`,
   `mode` as `mode & 0o7777`, `size` as a `bigint`, `modified` (task
   1973) as `mtimeNs` in whole seconds, rounded down, and `modifiedNs`
   (S2-01) as `mtimeNs` itself, held to `int`'s range. `DirEntry`
   (S2-01) is built the same way, by `$dirEntryMake`, and a program's
   `FileInfo(...)` literal by `$builtinFields`, `modifiedNs` 0 when it is
   left out, as native's (S2-01's review). `list` sorts the
   names by bytes, without `.` and `..`, and decodes them as native does
   (one U+FFFD per maximal invalid UTF-8 subpart).

**Decisions.**

1. Capabilities are hidden parameters, as on native, not dynamic scope.
   Per-call narrowings, closures and tasks then keep the value they were
   given.
2. Confinement is the verified `chdir` walk (design item 4), on macOS
   and Linux alike. It is the only route on macOS that acts on a checked
   directory rather than on a path string.
3. The walk is synchronous, with no lock (the reviewer's
   review of the first version, which held a lock across event-loop
   turns). A walk costs a few system calls on the scheduler's thread. In
   return:
   1. no host callback, timer, signal handler or diagnostic report
      (`--heapsnapshot-signal`, `--report-on-signal`, `--cpu-prof`,
      `--heap-prof`) runs with the process inside a narrowing;
   2. one confined operation never waits for another.
4. Under a narrowing, `readText` and `writeText` of a file that is not
   regular (a FIFO, a device, a socket) is "file I/O failed", at once. ❗
   A deviation: native opens a FIFO and waits in that task. A synchronous
   open that waited would stop every task, and an asynchronous one would
   need the directory across a turn. On the root `fs`, node matches
   native.
5. Where the walk cannot match native safely, it fails closed:
   1. a directory that changed during the walk is "permission denied";
   2. `makeDir` fails with native's error for the call if the new
      directory cannot be opened (for example, a umask that removes the
      owner's read bit); native would set the mode by path;
   3. a real path that is not UTF-8 is "permission denied" under a
      narrowing, and native's failure message otherwise. ❗ Native
      compares its bytes and may allow it.
6. A hard link inside the prefix to a file outside it is followed, as
   natively: the check is on paths, and a hard link is a path inside.
7. `readText` gives native's `IoError(kind: "invalidData", message:
   "invalid UTF-8 at byte n")`, with the path, for a file that is not
   UTF-8 (`$utf8Text`, jsgen-runtime-bytes.js), and `readTextLossy` puts U+FFFD in place of
   each maximal invalid subpart, as native's `lsc.bytes.lossy_text` does
   (S1-02). Before S1-02, node replaced bad bytes and native kept them.
8. A service method that takes a runtime capability is a clean "not
   yet on the node target" error. No program has one.
9. `lsc caps --target node` prints `fs: runs on node`, and the node
   command allows the whole file system (`--allow-fs-read=*`, plus
   `--allow-fs-write=*` for `fs` or `fs.write`), with the program at its
   real path. A second line says to replace each `*` with the real paths
   the program uses, one flag each, for example
   `--allow-fs-read=<real path of program.mjs> --allow-fs-read=<dir>
   --allow-fs-write=<jail>`. The membrane, not node's permission model,
   confines a narrowing. Every operation resolves its path first, which is
   a read, so `fs.write` needs reads too.
10. Under node's permission model, a narrow grant names real paths.
    1. The rule. Grant the real (canonical) path of each directory: on
       macOS `/private/var/...`, not `/var/...`, and `/private/tmp`, not
       `/tmp`. A path the program is given through a symbolic link needs
       that spelling granted too. A program with `fs.under` also needs
       `--allow-fs-read` of the real path of the directory it starts in.
    2. Why. Node's model resolves each granted path and each requested
       path lexically (`PathResolve`, a `path.resolve` against `getcwd()`)
       and compares the strings in a radix tree (`src/permission/
       fs_permission.cc`, node 24 and 26). It never resolves a link. The
       runtime opens the real path that `realpath` gave, and the walk uses
       names relative to a directory it entered, which node resolves
       against `getcwd()`, always a real path. Under
       `--allow-fs-read=/var/x`, `realpath.native("/var/x/a")` is allowed,
       but `open("/private/var/x/a")`, `process.chdir("/private/var/x")`
       and, after `process.chdir("/var/x")`, `lstat("sub")` are all
       `ERR_ACCESS_DENIED`. So no route that keeps the walk can work under
       a grant spelled through a link.
    3. `realpath` of a granted path needs no access to its ancestors:
       node checks only the path it is given, and libc's `realpath` runs
       unchecked. (`fs.realpathSync` without `.native` is JavaScript that
       `lstat`s each ancestor, and is refused at `/var`; node's own loader
       uses it for the program's path, hence the program's real path in
       the command.)
    4. The starting directory. The load-time check `statSync(".")` is a
       read of it, and the walk returns to it with `process.chdir`, which
       node checks as a read (`src/node_process_methods.cc`). Without the
       grant, the runtime keeps no starting directory (design item 3.9),
       and every confined operation is "permission denied"; it never
       enters a narrowing it could not leave.
    5. `lsc caps --target node` prints the rule, and names each `fs.under`
       prefix that is a string literal naming an existing directory by its
       real path, with `--allow-fs-read` (and `--allow-fs-write` for `fs`
       or `fs.write`). Any other prefix keeps the placeholders.
11. An operation on a prefix's own directory under a narrow grant (for
    example `list(jail)` under `--allow-fs-read=<jail>`): native resolves
    the parent, which the grant does not cover. When node refuses that
    `realpath` (`ERR_ACCESS_DENIED`) and the last component is not a
    symbolic link (`lstat`), the parent's real path is the directory part
    of the path's own real path, which is the same path. A link, or any
    other error, keeps the refusal. The check and the walk that follow do
    not change: a link swapped in between only moves the checked path,
    which must still lie under every prefix, and the walk verifies each
    directory of it.
12. `makeDir` under node's permission model. Node disables `fchmod` and
    `FileHandle.chmod` there, whatever the grant (`lib/fs.js`, node 24 and
    26). So the runtime creates the directory with the mode itself, and
    `lstat` (which never follows a link) must show a directory with exactly
    that mode. ❗ A deviation: if the umask removed a bit (for example
    `mode: 0o777` under umask `022`), the new directory is removed again
    with `rmdir`, which never follows a link, and the call is "permission
    denied"; native sets the exact mode. The runtime never sets a mode by
    name, which would follow a link swapped in, and never changes the
    umask, which the thread pool's other file operations share.

**Threats and answers.**

1. `..` in a path: resolved by `realpath` before the check, as natively.
2. An absolute path, or a relative one, outside the prefix: refused by the
   component-wise check.
3. A symbolic link to outside, to a file or a directory, or a chain of
   links: `realpath` resolves it, and the check refuses it. A link as the
   last component of `writeText` is refused by `O_NOFOLLOW`; `info` and
   `remove` act on the link itself, as natively. `chmod` and
   `rename(noReplace: true)` take the link check from an `O_NOFOLLOW`
   open, not from `lstat`, whose object JS can change. `ELOOP` is a link.
   Only `EACCES`, `ENXIO` and `EOPNOTSUPP` show a file that is not a link,
   so the call goes on by name. macOS gives `EOPNOTSUPP` (102) for a
   socket, which libuv does not name: node's error then has the code
   "Unknown system error -102", so the runtime matches it by its `errno`,
   against `os.constants.errno.EOPNOTSUPP`. Every other error refuses the call, `EMFILE` and `ENFILE`
   included, which come before the kernel looks up the name.
  Node assigns each field of its errors as it does a
   stats object's, so a setter on `Object.prototype` can rewrite the
   open's `ELOOP` as one of those three codes, or its `errno`. So a
   failed open's error only steers the call: before the call by name,
   the `realpath` of the name must be the checked path, and a link's
   real path is its target's. That answer is a string from libc, which
   no setter writes; a mismatch or any error is "permission denied".
  An open that succeeds needs no such check: no setter
   turns a thrown error into a descriptor. ❗ A deviation that fails
   closed: on macOS, a last name spelled with another case or
   normalization than the one on disk fails that comparison. So a
   `chmod` or a `rename(noReplace: true)` of a file the open cannot
   open (no read bit, or a socket), by such a name, is refused where
   native goes on.
4. A symbolic link swapped in during an operation: after each `chdir`, the
   walk asks libc's `realpath` of "." where it is, and refuses unless that
   is the directory it meant to enter. So a directory swapped for a link
   cannot lead it out, whatever a stats object says. The
   last component is opened with `O_NOFOLLOW` wherever the call takes a
   descriptor. Three steps still act by name, and follow a link that
   another party swaps in during that one call:
   1. `chmod` of a file the open cannot read (no read bit, a socket:
      threat 3), and every `chmod` under node's permission model, which
      disables `fchmod`: the mode is set by name after an `lstat`, and
      after a failed open threat 3's real-path check comes right before
      the call. A swap between that check and the call is followed.
      Native uses `fchmodat(AT_SYMLINK_NOFOLLOW)`; node has no `lchmod`
      on Linux.
   2. `rename(noReplace: true)` on macOS, whose `link(2)` follows `from`:
      a link swapped in between the `O_NOFOLLOW` open and `link` is
      followed. Native uses `renamex_np(RENAME_EXCL)`, which node lacks.
   3. `rename` into another directory: the walk enters `from`'s
      directory, and `to` is named by its absolute checked path. A
      directory on that path swapped for a link after the checks moves
      the file out of the jail. Native renames checked paths too, so it
      has the same race (review note 3).
5. A hard link: followed, as natively (decision 6).
6. A file used as a directory: `ENOTDIR`, with native's message.
7. NUL bytes, an empty path, an overlong name or path: refused before any
   host call, with native's message.
8. Another unicode normalization or case of a prefix or a path: the same
   libc `realpath` as native, so each platform treats it as native does.
9. A forged or look-alike capability: private stamps; the chain must end
   at `main`'s root.
10. A patched host function after load: every function above, plus
    `process.chdir`, `process.cwd` and `process.geteuid`, is captured
    before the runtime-ready marker. The poisoned prelude poisons all of
    them, and the operation records' field names.
11. A FIFO in a narrowing, which would block an open: `O_NONBLOCK`, then
    the regular-file check (decision 4).
12. Two directory names that are not UTF-8 and decode to the same string:
    each real path is compared only when it is valid UTF-8 (design item
    3.8).
13. A callback or a diagnostic that writes into the process's directory:
    the directory is inside a narrowing only within the synchronous walk
    (decision 3). A failed return from the walk kills the process.
14. Residual risks:
    1. The outermost prefix's own path is trusted when the walk starts.
       Only a process outside the program can swap it, since LightScript
       has no rename and no way to make a link.
    2. A directory that another process moves out of the prefix after the
       walk entered it is still used, as `openat` would use it.
    3. `process.chdir` changes the directory of the whole process. A
       native addon or a worker thread that reads it during a walk would
       see the narrowing; a program build has neither.
    4. A relative path, a relative `fs.under` prefix included, uses the
       path of the working directory at load. If another process renames
       that directory, the path names whatever is there now.
    5. `list` under `fs.under` runs `readdirSync` inside the synchronous
       walk. A very large directory in the jail blocks node's event loop
       while it is read, and no other task runs until the read ends.
    6. A FIFO under a narrowing is opened with `O_NONBLOCK` and then
       refused (item 11). That open can let a writer that is blocked on the
       FIFO's other end go on; the writer then gets `EPIPE` when the
       runtime closes the descriptor.
15. Descriptor reuse after `close()` of a standard stream: an `fs` open
    can get descriptor 1. The runtime keeps a flag per closed standard
    stream, and `print`, each `Stream` write and each retry of a partial
    or `EAGAIN` write check it, so a later `print` is lost and never lands
    in the file. ❗ Native has this exposure: in the test below, native
    wrote such `print` lines into the file (167 of 300 rounds). Reported,
    not fixed here.
16. Two more poisons of the same class as the stats fields (item 3),
    reported by the reviewer:
    1. A setter on `Object.prototype.oncomplete`. Node stores each
       callback-style `fs` function's callback as `req.oncomplete =
       callback`, so a setter there runs as the request is made and can
       answer the callback with a real path it chose. The real paths that
       decide authority — a narrowing's prefix and a path's parent — are
       now read synchronously (`realpathSync.native`), as the walk reads
       them (`$fsIsChecked`); a synchronous call makes no `req`, so no
       `oncomplete` setter fires for a check, and no check ever runs on a
       host callback. (The membrane already runs the whole confined
       operation synchronously; this extends that to the checks that gate
       it.) A program that poisons its own `oncomplete` still corrupts its
       own data reads on the root `fs`, which is its loss, not an escape.
    2. Getters on `Object.prototype.href` and `.protocol`. Node's
       `getValidatedPath` runs `isURL(path)`, which reads those through the
       prototype even for a string, so getters there make a jail name like
       `file:probe` a `file:` URL that `fileURLToPath` resolves to the
       absolute `/probe`, outside the narrowing; in the walk the last
       component is opened by its name, with no further check. Off node's
       permission model, every path now goes to node as the name's UTF-8
       bytes in a `Uint8Array` with an own `href` of `undefined`, so
       `isURL` is false at its first read and node uses the bytes, as
       native names a path (checked on node v22.23.3 and v26.4.0). Under
       the permission model the path must stay a string (node rejects a
       `Uint8Array` path to `lstat`, `chmod`, `rename`, `mkdir` and
       `rmdir`), and node's grant is no second boundary: `lsc caps
       --target node` prints `--allow-fs-read=*` by default (item 9), so
       `fileURLToPath` of a jail name can leave the narrowing with the
       grant's blessing. So under the model a relative name — the leaf the
       walk operates by, relative to the directory it entered — is given a
       leading `./`: `./file:probe` has no scheme, so `new URL` of it
       throws and `fileURLToPath` never resolves it, while the name still
       reaches the same file in the current directory. An absolute path has
       no scheme either and is passed unchanged, and the authority
       comparisons all go through `realpath` (absolute), so the `./` is
       transparent to them. `process.chdir` always takes the string; it
       resolves no URL.
       3. `fs.removeTree`'s walk reads each directory's
          entries as raw bytes (`readdirSync` with `encoding: "buffer"`) and
          removes each by that name. Before the walk it refuses the file
          system root: if the target canonicalizes to `/` — `removeTree("/")`
          or `"/.."` — it is "the file system root is not removable" (the same
          text native returns), since the whole-file-system capability would
          otherwise walk the whole disk; a link whose own canonical path is
          not `/` is unaffected, removed as a link. Entering a directory, it
          confirms with a dev/ino and `realpath` check (`$fsRemoveTreeDir`)
          that the directory `chdir` reached is the one it stat'd, so a
          directory swapped for a link between the stat and the `chdir` is
          caught (`permission denied`), never followed — as item 4's parent
          check guards `fs.under`. Off the permission model the bytes go to
          node directly, with an own `href` of `undefined` as above, so a
          name that is not UTF-8 is removed as native removes it. This leaves
          three differences. In the first two, native, which names
          everything by bytes, removes and node refuses — `TreeError`, no
          escape:
          1. Under the permission model a `Uint8Array` path is rejected, so
             an entry whose name is not valid UTF-8 cannot be named at all:
             "a non-UTF-8 name is not supported under --permission".
          2. A directory is entered with `chdir` (node's only
             descriptor-relative descent, its stand-in for
             `openat(O_NOFOLLOW | O_DIRECTORY)`), which takes no bytes, so a
             directory whose own name is not valid UTF-8 cannot be entered to
             empty it, even off the model: "a non-UTF-8 directory name is not
             supported on the node target". A non-UTF-8 *file* has neither
             gap off the model (it is unlinked by its bytes).
          3. The other way round: native holds one descriptor per directory
             it is inside, and node, which climbs with `chdir`, holds none.
             So under a descriptor limit lower than the tree's depth, native
             stops with "too many open files" and node removes the tree.
             The walk's two bounds, a path of 4096 bytes and 128
             directories deep, are the same on both (m11-files.md item 3,
             
          4. `writable: true`: on Linux, before entering a
             directory of the effective user's own that lacks any of
             0o700, `$fsTreeOwnerWritable` opens it with `O_PATH |
             O_NOFOLLOW | O_DIRECTORY`, compares that descriptor's `fstat`
             with the `lstat` (device, inode, owner) and `chmod`s
             `/proc/self/fd/<n>`, as native does before Linux 6.6; a
             directory on another device than the target's stops the walk.
             On macOS node has no `O_PATH`, and `lchmodSync` opens with
             `O_WRONLY`, which a directory refuses, so a directory that
             needs the change is a `TreeError` there naming a native build.

**Tests** (`tests/node_fs.rs`). Each program runs natively and on node,
plain and poisoned, each in a fresh copy of one directory tree under the
test's own temporary directory, and must match byte for byte, unless the
item says otherwise:

1. every escape from `fs.under(jail)`, for each of the seven operations
   where it applies: `..`, an absolute path, a relative path, a link to a
   file, a link to a directory, a link chain, a hard link, a file used as
   a directory, NUL, an empty path, a 300-byte name, a path over 4,096
   bytes, and a name in NFC and in NFD; and a prefix spelled in NFD. After
   each run nothing in `outside/` changed except through the hard link;
2. nested narrowings, including a missing prefix and one outside;
3. capability values through an interface whose implementation takes
   `fs.write`, a closure, a task, and `task fs.readText(p)`;
4. a race (node only, because native is racy here): a thread swaps
   `jail/sw` between a directory and a link to `outside/` while the
   program reads, writes, lists and makes directories through it, 3,000
   rounds. Nothing leaks. With an open of the checked path in place of the
   walk, this test sees a leak;
5. the root `fs`: modes, `info` on a link, `list` through a link, and
   relative paths;
6. `fs` at a library export is a compile error;
7. a task prints while `main` writes and reads a file 300 times after
   `stdio.output.close()` (node, plain only): no line reaches the file;
8. a task reads a FIFO on the root `fs` while `main` reads through a
   narrowing; the narrowed read completes first, and a writer thread then
   feeds the FIFO;
9. a FIFO in a narrowing (node only, decision 4): `readText` and
   `writeText` of it give "file I/O failed" at once, and another task's
   narrowed read completes. No writer ever opens the FIFO. With the first
   version (a lock and an open that waited), this run hung;
10. a host-side probe, added after the runtime-ready marker, checks the
    process's directory (its path and its inode) on every timer and
    `setImmediate` turn while three tasks run 1,800 narrowed operations
    each (node, plain only). It sees no turn inside a narrowing. In one run
    of the first version it saw 22,573;
11. Linux only: `good` and `bad` link to two directories whose names are
    not UTF-8 and decode to the same string. Under `fs.under(root/good)`,
    every operation through `bad` is refused, as natively.
12. under `node --permission` with a narrow grant of a jail under
    `$TMPDIR` by its real path (`--allow-fs-read` and `--allow-fs-write`
    of the jail, `--allow-fs-read` of the program), started in the jail,
    plain and poisoned (decisions 10 to 12): `readText`, `writeText`,
    `info`, `makeDir`, `removeDir`, `remove`, a relative path, and `list`
    and `info` of the jail itself all run, with native's lines; `..`, an
    absolute path and a link out are still "permission denied"; the root
    `fs` reads inside the grant and gets "file I/O failed" outside it.
    `makeDir` with `mode: 0o777` is either exact or refused with no
    directory left, as the umask decides. On macOS, the same grant spelled
    through `/var` gives "permission denied" for the first read. The `lsc
    caps` test checks the real-path line, and a literal prefix printed as
    its real path.
13. the two poisons of threats-and-answers item 16, on plain node (the
    membrane is then the only boundary), each in a fresh tree:
    1. a setter on `Object.prototype.oncomplete` that answers each call
       with the filesystem root as the real path, run against the escape
       program: no confined escape succeeds and `outside/` is untouched.
       Before the fix the control reads the whole filesystem root
       (`dotdot list: / …`);
    2. getters on `href` and `protocol` that answer only for a `file:`
       name, with a `chmod` of `jail/file:probe`, a real file in the jail,
       and a plain in-jail `chmod` as a control: node changes the literal
       in-jail file (its mode becomes 0640). Before the fix node resolved
       `file:probe` to `/probe` and left the jail, so the in-jail file was
       untouched. A `--permission` arm runs the same under the default wide
       grant (`--allow-fs-read=*`), starting in the jail's real path so
       `$cwd0` is covered: the literal file is changed, and before the fix
       `file:probe` escaped to `/probe` with the `*` grant's blessing.
14. `fs.removeTree`, each in a fresh tree:
    1. `remove_tree_matches_native` (native, node, poisoned): a whole
       subtree goes — nested directories, an empty one, a file whose name is
       not UTF-8, and links, which are removed and never followed; a plain
       file goes; a missing path is `not found` with the caller's spelling;
       under `fs.under` the subtree goes and the narrowing root is refused.
       The failing-entry path is shown relative to the per-run root (via
       `replace`) so the line is the same across runs;
    2. `remove_tree_reports_the_same_failing_entry_as_native` (native,
       node, poisoned): a read-only directory makes an inner `unlink` fail;
       the walk stops there and names that entry by its canonical path, the
       same on both targets, with no rollback;
    3. `remove_tree_refuses_a_non_utf8_name_only_under_permission` (node
       only): off the model a byte name is removed; under `--permission` it
       is the `TreeError` of item 16.2.3.1 and the tree stays;
    4. `a_symlink_swapped_in_during_remove_tree_never_escapes` (node only,
       as item 4): a thread swaps the target between a directory and a link
       to `outside/` for 3,000 rounds; nothing in `outside/` changes;
    5. `remove_tree_refuses_the_file_system_root` (node, plain and poisoned):
       `removeTree("/")` and `"/.."` with the unconfined `fs` are "the file
       system root is not removable @ /". Run under `strace` with the removal
       syscalls injected to fail, so a regression (the refusal removed) walks
       `/` but deletes nothing; the clean trace confirms no removal was
       attempted. Skipped where strace is absent (e.g. macOS). `?unlink` and
       `?rmdir` so aarch64, which has only `unlinkat`, does not abort strace;
    6. `remove_tree_catches_an_inner_directory_swapped_for_a_link` (node
       only): a test-only hook (`swap_hook`, injected into the built script's
       own copy) replaces `jail/t/sw` with a link to `outside/` exactly in
       the lstat->chdir window, so `$fsRemoveTreeDir`'s dev/ino and realpath
       guard is exercised deterministically; with it `outside/` is untouched
       and the walk is refused at `sw`, without it the walk empties
       `outside/`. The sibling item 14.4 swaps the *parent*, so the walk
       never `chdir`s and that guard never runs;
    7. `remove_tree_removes_a_link_to_the_root_as_a_link` (native in `m11`;
       node and poisoned here): a link whose target is `/` is removed as a
       link — its own canonical path is not `/`, so the root refusal does not
       apply. Run under `strace` with the removal syscalls injected to fail,
       so that if a regression ever followed the link the walk into `/`
       removes nothing. The one injected removal must name `link` itself (the
       removal call discriminates, not the opens, since the process opens
       files under `/` at startup), and node never `chdir`s into `/`; the link
       survives. The mutation check (follow the top-level link: node drops the
       lstat and the descent guard, native drops the two `NOFOLLOW` guards)
       walks `/`, names a `/` entry and deletes nothing. Skipped where strace
       is absent;
    8. `remove_tree_refuses_a_parent_reached_through_an_ancestor_swapped_for_a_link`
       (native in `m11`; node only here): under `fs.under`, an
       ancestor of the target's parent is swapped for a link to `outside/`
       between the authority check and the parent's open (native, by an
       `LD_PRELOAD` shim on `open`) or the `chdir` into it (node, by
       `swap_hook`). Both refuse with "permission denied" at the target's
       canonical path before any removal, under `strace` removal injection.
       Node's target is a file, so the descent guard cannot hide a regression
       in `$fsEnter`. Mutation checks: native without the descriptor re-check,
       or node without `$fsEnter`'s guard, each removes from `outside/`
       (injected to fail; nothing deleted) and the test fails;
    9. `remove_tree_stops_at_a_path_of_4096_bytes_on_both_targets` (native,
       node, poisoned; Linux only, since macOS's paths stop at 1024 bytes): a file whose canonical path is 4095 bytes is removed.
       One of 4096 bytes stops the walk, named at its directory, whose path
       is 3900 bytes in every run. The trees are made one relative `mkdir`
       at a time, as no path-based call takes their whole path;
    10. `remove_tree_stops_at_the_129th_nested_directory_on_both_targets`
        (native, node, poisoned): a tree 128 directories deep, counting the
        target, is removed. In one 129 deep, the 129th stops the walk and
        nothing is removed;
    11. `remove_tree_names_running_out_of_descriptors_on_native` (native and
        node): under `ulimit -n 64`, a 100-deep tree stops native with "too
        many open files" and node removes it (item 16.2.3.3). Mutation
        checks: native at a depth of 129, node at 129 or with its path bound
        at 4097 bytes, or native with EMFILE as "I/O failed", each fails its
        test;
    12. `remove_tree_writable_matches_native` (native, node, poisoned;
        Linux only): `writable: true` removes nested folders of modes
        0o500, 0o300, 0o600 and 0o000, pinned or not, where a plain call
        fails, and a link in the tree, or at the path, to a 0o500 folder
        outside it is removed as a link, that folder's mode kept.
        `remove_tree_writable_empties_own_read_only_folders` runs it
        natively on every host, and `remove_tree_writable_without_fchmodat2`
        natively with fchmodat2 taken as missing (`LSC_TEST_NO_FCHMODAT2`).

`tests/programs/capabilities.lsc` and `files.lsc` run through
`tests/golden_node.rs`. The `lsc caps` test now uses `net` for the "not
yet" line, because `fs` runs, and checks the line on narrowing the flags.

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 164 of 178
programs built and matched native (C1). With it, 166 of 178 build
and match, plain and under the poisoned prelude: `capabilities` and
`files` are new.

## J2 slice C1: basic capabilities

**Scope.** Milestone J2 slice C1: the
capabilities that need no membrane, in a program build. They are `clock`
(`nowMs`, `monoNs`, `sleepMs`), `random` (`int`), `env` (`get`), `args` (`list`,
`executable`), `log.err` (now a compile error; `log.error` writes the same
line), and `stdio` (`input` and `output` as `Stream`s,
with `read`, `write` and `close`). `fs`, `net`, `listen`, `proc` and
`signals` stay a clean "not yet on the node target" error, for a later
slice.

**Takeaways.**

1. `args-executable` and `saturate-with-io` now build and match native,
   plain and under the poisoned prelude: 164 of 178 programs.
2. Each operation checks a root object that `main` was granted. A root is
   frozen, has a `null` prototype and no own property, and carries its
   grant in a private field.
3. A sleep and a `Stream` read or write wait through the T1 scheduler.
   They use callback-style host APIs captured at load, never a host
   promise. A pending operation is not a deadlock.
4. A library export that takes a capability is a compile error that names
   it, a J2 restriction. A library build still has no capability code and
   no kill path.
5. `--memory` and `--stack` with `--target node` are a CLI error.
   `lsc caps --target node` prints `main`'s request.
6. A program writes descriptor 1 itself, as native does. A `print` to a
   closed pipe is lost, a `Stream` write to it is an `IoError`, and
   `stdio.output.close()` closes descriptor 1, all as on native.

**Design** (`src/jsgen-runtime-caps.js`, program builds only;
`src/jsgen/capabilities.rs`; the slice loop in
`src/jsgen-runtime-tasks.js`).

1. Authority. The program entry calls `$grantRoots([...])` with the names
   in `main`'s list, before `main` runs. Each operation reads its
   module-private root and throws an internal error (the abort path) if the
   root is `null`. The checker already refuses code that uses a capability
   it does not hold, so this check is defense in depth.
2. Load-time copies. `process.argv[2..]`, the environment and the
   realpath of the module file are copied when the module loads. `env.get`
   and `args.list` read the copies. `args.list` returns a fresh list each
   call.
3. Native semantics, from `runtime/capabilities.lsc` and `runtime/io.lsc`
   (on macOS, `src/runtime-io.c`; until Oct 12 2026,
   `src/runtime-capabilities.ll`):
   1. `nowMs` is `Date.now()`, whole milliseconds since the epoch. `monoNs`
      is `process.hrtime.bigint()`, as native reads CLOCK_MONOTONIC.
   2. `random.int` is native's 64-bit rejection sampling, on bytes from
      the captured `crypto.randomFillSync`. `random.bytes`,
      `random.token` and `random.hex` (S1-09) fill a new buffer from the
      same function, never the `random.int` pool, and encode as native
      does; `a.equalSecret(b)` runs native's loop with no early exit, with
      no promise about time from node's JIT.
   3. `sleepMs` of 0 or less resumes at once, after the tail of the run
      queue.
   4. `read(max: n)`: a negative `n` is an `IoError`, `n` is capped at
      65,536, 0 gives empty `Bytes`, and the end of input gives `null`.
   5. `env.get` gives `null` for an empty name or a name with `=` or NUL.
   6. A read or write after `close` is an `IoError` "I/O failed".
4. Timers. The runtime keeps its own sorted timer list. When the run queue
   is empty, the slice loop fires due timers. Then:
   1. If no event-loop operation is pending and standard output has
      drained, only a timer can wake a task. The loop blocks in the
      captured `Atomics.wait` until the first deadline.
   2. Otherwise it arms one captured `setTimeout` for the first deadline
      and returns to the event loop. A timer that a stop or an early end
      takes off the list (`$timerCancel`) clears that timeout with the
      captured `clearTimeout` when it was armed for that timer, and
      `main`'s end clears it (`$rootDone`), since node's process lives
      until its event loop is empty. (S1-13 sixth review: the timeout
      stayed, so a cancelled `clock.sleepMs(60000)`, or a
      `within(ms: 60000, f())` whose call ended at once, held the
      process for the 60 s once a child had run.)
5. Standard input. `stdio.input.read` calls the captured `fs.read` on
   descriptor 0, into a fresh `ArrayBuffer` through a `DataView`, with a
   callback. It never touches `process.stdin`. `EAGAIN` (a non-blocking
   descriptor) retries after 5 ms.
6. Standard output, as native's `lsc.write_fd` (`runtime/print.lsc`):
   1. In a program, `print` encodes its line with the captured
      `TextEncoder.prototype.encodeInto` into a reusable buffer and writes
      it to descriptor 1 with the captured `fs.writeSync`, through a
      `DataView`. A short write goes on, and `EAGAIN` (a full non-blocking
      pipe) waits 1 ms and retries. Any other error, such as `EPIPE` or
      `EBADF`, loses the line. A library still prints through the host's
      `process.stdout`.
   2. `stdio.output.write` parks its task on the captured `fs.write`, with
      a copy of the bytes. Its callback goes on after a short write,
      retries `EAGAIN` after 1 ms, and maps any other error to `IoError`.
   3. `close` closes the descriptor with the captured `fs.closeSync`, as
      native's `io_close_locked` closes it and its saved copy. The reader
      of standard output sees its end at once. A later `print` writes to
      the closed descriptor 1 and is lost.
   4. Native ignores `SIGPIPE`, and so does node, so a closed pipe is an
      error on the write, never the end of the program.
7. Host callbacks. A read callback or a timer ends the host operation,
   puts the task at the tail of the run queue, and runs the slice at once
   (`$hostWake`).
8. Fairness. At a slice boundary the loop returns to the event loop only
   while an event-loop operation is pending. Otherwise it goes on, as T1's
   `lsc run` did.
9. Codegen. A capability call is compiled before its receiver, which is
   the capability's name and has no value. `sleepMs`, `read` and `write`
   are waits (`yield_value`), and each can start as a task (`task
   clock.sleepMs(ms)`, `task s.read(max: n)`).

**Decisions.**

1. Roots are module-private stamped objects granted from `main`'s list,
   not hidden parameters. No C1 capability has a value narrowing (`fs.under`
   is C2), so native passes no C1 root as a parameter either.
2. Sleep uses the runtime's own timer list and blocks in `Atomics.wait`
   when nothing else can wake a task. A program shares its thread with no
   other host code, and under the poisoned prelude node runs no timer
   callback at all: its `pushAsyncContext` writes array indices through the
   poisoned `Array.prototype[1]` setter.
3. A host callback runs the slice directly instead of through
   `setImmediate`. Under the poisoned prelude, node runs an `fs.read`
   callback (driven from C++) but no `setImmediate` callback.
4. The slice loop yields to the event loop only while an event-loop
   operation is pending. A program with no I/O keeps T1's scheduling and
   its speed.
5. Standard input is read with `fs.read` on descriptor 0, never
   `process.stdin`. `process.stdin` builds a stream through prototype
   methods and keeps node alive after `main` ends.
6. A program writes descriptor 1 with `fs.writeSync` and `fs.write`,
   never `process.stdout`. Node's stream reports an `EPIPE` later, as an
   `error` event, which ended the program with a runtime error (review of
   the PR). It also cannot be told apart from a later write, and under the
   poisoned prelude its event never runs. The direct writes report each
   error on the write that caused it, as native does. They pass a
   `DataView`, whose `byteLength` getter the poisoned prelude leaves alone,
   never a typed array.
7. `args.executable()` is the realpath of the module file, not
   `process.execPath`. The module is the program, as the native binary is.
   Re-running it needs `node` in front, which matters for `proc` (C3). If
   the realpath fails, it is `null`, as native's
   `io_executable_callback` gives `null` when `realpath` fails.
8. `args` and the environment are copied at load, as native copies them
   at startup. A later change to `process.argv` or `process.env` changes
   nothing.
9. `close` closes the descriptor, as native does. Native keeps no
   copy open after `close`, so the reader of standard output sees its end
   at once on both targets. Later reads and writes on the stream give
   `IoError`.
10. A library export that takes any capability except `task` is an
    unsupported error naming it. This is a J2 restriction, not section
    3.14.8 item 6, which bars only `Task<T>`, `Channel<T>`, service
    handles and `Seq<T>`. Section 6.2 item 2 plans exports that take
    `nodeCaps(...)`, and until then a host has no capability to pass.
    `task` only starts tasks on the runtime's own scheduler, so T5's
    waiting exports keep it. Since M3, `clock`, `random` and `log` cross
    with a capability object ("Capabilities across a library export").
11. `lsc caps --target node <source>` prints each capability in `main`'s
    list and whether node runs it. It then builds the program for node, as
    `lsc build --target node --main` does. If a construct blocks that
    build, it prints the error and exits 1, so it never reports a program
    as runnable when jsgen blocks it. Last it prints the command `node
    --permission --allow-fs-read=<real path of program.mjs> <real path of
    program.mjs>`. Node resolves the path it runs before the program
    starts, and under `--permission` each link on an unresolved path needs
    read access, so both paths must be the real one. `lsc caps` without
    `--target node` is an error, because native has no `lsc caps` yet.
12. `--memory` and `--stack` with `build --target node` are a CLI error.
    Node sets its own limits, and a silently ignored budget would mislead.
    The flags are parsed as `lsc build` parses them, so `-o --stack` names
    an output file.
13. A library build defines each capability operation as a stand-in
    that throws, and the scheduler hook `$hostIdle` as an inert one
    (`jsgen-runtime-library.js`). Since M3, the `clock`, `random` and `log`
    operations and the timers are real ones ("Capabilities across a
    library export"). Code that
    only `main` reaches can name a capability operation. A later change
    that reaches one fails as a runtime error, never a `ReferenceError`.

**Threats and answers.**

1. A forged capability: roots live in module-scope `let`s, never on a
   global or an export. Operations check the private stamp.
2. A patched host function after load: every host function is captured
   before the runtime-ready marker. The poisoned prelude now also poisons
   `fs.read`, `fs.write`, `fs.readSync`, `fs.realpathSync`,
   `fs.closeSync`, `crypto.randomFillSync`, `process.argv`, `process.env`,
   `process.stdin`, `process.hrtime`, `Date.now`, `Atomics.wait`,
   `Object.keys`, `TextEncoder.prototype.encodeInto`, `SharedArrayBuffer`
   and `Int32Array`, plus the new record field names. `fs.writeSync` was
   already poisoned.
3. A live view of the environment: `env.get` reads a private `Map` copy.
   The poisoned run replaces `process.env` with a throwing getter, and
   `env.get` still matches native.
4. A library reaching a capability: `jsgen-runtime-caps.js` is only in a
   program build, and an export with a capability does not compile.
   `a_library_export_cannot_take_a_capability` checks that a library has
   none of the capability or kill-path names.

**Deviations.**

Items 1, 3 and 5 hold only under the poisoned prelude, where node runs no
`setTimeout` or `setImmediate` callback. The plain host runs each case.

1. With a `Stream` read or write and a sleep both pending, the sleep needs
   node's `setTimeout`. Under the poisoned prelude that callback never
   runs, so this case is tested plain only
   (`a_sleep_and_a_read_pending_at_once`).
2. An environment name that is not valid UTF-8 cannot be found: node
   decodes names as UTF-8 before the copy.
3. A read retry after `EAGAIN` (a non-blocking standard input) uses
   `setTimeout`, so under the poisoned prelude it never runs.
4. `stdio.input.close()` while a read is pending on it marks the stream
   closed but leaves descriptor 0 open. Node's thread pool may still be
   reading it, and a descriptor number reused under it would take another
   file's bytes. Native closes it and fails the pending read at once.
   Without a pending read, both close descriptor 0.
5. While a read or write is pending, a slice that ends after 1,000 steps
   with tasks still queued goes on from node's `setImmediate`. Under the
   poisoned prelude that callback never runs, so such a program stops
   there.
6. `read(max: n, timeout_ms: t)` times out through node's
   `setTimeout`, so on standard input it is tested plain only; under
   `NET_UNPOISON` a socket's timeout runs poisoned too. Node cannot stop
   a timed-out read of standard input in its thread pool: the next read
   waits for it or takes what it brought, so no byte is lost. If `main`
   returns first, node exits once that read ends, at the next byte or the
   end of input; native exits at once.
7. `write(bytes, timeout_ms: t)` times out through node's
   `setTimeout` too, so on standard output it is tested plain only; a
   socket's timeout runs poisoned too, under `NET_UNPOISON`. Native stops
   writing at the deadline. Node cannot take back what it handed on:
   1. A socket keeps the unsent rest of a timed-out write and sends it,
      before any later write, if the peer reads again. Closing the stream
      drops it.
   2. A write to standard output whose `fs.write` still runs in node's
      thread pool at the deadline goes on with no task. That `fs.write`
      may still write its bytes; the write then stops. A later write waits
      for it, so its bytes never land first. If `main` returns first, node
      exits once that `fs.write` ends; native exits at once.

**Tests.**

1. `tests/node_capabilities.rs` runs each program natively and on node,
   plain and poisoned, with the same arguments, environment and standard
   input, and compares standard output, standard error and the exit
   status:
   1. standard input empty, one line, without a newline, and 300,000
      bytes;
   2. `read(max: 0)`, a negative `max`, reads at and after the end, a read
      after `close`, and a `write` between two `print`s;
   3. `sleepMs(0)`, a negative sleep, three concurrent sleeps that wake in
      deadline order, and a sleep that lasts its time;
   4. a channel wait while a sleeping task will send (no deadlock), and a
      deadlock once the sleep ends;
   5. a sleep and a read pending at once (plain only);
   6. `env.get` with unicode names and values, an empty value, an empty
      name, a name with `=`, and a missing name;
   7. arguments with spaces, an empty one, unicode, `--`, and bytes that
      are not UTF-8;
   8. `random.int` in bounds, a one-value range, and the full 64-bit
      range.
2. Standard output against native, plain and poisoned:
   1. 200,000 `Stream` writes into a reader that stops after 100 bytes, as
      `| head -c 100` does: the program's own `IoError` branch runs, on
      both targets;
   2. 200,000 `print`s into the same reader: the lines are lost, and the
      program goes on to its end;
   3. `print`, `stdio.output.close()`, `print`, a `Stream` write, a 1.5 s
      sleep, then `print`: only the first line arrives, the write is an
      `IoError`, and the reader sees the end of output within 1 s.
3. The same file checks the export error, that a library loads with no
   kill path, the budget-flag errors (with `-o --stack` as an output
   path), `lsc caps` (with a program that jsgen blocks), and a program
   that runs under `node --permission`.

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 162 of 178
programs built and matched native (main at 8dc2031). With it, 164 of 178
build and match, plain and under the poisoned prelude: `args-executable`
and `saturate-with-io` are new.

## L3.3: error traces

Error traces (docs/reference.md, "Error traces") give native's bytes on
node: `main`'s report and `e.trace()` (tests/node_error_traces.rs).
`src/jsgen/traces.rs` emits them, and the runtime's helpers are at the end
of `src/jsgen-runtime-values.js`:

1. The trace is not a property. `$traces`, a WeakMap, maps an error
   struct to a `$Trace`, `{ ids, dropped }`, which never changes: `ids`
   holds at most 32 ids into the location table, `dropped` counts those
   left out after the first 16. `==`, `print`, hashes and JSON walk a
   struct's own keys and never see it.
2. The location table: `$traceTable([texts], [kinds]);`, one line before
   `main`'s entry (or at the end of a library). `texts[id]` is
   `function (file:line)`, ids in the order the emitter first uses each
   text; `kinds` are the error structs' names a `$traceIf` may meet,
   sorted. The texts are written only when the program reads a trace
   (`e.trace()`, or `main` returning an error), as native's table is dead
   and dropped otherwise, so moving a line of a program that never reads
   one leaves its output unchanged (tests/catalog.rs); with neither texts
   nor kinds there is no line.
3. Where native's chokepoint adds a location (`codegen::adds_location`),
   `FnGen::expr` wraps the value: `$traceNew(v, id)` for an error literal
   (a new struct, so the trace starts on it), `$traceAdd(v, id)` when
   every member of the type is an error, and `$traceIf(v, id)` when only
   some are. A bare built-in error name (`TimedOut`) takes `$traceNew` too.
   A `!` returns `$traceAdd(t, id)`. `$traceAdd` gives a new frozen struct
   of the same kind and fields with the longer trace (`$structCopy`), so
   another holder keeps its own, as native copies on write; with the last
   id already `id`, it gives `v` itself.
4. `task call` on a built-in call: `$traceSpawn(h, id)` sets the task's
   `traceId`, and `$finish` passes its result through `$traceIf`, as
   native's task body adds the place after the call.
5. A field write keeps the trace (`$traceKeep(rebuilt, old)`), `e.trace()`
   is `$traceList(v)`, and `$mainError`'s lines come from `$traceLines`.
6a. All of 3 to 5 happen only when the program can read a trace
   (`jsTraceWanted`, compiler/lsc/js_gen.lsc): it calls `e.trace()`, or
   `main` returns a type that is or holds an error. Otherwise no value is
   wrapped, no `$traceKeep` is written and the table has no kinds, so the
   shaker drops the trace runtime.
6. The function a place names (`codegen::trace_place`) is set per function
   instance and service method; a service's field initializers and the
   hidden built-in modules add none, as natively.

## S1-13: cancellation

`r <= h.cancel()`, `r <= within(ms: n, f(x))`, a grouped wait's stop of
the other elements, and the stop at a `!` exit run on node as on native
(docs/m7-tasks.md, "Cancellation (S1-13)"; src/jsgen-runtime-tasks.js,
"S1-13: cancellation"):

1. A request sets the task's `stop` and reaches the tasks it owns at once
   (`$cancelTask`). `$step` throws `$CANCEL` into the task's top
   generator frame at its next resume, unless the frame is a join's
   runtime frame (`held`); a frame's `finally` joins its tasks, so the
   task unwinds as a thrown error does, and ends `unwound`, with no
   result. A join that parks (`$joinWait`) keeps the child it waits for
   owned until it ends, so a stop reaches it (S1-13 third review: the
   join disowned the child before it parked, so a stop never reached
   it). Once a join is over (`$join`, `$joinWait`, `$joinBubbling`), the
   frame that joined resumes with no hold, so a task stopped while it
   waited there gets `$CANCEL` at the join's end: an `await:` block's
   end, a `break`, `continue` or `return` out of one, or a function's
   end, as natively the check after the join or after the call stops it
   (S1-13 fourth review: the frame resumed held and the task ran on to
   its next wait, where each new frame stopped before its first line,
   while natively a callee ran up to its first wait). A stopping task
   whose last frame returns still ends `unwound`. A task that
   has not run never runs: a plain one ends at once (`$stopPlain`), and a
   generator frame that never started takes the throw before its first
   line. Node runs a new task only once its parent waits, so a cancel
   right after `task f()` always finds it not started, where native's
   other cores may already run it (docs/m7-tasks.md, Cancellation item
   1).
2. Each park site that a stop may end registers it: `onCancel(t,
   cancelOn)` ends the wait, as its timeout would. A sleep's timer, a
   channel's send or receive queue, a timed receive, a stream's read or
   write, a socket's read, write or accept, a connect with its name
   lookup (`$netConnectCancel`, which cuts it as its deadline does, and
   first stops a `timeout_ms:` connect's own deadline timer, so it never
   fires into the stopped task; `$netConnectTimedOut` does nothing once
   the connect is cut), and a child's wait each have one. A task that parks while stopping ends its
   wait at once. A file system call (`$fsRun`) has none: node cannot cut
   one, so it runs to its end, and the task stops after it.
3. A wait for a task's value (`x <= h`) on a task that ended `unwound`
   stops the waiter. `main` stopped writes `Cancelled: cancelled` and
   exits 1 (`$rootCancelled`); a library's export rejects with
   `name: cancelled`.
4. `$within` arms a timer and parks on the call's task; past the deadline
   it stops the task and waits for it. A stop of the waiter stops the call
   too (`$withinCancel`). `task within(...)` is `$spawnWithin`, whose
   task's `inner` is the call's task, so `$cancelTask` stops the call
   even when the `within` task never ran. With `n` 0 or less the call's
   task is asked to stop before it runs, so it never does, as native's
   `lsc_task_spawn_within`.
5. A grouped wait with `!` waits with `$waitGroup`, then takes each
   element with `$waitTask`, or with `$taskStop` once one failed, which
   gives `$SKIP` for a task that stopped. A `!` exit stops the tasks the
   function started since its marker (`$cancelSince`), before the join.
   `task f(x)!` in an `await:` block keeps its error test on the task
   (`$bubbles`); the block's end is `$joinBubbling`, which parks as
   `$waitGroup` does until every task since the block's mark has ended,
   stops the others once one with a test failed, and gives that error or
   `$SKIP`, which the block's `!` returns. It is a join, as `$join`: no
   stop cuts it, and a task stopped while it waits there stops at the
   block's end once it is over, as natively.
6. A waiting generator ends at its wait when its reader's task stops, as
   native's does (`unwind_exit`). Its request runs in a frame of the
   reader's task (`$seqSlow`). When `$CANCEL` reaches that frame, the
   frame throws it into the generator object at its wait, and goes on
   driving it: each join that the generator's `finally` or `catch` asks
   for goes to the scheduler held, and once it is over the generator gets
   `$CANCEL` again there, until its frame has ended; then `$CANCEL` goes
   on to the reader's frame. A generator that starts tasks has a `catch`
   for `$CANCEL` around its body (src/jsgen/generators.rs, `stop_catch`;
   lsc's `stopCatch`) that runs `$cancelSince` and joins the tasks it
   started since its mark, a kept handle's included. It is a `catch`, not
   a `finally`: on every other exit those tasks are already joined, and
   after an error's last item the mark may be another reader's, whose own
   tasks a `finally` would stop. `$seqNext` hands `$seqSlow` the hold its
   request's join set, and starts the new frame held, so the reader's
   step into it neither uses up that hold nor throws `$CANCEL` into a
   frame that has not started; a `$RESUME` after which the task must stop
   goes there too. (S1-13 fifth review: `$CANCEL` left `$seqSlow` at
   once, the generator's joins never ran, and a reader that starts no
   task of its own ended with the generator's tasks still its children,
   so the program aborted with "a task ended with an unjoined child task",
   status 137, where native printed `Cancelled` and exited 0.)
7. A child process is owned by the task that started it (`$procOwn`); a
   stop kills each child still running with SIGKILL (`$procStopOwned`).
   Until node reaps it, the killed child counts in `$loopPending`, as a
   polled child does (S1-12), so an idle scheduler runs node's event loop
   instead of blocking in `Atomics.wait` for the next sleep. Without
   that, on Linux the child stayed a zombie until the next child's exit
   (tests/cancellation/kill.lsc on a build host).
8. ❗ A stopped task's sockets, listeners and child pipes stay open until
   `close()` or the end of the program (items 4 and 5 of slices C4 and C3
   below), so tests/cancellation/leaks.lsc runs natively only.
9. ❗ No `group:`: a stop kills the child alone, and `proc.output(...,
   group:)` other than the literal `false` fails to compile with
   ``` `proc.output` with `group:`: not yet on the node target ```. So
   `proc.output`'s `group:` stays opt-in on every target until node has
   it (a ruling of Nov 3 2026; docs/m8-processes-sockets.md item
   5.6.1.2).
   Node's `detached:` starts a child in a new session, not in a new
   process group of this session, so it is not `group:` (S2-03).

tests/node_cancellation.rs runs each program natively, on node and on node
poisoned, and compares the output, error and status byte for byte.

## S1-15: terminals

`s.isTerminal()`, `x <= stdio.readSecret(prompt)` and `log.debug(x)` run on
node as on native (`src/jsgen-runtime-caps.js`, "Terminals"):

1. `$streamIsTerminal` asks the captured `tty.isatty` for a descriptor
   Stream that is open; a socket, a child's pipe (descriptor -1) and a
   closed Stream are not terminals.
2. `log.debug(x)` writes `print`'s form of `x` through `$logErr`, after
   standard output drains, as `log.error` (originally `log.err`) writes.
3. `$readSecret` has no termios call to make: a `tty.ReadStream` on
   descriptor 0, never read from, turns raw mode on, and back off before
   the read ends, where libuv restores the settings it saved. The line is
   read a byte at a time with the captured `fs.read`, so no byte after its
   end is lost to a later `stdio.input` read, and the same keys edit it.
   Raw mode also turns `IXON` and `ICRNL` off, which native leaves on, so
   ^S and ^Q are bytes of the line here. ^C and ^\ restore the terminal,
   then signal the process group with the captured `process.kill`; node's
   own handler restores it again at exit. The abort path (`$dieWith`)
   restores it before its SIGKILL, which runs no handler. Node's handler
   restores the terminal for a SIGINT or SIGTERM from outside too; for
   SIGHUP and SIGQUIT, which it leaves to their default action, the read
   adds a listener while it waits (only where the signal has none), which
   restores the terminal, goes, and sends the signal again.
4. One read at a time, as native's `secretBusy`: while `$secretActive`
   holds a read, another `$readSecret` gives `IoError("another secret read
   is in progress")`, of kind `"invalid"`, at once, with no prompt and
   nothing read. Standard input that is no terminal is kind
   `"unsupported"`, as on native.
5. A library build has none of these: `$streamIsTerminal` and
   `$readSecret` only throw there, as every capability function does.
   `task stdio.readSecret(p)` runs the read as the child's one frame
   (`$readSecretTask`), as `task clock.sleepMs(ms)` does.

tests/stdio_terminal.rs runs each program on a pty, natively and on node.

## S1-17: host facts

`env.cwd()`, `env.homeDir()`, `env.tempDir()`, `env.configDir()` and
`env.hostname()` call `$envFact(code)` (`src/jsgen-runtime-caps.js`), with
src/check/capabilities.rs's `env_fact` code, as native calls
`lsc_env_fact`:

1. The variables come from the copy `env.get` reads (`$envCopy`), so a
   change to `process.env` after the program starts changes nothing, as
   on native. A value counts when it is not empty and under 4096 UTF-8
   bytes, and loses its trailing slashes.
2. `env.cwd()` is the captured `process.cwd()`, uv_cwd(3): getcwd(3)
   into a buffer of the OS's PATH_MAX, as native's. Node caches it until
   a `process.chdir`, so `env.cwd()` first calls the captured
   `process.chdir(".")`, which drops the cache without moving: a
   directory removed while the program runs is then `"notFound"`, as
   natively. Node's permission model (`lsc caps --target node`'s
   command) refuses that chdir, a read of the directory, but not
   `process.cwd()`, which then gives the cached path, the directory node
   started in; no LightScript code can change it. `fs.realpathSync`
   would be refused there, and it has no PATH_MAX limit on Linux. A path
   of PATH_MAX bytes or more is ERANGE, or ENOBUFS when it just fits
   uv_cwd's second try, both native's plain "I/O failed". Node cannot
   start in a directory removed before it starts, so that case never
   reaches it.
3. `env.homeDir()` with no `HOME` asks the captured `os.userInfo()`, which
   is `getpwuid_r(geteuid())`, as native's C runtime is on macOS. On
   Linux, native reads `/etc/passwd` alone, so a user that only NSS knows
   has a home on node and none natively, as with `env.userName()`.
4. `env.hostname()` is the captured `os.hostname()`, gethostname(3).
5. `env.platform` and `env.machine` are `$envPlatform` and `$envMachine`
   (`src/jsgen-runtime.js`), read from `process.platform` and
   `process.arch` once at load, with `"x64"` written `"x86_64"`. They need
   no grant. Native fixes them when it builds. On an OS or CPU that lsc
   does not build for natively, node's own word passes through
   (`"win32"`, `"freebsd"`, `"riscv64"`, `"ia32"`, ...): the checker's
   "is never" error still refuses comparing with those words, and the
   reference says so ("Host facts", item 6).
6. A library build has none of the five: `$envFact` only throws there, as
   every capability function does.

tests/node_env_dirs.rs runs tests/env_dirs.rs's program in its
environments, plainly and under the poisoned prelude, and again under the
node command `lsc caps --target node` prints; it also holds node to
native at PATH_MAX and for a directory removed while the program runs.

## S2-05: no keychain

The node target has no `keychain` (C7; docs/reference.md, "Keychain"). `lsc build --target
node`, with or without `--main`, refuses a program that names it, before
any code, at its first `keychain.*` call, else at the first function that
lists `keychain`: "`keychain` needs native macOS: the node target has no
keychain", with a help line that names the other ways to keep a secret.
`lsc check --target node` refuses it as the build does, as it refuses a
`camera` one; a native `lsc check` passes it. Node has no keychain API
of its own: a module such as `keytar` would be native code, and running
`/usr/bin/security` would need `proc` and take 9 to 41 ms a lookup, by
the machine's load, with other access rules (its items belong to
`security`, not to the program). So the target refuses rather than
fakes it. tests/node_keychain.rs holds the
refusal; compiler/lsc/js.lsc refuses the same program (`jsUnported`).

## Slice T5

**Scope.** Slice T5: the TypeScript
boundary for waiting code. A library export that waits
returns a `Promise`. A task handle, a channel, a service and a `Seq` or
`Iterator` stay off the boundary. List parameters cross, checked and
copied. Export calls need a host, so the tests are a host harness, not a
golden program.

**Takeaways.**

1. A waiting export returns a plain `%Promise%` from the `Promise`
   constructor captured at load. It settles only through that
   constructor's resolve and reject functions, with the call's own result.
2. A bad argument, a deadlock of the call and a runtime error each reject
   the promise. Nothing throws out of a scheduler slice, nothing ends the
   host, and the library still has no kill path.
3. A deadlock rejects only the call whose tasks all wait. A runtime error
   rejects every pending call and leaves the runtime unusable, as section
   3.14.6 item 4.2 says. Since the change in "A JS method's throw fails only its call", a JS object's method that
   throws rejects only its call ("A JS method's throw fails only its
   call").
4. The host test (`tests/node_waiting_exports.rs`) runs plain, under the
   poisoned prelude with new `Promise` probes, and under that prelude with
   host callbacks let through. The host keeps its exit status and its
   listeners in all three.

**Design** (`write_export` in `src/jsgen.rs`; `src/jsgen-runtime-library.js`;
the root-call record in `src/jsgen-runtime-tasks.js`).

1. The wrapper. For a waiting export `f`:

   ```js
   function $e_total($v_xs) {
     try {
       $checkList($v_xs, "total: xs");
       // ... each element read as an own data property, checked, copied
       $v_xs = $lp0;
     } catch ($e) {
       return $rejected($e);
     }
     return $runExport("total", $f_total($v_xs), null);
   }
   ```

   1. The checks and copies of section 5.4 run before the call returns
      (section 3.14.8 items 2 and 3). A failed check gives a rejected
      promise with the `TypeError`, not a throw.
   2. The last argument of `$runExport`, `out`, sends the result out
      (item 5): `null` when it goes out as it is, `$handleOut` for an
      interface value, or a generated helper that copies each list in it.
   3. The `.d.ts` says `Promise<T>`, and `Promise<void>` for no result.
2. A root call (`$Root`). Each export call is one: a program's `main` is
   the other kind. A task records its root (`t.root`), and a task inherits
   the root of the task that starts it. A root counts its live tasks and
   the tasks it has in the run queue, and it holds its own services.
   1. No value that could wake a task crosses an export (item 7), and a
      library has no module-level state. So a task of one call can wake
      only tasks of the same call.
   2. Services close per root: when an export call's root task ends, only
      that call's mailboxes close. T2 closed every service when `main`
      ended, which under two concurrent calls would strand the second
      call's service callers.
3. The schedule.
   1. `$runExport` puts the root task at the tail of the run queue and runs
      one slice at once, inside the call (`$runSlice`). A call whose work
      fits one slice (1,000 steps or 5 ms) settles before it returns.
   2. Work past that goes on in later slices through the captured
      `setImmediate`, shared by every pending call in FIFO order. Host
      callbacks run between slices, never inside a step. The one
      exception: since the change in "A JS object as an interface value", lsc code can call a JS object's
      method inside a step ("A JS object as an interface value").
   3. A call made while a slice runs joins that slice's queue. A host's
      promise hook (`async_hooks`), which runs inside a resolve function,
      can make one, and since the change in "A JS object as an interface value" so can a JS object's method.
4. Settling.
   1. The root task ends: `$rootDone` resolves the promise with the copied
      result (item 5).
   2. Deadlock (the recommended option). After each step, if the
      stepped task's root has live tasks, none in the run queue, and no
      pending host operation, no task of that call can ever run again.
      `$rootStuck` drops its tasks and rejects the call with
      `<export>: deadlock: every task is waiting`. Other calls run on. If
      every live task in the runtime waits, each root with a live task is
      found this way, so each blocked call rejects.
   3. Abort. A JS exception anywhere in a slice (inside a step, or in the
      queue, clock, deadlock or scheduling calls around it; a runtime bug,
      or a stack overflow) stops the scheduler. `$runSlice`'s `catch` first
      clears the queue and marks the runtime unusable with plain stores,
      which cannot throw, and then calls the library's `$abort`. Every
      pending call rejects with one `Error`,
      `<export>: runtime error on the node target: <message>`, naming the
      export whose task threw. Every later call to a waiting export rejects
      at once with
      `<export>: the runtime stopped after an earlier runtime error: <message>`.
      A plain (non-waiting) export does not use the scheduler, so it still
      runs after an abort. Since the change in "A JS method's throw fails only its call", a JS object's method that
      throws, or whose result fails its check, takes no abort: it rejects
      only its call ("A JS method's throw fails only its call").
   4. A rejection waits one microtask (`$rejectLater`), so a host that
      awaits the call at once has its handler in place first (security
      item 5).
   5. A settling call that cannot go out now (a stack overflow in the
      resolve call, or in the `then` call that queues a rejection) leaves
      the root on the pending list with its outcome recorded. `$flush` sends
      it later, from a shallower stack: at the start and end of each export
      call, after each slice from `setImmediate`, and in each rejection's
      microtask. One root that cannot be settled does not stop the others.
   6. `$deadlock`, which the shared slice code calls when the run queue is
      empty and tasks are live, rejects each stuck root as a second check.
      Neither it nor `$abort` throws.
   7. A call from a nearly full stack (review of the PR).
      1. The wrapper runs every statement after its first inside a `try`,
         and its `catch` has its own `try`. `$runExport` and `$rejected`
         never throw once they are entered.
      2. Before `$runExport` makes a promise, `$hasRoom` recurses a small
         function inside a `try`, first 4,096 frames, then 512.
         1. 4,096 frames fit: the first slice runs inline, as above.
         2. Only 512 fit: the call is linked and queued, and its first
            slice runs from a microtask, on a shallow stack. Each such call
            queues its own microtask, so each gets one slice, as an inline
            call does. While one is due, no slice schedules a
            `setImmediate`; the last one does, if work is left.
         3. Fewer than 512 fit: the call returns `$noStack` and changes
            nothing. `$rejected` refuses the same way below 512.
      3. `$noStack` is one promise that the runtime made at load and
         rejected with
         `lsc: a waiting export was called with too little stack left`.
         Its handler was attached before it rejected, so node never sees an
         unhandled rejection. Every refused caller gets it, so the promise
         and its error are frozen (security item 9).
      4. The reason for the 512-frame floor: `new Promise` calls its
         executor, and if the executor overflows, the promise rejects with
         no handler. Node's rejection callback then overflows too and
         writes `Exception in PromiseRejectCallback` to standard error.
      5. Every call to `$hasRoom` and `$flush` in `$runExport` and
         `$rejected` sits inside a `try` that returns `$noStack`. So an
         overflow at their entry never reaches the wrapper's `catch` as a
         bare `RangeError`, and never drops a call's own promise.
      6. A call whose first slice overflows anyway takes the abort path
         (item 3).
      7. One case still throws: when the host's own call into the wrapper
         overflows before the wrapper's first statement runs. No runtime
         code has run then, and no state has changed.
   8. No call is left pending. A resolve that throws three times makes the
      runtime take the abort path (`$stop`), and the call goes back to
      pending, so the next flush rejects it with the abort error. A
      rejection that throws (only a stack overflow can make it throw) stays
      owed, and every flush tries it again.
5. Results (section 3.14.8 item 4). A primitive and a struct of scalars
   (frozen, with a `null` prototype) go out as they are. A list is copied
   level by level into fresh arrays. Each copy gets an own,
   non-enumerable `then` of `undefined` and is frozen (`$sealOut`). So the
   resolve function's read of `then` stops at the copy. Another task of
   the library may still hold the result, and `Object.freeze` is shallow,
   so a struct that holds a list, at any depth, goes out as a fresh struct
   whose lists are such copies (`Ctx::value_out`, as for a JS method's
   argument; `$runExport`'s `out`). The copy reads only lsc values, so a
   throw in it, such as a `RangeError` on a recursive struct thousands of
   levels deep, rejects only that call ("<name>: the result cannot go
   out: <message>"), and the scheduler goes on. The export promise itself
   has no own property, so the caller's `await` takes the engine's fast
   path and reads no `then`.
6. List parameters, plain and waiting. `$checkList` tests `Array.isArray`;
   `$listLength` reads `length` once and needs a non-negative integer
   `number`; each element is read as an own data property (`$listElem`),
   checked, and written into a fresh array with a null-prototype
   descriptor. `emit_list_check` emits this for a list parameter and for a
   struct's list field alike. A nested list, or an element the boundary
   cannot check, is a compile error that names the type.
7. Not exportable: `Task<T>`,
   `Channel<T>`, a service handle, `Seq<T>` and `Iterator<T>`, as a
   parameter or a result, alone or inside a type, from a plain or a
   waiting export. Each is a compile error that names it.

**Decisions.** Each follows section 3.14.8; each can be revisited.

1. Channels, services and task handles stay refused at an export, not
   wrapped as host handles.
   1. Section 3.14.8 item 6 makes them compile errors in J2.
   2. A handle that could wake a parked task would link two export calls.
      A deadlock of one call could then no longer be found exactly, which
      per-call deadlock detection needs.
   3. Wrapping needs an unforgeable handle that works in one library
      instance only, and a promise per method call. Nothing needs it yet.
2. A `Seq` or `Iterator` stays refused at an export. Section 3.14.8
   item 6 requires it. A host-driven sequence would need a decision on who
   drives a waiting generator, and would expose the generator object, and
   through it `$INNER` and `$innerReq`. `holds_sequence`
   (`src/jsgen/generators.rs`) keeps its note: it is enough only while the
   checker refuses a stored `Seq`.
3. The first slice runs inside the export call. A call that fits one
   slice needs no host callback, so it settles even where node cannot run
   one (deviation 1). No host callback runs inside the slice either way.
   Since the change in "A JS object as an interface value", a JS object's method that lsc code calls is host
   code inside the slice. It must return; a throw fails only its call
   ("A JS object as an interface value", takeaway 5).
4. A deadlock rejects that call only (the recommended option, the
   default until answered). A runtime error rejects every pending call
   and makes the runtime unusable (section 3.14.6 item 4.2).
5. Rejections wait one microtask; resolutions do not. A promise that
   rejects with no handler enters node's unhandled-rejection bookkeeping,
   which runs the iterator protocol over a `Map`. Under a patched
   `%IteratorPrototype%[Symbol.iterator]` that bookkeeping ends the host
   with exit status 1, although the host handles every rejection.
   1. So `POISON_PRELUDE` gates that method rather than poisoning it, as
      `PROC_GATES` gates others ("J2 slice C4", decision 6): a caller in a
      `node:` module reaches the original, and the runtime, generated code
      and every other caller meet the poison. On node 26 a host's own
      refused `async` method that rejects (`$dropRefused`) set the
      bookkeeping off and ended the poisoned run of
      `tests/node_interface_objects.rs`. Node 26's `SafeMap` iterators are
      the built-in `Map` iterators; node 24's had their own
      `[Symbol.iterator]`.
6. The runtime attaches no handler of its own to an export's promise.
   A handler would need a `then` or an `await` that reads `constructor`
   on the export promise, which a host can patch. A host that ignores a
   rejected call gets node's default for an unhandled rejection, as with
   any promise API (section 3.14.9 item 3.2).
7. Every error the runtime builds uses a constructor captured at load
   (`$ErrorCtor`, `$TypeErrorCtor`). T1 to T4 wrote `new TypeError` and
   `new Error` in the runtime and in `emit_struct_check`; every copy
   changed.
8. List parameters are accepted, plain and waiting, copied by the one
   emitter that struct list fields use, with a checked `length`.
9. Calls from a deep stack, by room left (design item 4.7).
   1. With ample room (4,096 probe frames), the first slice runs inline,
      as decision 3 says.
   2. With less room (512 frames), the first slice runs from a microtask.
      At a 512-frame margin alone, the reviewer found that 384 frames
      aborted and 448 passed for a trivial first slice. The review asked for
      `setImmediate` here. A microtask was used instead, because under the
      poisoned prelude no `setImmediate` callback runs (deviation 1), and
      those calls would never settle. With the microtask, the scratch probe
      below had no aborts; with the 512 margin alone it had one.
   3. Below that, the call is refused with `$noStack`, and nothing throws
      or changes.
   4. A first slice that overflows anyway takes the abort path, and the
      runtime becomes unusable. That fails closed: after a throw inside a
      step, the scheduler state may be torn.

**Security.**

1. No kill path. A library still leaves out `jsgen-runtime-host.js`.
   `tests/node_boundary.rs::a_library_build_carries_no_kill_path` and
   `waiting_exports_return_promises` grep a library with waiting,
   deadlocking and aborting exports for `process.on`, `process.kill`,
   `_kill`, `SIGKILL`, `uncaughtException`, `beforeExit`, `exitCode`,
   `stderr`, `writeSync` and the program-entry names. The host test checks
   exit status 3 and no signal, an empty standard error, and unchanged
   listener counts for `uncaughtException`, `unhandledRejection`,
   `rejectionHandled`, `beforeExit`, `exit` and `warning`.
2. Captured built-ins. The library captures `Promise` and
   `Promise.prototype.then` at load. The generated code names no
   `Promise`, `then`, `setImmediate`, `queueMicrotask`, `async` or
   `await` (`waiting_exports_use_only_captured_promise_and_timer_built_ins`).
3. No `then` on a host value. An argument is tested with `typeof`, a
   `WeakMap` brand or `Array.isArray`, and copied. No host value is ever
   passed to a resolve function, awaited or read for `then`. The host
   test passes a thenable, a `Proxy` whose traps count every read, and a
   `Proxy` of an array: the thenable is never called, `then` is never
   read, and the plain-object `Proxy` sees no read at all. Since
   the change in "A JS object as an interface value", a JS object passed for an interface is read: each field
   and method once ("A JS object as an interface value", design item 2).
   The object is never passed to a resolve function, and a method's
   promise result is refused without a `then` read.
4. The promise is settled only through the functions its captured
   constructor gave. A resolve with an object reads `then`: a struct has
   none, and a list copy has an own `then` of `undefined`.
5. `$rejectLater` calls the captured `then` on `$tick`, a promise the
   runtime made and fulfilled at load. `$tick` has an own `constructor` of
   `undefined`, so `then`'s species lookup stops there and makes the
   derived promise with the built-in `%Promise%` (section 3.14.9 item
   2.2). Its callback never throws, so the derived promise never rejects.
6. Records. `$Root` and `$Capability` records have the frozen `$NoProto`
   prototype; the poisoned prelude gains getters and setters on
   `Object.prototype` for `root`, `live`, `queued`, `services`, `closing`,
   `prevRoot`, `nextRoot`, `outcome`, `outValue` and `tries`.
7. Resolve and reject run inside a `try` (`$settle`, `$deliver`), so a
   host's promise hook that throws cannot reach the scheduler. A settling
   call that throws is tried again at the next flush (design item 4.8).
   Settling a settled promise does nothing.
8. Stack exhaustion. A host controls how deep the stack is when it calls
   an export. The design section above (item 4.7) lists what then happens.
   The probe from the review of the PR made 400 calls near the limit. On
   the old code, 325 of them threw, the other 75 did not settle, and a
   later call did not settle either. Now every call that entered the
   wrapper returns a promise, and every promise settles. With a scratch
   host, 2,630 calls entered the wrapper near the limit: 2,555 resolved and
   75 were refused. A counter at the wrapper's first statement showed that
   2,630 calls entered and 2,630 returned. The same probe with a recursing
   export (`boom(400)`) aborted the runtime once when only the 512-frame
   margin existed. With the microtask path, it did not abort at all.
9. Shared objects are frozen. The runtime hands the same object to more
   than one caller in two places only:
   1. `$noStack` and its error, to every refused call;
   2. the abort error (`$abortError`), to every call pending at an abort.
   Both are frozen with the captured `Object.freeze`. Before this fix,
   The reviewer's probe had caller X define
   `then: (res) => res(42n)` on `$noStack`, and caller Y's own refused call
   then resolved to 42, a value LightScript never computed. Every other
   value that crosses the boundary is made per call: each promise, each
   `TypeError` from a check, each deadlock and "runtime stopped" error,
   and each result copy (a struct is new per call and frozen). Strings,
   numbers and bigints cannot be changed.

**Deviations and limits.**

1. Under the full poisoned prelude, node runs no `setImmediate` callback at
   all: its own `processImmediate` writes array indices through
   `Array.prototype`, calls `Array.prototype.pop` and reads the
   `%TypedArray%.prototype.length` getter, all poisoned, and ends the
   process with exit status 1. A host that patches these cannot use
   `setImmediate` either. So under that prelude only calls that fit the
   first slice settle; the third host run puts back only those probes and
   runs calls of many slices.
2. `Promise[Symbol.species]` is probed only once the host's imports have
   loaded: node's ESM loader calls `then` on each module's evaluation
   promise. `Promise.prototype.constructor` is not probed: the host's own
   `await` reads it.
3. A promise hook (`async_hooks`) runs host code inside resolve and
   reject. That is same-realm host code, which section 3.14.9 leaves out
   of scope until J4; `$settle` keeps its exceptions out of the scheduler.
4. Under the first slice, a call runs on the host's own stack, so a plain
   recursion overflows a little sooner than from a `setImmediate`
   callback. Either way the result is the abort path above.
5. No TypeScript compiler is available offline, so the host is an ES
   module and the `.d.ts` is tested as text
   (`the_cli_writes_promise_types_for_waiting_exports`,
   `waiting_exports_return_promises`).
6. `$hasRoom` counts frames, not bytes. Once the JIT optimizes `$probe`,
   each of its frames uses less stack, so the room it guarantees shrinks.
   A first slice that still overflows takes the abort path. The 4,096-frame
   probe costs each waiting export call a few microseconds; nobody has
   measured it.
7. A call that runs its first slice from a microtask no longer settles
   before it returns, and its slice runs before the host's next macrotask,
   as an inline slice would.
8. `$noStack`'s error does not name the export: the name is known only
   inside `$runExport`, and building a message needs stack.
9. After an abort, plain exports still run: they use no scheduler state.
   Only waiting exports refuse.

**Tests.**

1. `tests/node_waiting_exports.rs`, one host in three runs (plain;
   poisoned, with probes for the `Promise` statics,
   `Promise[Symbol.species]`, `Array.prototype.then` and
   `Object.prototype[Symbol.asyncIterator]`; poisoned with host callbacks
   let through). The host checks:
   1. native's lines for the same calls as a native `main`: a list sum
      over tasks, a service loop, an error-struct result, a struct result
      and a nested list result;
   2. a plain promise with no own property; a frozen list copy with an own
      `then`; a frozen struct; `Promise<void>` resolving `undefined`;
   3. bad arguments: no throw, and a rejected `TypeError` for a bad
      element, a bad range, a `number` for a `bigint`, a list-like object
      and a look-alike struct;
   4. a thenable and two `Proxy` objects, as a struct, a list and an
      integer;
   5. two stuck calls, each rejected, beside a call that resolves; a call
      that deadlocks after 2,000 service calls, beside a 4,000-call loop
      and a short call that both resolve; an array the caller changes
      while the call is parked;
   6. calls from a nearly full stack: the host recurses to the limit and
      calls `slow` at each of the 3,000 levels on the way back. Each promise
      it got resolves or is refused, and then a fresh call from a shallow
      stack resolves. How many calls are refused is not checked, because
      it depends on the JIT;
   7. an abort that rejects its own call and a pending one, then a later
      call that rejects at once;
   8. exit status 3, no signal, empty standard error, unchanged listener
      counts. A promise that never settled would end the host early with
      node's exit status 13, so the exit status also bounds the time.
2. `a_struct_from_another_library_instance_is_refused`: two imports of one
   library under two URLs. Instance B refuses a `Point` from instance A,
   and takes A's list result as a list.
3. `the_shared_no_stack_promise_is_frozen`, plain and poisoned. It runs a
   fresh node process, so the JIT has not yet shrunk the probe's frames.
   The host collects refused calls near the stack limit and checks that
   they share one frozen promise. Defining `then` or `constructor` on it
   throws a `TypeError`, and neither becomes an own property. The error is
   frozen too. Another refused caller still sees the refusal.
4. `a_call_with_little_stack_left_runs_its_first_slice_from_a_microtask`,
   plain and poisoned, with nothing added to the runtime.
   1. How it tells the paths apart: an inline call has settled when it
      returns, so a reaction attached to it runs before a marker reaction
      attached next; a deferred call settles in `$runDeferred`'s
      microtask, after the marker.
   2. The host measures its stack at run time and scans for the band of
      deferred calls, which moves as the JIT warms up.
   3. From the middle of the band, two calls alone both settle as
      deferred. Two more, beside an inline call from a shallow stack, all
      settle, and the shallow call settles inline.
   4. With `$runDeferred` changed to return at once, the host printed "a
      deferred call did not settle", and the test failed.
5. `tests/node_boundary.rs`: `waiting_exports_return_promises` (replacing
   `waiting_exports_cannot_cross_an_export`), `list_parameters_are_copied_or_refused`,
   waiting cases in `channels_and_services_cannot_cross_an_export`, and
   the waiting library in `a_library_build_carries_no_kill_path`.
6. `.d.ts`: `the_cli_writes_promise_types_for_waiting_exports` checks the
   file `lsc build --target node` writes.
7. From the T4 review: `tests/programs/node-generator-nested-slow.lsc`
   ("Slice T4", tests item 5).

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 161 of 177
programs built and matched native (main at 61f2d54). With it, 162 of 178
build and match, plain and under the poisoned prelude. The one new program
is `node-generator-nested-slow`. No program under `tests/programs/` has a
library export, so export calls are tested by the host harness above.

## Slice T4: generators

**Scope.** Slice T4: `yield`, `Seq<T>`,
`for x in seq`, `seq.next()`, `seq.collect()`, `End`, struct iterators
(a struct with `next(mut self) -> T | End`), `as Iterator<T>`, and both
protocols, on the T1 scheduler.

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 152 of 175
programs built and matched native (main at b64cb0a). With it, 161 of 177
build and match, plain and under the poisoned prelude. The nine new ones:

1. the seven M25 programs `m25-control-flow`, `m25-errors-as-items`,
   `m25-iterators`, `m25-lazy-break`, `m25-lines-and-collect`,
   `m25-methods-and-moves` and `m25-tasks-and-authority`;
2. the two new golden programs below.

A scratch run built all 177 programs natively and for node with `--main`
and compared standard output, standard error and the exit status. It found
the same 161 byte-identical to native. `deep-recursion` also builds, but it
carries `// targets: native` and differs by design (exit 137 on node, the
abort path). `m25-unix-socket` stays blocked by `Listener` and `Stream`.
Native printed the same lines on 50 of 50 runs of each new program and of
`m25-tasks-and-authority`.

**Semantics, and their native sources** (docs/m25-generators.md;
`generator_function`, `generator_yield`, `generator_end`, `generator_for`,
`generator_collect` and `iterator_value` in `src/codegen/generators.rs`).

1. A call to a generator runs no statement. It copies the arguments into
   the frame and returns the sequence (`generator_function`'s
   constructor).
2. Each `next` runs the body to the next `yield` or to its end. After the
   end, every `next` gives `End` (state `-1`).
3. An early `break`, a `return` from the reader, or a sequence that is
   never read drops the frame. The drop frees the frame's slots and runs no
   user statement (`generator.drop.*`).
4. `!` or `?` on an error in a generator body gives the error as the last
   item, then `End` (M25 "Implemented behavior" item 11).
5. A wait in a generator body parks the task that called `next`
   (docs/m25-generators.md, Scope item 8).
6. A generator with the `task` capability takes a task mark on each resume
   and joins the tasks it started before each item and at its end
   (`task_markers` and `lsc_task_join` in `generator_yield`). No task lives
   across a `yield`.
7. A struct iterator's `next` runs on each read. `as Iterator<T>` erases
   it; a read of the erased value calls the struct's `next` again, even
   after it gave `End` (`iterator_value`).
8. `seq.collect()` reads every item into a fresh list.

**Design: option 1, the tagged protocol** (`src/jsgen/generators.rs`, the
"Generators (T4)" section of `src/jsgen-runtime-tasks.js`).

1. Each LightScript generator is one JS `function*`. The JS generator
   object is the `Seq<T>` value. The compiler emits no call to it until a
   read.
2. The protocol is chosen per item type, through a dispatch set
   `s:<item type>` in the waiting analysis. `Seq<T>` and `Iterator<T>`
   share the set of `T`.
   1. Each generator body is its own unit, `g:<name>`. A call to a
      generator never waits, since it runs nothing.
   2. Edges `s:T ↔ g:<name>` put every generator of item type `T` in the
      set. Edges `s:T ↔ S.next` add each struct iterator adapter.
   3. A reader of a `Seq<T>` has the edge `reader → s:T`. So a reader waits
      only if some generator of its item type waits.
3. The pure protocol (no member of the set waits):
   1. the body yields only items;
   2. a reader calls `$seqNextPure(s)`, a plain function, and stays plain.
4. The waiting protocol (some member waits):
   1. the body yields an item as a plain value;
   2. it yields each scheduler request as `($innerReq = req, $INNER)`;
   3. a reader does `let t = $seqNext(s); if (t === $SUSPEND) t = yield
      $seqFrame;`.
   4. `$seqNext` loops on `$RESUME` requests, which resume at once, with no
      frame. It gives any other request to a new frame
      `$seqSlow(s, q, pending)`, which the reader's task runs. That frame
      puts the pending `input` back first, then forwards each request.
5. `End` is `$End`, a frozen null-prototype token, with its own union class
   (`Class::End`, the test `v === $End`). `== End` and pipe-case `== End`
   compile to that test.
6. Early exit: a `break`, a `return` or an unread value drops the JS
   generator object. The runtime never calls its `return()`, so no body
   statement runs, as native (semantics item 3).
7. Errors: `!` and `?` in a generator body emit `yield err; return;` (after
   the task join, item 8). A JS exception inside a generator (stack
   overflow) reaches the scheduler and takes the abort path, as any
   exception in a task.
8. Task joins: a generator with the `task` capability declares
   `let $m = $mark()` at its start. It emits the request `$join($m)` before
   each item and at each exit, and `$m = $mark()` after each item
   (semantics item 6).
9. Struct iterators:
   1. a `for` over a struct keeps the struct in a box `{ __proto__: null,
      v }` and calls `S.next(box)` through the method's own function;
   2. `x.next()` on a struct local boxes it and writes the box back;
   3. `as Iterator<T>` from a struct wraps it in a helper `function*
      $h<n>(v)`, which yields every `next` result, `End` included, so a
      later read calls the struct again (semantics item 7);
   4. `Seq<T>` to `Iterator<T>` is the identity.
10. Integers: `yield_item` commits the item to the item type's
    representation through `int_expr_as`, the same path as a `return`. So
    the number/bigint rule and the `-0` rule hold (`node-generator-edges`,
    the `zero` lines that print `inf`).
11. Evaluation order: every operand goes through `FnGen::operand`, and
    names resolve through `Typed::calls`, as in T1 to T3.

**Why option 1, and not option 2** (a separate JS generator object per
LightScript generator, driven as a frame of the consumer's task).

1. A pure sequence costs no scheduler work. With option 2, every read
   pushes the generator as a frame, and every reader is a `function*`,
   even when no generator of its type waits. Option 1 keeps such readers
   plain (`$seqNextPure`).
2. The T1 frame stack runs a frame to its `return`, and the return value is
   the result. A generator gives many items and stays alive. Option 2 needs
   a new "item, keep me" step kind in `$step`, the scheduler's hot loop for
   every task.
3. Early exit. Under option 2 a dropped generator is still a frame, or is
   known to the frame stack, so a `break` needs scheduler bookkeeping.
   Under option 1 the reader drops its reference and nothing else holds
   the object.
4. A generator passed as a value, stored, and read later, or read from two
   tasks at different times, is one object under option 1. Whoever reads
   it drives it, in the reader's own task. That is native's rule (a wait
   parks the task that called `next`).
5. Evaluation order in the consumer is unchanged: a read is one expression
   in the reader's statement sequence, with no frame between.

**Security decisions.**

1. No JS iterator protocol at run time: no `for...of`, `yield*`, spread,
   `Symbol.iterator`, `return()` or `throw()`. Every resume calls the
   captured `%GeneratorPrototype%.next` through the captured
   `Reflect.apply` (`$seqResume`), with one argument array, `$seqIn`.
2. `r.done` and `r.value` are own data properties of the engine's result
   object, as in T1.
3. `$End`, `$INNER` and `$SUSPEND` are frozen null-prototype objects,
   compared by identity. No LightScript value is one of them, and no item
   is a generator object, since M25 forbids a `Seq` as an item. So an item
   cannot pose as a request.
4. `$innerReq` and `$seqFrame` are module-scoped slots. Each is set and
   read with no user code between, and reset to `undefined` at once.
5. The struct box is a null-prototype literal.
6. A `Seq` or `Iterator` at an export is a compile error that names the
   function (`generators::check_export`, and the five cases of
   `tests/node_boundary.rs::generators_cannot_cross_an_export`). So no host
   value reaches `$seqNext`, and no host can hold a generator object.
7. The poisoned prelude already makes `%GeneratorPrototype%.next`,
   `return` and `throw` and `%IteratorPrototype%[Symbol.iterator]` throw.
   Every generator program passes under it.

**Deviations.**

1. Only `%GeneratorPrototype%.next` is captured. The runtime never calls
   `return` or `throw`, because native's drop runs no user statement
   (design item 6), so there is nothing to capture them for.
2. A generator with a `mut` parameter is a "not yet on the node target"
   error. Native copies the argument into the frame at the call; on node a
   box would alias the caller's value. No program needs it.
3. The dispatch set is keyed by the item type, and `Seq<T>` and
   `Iterator<T>` share one set. Section 3.14.7 item 2 names a set per
   `Seq<T>`. Sharing is needed because `Seq<T>` converts to `Iterator<T>`
   by identity.
4. `$INNER` is one token plus a slot, `$innerReq`, not a wrapper object per
   request (3.14.7 item 2.1). It allocates nothing per wait.
5. `$seqNext` is a plain function that answers `$RESUME` inline, and makes
   the `$seqSlow` frame only for a request that parks. Section 3.14.7 item
   2.2 wrote it as one `function*`.
6. A generator with the `task` capability joins before every item, even
   when it started no task since the last item. Native does the same
   (`generator_yield`). The join of an empty scope costs one comparison.
7. A recursive generator a million frames deep aborts on node with
   "Maximum call stack size exceeded", where native finishes: each nested
   read resumes the generator below it on node's own stack. This is a
   documented limit.

**Tests.**

1. `tests/programs/node-generator-edges.lsc` (pure protocol), with
   native's output:
   1. an infinite generator read partly, with an early `break`;
   2. error items, direct and through a nested generator;
   3. three levels of nesting, a `break` inside a generator, and a
      two-name `for`;
   4. two generators read in turn, a generator stored and resumed later,
      and one moved into a helper;
   5. a struct iterator whose `next` gives `End` and then more items, read
      by a `for` and read erased;
   6. a generic generator, `bigint` items, and `int32` zeros made by `*`,
      negation and `%`.
2. `tests/programs/node-generator-waits.lsc` (waiting protocol), with
   native's output: a generator that waits on a task, one that calls a
   waiting helper, one that receives from a channel, an error after a
   wait, nested waiting generators, an infinite waiting generator, a
   generator read in `main` and then drained in a task, `collect`, a
   struct iterator whose `next` waits on a channel (direct and as
   `Iterator<int>`), a `Seq<int>` generator that does not wait itself
   (`fixed`), and a `Seq<str>` generator with a plain reader
   (`joined`) in the same program.
3. `tests/golden_node.rs`:
   1. `an_exception_inside_a_generator_takes_the_abort_path`: a deep
      recursion inside a pure and a waiting generator, plain and poisoned;
      stdout `1`, the stack-overflow abort line, signal 9;
   2. `generator_protocols_follow_the_item_type`: in the waiting program,
      the `Seq<int>` readers and generators are `function*`, the
      `Seq<str>` reader `joined` is a plain function that calls
      `$seqNextPure`, and `fixed`, which does not wait, is a `function*`
      with no `$INNER`.
4. `tests/node_boundary.rs::generators_cannot_cross_an_export`: a pure
   and a waiting generator export, a `Seq` parameter, an erased
   `Iterator` result, and a generator with a `mut` parameter.
5. Added in Slice T5, from the T4 review: `tests/programs/node-generator-nested-slow.lsc`,
   with native's output. Three tasks each read a chain of three waiting
   generators whose inner one parks on a channel before each item, so every
   level of every read takes `$seqSlow` while the other tasks' reads are
   parked. `$innerReq` and `$seqFrame` are module-level slots; the golden
   run checks the lines plain and under the poisoned prelude.

**Benchmark.** `bench/efficiency/generator.lsc` sums 1,000,000 ints from
a generator with a `for` in `main`. `generator-waiting.lsc` is the same
sum, with one more `Seq<int>` generator that waits (and never runs), so
the loop takes the waiting protocol. The hand-written version is a JS
`function*` of `bigint`s read by `for...of`, with plain `bigint` addition.
CPU time (user plus system) of the whole process, as in Slice T3, median
of 5 runs, node 26.4, built with `--main`, on the Mac mini at a load
average of about 4. Compare only within the table.

| Program | CPU time | Net of startup |
|---|---|---|
| `generator.lsc` (pure protocol) | 58.2 ms | 26.1 ms |
| `generator-waiting.lsc` (waiting protocol) | 57.6 ms | 25.5 ms |
| hand-written `function*` with `for...of` | 48.9 ms | 21.4 ms |
| a `while` loop with the same sum, in LightScript | 38.7 ms | 6.6 ms |
| `empty.lsc` (startup) | 32.1 ms | |
| a one-line JS module (startup) | 27.5 ms | |

1. Net of startup, the generator is about 1.2 times the hand-written JS
   generator, under section 3.14.10 item 4's two-times bar.
2. The two protocols cost the same here: every request in this loop is an
   item, and `$seqNext`'s extra test is one comparison per item.
3. The generator costs about 20 ns per item over the `while` loop. That is
   the engine's generator resume, which the hand-written version also pays.

## Slice T3: `.then`

**Scope.** Slice T3: `h.then.map(f)`,
`h.then!.m(a)`, `h.then.m(a)` and their chains, on the T1 scheduler. It
also adds `xs.parallelMap(f)`, which `m17-then-widened-callback` needs
(deviation 1).

**Count** (`tests/golden_node.rs`,
`programs_print_expected_output_on_node`). Before this slice, 138 of 174
programs built and matched native (main after the generator-frame change). With it, 151 of
those 174 build and match, plus the new golden program below: 152 of 175,
plain and under the poisoned prelude. A scratch run that built all 175
natively and with `--main` found the same 152 byte-identical to native (standard output
and standard error together, and the exit status); `deep-recursion`, which
carries `// targets: native`, is the one other program that builds. The
thirteen that now build are `closures` (for
`parallelMap`) and the twelve `.then` programs: `m17-then-map`, `m17-then-map-chain`, `m17-then-methods`,
`m17-then-named-map`, `m17-then-unit`, `m17-then-bang-infallible`,
`m17-then-widened-callback`, `m17-then-does-not-wait`,
`m17-then-task-scope`, `m17-then-owned-errors`, `m18-task-uses` and
`m17-await-task-expressions`. Each `.then` program matches native byte for byte, plain and
under the poisoned prelude. Native printed the same lines on 50 of 50
runs of each.

**Semantics, and their native sources** (docs/m17-await-then-closures.md;
`Parser::then_expr` in `src/parser.rs`; `spawn_then` in
`src/codegen/tasks.rs`).

1. The parser turns every form into one closure over the whole result:
   1. `h.then.map(f)` passes `f`;
   2. `h.then.m(a)` is `$then<n> => $then<n>.m(a)`;
   3. `h.then!.m(a)` is `$then<n> => $then<n>!.m(a)`, where the `!` is
      `ThenBubble`;
   4. `h.then.map(f).m(a)` is `$then<n> => f($then<n>).m(a)`: a suffix
      after `.map(f)` stays in the same continuation.
2. Evaluation: the handle, then the closure, in the parent, in source
   order. A closure literal copies its captures then, as every closure
   does.
3. When the continuation runs: `spawn_then` starts a new task
   (`lsc_task_spawn`), owned by the parent, that waits for `h` and then
   calls the closure. So the continuation runs after `h` ends, in its own
   task, never in the parent. `.then` itself never waits.
4. What it returns: the new task's handle, a `Task<U>` where `U` is the
   closure's result. A chain `.then` waits for that task in turn.
5. Errors: the closure gets the whole result, value or error. `.then!`
   returns an error member of the result as the continuation's value, and
   passes the result through when it has no error member (the checker
   allows an empty error set, `check/unions.rs::bubble`; native's
   `codegen/unions.rs::bubble`). An error the continuation returns is the
   new task's result, as any other value.
6. Waiting: the closure may wait, since it runs in its own task. A task it
   starts is joined by the closure itself, as in any closure.
7. Ownership: the parent's join waits for the `.then` task, which waits for
   `h`. A `.then` whose task is never waited must sit in an `await:` block,
   as a `task` must (`m17-then-task-scope`).

**Design** (`FnGen::then_task` in `src/jsgen/tasks.rs`,
`src/jsgen-runtime-tasks.js`).

1. `.then` compiles to `$spawnThen(h, f)`, or to
   `$spawn($thenWaiting(h, f))` when the closure's unit is in the waiting
   set. The handle and the closure go through `FnGen::operand`.
2. A plain continuation takes the generator frame's direct-argument path: `$spawnThen`
   makes a plain call started as a task, as `$spawnCall1` does, with no
   generator frame and no argument list.
   1. The record holds the arrow in `plainFn`, and the handle in `plainA`
      with `plainN` 3.
   2. Its first step (`$thenWait`) sets `plainN` to 4 and calls
      `$waitTask(h)`, the same wait as `x <= h`. The result lands in the
      task's `input`: at once, after a turn at the tail, or from `h`'s
      `$finish` when the task parked.
   3. `$runPlain` then calls `fn(input)` directly, and the value is the
      task's result.
   4. `$waitTask`'s inline path, which runs a lone queued plain call in
      the waiter's step, skips a `.then` task (`plainN` 3 or 4), since that
      task must wait for its own handle first.
   5. No new record field: `plainN`, `plainA` and `input` exist, and the
      poisoned prelude squats all three.
3. `$thenWaiting` is a runtime generator, the one frame of a task with a
   waiting continuation. It does `yield $waitTask(h)`, then `yield fn(r)`,
   which the scheduler pushes as the task's next frame.
4. Integers: the continuation's result is the closure's own `return`, so
   that lowering and its `-0` rule apply unchanged. `x => x * -5` on a
   `number` is `($v_x * (-5) + 0)`, `x => -x` is `(0 - $v_x)`, and
   `x => x % 2` is `($v_x % 2 + 0)`. The runtime passes the value on and
   does no arithmetic of its own (`node-then-edges.lsc`, the three `zero`
   lines).
5. `ThenBubble` compiles as `!` (an `if (<error test>) return` in the
   closure), or to its operand when the result has no error member.
6. The unit that contains `.then` starts a task, so it takes a mark and a
   join (T1 design item 5) and waits. The closure's own unit waits only by
   its own facts: it runs in the new task, so no edge links it to the
   caller.
7. Native coerces the result to the closure's parameter and the closure's
   result to `U`. On node an integer's width decides `number` or `bigint`,
   and no runtime frame knows the types, so a `.then` whose parameter or
   result would change an integer's representation is a compile error that
   names it (`same_int_repr`; unit test
   `a_then_continuation_refuses_only_an_integer_representation_change`).
   The checker does not widen an integer's width here today (a `uint8`
   result to an `int | str` closure is its error), so no program reaches
   it.

**Security decisions.**

1. No host promise. `.then` never calls `Promise.prototype.then`, and no
   `then` or `constructor` is looked up: the continuation is a scheduler
   step or frame, and its wait is `$waitTask`. The poisoned prelude already makes
   `Object.prototype.then`, `Promise.prototype.then`, `catch` and
   `finally` throw, and all thirteen `.then` programs pass under it.
2. The closure is compiled code (an arrow, or a `function*`), called
   directly, as `$listMapWaiting` calls its closure. No host value reaches
   `$spawnThen` or `$thenWaiting`: a task handle cannot cross an export,
   and a function that uses `.then` starts a task, so it waits. Since
   Slice T5 a waiting export can start one, but only on the checked
   copies of its arguments, and no handle crosses the boundary.
3. A library build keeps no kill path: nothing in this slice adds to the
   host file. Slice T5 lets a library export start a task, and shows again
   that the library has no kill path ("Slice T5", security item 1).
4. No new record, field, token or built-in: the new code uses only
   `$waitTask`, the existing plain-call fields, and the scheduler's
   captured `%GeneratorPrototype%.next`.

**Deviations from native.**

1. `xs.parallelMap(f)` runs `$listMap` in the calling task: each item in
   order, with no task between. Native splits the list into up to sixteen
   ranges, runs each as a task and joins them (`parallel_map`,
   `src/codegen/closures.rs`). The closure cannot wait (the checker, and a
   node plain-use fact: "a waiting closure passed to `parallelMap`"), so
   the ranges in order on one thread are one of native's schedules, and
   the result list is the same. Only the order of a closure's own prints
   can differ, and native's order there varies.
2. Schedule. The `.then` task joins the tail of the run queue, as a `task`
   does (section 3.14.3 item 9). Native runs tasks on several threads, so
   the order of prints from different tasks varies there:
   1. `a = task say("a")`, `a.then.map(x => print("then"))`,
      `task say("c")` in an `await:` block: in 200 native runs, 199
      printed `c`, `a`, `then` and 1 printed `a`, `c`, `then`. Node prints
      `a`, `then`, `c`.
   2. The same with `a` waiting on its own task: native printed node's
      order `c`, `inner`, `late`, `then` in 197 of 200 runs.
   3. On every run of both targets, the continuation runs after its task
      ends. `tests/golden_node.rs::node_schedule_runs_then_continuations_in_fifo_order`
      checks node's order, not parity.
3. The runtime names are `$spawnThen` and `$thenWaiting`, where section
   3.14.3 item 5 wrote `$rt.then` and `$rt.thenWaiting`. A waiting
   continuation's frame is the one item 5.3 describes; a plain one has no
   frame (design item 2).

**Tests.**

1. `tests/programs/node-then-edges.lsc`, with native's output, plain and
   poisoned: a chain of four continuations (`.then.map`, `.then.m`,
   `.then!.m`, `.then.map`), a chain of two maps, an error that a
   continuation makes, an error forwarded by `.then!`, `.then` on a task
   that has already ended (and `.then!` on one), `.then` inside a channel
   `while <:=` loop and inside a service method, a capture, a
   continuation that waits, a `.then` inside a continuation, and a `.then`
   task that an `await:` block joins, and int32 continuations whose result
   is a zero made by `*`, negation or `%` (`1.0 / zero` prints `inf`, as
   native). Native printed the same lines on 50 of 50 runs.
2. `tests/golden_node.rs`:
   1. `node_then_deadlock_matches_native`: a `.then` task waits on a task
      parked on a channel with no sender, and `main` waits on the `.then`
      task. Plain and poisoned: stdout `before`, the exact deadlock line,
      signal 9, as native (5 of 5 native runs);
   2. `node_schedule_runs_then_continuations_in_fifo_order`: deviation 2, 10 runs plain
      and 10 poisoned;
   3. `waiting_closures_passed_to_sort_by_or_parallel_map_are_refused`
      gains the `parallelMap` case with a waiting callee.
3. The unit test of design item 7.

**Benchmark.** `bench/efficiency/then.lsc` starts 100,000 tasks, each
with a `.then` continuation that adds 1, and waits on the continuation's
task, each pair in its own `await:` block. The hand-written version uses
an `async` call for the task, the promise's own `then` for the
continuation, `await` for the wait, and plain `bigint` addition. CPU time
(user plus system) of the whole process, from `process.cpuUsage()` in a
`process.on("exit")` listener that a `--import` preload adds, median of 5
runs, node 26.4, programs built with `--main`, on the Mac mini. Each
table comes from one run of every row; compare only within a table.

After the merge of the generator-frame change, at a load average of about 28 (1 minute).
"Generator frame" is the same build with the plain continuation hand
edited back to the first version of this slice, a runtime generator
(`$spawn($thenGen(h, f))`, where `$thenGen` yields `$waitTask(h)` and
returns `fn(r)`).

| Program | CPU time | Net of startup |
|---|---|---|
| `then.lsc`, `$spawnThen` | 142.2 ms | 72.2 ms |
| `then.lsc`, generator frame | 150.8 ms | 80.8 ms |
| `spawn.lsc` (the same loop without `.then`) | 112.9 ms | 42.9 ms |
| hand-written `async` with `Promise.prototype.then` | 84.0 ms | 22.1 ms |
| `empty.lsc` (startup) | 70.0 ms | |
| a one-line JS module (startup) | 61.9 ms | |

1. Whole process, `then.lsc` is 1.7 times the `async` version; net of
   startup, 3.3 times. That is over section 3.14.10 item 4's two-times
   bar, as `spawn.lsc` already was against its own `async` version.
2. The direct path (`$spawnThen`) saves about 8.6 ms per 100,000 over the
   generator frame, about 11% of the net time.
3. `.then` adds about 29 ms per 100,000 over `spawn.lsc`, about 0.3 µs
   each, which is about the cost of the second task: one more task
   record, its run through the queue, and the closure. So the rest of the gap
   is the scheduler's cost per task (T2 recommendation 4, and the generator frame's "Not
   done: the record split"), not the continuation.

Before the merge of the generator-frame change (the generator frame, and the integer code
before it), at a load average of about 14:

| Program | CPU time |
|---|---|
| `then.lsc` | 83.3 ms |
| `spawn.lsc` | 61.2 ms |
| hand-written `async` | 39.3 ms |
| `empty.lsc` (startup) | 32.7 ms |
| a one-line JS module (startup) | 30.0 ms |

## Slice T2: channels and services

**Scope.** Slice T2: `Channel<T>(capacity:
n)`, `send`, `receive` and `close`, services (fields, plain and waiting
methods, calls from many tasks), each operation as a wait (`<=`, `.await`,
an `await` statement, `<:=`) or as a task, the end of services when
`main` ends, and the channel deadlock. It runs on the T1 scheduler.

**Count** (`tests/golden_node.rs`, `tests/node_blockers.rs`). Before this
slice, 118 of 166 programs built and matched native. With it, 129 of those
166 build and match, plus the two new golden programs below: 131 of 168,
plain and under the poisoned prelude. The eleven that now build:
`channels`, `channel-send-result`, `services`, `m17-await-bubble`,
`m17-await-expressions`, `m17-wait-bind-bubble`, `m17-wait-bind-heads`,
`m17-wait-bind-patterns`, `m18-await-scopes`, `m19-await-statement` and
`wait-after-inline-branch`. The concurrency blockers left are `.then`
(12 programs, T3) and `yield` (T4).

**Semantics, and their native sources.**

1. A channel is a bounded FIFO ring (`@lsc.channel_new`,
   `runtime/channels.lsc`). The checker proves `1 <= n <=
   1,000,000`.
2. `send(v)` (`@lsc.channel_send`):
   1. on a closed channel, it returns `ChannelClosed` and drops the value;
   2. with room in the ring, it adds the value and returns `null`;
   3. on a full ring, it waits, then tries again.
3. `receive()` (`@lsc.channel_receive`):
   1. it takes the first value in the ring, even after `close`;
   2. on a closed, empty channel, it returns `null`;
   3. on an open, empty channel, it waits, then tries again.
4. `close()` (`@lsc.channel_close`) sets the flag and wakes every waiter.
   A second `close` does nothing.
5. A send copies a list, as every value that crosses a task does.
6. A service (`@lsc.service_new`, `runtime/services.lsc`) is a detached
   runner task with a mailbox channel of 64 requests. It runs one request
   at a time, on its own fields.
7. A service call (`@lsc.service_call`) evaluates the receiver and the
   arguments in the caller, sends the request, ignores the send's result,
   and waits for the reply.
8. When the root task ends and has joined its tasks, every mailbox closes
   (`shutdown_services`, `src/runtime-tasks.c`; now the shutdown hook
   that `runtime/tasks.lsc`'s `schedulerRun` calls). A runner drains the
   requests already queued, then ends. A service made later closes at once.
9. When no task can run and no host operation is pending, the program
   writes `deadlock: every task is waiting` to standard error and ends
   with `SIGKILL`, as T1's deadlock path.
10. There is no `select`, on native or here.
11. S1-12's `receive(timeout_ms:)`, `trySend` and `tryReceive`
    (`$chanRecvUntil`, `$chanTrySend`, `$chanTryRecv`) check the channel,
    then return `$YIELD` with an answer they give at once, and native's
    `lsc.channel_receive_until`, `lsc.channel_try_send` and
    `lsc.channel_try_receive` check first and yield after. Here no other
    task runs before the check, so a task started just before has not
    run. Natively one started earlier may already be running on another
    worker thread, so an answer given at once depends on scheduling
    there, and a program must not rely on it (docs/m7-tasks.md,
    Channels, 2.3). A zero deadline never parks and arms no timer.

**Design** (`src/jsgen/channels.rs`, `src/jsgen-runtime-tasks.js`).

1. A channel operation is a plain runtime function that returns the token
   its frame yields (`$chanSend`, `$chanRecv`, `$serviceCall`):
   1. `$YIELD` when it completed at once: the result is in the task's
      `input`, and the task goes to the tail of the run queue;
   2. `$PARK` when the task waits for a waker, which sets `input` and
      enqueues it.
2. A channel record holds the ring (an object indexed from 0 to `cap - 1`,
   with a `head` and a `count`), the `closed` flag, and two FIFOs of parked
   tasks, linked through each task's own `wnext`. A parked sender keeps
   its value in its task's `sendValue`. An operation allocates nothing.
3. A send to a channel with a parked receiver hands the value to the first
   receiver. A receive from a full ring takes the first value, moves the
   first parked sender's value into the ring, and wakes that sender.
4. `close` wakes every parked sender with `ChannelClosed` and every parked
   receiver with `null`.
5. A service is a record with its fields' state (`{ $v_<field>: ... }`,
   initialized in order by `$svcNew_<Name>`), a mailbox channel record,
   and links in a list of live services.
   1. The runner (`$serviceRun`) takes each request and calls
      `req.run(state)` through the captured `$apply`.
   2. If the method waits, the runner yields its generator object as a
      frame of the runner's own task.
   3. It then sets the caller's `input` to the reply and enqueues the
      caller.
6. A service method compiles to `$f_<Service>_<method>($svc, ...)`. It
   copies each field into a local at entry, and writes each back in a
   `finally`. So the checker's view (fields as mutable locals of the
   method) holds, and a waiting method keeps its state across its waits.
7. `task ch.send(v)`, `task ch.receive()` and `task svc.m(a)` evaluate
   their operands in the parent. The child's one frame is a runtime
   generator (`$chanSendTask`, `$chanRecvTask`, `$serviceCallTask`).
8. `$finish` of the root task calls `$closeServices`. A service made with
   no running task (a plain `main`) gets a closed mailbox and no runner,
   since no code there can call it: every call waits.

**Security decisions.**

1. A channel value and a service handle are frozen objects with a `null`
   prototype and no own property. The state is a private class field
   (`#c` on `$ChannelStamp`, `#s` on `$ServiceStamp`), stamped by a
   constructor that returns the object it is given, before the freeze.
   1. Only the runtime can read the state.
   2. A look-alike object has no such field, so the read throws.
   3. Two values are equal only when they are the same object.
2. Every runtime record's prototype chain is `$NoProto` (a frozen, empty
   object whose prototype is `null`), then `null`. So a store to a record
   reaches no setter, and a read of a missing field never reaches
   `Object.prototype`.
3. `ChannelClosed` is a fresh frozen struct, branded as every struct is.
4. A channel or a service at a library export is a compile error that
   names it, in any position: a parameter, a return, a list element, a
   struct field, or a `pub service`
   (`tests/node_boundary.rs::channels_and_services_cannot_cross_an_export`).
   T5 designs that boundary.
5. A library build has no kill path (T1 design item 7.1). No export
   waits, and a service made outside a task starts no runner, so no task
   starts in a library and its scheduler never runs.
6. `POISON_PRELUDE` squats `Object.prototype` getters and setters for
   every new record field: `top`, `below`, `sendValue`, `plainFn`,
   `plainN`, `plainA`, `plainB` (`plainArgs` before the integer fast
   paths), `ring`, `cap`, `head`, `count`, `closed`, `sendHead`,
   `sendTail`, `recvHead`, `recvTail`, `mailbox`, `state`, `run`,
   `waits`, `task`, `prevService`, `nextService`.
7. A `mut` argument to a service method, and a generic service method, are
   compile errors that name the construct.
8. A program build (`--main`) has no exports, so a `pub service` there is
   a compile error that names it, as a `pub fn` is
   (`tests/node_boundary.rs::a_program_build_needs_main_and_has_no_exports`).

**Deviations from native.**

1. Scheduling points. Natively the compiler emits no yield before a
   `send` or a `receive` without a deadline (lower_tasks.lsc,
   `turnsItself`; a timed `receive` keeps its `lsc_task_yield`), and
   `lsc.channel_send` and `lsc.channel_receive` yield at their start once
   in each 64 operations on a worker, before every one on bare metal
   (runtime/tasks.lsc, `taskChannelTurn`). Here an operation runs first,
   then goes to the tail of the run queue every time, or parks. A service call parks at once. On
   native's multi-threaded scheduler the number of yields is not
   observable in any program's output, and every golden program matches.
2. Wake order. Native's `event_notify` wakes every task that waits on the
   channel, and each tries again. Here a send wakes only the first parked
   receiver, and a receive only the first parked sender, in FIFO order,
   and the value moves directly. The values and their order through one
   channel are the same.
3. A caller parked on a full mailbox is not woken when the mailbox
   closes, as on native, where `service_call` ignores the failed send and
   waits for a reply that never comes. The caller hangs until the deadlock
   check: if no other task can run, the program takes the deadlock path;
   while other tasks run, the caller stays parked.
4. A service made outside any task has no runner (design item 8). Native
   starts one, but no code can reach it.

**Tests.**

1. Two golden programs, with native's output, each run plain and
   poisoned:
   1. `node-channel-edges.lsc`: `close` with parked senders and parked
      receivers, values that outlive `close`, a send and a receive on a
      closed channel, a second `close`, FIFO order under backpressure, a
      list that a send copies, structs and unions through a channel, and
      channel operations as tasks and in a grouped wait;
   2. `node-services.lsc`: five tasks that call one service 50 times each
      and check their own replies, state that persists between calls, a
      list returned by value, a method that waits on a channel, on its own
      task and on another service, a service made in a helper, and a
      service call started as a task.
2. `tests/golden_node.rs`:
   1. `node_channel_deadlock_matches_native`: plain and poisoned, stdout
      `before`, the exact line, signal 9;
   2. the channel deadlock with standard error a closed pipe, in
      `node_die_paths_sigkill_even_when_stderr_is_a_closed_pipe`;
   3. `lsc run --target node` on the `tests/m7_review.rs` program exits 1
      with the same output and line as native, in
      `lsc_run_ends_a_killed_program_the_same_way_on_both_targets`;
   4. `a_plain_task_waited_at_once_keeps_the_fifo_wake_order`: a watcher
      parked on `ch.receive()`, then `n <= task shut(ch)` where the plain
      `shut` closes `ch`. The watcher prints first, plain and poisoned.
      Native's order between these two lines varies from run to run: in
      200 runs, 192 printed `main resumed` first. In 72 of the 200, the
      two lines interleaved, because native's `print` writes its text and
      its newline separately. So this checks node's FIFO schedule, not
      parity.
3. `tests/node_boundary.rs::channels_and_services_cannot_cross_an_export`,
   and a `pub service` in a program build in
   `a_program_build_needs_main_and_has_no_exports`.

**Performance** (section 3.14.10 item 4). Profiles (`node --cpu-prof`)
showed these costs, and this slice removed each:

1. A `{ __proto__: $NoProto, ... }` literal costs about 0.54 µs, and a
   constructor function whose `prototype` is `$NoProto` about 0.13 µs
   (one million records, scratch benchmark). `{ __proto__: null, ... }`
   literals are dictionary-mode objects, so T1's task record paid a hash
   lookup on every field read. Task, channel, service and request records
   now come from constructors.
2. The first element store into a new object costs about four times a
   named field's. The running frame is now the task's `top` field, and
   `below` (the frames under it) is made only on the first waiting call.
3. The WeakSet brand of each task was about a quarter of `spawn.lsc`'s
   profile. `$Task` is a class with a private `#task` brand for `is Task`.
4. `$waitTask` and `$join` were generators, allocated on every wait. They
   are plain functions now that return a token: a third token, `$RESUME`,
   resumes the task at once with the value left in `input`. A join that
   must park still returns a runtime generator (`$joinWait`). `$finish`
   hands each waiter the result and disowns the task.
5. A plain call started as a task (`$spawnCall`) has no generator frame:
   its one step calls the function. When a task waits for such a task and
   it is the only task queued, it runs at once: on the FIFO schedule it
   would run next and alone, then wake the waiter. If the call queues
   other tasks (a `close` that wakes a receiver, a new service's runner),
   the waiter goes to the tail after them, as the FIFO schedule orders
   them; else it resumes at once
   (`tests/golden_node.rs::a_plain_task_waited_at_once_keeps_the_fifo_wake_order`).
   The other `$RESUME` paths (a wait on a task that has already ended, a
   join whose children have all ended) run no code, so they queue
   nothing.
6. `performance.now` (node checks its receiver's brand on each call) ran
   on every step; the clock is now read every 64 steps. So a run of long
   steps can overrun the 5 ms slice by up to 63 steps before the next
   slice lets host callbacks run.
7. Each step allocated an argument array for `next`; one array is reused.
8. A waited channel operation or service call no longer emits T1's
   `yield $YIELD` before it (deviation 1).

**Benchmark.** CPU time (user plus system) of the whole process from
`process.cpuUsage()` in a `process.on("exit")` listener that a `--import`
preload adds, median of 5 runs, node 26.4, on a Mac mini under load. The
programs are built with `--main`. The hand-written versions use an `async`
call for a task, `await` for a wait, plain `bigint` addition, and (for
`pingpong`) a promise-based channel with the same capacity-1 semantics.
Startup is the empty program's CPU time: 68.9 ms for `empty.lsc` and
58.8 ms for a one-line JS module.

| Program | T1 | T2, before the changes above | T2 | hand-written `async` |
|---|---|---|---|---|
| `spawn.lsc` | 250.8 ms | 232.3 ms | 128.7 ms | 70.1 ms |
| `pingpong.lsc` | (no channels) | 167.0 ms | 123.3 ms | 113.3 ms |
| `service.lsc` | (no services) | | 121.1 ms | |
| `spawn.lsc` without tasks (a scratch copy with a direct call) | | | 86.1 ms | |


A rerun after the review fixes of the PR, under a lighter load (startup
37.2 ms for `empty.lsc`): `spawn.lsc` 75.1 ms against 45.2 ms for
`async`, `pingpong.lsc` 77.3 ms against 66.4 ms, and `service.lsc`
69.7 ms. Each is within noise of the build before those fixes.

1. Whole process, T2 is 1.8 times the `async` version on `spawn.lsc`, and
   1.1 times on `pingpong.lsc`. T1 was 3.6 times on `spawn.lsc`.
2. Net of startup:
   1. `pingpong.lsc`: 54 ms against 55 ms, so the 2x bar is met.
   2. `spawn.lsc`: about 60 ms against about 11 to 23 ms (the async
      version's net time varies with the load), so about 3 to 5 times.
      About 17 ms of the 60 is the loop itself: the same program without
      tasks takes that much, from the integer code (`$BigInt($Number(...))`
      per increment, and `$add` with saturation), which the `async` version
      does not have.
3. Is the 2x bar reachable for `spawn.lsc` within the generator model?
   Not by more cheap fixes. The scheduler now spends about 0.4 µs per
   task on: one 20-field record, one argument array, a park and a resume
   of the parent's generator when the child is not the only queued task,
   and the `$mark` and `try`/`finally` join of each `await:` block. V8
   needs about 0.13 µs for the record alone.
4. Recommendation: close the rest in the compiler, not the scheduler.
   1. Emit the integer increment and the saturating `add` on plain
      `bigint` where the range proves it safe (the J1 integer rule), about
      17 ms of the 60 on `spawn.lsc`, and a benefit for every program.
      Cost: about a day in `src/jsgen.rs`, with the range tests.
   2. Pass a plain callee's arguments directly (`$spawnCall1(f, a)`) in
      place of an array, and split the task record into a small hot part
      and a lazy part for owner and waiter links. Estimated gain 10 to 20%
      of the scheduler's share. Cost: about half a day.
   3. With both, `spawn.lsc` should come to about 2 to 3 times net of
      startup. A change of execution model is not needed for `pingpong`,
      and would not remove the record per task.

## Slice T1: the scheduler and waits

**Scope.** Slice T1: the waiting analysis, `function*` lowering, the run loop
and frame stack, `task`, `<=` and `.await` on handles and on calls, list
waits, grouped waits (`[a, b] <= [...]`), `await:`, `await for` and
`await while`, owned-task joins, the waiting forms of a closure call and
of `xs.map` (`$listMapWaiting`), the interface rule, and the abort and
deadlock paths of the `lsc run` host. Channels and services (T2), `.then`
(T3), generators (T4) and waiting exports (T5) stay out.

**Count** (`tests/node_blockers.rs`). Before this slice, 106 of 160
programs built. With it, 113 of those 160 build and match native, plus
the four new golden programs below: 117 of 164. The seven that now build:
`tasks-fanout`, `task_wait_reclaims`, `m17-await-bubbled-task`,
`m17-await-returned-task`, `m18-task-lists`, `m19-collection-tasks` and
`m22-capabilities`. With `node-bytes-text.lsc` from `Bytes.text`,
118 of 166 build and match native.

**Design** (`src/jsgen/tasks.rs`, `src/jsgen-runtime-tasks.js`).

1. The waiting analysis. Each round of code generation records facts:
   1. the units whose own code waits (a wait, or the join of a task they
      start);
   2. each unit's callees, resolved exactly as the emitted call is
      (`Typed::calls`, the monomorphized instance, a closure's definition
      id from its type, a vtable's dispatch set);
   3. each place where a generated helper calls a unit where no wait can
      happen.

   A unit is a function instance (`$f_...`), a closure (`<instance>#<id>`)
   or a dispatch set (`d:<Interface>.<method>`). `tasks::solve` grows the
   waiting set to its fixpoint over these facts, and the next round
   generates with it. When a round adds nothing, its output is final. The
   set only grows and the units are finite, so the rounds end (a cap of 64
   rounds reports an internal error).
2. A waiting function or closure is a `function*`. A call to it is the
   statement `const $tN = yield f(a);`, so `FnGen::operand` copies the
   operands before it, as for any statement-emitting operand. The
   scheduler pushes the yielded generator object on the task's frame stack
   and resumes the caller with its result.
3. The run loop, `$step`, calls only the captured
   `%GeneratorPrototype%.next`, through `$apply`. A frame yields one of
   three things: the private token `$YIELD` (go to the tail of the run
   queue), the private token `$PARK` (leave the queue until a waker
   enqueues the task), or a generator object (a call, pushed as a frame).
   Runtime waits (`$waitTask`, `$waitList`, `$join`, `$listMapWaiting`)
   are generator functions pushed the same way.
4. The schedule is section 3.14.3 item 9:
   1. `task f(x)` evaluates the arguments in the parent, then appends the
      child to the tail;
   2. `x <= f()` on an ordinary call first yields once to the tail
      (native's `lsc_task_yield`);
   3. a finished task wakes its waiters at the tail.
   4. A slice runs 1,000 steps or 5 ms, on the clock captured from
      `performance.now`.
5. Owned tasks mirror native's `lsc_task_mark` and `lsc_task_join`. A
   function or closure that starts a task, and every `await:` block, is
   `const m = $mark(); try { ... } catch ($e) { throw $failing($e); }
   finally { yield $join(m); }`. The join waits, newest first, for each
   task started after the mark and not yet waited; an explicit wait
   disowns the task.
6. A dispatch set with one waiting member makes every member waiting. A
   direct call to a member then waits too, so a plain caller never gets a
   generator object in place of a value (section 3.14.3 item 4.4;
   `node-waiting-interface.lsc`).
7. Two build kinds (`src/jsgen/entry.rs`, `jsgen::Kind`).
   1. A library, `lsc build --target node -o out.mjs` (the default): the
      exports and the `.d.ts` only.
      1. It never runs `main`. A library's `main` is not its host's `main`.
         So a library needs no `fn main`, and it omits `$f_main` unless
         other code calls `main`.
      2. It has no kill path and no process listener: its runtime text
         leaves out `jsgen-runtime-host.js`, so it has no `$runMain`,
         `$runMainPlain`, `$installHost`, `$dieWith`, `process.on`,
         `process._kill` or `process.kill`. The scheduler's `$abort` and
         `$deadlock` come from `jsgen-runtime-library.js`. Since Slice T5
         they reject the promise of the export call that started the work,
         and never throw ("Slice T5").
      3. An export's boundary error is an ordinary `TypeError` that the
         host can catch. An uncaught one ends the host the way node ends
         it (exit status 1), not with `SIGKILL`.
      4. `tests/node_boundary.rs::a_library_build_carries_no_kill_path`
         greps the emitted library for each of these names.
   2. A program, `lsc build --target node --main -o out.mjs`, and every
      `lsc run --target node`: it runs `main` and has the abort and
      deadlock paths below. It has no exports.
      1. A root `pub fn` is a compile error that names it, rather than an
         export that is silently dropped. A program with no `fn main` is a
         compile error too.
      2. Its entry is `$runMain($f_main())` for a waiting `main`, and
         `$runMainPlain($f_main)` otherwise. Both install
         `uncaughtException` and `beforeExit` listeners through the
         captured `process.on`.
   3. A program's `main` must be the entry file on the main thread. The
      host file arms `main`, the listeners and the kill paths only when
      both hold (`$armed`, read once at load):
      1. `import.meta.main === true`. Node's ESM loader sets it to `true`
         for the module node was started with, and to `false` for an
         imported one. Another module cannot reach it, and no
         `process.argv` or URL is compared, so a symlink, a relative path
         or a loader does not change the answer.
      2. `isMainThread`, captured from `node:worker_threads`. A worker's
         entry module also sees `import.meta.main === true`, and a worker
         must never kill the process that started it.
      3. Otherwise `main` does not run, nothing is killed and no listener
         is installed. The program writes
         `lsc: this program must be the process entry on the main thread`
         to standard error and sets exit code 1 through the captured
         `process.exitCode` setter. `$dieWith` also returns at once when
         not armed.
      4. A program build must never be bundled or imported into a host.
         Only a library is for hosts. The gate does not survive a bundle:
         a bundler such as esbuild copies `import.meta.main` into the
         bundle, the bundle is then the entry on the main thread, and the
         program arms its kill paths inside the host
         (the reviewer saw the host die with status 137). The
         gate only makes a program that is imported directly, or started
         in a worker, refuse instead of killing. The emitted program's
         header comment says this.
      5. Tests in `tests/node_boundary.rs`:
         `a_program_build_in_a_worker_thread_refuses_without_killing_the_host`,
         and `a_bundled_library_has_no_kill_path_and_an_imported_program_refuses`,
         which bundles only the library (by concatenation; esbuild is
         not available offline) and checks that a program imported
         directly, not bundled, refuses.
      6. A separate entry file was the other design for the first gate. It
         needs either a public export that starts `main` or a global or
         environment flag (which a child process inherits, and any code
         can set). `import.meta.main` needs neither.
   4. The minimum node for a program build is 22.18 on the 22 line, or
      24.2 or later. The 23 line never had `import.meta.main`, and a node
      without it gives `undefined`, so the program would refuse to run.
      1. `lsc run --target node` probes node before it compiles or runs
         anything, in one spawn: `node --input-type=module -e` with a
         script that prints `process.version` and exits 0 only if
         `import.meta.main === true`. If the version is below the minimum
         or the probe fails, `lsc run` fails with an error that names the
         version found, the minimum and `import.meta.main`
         (`tests/golden_node.rs::lsc_run_refuses_a_node_without_import_meta_main`,
         with a `node` shim on `PATH` for each old version).
      2. The minimum is `jsgen::MIN_NODE` and the header of the emitted
         `.mjs`. A library does not read `import.meta.main`, so it has no
         such minimum.
   5. Deadlock: when the run queue is empty, a task is still live, and no
      host operation is pending, the runtime writes
      `deadlock: every task is waiting` to standard error and ends the
      process with `SIGKILL`, as native does.
   6. Abort: a JS exception in a step (for example, a plain recursion past
      node's stack) writes
      `lsc: runtime error on the node target: <message>` and ends with
      `SIGKILL`. The frame's `catch` (`$failing`) marks its root call as
      failing, so the joins of the throwing frame return at once, and the
      process does not wait for other tasks first. The mark is per root
      call since the change in "A JS method's throw fails only its call" (`$Root.failed`); a program has one.
   7. Both paths first let standard output drain: if the captured
      `writableLength` getter of `process.stdout` reports buffered bytes,
      the line and the kill run from the callback of one empty write,
      which the stream runs after every earlier write. The line goes out
      with the captured `fs.writeSync(2, ...)`. The kill is the captured
      `process._kill(pid, 9)`, because `process.kill` looks up
      `process._kill` when it runs.
   8. The line is best effort and the kill is not. If standard error is
      a closed pipe, `fs.writeSync` throws `EPIPE`, and a `finally` still
      kills. If the drain itself throws, the line and the kill run at
      once. So the status is signal 9, as on native, and never exit 0.
   9. `lsc run` reports that signal the same way on both targets: it maps
      a child that died by a signal to exit status 1
      (`status.code().unwrap_or(1)` in `src/main.rs`), after the child's
      output and its one stderr line. Native's `lsc run` does this for a
      native deadlock, so `lsc run --target node` keeps the mapping and
      does not re-raise signal 9. Running the built file directly
      (`node out.mjs`, or the native executable) shows signal 9
      (`tests/golden_node.rs::lsc_run_ends_a_killed_program_the_same_way_on_both_targets`).
8. `Task` is a union class (`$isTask`), for a `Task<int> | Failure`
   value. T1 branded tasks in a WeakSet; T2 uses a private class field
   ("Slice T2", performance item 3).

**Security decisions.**

1. Every built-in the scheduler uses is captured at load:
   1. `%GeneratorPrototype%.next`, `setImmediate`, `performance.now`,
      `process.on`, `process._kill`, `process.kill`, `fs.writeSync` (a
      static `node:fs` import), `Error`;
   2. the `writableLength` getter, found once on the prototype chain of
      `process.stdout`.
2. No promise, microtask, `yield*`, `for...of`, iterator, spread or
   species lookup. `r.done` and `r.value` are own data properties of the
   engine's result object.
3. The tokens (two in T1; T2 adds `$RESUME`) are frozen null-prototype
   objects, compared by identity. No LightScript value can be a token or
   a generator object, so user code cannot forge a request.
4. Task records are null-prototype literals, branded in a private
   WeakSet (T2 changed both; see "Slice T2", performance). The run queue
   and each handle's waiters are linked lists through the records
   (`qnext`, `wnext`). A frame stack is a
   null-prototype object indexed by a `depth` counter, so no write to it
   can reach a prototype setter. `$waitList` and `$listMapWaiting` write
   their result lists through `$listSet` and read items through
   `$listElem`.
5. The abort path reads an exception's `message` only as an own data
   property.
6. A waiting export was a compile error in T1; Slice T5 builds it
   (`tests/node_boundary.rs::waiting_exports_return_promises`). A task
   handle cannot reach an export, because the checker refuses a task that
   is not waited.
7. A waiting unit called where no wait can happen is a compile error that
   names the construct:
   1. a waiting closure passed to `sortedBy` or `sortedWith` (`sortBy`
      when J1 landed);
   2. a waiting `I.m` called by a generated helper (a derived `equals` or
      `compare`, a keyed map's `hash`, a struct's `text`, an interface
      adapter, the interpolation of an interface value);
   3. a dispatch set that holds a generated method and has a waiting
      member.
8. `POISON_PRELUDE` gains probes for:
   1. `%GeneratorPrototype%.next`, `return` and `throw`, and
      `%IteratorPrototype%[Symbol.iterator]`;
   2. `Promise.prototype.then`, `catch` and `finally`, and
      `Promise.reject`;
   3. `queueMicrotask`, `setImmediate`, `setTimeout`, `clearTimeout` and
      `performance.now`;
   4. `process.on`, `process.kill`, `process._kill`, `fs.writeSync` and
      `process.stdout.write`;
   5. `Array.prototype.push`, `pop`, `shift`, `unshift` and `splice`;
   6. getters and setters on `Object.prototype` for every task record
      field, and for `done`.

**Deviations from section 3.14.**

1. `$print` passes no write callback (section 3.14.6 item 5.5 says it
   does, and counts pending writes). The drain check reads the stream's
   own `writableLength` instead (design item 7.7).
   1. Reason: a write callback makes node schedule a `nextTick` after each
      synchronous write, and node's own `pushAsyncContext` then writes
      array indices through `Array.prototype`.
   2. The existing poisoned prelude puts throwing setters on
      `Array.prototype[0]` to `[3]`, so every poisoned golden run failed.
2. Under `lsc run` with no host operation pending, the next slice starts
   at once, not through `setImmediate` (section 3.14.3 item 9.4).
   1. Reason: node runs every host callback, a `setImmediate` included,
      after `pushAsyncContext`, so under the existing poisoned prelude no
      callback can run.
   2. `task_wait_reclaims.lsc` runs 200,000 steps, so it needs 200
      slices. It must still pass its poisoned rerun.
   3. In T1 no host callback can wake a task, so the output is the same.
      Host work that other code queued before `main` runs after `main`
      ends. When a host operation is pending (the J2 bindings) or the host
      is not `lsc run` (T5), slices go through `setImmediate` as section
      3.14 says.
3. Waits are the two tokens plus runtime generator frames, not request
   objects branded by a private field with a `run(t)` method (section
   3.14.3 items 7 and 8). The protocol is the same. Identity against two
   private tokens needs no brand lookup.
4. The closure rule is a superset of `ClosureInfo.waits` (section 3.14.3
   item 2.2): a closure that only calls a waiting function waits too. The
   checker sets `waits` only for a direct wait, and the emitted call must
   still yield.
5. A dispatch set is one per interface method (`d:I.m`), not one per
   erased type instance (section 3.14.3 item 4.1). No T1 program has a
   generic interface with a waiting member. A coarser set only makes more
   members waiting, which is sound.
6. The node limits the poisoned prelude cannot probe:
   1. `Promise.prototype.constructor` and `Promise[Symbol.species]`: node's
      ESM loader awaits the module's evaluation promise after the module
      body returns, and that `await` reads `constructor`.
   2. The `Array.prototype` `length` setter: an array's `length` is its
      own property, and the run queue is not an array.
   3. The slow-reader deadlock: under this prelude the drain callback
      cannot run. The slow-reader test runs plain, and the poisoned
      deadlock test uses output that reaches the OS at once.
      1. The result is a hang with no kill, not a lost line: if standard
         output still holds buffered bytes when a deadlock or an abort
         starts, the line and the kill wait for a callback that never
         runs, and the process waits until something else ends it.
      2. A cheap fix does not exist. A timer fallback is a host callback
         too, so under this prelude it cannot run either. Killing at once
         would drop the buffered output, which section 3.14.6 item 5.5
         forbids.
7. Waiting exports were a compile error in T1, so the TypeScript-host
   half of the abort and deadlock paths (section 3.14.6 item 4.2) was not
   built. Slice T5 builds it.
8. `$runMainPlain` catches an exception from a plain `main`. Such an
   exception now takes the abort path (one line, `SIGKILL`) in place of
   node's stack trace and exit status 1. No golden program throws.
9. Of the programs section 3.14.11 lists for T1:
   1. `m17-await-task-expressions` and `m18-task-uses` still skip on
      `.then` (T3);
   2. `m17-await-bubble` still skips on the service `Source` (T2).

   `m17-await-returned-task` and `m22-capabilities` were not listed, and
   they build.
10. The deadlock tests append a JS harness that parks a task with no
    waker. T1 has no channel, so no LightScript program can deadlock yet.
    Slice T2 adds the channel deadlock program of `tests/m7_review.rs`.
11. Benchmark (section 3.14.10 item 4): `bench/efficiency/spawn.lsc` on
    node against a hand-written async-function version (see
    "Benchmark" below). Slice T2 measures `pingpong.lsc`.

**Tests.**

1. Four golden programs, with native's output, each run plain and
   poisoned:
   1. `node-task-joins.lsc`: handles, list and grouped waits, `await:`,
      `await for`, `await while`, nested tasks, a task started in a helper;
   2. `node-waiting-chain.lsc`: a chain of 100,000 waiting calls, then
      10,000 `x <= f()` calls in a loop;
   3. `node-waiting-closures.lsc`: `xs.map(v => (task double(v)).await)`,
      waiting and plain closure calls;
   4. `node-waiting-interface.lsc`: one waiting and one plain
      implementation, called through `as Source` and directly.
2. Node-only tests in `tests/golden_node.rs`:
   1. `node_task_schedule_is_fifo_and_repeatable`: the exact FIFO order,
      20 runs plain and 20 poisoned;
   2. `node_deadlock_drains_stdout_then_sigkills`: 2 MB into a reader
      that starts 300 ms late and reads 4 KB at a time. All bytes arrive,
      then the exact line and signal 9. A mutant that skips the drain
      delivered 65,448 bytes;
   3. `node_deadlock_path_survives_the_poisoned_prelude`;
   4. `node_step_exception_takes_the_abort_path`, plain and poisoned;
   5. `waiting_closures_passed_to_sort_by_or_parallel_map_are_refused`.
3. `tests/node_boundary.rs::waiting_exports_cannot_cross_an_export`, which Slice T5
   replaced with `waiting_exports_return_promises`.

**Benchmark** (section 3.14.10 item 4). `bench/efficiency/spawn.lsc`
starts and waits 100,000 tasks, each in its own `await:` block. It was
measured on node 26.4 with `process.cpuUsage()` around the module import,
on a Mac mini under a load average of about 90, so wall times are not
usable. This was measured before an imported module stopped running
`main` (design item 7.1). To measure again, build it with `--main`, run it
and read `process.cpuUsage()` in a `process.on("exit")` listener that a
`--import` preload adds:

| Program | CPU time |
|---|---|
| `spawn.lsc`, node target | 205 to 213 ms |
| hand-written `async` version (a task is an `async` call, the wait is `await`, plain `bigint` addition) | 17.5 ms |
| a trivial program (`arithmetic.lsc`), for the load cost | 7.8 ms |

1. The scheduler is about 12 times slower than the async version. That is
   over the doc's limit of two times, so this reopens section 3.14.4
   item 1.
2. Each iteration allocates:
   1. a task record and its frame stack;
   2. a `$callFrame` generator and its argument array;
   3. `$waitTask` and `$join` generators;
   4. one WeakSet brand.

   The saturating `add` goes through `$add`, where the async version uses
   plain `bigint` addition.
3. An earlier version kept the frame stack and the waiters in arrays
   written through `$listSet` (`defineProperty`). The null-prototype
   frame object and linked waiters cut the process's user time from
   0.38 s to 0.24 s.
4. `pingpong.lsc` needs channels: see "Slice T2", which also measures
   `spawn.lsc` again after its scheduler changes.

## Slice 4: interfaces, Bytes, keys, `==`, conversions and strings

**Scope.** Every node blocker that involves no concurrency and no
capability or I/O. Tasks, channels, `<=`, `.await`, `.then`, `tasks`
blocks and `yield` are designed separately. Capabilities and I/O
(`clock`, `random`, `args`, `Stream`, `Listener`, `Process`, `IoError`)
are left out of this slice.

**Count.** Main built 71 of 155 programs. With this slice, 101 of those
155 build and match native, plus the five new golden programs below:
106 of 160.

**Ranking** (`tests/node_blockers.rs`, programs with only pure blockers,
grouped by feature, measured on main before this slice). A tie at 8 was
broken by doing interfaces first, since `Bytes`, keys and `==` dispatch
through the same method machinery:

| Step | Feature | Newly building | Total building | Programs |
|---|---|---|---|---|
| 1 | `Bytes` | 8 | 79 | bytes-equality, framing-u64, n3-codec-bounds, n3-codecs, n3-copy-on-write, n3-edits, n3-hex, n3-varint |
| 2 | interface values and dispatch | 8 | 87 | m22-as-error-value, m22-generic-type-tests, m22-interfaces, m22-self-bound, m22-union-method-casts, m22-value-copy, m23-interpolation, node-struct-interpolation-rejected |
| 3 | structural `==` | 5 | 92 | json-tree, m26-dir, m26-generic, m26-mutual, m26-node |
| 4 | float conversions | 3 | 95 | m24-float-conversions, m24-floats, m26-json |
| 5 | struct map keys and `Hasher` | 3 | 98 | m22-key-custom, m22-key-storage, m26-equality |
| 6 | `sortBy` | 3 | 101 | m22-key-order, m24-float-order, m24-integers |
| 7 | Unicode `str` methods | 1 | 102 | m23-unicode |
| 8 | `str.to` | 1 | 103 | m23-string-ranges |
| 9 | `str` methods | 1 | 104 | m23-string-methods |
| 10 | `math.*` functions | 1 | 105 | m24-float-methods-math |

Steps 1 to 5, 8 and 9 are done. Of step 4, `.bits()` stayed out until
slice 5, which makes m24-float-conversions build; of step 6, float `compare` stays out,
so m24-float-order still skips. Steps 7 and 10 are deviations (below).

**Features.**

1. Interface values (`src/jsgen/interfaces.rs`). `x as I` is `$iface(v,
   vtable, "I")`: a frozen null-prototype `{v, t}` stamped with a private
   field of `$IfaceStamp` (its interface's name), never a JS class. A vtable is one frozen
   null-prototype object per (type, interface) pair, with `g_<field>`
   getters and `m_<method>` functions. A `mut self` method takes a box, so
   a rename through a second interface box reaches the shared value as
   native does. An interface value boxed again as another interface gets a
   vtable that forwards each call to the inner value's vtable. Built-in `Text`, `Key` and `Order` impls on `int`,
   `float`, `str`, `bool` and `Bytes`, and derived `Key`/`Order` on a
   struct or a tuple, are generated functions. Derived `equals` and
   `compare` visit every field, or every tuple part by index (`a[0]`), with
   no short-circuit, like native's and/select chains.
2. `Bytes` (`src/jsgen/bytes.rs`, `src/jsgen-runtime-bytes.js`). A frozen
   wrapper whose record `{buf: {u8, used}, len}` lives in a private field
   of `$BytesStamp` on the wrapper. Values are immutable: an edit returns a new
   wrapper and rebinds the local. An append reuses the buffer only when
   the value ends where the buffer's written bytes end
   (`rec.len === buf.used`), so a copy never sees a later append. Bytes
   are copied by index loops only. All the codecs (`u16`..`u64`,
   `i16`..`i64`, `f32`/`f64`, both byte orders), the varint, hex and
   `fromU32Be`/`fromU64Be` constructors, `set*`, `push*`, `append`,
   `truncate`, `clear`, `slice`, `==` and `compare` are supported.
3. The `Hasher`: SipHash-2-4 in BigInt. Native targets use SipHash-1-3
   (runtime/maps.lsc, `hashWord`); no program can see a hash value, so
   the targets need not agree (docs/m22-interfaces.md, item 8). No test
   checks node's hash values at this head: the vector test went with the
   Rust lsc's sources (tests/golden_node.rs's header). `add` feeds
   an 8-byte little-endian length prefix, then the data. An int feeds its
   width's bytes in little-endian two's complement, a bool one byte, a
   string its UTF-8 bytes. The random key comes from
   `crypto.getRandomValues`, captured at load, and is read once: at load,
   or, where the host refuses random values in global scope (Cloudflare
   Workers), on the first hash (`tests/node_hasher_seed.rs`). `tests/workerd_smoke.rs`
   runs such a library in workerd itself, with `workerd test`; it skips
   where no workerd runs (`LSC_WORKERD`, else `workerd` on PATH).
4. Keyed maps (`src/jsgen/keys.rs`, `$kmap*`), for struct, tuple and
   `Bytes` keys. A host `Map` from cell to cell keeps insertion order; a second
   host `Map` indexes each hash to its bucket chain, which lookups walk
   with the key's `equals`. A replaced key keeps its first key and
   position, as native.
5. `sortBy`: a stable bottom-up merge sort. Each projection runs once per
   element, and the key type's `Order.compare` orders them.
6. Structural `==` (`src/jsgen/equality.rs`). One helper per ADT or union
   type walks lists and maps on an explicit frame stack (`$eqRun`), never
   recursion, and memoizes each container pair already opened, like
   native's `eq_seen`. A hand-written `equals` is a leaf. A union with two
   int members, or an int and a float member, is a compile error unless its
   members are tagged as a colliding internal union (non-`"null"` shared JS
   classes), since untagged JS
   values cannot tell them apart.
7. Numeric conversions (`src/jsgen/numbers.rs`). Int to float rounds once,
   to nearest even (a bigint past 2^53 rounds to float32 directly). Float
   to int rounds by the chosen mode and returns `NotFinite`/`OutOfRange`,
   or clamps with `saturate`. `float.fromBits` goes through the private
   `DataView`. `float.parse` checks native's literal grammar, and
   `float32.parse` resolves a double that lands exactly on a float32
   midpoint against the exact decimal, so it matches `strtof`.
8. `str` methods (`src/jsgen-runtime-strings.js`): `slice`, `contains`,
   `startsWith`, `endsWith`, `indexOf`, `split`, `replace`, `trim`,
   `trimStart`, `trimEnd`, `chars` and `str.to` count UTF-8 bytes as
   native does. `trim` uses Unicode `White_Space` (U+0085 is trimmed,
   U+FEFF is not), not JS's set.

**Security decisions.**

1. Every built-in this slice uses is captured at load and called through
   the captured `Reflect.apply`: `Uint8Array`, `Uint32Array`, the
   `%TypedArray%` `length` getter, `RangeError`, the DataView methods
   `setUint32`/`setFloat32`/`getFloat32`/`getFloat64`,
   `crypto.getRandomValues`, `String.prototype.slice` and `codePointAt`.
2. No TypedArray method is used. `subarray`, `slice` and `set` consult
   `Symbol.species` or the `constructor` at call time, so Bytes are copied
   by index loops.
3. `String.prototype.split` and `replace` look up `Symbol.split` and
   `Symbol.replace` on the separator, and `indexOf` and `trim` are
   prototype lookups, so search, split, replace and trim are written by
   hand over code units.
4. Every record (interface value, vtable, Bytes record, Hasher state,
   keyed-map cell, `==` frame) is a null-prototype literal, frozen where
   it escapes to user code. Brands live in private class fields
   (`$IfaceStamp`, `$BytesStamp`, `$Struct`, `$TupleStamp`), so a
   plain object with `v`/`t` fields is never taken for an interface value.
   A stamp is added by a base constructor that returns its argument; a
   struct's is defined by `$Struct`'s own constructor, which makes the
   struct. A brand is read with `#field in v`, a brand
   check that runs no trap of a Proxy and no getter. It replaced WeakMap
   and WeakSet tables, whose inserts grew slow with millions of live
   structs (the tree-model lib/ot vectors).
5. The Hasher key is drawn once at load, so a later patch of `crypto`
   cannot choose it.
6. Bytes and struct- or Bytes-keyed maps have no checked export boundary
   yet, so exporting one, directly or inside a struct or list, is a compile
   error that names the type
   (`tests/node_boundary.rs::slice_four_value_kinds_cannot_cross_an_export`).
   An interface value crosses on its own as an opaque handle, but not
   inside a struct or a list ("Interface values across a library export").
7. `POISON_PRELUDE` patches each new capture after load, plus the
   `%TypedArray%` methods, getters and species hook, the listed
   `String.prototype` methods and symbol hooks, and getters and setters on
   `Object.prototype` for every record field name.

**Deviations.**

1. Float `compare` and the `math.*` transcendentals stay unsupported
   (`.bits()` until slice 5), as in slice 2: JS's `Math` functions do not promise
   native's results bit for bit. (S1-10 adds both, without V8's `Math`:
   see "Floats".)
2. `str.graphemes`, `upper`, `lower`, `nfc` and `nfd` stayed
   unsupported in this slice: native pins its own Unicode tables, and
   JS's may differ by version. "Unicode `str` methods" above adds them
   with native's tables.
3. `Bytes.text` is implemented after this slice; see "`Bytes.text`" below.
4. Capabilities and I/O are out of this slice.
5. `==` memoizes every container pair, where native memoizes only pairs
   with more than one reference. The results differ only if a custom
   `equals` has side effects, and a `Key` `equals` cannot take a
   capability such as `[log]`.
6. A Hasher cannot be copied: the checker rejects a Hasher binding. The
   `$hasherCopy` arm in `copy_value` is defensive only.

**Tests.** Four new golden programs, each with native's output and each
run plain and poisoned: `node-interface-dispatch.lsc`,
`node-hash-keys.lsc`, `node-string-offsets.lsc` and
`node-bytes-sharing.lsc`, plus `node-float-conversions.lsc` for the
rounding edge cases.

## Slice 3: blockers named, then unions, tuples and maps

**Step 1: every blocker names its construct.** Each "not yet on the node
target" error now names the exact construct in backticks ("`is` type
test", "method `List.pop`", "`Map<K, V>()` literal"), never "this
expression form". `jsgen::blockers` (`lsc::node_blockers`) compiles past
each one and lists every blocker a program hits. `tests/golden_node.rs::
every_node_blocker_names_its_construct` fails on a vague message, and
`tests/node_blockers.rs` prints the tables below (`cargo test --release
--test node_blockers -- --nocapture`).

**Step 2: the tally, before this slice's features** (41 of 151 programs
built, measured on the slice-2 branch before its review round 1; after that
round main had 43 of 155). First blocker per program, for constructs
that block two or more (19 more constructs are the first blocker of one program each):

| First blocker | Programs | Examples |
|---|---|---|
| `<=` wait | 11 | channels, listen-zero-port, m18-await-scopes |
| `task` expression | 11 | m17-await-bubbled-task, m17-await-returned-task, m17-await-task-expressions |
| `is` type test | 9 | bits, generic-narrowing, generic-not-null |
| pipe-case `if` | 7 | enums, files, m24-float-conversions |
| `?` error bubbling | 6 | capabilities, channel-send-result, errors-bubble |
| `yield` statement | 5 | m25-control-flow, m25-errors-as-items, m25-lazy-break |
| tuple literal `(a, b)` | 5 | m20-map-pairs, m20-pair-loops, m20-tuple-return |
| method `List.pop` | 4 | json-tree, m26-generic, m26-json |
| `:=` binding | 3 | m17-wait-bind-bubble, walrus-and, walrus-generics |
| `Map<K, V>()` literal | 3 | m20-tuple-copies, m26-dir, maps |
| collection `for` clause | 3 | m19-collection-tasks, m19-collections, m19-leading-dot |
| method `Bytes.fromHex` | 3 | n3-codec-bounds, n3-codecs, n3-hex |
| method `Bytes.withCapacity` | 3 | n3-copy-on-write, n3-edits, n3-varint |
| method `Hasher.add` | 3 | m22-key-custom, m22-key-storage, m26-equality |
| method `str.bytes` | 3 | bytes-equality, process-environment, unix-sockets |
| `Channel<T>(n)` literal | 2 | m17-wait-bind-heads, wait-after-inline-branch |
| `as` interface cast | 2 | m22-as-error-value, m22-value-copy |
| `tasks` block | 2 | m17-then-owned-errors, m17-then-task-scope |
| interpolating a `T` value | 2 | m23-interpolation, m24-integers |
| method `T.describe` | 2 | m22-interfaces, m22-union-method-casts |
| method `T.equals` | 2 | m22-key-order, m22-self-bound |

The greedy plan: support the construct that makes the most further
programs build, and repeat (first 16 of 35 steps; a program counts once
its last blocker is supported):

| Step | Support | Newly building | Total building |
|---|---|---|---|
| 1 | `is` type test | 2 | 43 |
| 2 | `fits` range test | 2 | 45 |
| 3 | `as` interface cast | 2 | 47 |
| 4 | `<=` wait | 2 | 49 |
| 5 | pipe-case `if` | 3 | 52 |
| 6 | `:=` binding | 2 | 54 |
| 7 | `?` error bubbling | 2 | 56 |
| 8 | struct constructor call `Empty()` | 2 | 58 |
| 9 | `==` on `Dept` values | 1 | 59 |
| 10 | `==` on `T` values | 1 | 60 |
| 11 | `Channel<T>(n)` literal | 1 | 61 |
| 12 | `tasks` block | 2 | 63 |
| 13 | method `Channel.close` | 3 | 66 |
| 14 | `task` expression | 2 | 68 |
| 15 | `.await` | 5 | 73 |
| 16 | `.then` continuation | 7 | 80 |

**Step 3: what this slice added**, pure constructs only (no I/O, net,
tasks or FFI), taking the table's highest pure rows first. Main built 43
of 155 programs; with this slice 70 build and match native (27 more): bits,
enums, errors-bubble, generic-narrowing, generic-not-null, m19-collections,
m19-leading-dot, m19-null-skipping, m20-map-pairs, m20-pair-loops,
m20-tuple-copies, m20-tuple-return, m20-tuple-types, m20-tuples,
m22-union-key-tests, m22-unions, maps, mut-params, mut-self,
narrowing-joins, option-result, pipe-case, struct-alias-literal,
union-branch-ranges, unions-null, walrus-and, walrus-generics. Review round
1 adds a 156th program, `node-evaluation-order` (item 12), so 71 build.

The tally after this slice (71 of 156 build; 155 programs are listed, since
one carries `// targets: native`), for first blockers of two or more
programs (22 more constructs are the first blocker of one program each):

| First blocker | Programs | Examples |
|---|---|---|
| `<=` wait | 16 | capabilities, channel-send-result, channels |
| `task` expression | 14 | m17-await-bubbled-task, m17-await-returned-task, m17-await-task-expressions |
| `as` interface cast | 7 | m22-as-error-value, m22-generic-type-tests, m22-interfaces |
| `yield` statement | 5 | m25-control-flow, m25-errors-as-items, m25-lazy-break |
| method `Bytes.fromHex` | 3 | n3-codec-bounds, n3-codecs, n3-hex |
| method `Bytes.withCapacity` | 3 | n3-copy-on-write, n3-edits, n3-varint |
| method `Hasher.add` | 3 | m22-key-custom, m22-key-storage, m26-equality |
| method `str.bytes` | 3 | bytes-equality, process-environment, unix-sockets |
| `.await` | 2 | m17-await-bubble, m17-then-does-not-wait |
| `==` on `JsonBool \| JsonFields \| JsonItems \| JsonNull \| JsonNumber \| JsonText` values | 2 | json-tree, m26-json |
| `Channel<T>(n)` literal | 2 | m17-wait-bind-heads, wait-after-inline-branch |
| `tasks` block | 2 | m17-then-owned-errors, m17-then-task-scope |

The next greedy steps are all tasks, channels or interfaces: `as` (+2),
`<=` (+2), `task` (+2), `.await` (+4), `.then` (+5), `Channel<T>(n)` (+3),
`tasks` (+3), `Channel.close` (+4); together they reach 96.

1. **Generic functions** are monomorphized, as native does: each call's
   recorded type arguments (`Typed::calls`, with the caller's own
   substitution applied) pick one JS function per instance,
   `$f_<name>$$<n>` (`Ctx::instance`). The key includes ranges, since
   `x is T` can depend on `T`'s range. A generic struct shares one factory.
2. **`mut` parameters** are passed in a box, `{ __proto__: null, v: x }`.
   The callee reads the box into its local on entry and writes the local
   back in a `finally`; the call site emits the call and stores each box's
   value back into `x` as statements before returning the result temporary.
   A `now x.m()` on a `mut self` method is the same call.
3. **Unions** are untagged, except a member whose non-`"null"` JS class
   another member of the same internal union shares: that member is wrapped
   in a frozen `$Union` with a private tag (`jsMemberTagged`); `unit | null`
   stays untagged and refused on type tests. Otherwise a union value
   is its member's own value. A type
   test tells members apart by runtime class (`Class` in `src/jsgen.rs`):
   `typeof` for `number`, `bigint`, `boolean`, `string` and functions,
   `=== null` for `null` and `unit`, `$isStruct(v, "Name")` for a struct,
   captured `Array.isArray` for a list, and the `$tuples`/`$mapStore`
   brands for tuples and maps. An integer's class follows its declared
   width (`int8` is a `number`, `int` a `bigint`). Integers never widen
   implicitly (`Env::fits(int, int8)` is false), so a value stored into a
   union keeps the representation its own type committed it to.
4. **Tests**: `is`, `is not`, `fits`, an interface on either
   (`interface_conforms` per member, as native's `interface_test`), `==`/
   `!=` against `null`, and the pipe-case `is`/comparison/condition cases.
   A value that is not a union is tested statically, as native does.
5. **Pipe-case `if`** compiles to nested `if`/`else` blocks (a case's test
   can need statements of its own, which must run only after the earlier
   cases fail). The last case of a value-producing pipe `if` is its
   untested default, as native. A non-tail pipe `if` is hoisted into a temp,
   like a non-tail `if`.
6. **`:=`** in an `if`/`while`/pipe-case head declares its names in a block
   around the whole statement, so each head binding is scoped to its
   statement. A nullable name binding tests "not null"; `{a, b} :=` and
   `[a, b] :=` test not-null and (for a list) the length, then bind.
7. **`?` bubbling**, `x?.f`, `x ?: return ...` (and `break`/`continue`),
   zero-field constructor calls (`Empty()`), struct literals through an
   alias (`B(v: 3)` for `type B = Box`) and in source order, and
   `now xs.pop()`.
   1. `x?.m(args)`, as native: `x` runs once, first. When
      it is null the value is null, and neither the arguments nor the
      method run. Otherwise the call compiles on the narrowed receiver
      (`src/jsgen/optional.rs`); an argument that needs statements runs
      them only on that branch. `tests/programs/optional-method-calls.lsc`
      runs on both targets.
8. **Tuples** are frozen objects built from an object literal,
   `$tuple({ __proto__: $NoProto, 0: a, 1: b })` (null-prototype literals
   until a later change; see security decision 2), and branded in the
   `$tuples` WeakSet. `(a, b) = t` binds the parts (`_` discards one); `==`
   on tuples follows the older part-by-part rule (`tuple_equality`).
9. **Maps** (section 5.3.1): a frozen, null-prototype wrapper; the host
   `Map` it stands for lives only in the runtime's `$mapStore` WeakMap and
   never leaves the runtime. `Map<K, V>()`, `Map(pairs)`, `now m[k] = v`,
   `get`/`has`/`remove`/`keys`/`values`/`entries`/`length`, and `for k in
   m`/`for k, v in m`. A key is committed to `K`'s one representation at
   every use, so `5` and `5n` never both occur as keys of one map, and the
   host `Map`'s SameValueZero is LightScript key equality for the key types
   allowed (integers, strings, booleans). Insertion order and in-place
   replacement match native. A map is copied on every aliasing bind, like
   a list.
10. **Loops and collections**: `for k, v in pairs` over a list of 2-tuples,
    `for` over a map (a snapshot of its keys or entries, taken once before
    the loop), and list literals with `for`, `if` and `x?` clauses, built
    in statements into a fresh array. Since Nov 9, `for i, x in
    xs.enumerate()` (a statement or a clause) is the loop `for x in xs`
    makes, over the same snapshot, with `i` the loop's own index as a
    `bigint`: it builds no list of pairs, and no copy of one
    (`enumerate_for`; lsc's `enumerateFor`).
11. **A native-parity bug fix**: `shiftLeft(n, checked)` now checks the
    arithmetic value `a * 2**n`, as native does: `int8 -1` shifted by 1 is
    `-2` (it was reported as overflow), `int8 64` shifted by 1 overflows (it
    returned `-128`), and an out-of-range count is always an overflow. The
    `bits.lsc` golden program found both once `is` made it build.
12. **Evaluation order** (review round 1). A value that needs
    statements of its own (a non-tail `if` or pipe `if`, `?` bubbling, `x ?: return`,
    a list literal with clauses, a `mut` argument's box) emits them before
    the JS expression that holds its operand. So every n-ary construct (call
    and closure-call arguments, list, tuple and struct literals,
    interpolation, binary operators, a method's receiver and arguments, an
    index, an index assignment) compiles its operands through one emitter,
    `FnGen::operand`: when operand k emits statements, operands 0..k-1 are
    first copied into `const` temps, in order, placed before those
    statements. A local or a `.length()` read is copied too; only a literal
    or a temp is left as is. A list, a map, or a union that can hold one is
    copied by value (`copy_value`), temps included, since a later `mut`
    argument changes the same JS array or map in place (review round 2:
    `b.get(popOr(mut b))` printed 99, native 2). The receiver of a changing
    method (`push`, `remove`) is a place, read when the method runs, and is
    never copied. Programs with no hoisted operand pay nothing. The other
    places that hold a value across statements were audited: a `for`
    iterable is already copied (or its keys or entries read) once before
    the loop; a closure may capture only constants, copied at creation; a
    `x :=` binding is copied, and a `{...} :=` or `[...] :=` binding reads
    its parts in the same expression; a pipe-case subject temp is read only
    by the case tests, which test its class or compare a primitive, so a
    change to an array or map in place cannot change their result. A right
    operand of `and`/`or` that needs statements (a `!` that bubbles, as in
    `a and f()! == x`, or an `if` expression, as in `a and (if (e :=
    w.end): k < e else: true)`) compiles to `let t = a; if (t) { ...; t =
    right; }` (`if (!t)` for `or`), so it runs only when the left operand
    allows, after it, as native. An `if` expression as the whole right
    operand was a compile error until a downstream app's port met one. A `?:`
    fallback that needs statements (a waiting call's `yield`, a `!`, an
    `if`, another `?:`) compiles to `let t = value; if (t === null) { ...;
    t = fallback; }`, and a `now x ?= value` whose value needs statements
    to `if (x === null) { ...; x = value; }`, as native's
    `coalesce_assign`. Before, the node target refused such
    a fallback, and ran such a `?=` value's statements even when `x` held
    a value. `tests/programs/node-coalesce-statements.lsc` checks both. A `while` condition that
    needs statements is evaluated inside the loop, before each iteration.
    `tests/programs/node-evaluation-order.lsc` checks each construct
    against native, and `tests/node_evaluation_order.rs` runs an `if`
    expression as the right operand of `and`/`or` on node and checks that
    it short-circuits. A `mut` argument's box holds the local's value
    from when it is made, and the call writes it back after it returns;
    native's callee reads the local's storage after every argument has run.
    So when another argument may write a local (`may_write`), each box is
    made after every other operand: `op(mut g, bump(mut g))` sees `bump`'s
    change, where the node target printed `n 0` and native `n 1`.
   Otherwise the boxes keep their source order, and the
    output does not change. `tests/programs/node-mut-box-order.lsc` runs
    four such calls on both targets.

**Security decisions.**

1. Every new built-in is captured once at load and called through the
   captured `Reflect.apply`: `Array.isArray`, the `WeakMap`, `Map` and
   `WeakSet` constructors, `WeakMap.prototype.get`/`set`/`has`,
   `Map.prototype.get`/`set`/`has`/`delete`/`forEach`, and the
   `Map.prototype.size` getter. A map is walked with the captured
   `forEach`, never an iterator.
2. Every new object is null-prototype and built without a setter: the
   `mut` box is `new $Box(v)`, the tuple a `{ __proto__: $NoProto, ... }`
   literal, and the map wrapper `Object.freeze(Object.create(null))`. A
   struct is `new $Struct(name)` with one plain assignment per field: its
   prototype, `$structProto`, is one frozen, empty, null-prototype object
   made at load, so no lookup or assignment reaches a property anyone can
   define, and V8 keeps the struct in fast mode (a null-prototype object starts in
   dictionary mode, 3 to 5 times slower to build and read). The few
   structs the runtime builds itself (`IoError`, `FileInfo`, ...) are made
   the same way. Items 1 and 2 below give how the box, the tuple and the
   struct came to these forms.
   1. A later change gave the `mut` box, the tuple and the `Bytes` records
      the same chain, on `$NoProto` (jsgen-runtime.js): the box is
      `new $Box(v)`, the tuple `{ __proto__: $NoProto, ... }`, and the
      `Bytes` wrapper a `{}` whose prototype is then set to `null`. As
      dictionaries, a box's `.v` and a `Bytes` record's `len` were hash
      lookups on every read: about half of project Z's dev/scan CPU on
      node.
   2. A later change made a struct `new $Struct(name)`, whose constructor
      holds the type name in its private field; `$structProto` is
      `$Struct.prototype`, emptied, given a `null` prototype and frozen.
      The runtime's own structs are built the same way. A stamp class had
      put the name on after the fields, at one store site that every
      struct type reached with its own shape: project Z's dev/scan took
      40% less CPU on node without it.
3. A struct check now also verifies the struct's type name: each factory
   stamps it in a private field of `$StructStamp` (of `$Struct` since
   that change), and `$check_<Name>` starts
   with `$isStruct(v, "Name")`. Before this, a `Label` passed the brand
   check where a `Point` was declared.
4. A union, tuple, map, generic function or `mut` parameter cannot cross an
   export yet: each is a compile error (`tests/node_boundary.rs::
   new_value_kinds_cannot_cross_an_export`).
5. A type test that would have to tell apart two members of one class is a
   compile error, never a guess.
6. The poisoned prelude in `tests/golden_node.rs` gains a probe for every
   built-in above, plus an `Object.prototype[0]` setter squat for the tuple
   literal.

**Deviations.**

1. **Untagged unions** instead of section 3.8.3's boxing for ambiguous
   members: `int8 | int16`, or a `number`-width integer and a float, cannot
   be told apart at run time, so a test between them is a compile error.
   `unit` and `null` are both `null`.
2. **Map keys** are integers, strings and booleans only; a struct key (a
   `Key` impl) is a compile error.
3. **A struct field of a union, tuple or map type** in a struct that an
   export reaches is a compile error (slice 2's `emit_struct_check` has no
   pass-through arm), so such a struct cannot cross an export yet. The
   error names the struct, the field and its type.

## Slice 2: floats and closures

Adds two of J1's originally-deferred features: floats and closures.
Before this slice, 39 of 151 programs built for node. The first version of
this slice added `tests/programs/m17-closures.lsc` and
`tests/programs/m24-float-methods-math.lsc` (41 of 151). Review round 1
took `m24-float-methods-math.lsc` back out, because it calls the
`math.*` functions that no longer build for node, and added three
node-focused programs: `node-float-text-ties.lsc`, `node-float-methods.lsc`
and `node-closure-shadows-function.lsc`. Now 43 of 155 build, and each
matches native output line for line.
`Map<K,V>` was scoped into this slice's brief but not implemented (see
"Deferred from this slice" below); floats and closures were prioritized
since they unblocked complete, self-contained target programs, where the
remaining float/int programs are blocked on generics/interface dispatch
(`NumericConvert`) that a `Map` implementation would not have helped with
either.

**Floats.** `Type::Float(32|64)` renders as a JS `number` in both widths
(section 3.3); a `float32` value is additionally rounded through
`Math.fround` after every arithmetic operation (`$fround`, captured once at
load). Covered: literals; `+`/`-`/`*`/`/`; `==`/`!=`/`<`/`<=`/`>`/`>=`
(JS's own operators already match native `fcmp` bit-for-bit, including NaN
and signed-zero behavior — no helper needed); `.text()`, string
interpolation, and `print`; the instance methods `.isNan()`/`.isFinite()`/
`.isInfinite()`/`.abs()`/`.sqrt()`/`.floor()`/`.ceil()`/`.round()`/
`.trunc()`/`.rem(y)`/`.min(y)`/`.max(y)`; and the constants `math.pi`/
`math.e`. Two runtime helpers exist because JS has no equivalent built-in:
`$floatRound` (round-half-away-from-zero, C's `round`; JS's `Math.round`
rounds half toward +infinity, which disagrees with native at exact `.5`
boundaries below zero) and `$floatRem` (IEEE remainder, C's `remainder`,
`x - y * round(x/y)` with ties to even; JS's `%` is a truncating
remainder, not the IEEE one LightScript's `.rem()` specifies). `.min`/
`.max` use `Math.min`/`Math.max`, which order `-0.0` below `0.0` and
propagate NaN exactly as native's total-order select does.

*Only exact or correctly rounded operations run on node.* IEEE 754
requires `+`, `-`, `*`, `/`, `sqrt`, `fround` and the rounding, `abs`,
`rem`, `min` and `max` operations to give one exact answer; it does not
require that of the transcendental functions. The reviewer measured
last-place differences between V8's and the platform libm's `tan`,
`hypot`, `atan2`, `sin`, `cos`, `log10` and `exp`, in both widths, on
hundreds of inputs (review round 1 item 2), so until S1-10 every
`math.*` function failed to compile for node.

*The `math` functions since S1-10.* Native runs runtime/math.lsc's
ports of musl on every host, macOS included, and node runs the same ports
in src/jsgen-runtime-math.js (`Method::FloatMath` is `math_call`, which
calls `$muslSin`, `$muslSinf` and the rest; `entry::add_math` adds the
file only to a build that calls one, before the runtime-ready marker).
Each port is built only of the operations above, in runtime/math.lsc's
order: a float64's bits are two uint32 words through a private
`Float64Array`, a float32 operation is the float64 one rounded once by
`$fround` (which is correctly rounded for `+ - * /` and `sqrt`), and the
Arm routines' tables are runtime/math.lsc's own, as hex text. V8 fuses no
multiply and add, and neither does the native build, so every result has
native's bits; tests/node_math.rs compares about 119,000 calls of
tests/runtime-math/functions.lsc (special values, subnormals, and
pseudo-random arguments), also under the poisoned prelude, which keeps
V8's `Math.sin` and the rest poisoned. In a `gpu` function each operand
and the result flush, as natively. A NaN's sign and payload are not
compared: the CPU and V8 pick them. `math.pi`/`math.e` are exact
constants, as before. The file carries runtime/math.lsc's copyright and
licence notices (FreeBSD msun, Arm, musl) word for word, and so does each
module that includes it, about 3 KB; node_math holds the two copies to
each other.

*Float `compare` since S1-10.* `Order.compare` on a float is
`$floatCompare`: `-inf < ... < -0.0 < 0.0 < ... < inf < NaN`, every NaN
equal, as native's `float_compare`. It reads no NaN's sign or payload,
which V8 drops when it stores a NaN in a double array, so `sorted()`,
`sortBy` and a tuple or struct with a float part sort as natively.

`$floatText` (the float-to-string algorithm behind `.text()`/
interpolation/`print`) reproduces native's `lsc_float_bytes`
(`src/runtime-strings.c`) exactly. Native tries 1, 2, ... significant
digits (up to 9 for float32, 17 for float64): C's `%.*e` rounds the
value's exact binary expansion to that many digits, ties to even, and
`strtod`/`strtof` tests whether the result reads back as the same value.
(`lsc_float_bytes` is `runtime/numbers.lsc`, which gives the
same bytes without C.)
V8's `toExponential(p)` with an explicit precision rounds an exact decimal
tie up instead, so the first version of this helper printed
`595737315082324.3` where native prints `595737315082324.2` (review
round 1 item 1). So `$floatText` never passes a precision. Its exact
search decomposes the double into its integer significand and binary
exponent through a private `Float64Array` captured at load
(`$floatDecompose`), at the value's own width. It computes each
candidate's digits with exact `bigint` arithmetic, rounded half to even by
hand. It tests the round trip exactly too (`$roundsBack`): the candidate
must lie inside the value's rounding interval, whose midpoints belong to
the value only when its significand is even, as round-to-nearest-even
parsing requires. The fixed-or-exponential format is unchanged
(`power < -6 || power >= 21`). `tests/programs/node-float-text-ties.lsc`
holds the reviewer's three cases and 80 generated tie cases, each with
native's own output as the expected line.

*The fast path (Nov 8 2026).* The exact search took 7 to 45 µs a call
under node 22, and a downstream app's gallery update, about 6,000 `f.text()` calls,
spent most of its time there. Now a float64 whose rounding interval is
symmetric, every float64 but a power of two above the smallest normal,
takes its digits and exponent from `toExponential()` with no argument,
under 1 µs a call. That printer gives the shortest decimal that reads
back, the closest one when there are several, and the even last digit at
a tie (ECMA-262's recommended rule, which V8 follows through
double-conversion's shortest mode). With a
symmetric interval those are native's digits: native's candidate at `p`
digits is the closest decimal of at most `p` digits, so it reads back
whenever any such decimal does, and both printers stop at the same length
and take the same closest decimal. `$floatText`'s comment gives the whole
argument. At a power of two the interval's lower half is half as wide, and
the two differ (on 46 of the 2,045 such float64s under node 26.4: 2^-1017
is `7.1202363472230444e-307` natively and `7.120236347223045e-307` from
`toExponential()`), so those keep the exact search, as float32 does. `$floatShortestOk` checks the host's printer at
load, whatever its engine, on a tie, two closest-of-two cases, a shortest
text on an interval's end that reads back (1e23) and the text's layout,
and a host that fails keeps the exact search everywhere;
`node_passes_the_float_printer_check` holds node to it, since a failing
check would change no text, only the speed.
`tests/node_numbers_text.rs`'s
`floats_write_their_shortest_text_as_native_does_on_node` holds node's
lines to native's, plain and under the poisoned prelude, for the 553,633
values of tests/float_text/sample.lsc: 300,000 random float64 bit
patterns, every power of two with its neighbours by one and two units in
the last place, integers near 2^53, powers of ten and the format's
thresholds with their neighbours, subnormals, 60,000 generated values of
which about one in 15 is an exact tie, numbers a user interface shows, and
20,000 random float32s. A scratch differential of the two digit sources
alone matched on 16.8 million more float64 values that are not a power of
two.
S1-08's `f.text(decimals: d)` is `$floatFixed`, not V8's `toFixed`, which
rounds the decimal it reads rather than the binary value: it takes the
same `$floatDecompose` significand and exponent, scales by `10 ** d` in
`bigint`, and rounds half to even by hand, as native's `fixedBytes`
(runtime/numbers.lsc) does; `0.125.text(decimals: 2)` is `0.12` on both.
`n.text(radix:, width:, fill:)` is `$intText`, and `T.parse(s, radix: r)`
is `$intParseRadix`, which reads digits into a `bigint` and gives a JS
number only for a type whose every value is one (32 bits or narrower,
signed or unsigned);
`int.parse(s)` keeps its `$intParse(s)`, now a call of `$intParseRadix`.
The labels go in an object made in the order written, so their values
run in that order, as native's do. tests/node_numbers_text.rs runs
tests/numbers_text.rs's programs, plainly and under the poisoned prelude,
against `format!`'s output.
`.bits()` is grouped by the checker into the same `Method::FloatUnary`
`jsgen.rs` match arm as the implemented unary methods. This slice rejected
it at compile time; slice 5 compiles it to `$floatToBits`, never through
`$floatUnary` (whose `default:` case still throws, as defense in depth). `.to(...)`/`float32.fromBits(...)`/`float64.parse(...)`
route through `Method::NumericConvert`/`FloatFromBits`/`FloatParse`, which
`jsgen.rs` has no match arm for at all, so they fall through to the
existing generic "this method: not yet on the node target" error with no
extra guard code needed.

*Floats at the TypeScript boundary.* A float is `number` in the `.d.ts`,
in both widths. `$checkFloat` requires `typeof x === "number"` (never a
string, a `bigint`, or an object whose `valueOf` would otherwise run inside
the function body), and for float32 also `Math.fround(x) === x`, with NaN
allowed. It runs on an exported float parameter and on every element of a
struct's float list field. Before review round 1 the list-field case fell
through a pass-through arm in `emit_struct_check` unchecked, and the
`.d.ts` typed the field `unknown` (review round 1 item 4). Every boundary
check now handles each type by an explicit arm or fails the build: a
struct that an export reaches may hold only `int`, `bool`, `str`,
float, struct, or a list of one of those. Any other field type (a nested
list, a nullable value, a map, an enum) is a compile error. A nested list
is rejected rather than copied, because its inner arrays are
caller-supplied objects, possibly a `Proxy` whose traps a `.length` read
would run. `$check_<Name>` and the `.d.ts` interface are generated only
for structs that an export reaches, so a struct that no export reaches
still compiles whatever its fields are.

**Closures.** A closure literal (`(x, y) => expr`, `check.rs`'s
`ExprKind::Closure`) compiles to a JS arrow function. Its free variables
(`Typed.closures[id].captures`, sorted by name) are snapshotted by *value*
at the closure's creation site — an IIFE whose own parameters, spelled the
same as the captured names (`$v_<name>`), shadow the outer scope inside the
returned function — matching native's `codegen/closures.rs`, which copies
each capture into a heap environment at creation time rather than keeping
a live reference the way a bare JS closure would. This matters because
LightScript allows a later `now` reassignment of the outer binding, which
must not retroactively change what an already-created closure captured. A
captured value of `List` type is defensively copied into the snapshot
(`$listCopy`), matching section 3.7's aliasing rule for every other value
that escapes into independent storage. Zero-capture closures (e.g.
`join = (left, right) => left + right`) skip the IIFE wrapper entirely and
compile to a bare arrow function. Calling a closure-typed local variable
(`constant()`) is a call form `check.rs` accepts (`Type::Closure` from
`self.lookup`). `check.rs::call` resolves a bare callee in this order: a
service, `print`, an integer conversion, then a closure-typed local in
scope, and only then a top-level function, for which alone it records
`Typed::calls[id]`. `jsgen.rs`'s `call()` follows that record, not the
name: with no `Typed::calls` entry, the callee is a local closure
(`$v_<name>(...)`) if `FnGen::closures` holds it, and otherwise a clean
compile error. `FnGen::closures` is a stack of name sets, one per open
block, filled by `stmt()`'s `Stmt::Decl` arm whenever `Typed::of` says
`Type::Closure`, so a name counts from its declaration to the end of its
block, as in the checker. The first version tested the set of top-level
function names first, so a local `helper = (x) => x + 1` beside
`fn helper` called the function (review round 1 item 3);
`tests/programs/node-closure-shadows-function.lsc` covers that case, a
shadow that ends with its block, and a closure that captures the
shadowing closure. `.map(closure)`
(`Method::Map`, the non-`task` case) compiles to a new runtime helper,
`$listMap`, a plain indexed loop calling the compiled closure function
directly (no `Reflect.apply`: the callee is always a function this same
module's own codegen produced, never a value from outside this module's
control, so the `this`-independence review `$apply`-wrapping exists for
does not apply). `parallelMap` and every closure-typed example under
`m17-then-*.lsc` still needs the `task` capability and remains an
intentional, clean "not yet on the node target" skip.

**Deferred from this slice** (all fail to build with a clean "not yet on
the node target" error, never wrong output): `Map<K,V>` (section 5.3.1's
null-prototype wrapper was not implemented — none of the 110 remaining
skipped programs are unblocked by `Map` alone without also needing
generics or interface dispatch); `NumericConvert`/`FloatFromBits`/
`FloatParse` (`.to()`/`float32.fromBits`/`float64.parse`); generics and
interface/interface-boxing dispatch; enums/`match` beyond what already
worked incidentally. These were deprioritized because every remaining
node-buildable candidate scanned (`m24-floats.lsc`, `m24-float-
conversions.lsc`, `m24-float-order.lsc`, `m24-integers.lsc`) is blocked on
`NumericConvert`/interface-boxing/generic dispatch specifically, not on
`Map` — implementing `Map` alone this slice would not have moved the
buildable-program count.

## Integer representation: number or bigint, decided per operation

Section 3.1 assigns each integer expression a JS `number` (when its full
range fits `+-(2**53-1)`) or a `bigint`. Two kinds of expression need this
decision, and they use different information:

- A **fresh, self-consistent** value — an `Int` literal, a `Binary`/`Unary`
  result, an `if`-expression — is decided and rendered by the same call:
  the checker's flow-narrowed `RangeSet` (`typed.range_of`) is sound here,
  and is used, since a tighter range never disagrees with itself.
- A **reference to a value stored elsewhere** — a variable read, a struct
  field read, a list element read, a function's or method's return — must
  agree with whatever representation its OWN storage site rendered,
  because JS throws on mixing `number` and `bigint` in one operation. That
  storage site is a different expression, so a flow-narrowed range proven
  only at the reference cannot be trusted: two occurrences of the same
  variable can have different narrowed ranges (a fixed-point-widened range
  inside a loop differs from the range at the `let` outside it), which
  would render the same variable two different ways depending on where it
  is read. References instead use the value's *declared* `Type::Int`, a
  fixed choice for the value's whole lifetime.

Every storage site — `let`/`now`, `return`, a function argument, a struct
field, a list element — commits its value to that same declared-type
representation before storing it (`FnGen::commit` in `src/jsgen.rs`), so
what a later reference assumes always matches what was actually stored.

Two references render by more than their declared type (`FnGen::safe`):

1. A built-in `.length()` is fresh, as an integer conversion is: it is
   rendered where it is read, by its range, and nothing stores it.
2. An `int` local whose every `let` and plain `now` the checker bounds
   within `+-(2**53-1)` holds a `number` whatever its declared width
   (`src/jsgen/int_locals.rs`; lsc's `compiler/lsc/js_int_locals.lsc`).
   Each write stores a `number`, so each read is one, and every other
   use converts by asking `safe`, as for a fresh value. A local that a
   parameter, a `for`, `:=` or other binding, a closure or a write in an
   inlined body also names, or that any write could take past that
   bound, keeps its declared representation. So the counter of
   `while i < xs.length(): now i = i + 1` steps without a `bigint`.

A `Hasher` is never copied: it passes only as a `mut` argument, as its
caller holds it, and the checker rejects a Hasher binding (`$hasherCopy`
is a defensive arm only; see "A Hasher cannot be copied" above). A list
or map argument to a direct call of a user function is lent, not copied,
when six things hold (`FnGen::lends_arguments` and `lendable` in
`src/jsgen.rs`, and `src/jsgen/borrows.rs`):

1. The callee, as the checker resolved it for this call, is a top-level
   or struct function that does not return a `Seq`.
   1. A generator keeps its arguments after the call returns.
   2. A generic function's call is lent when its result in that instance
      can hold no `Seq` or `Iterator` (`FnGen::lends_to_instance`): the
      call's type arguments, with the caller's own substituted in, give
      it. Each instance is its own JS function, compiled with those types,
      so it copies a lent value wherever it keeps it, as a plain function
      does. lsc/ui's builders are all generic in the message type, and
      copied each list once per call before.
   3. An interface method call is never lent: the implementation is
      chosen at run time. A source name is never looked up again, so a
      top-level function that shares a method's name decides nothing.
2. The call is not started as a `task`.
   1. A task runs beside its caller, which may change its own list.
3. No argument can write a local while the arguments run
   (`FnGen::may_write`), or else no other argument mentions the
   argument's root at all (`alone` in `FnGen::call_with`, `mentions`;
   lsc's `jsAlone`).
   1. A write is a `now`, a `mut` argument, an assignment, or a call to a
      function with a `mut` parameter, at any depth: in a nested call, a
      block or a closure.
   2. `two(xs, now xs.pop())` must pass the three-element `xs`, as native
      does, and `now xs.pop()` compiles to an inline expression that
      `FnGen::operand` does not snapshot around. The second argument
      names `xs`, so `xs` is copied.
   3. A local changes only where its name shows: a `now`, a `mut`
      argument or an assignment. A closure captures no `mut` binding
      (check/tasks.rs), and a list that two live bindings share is never
      changed in place: a binding copies, a move or a kept parameter
      takes a local only at its last use, and a field chain is shared
      only when no owner token lets it change (rule 6.1;
      check/loop_exits.rs relies on the same). So an
      argument whose root no other argument names reads the same when
      the call runs. A block call's block that writes only its own
      locals leaves the call's other arguments lent: lib/ui's `div`
      lends its `own` list to `made` when its block builds the children
      (`a_block_writing_its_own_locals_leaves_arguments_lent_on_node`),
      where it was copied before.
   4. The call's own top-level `mut` arguments are boxes, covered by the
      next rule.
4. The argument is a local, or a field chain on one, whose name is not
   also passed to the same call as a `mut` argument.
   1. The callee changes a `mut` argument in place, so an argument that
      shares its array would change with it.
5. The value-copy rule also holds (`FnGen::borrows_parameters` and
   `FnGen::lends` in `src/jsgen/borrows.rs`).
   1. The callee is not `main` or a service method, and its result can
      hold no `Seq` or `Iterator`: for a generic function's instance,
      its result in that instance (rule 1.2).
   2. The argument is a local, or a struct field path on one, whose root
      no argument writes or binds (`crate::borrow::written_roots`).
   3. A method call's receiver is lent under the same six rules.
6. When the callee keeps the parameter (below), the argument is
   unchanging (`FnGen::unchanging`), or of a type `copy_value` does not
   copy.
   1. Unchanging is a parameter the caller keeps itself, a local at its
      last use (`FnGen::last_uses`: declared earlier in the same block,
      in `owned`, and read exactly once by the block's last statement),
      or a struct field chain whose root holds no owner token.
   2. Any other argument is copied at the call, as the callee copied it
      before.

A lent value is safe because the callee cannot change a non-`mut`
parameter in place, and it copies the value wherever it keeps it: a
binding, a return, an element or a capture. A further call follows the
same rule. The caller's frame waits for the call, so it cannot change the
value meanwhile.

A kept parameter is the exception (`src/jsgen/keeps.rs` and
`compiler/lsc/js_keeps.lsc`). A non-`mut` parameter is kept when its
function gives it by its bare name as a struct literal's field, or passes
it on to a kept parameter of a function the checker resolved (a least
fixed point over the call graph). Its function stores it in a struct
literal uncopied (`FnGen::stored_value`), so lib/ui's `element` and
`made` copy nothing. Rule 6 keeps that safe: every call that lends to it
passes a value that nothing changes in place afterwards, and every call
that does not lend (an interface call, a closure, a task, a generator)
passes a copy. A block whose value is a local at its last use, declared
in that block, moves it into the block's result too.

When a later argument emits statements (a `mut` box, an `if`, a `!`),
`FnGen::operand` snapshots each earlier
argument that is not lent. A lent argument takes no snapshot: rules 3 to 5
mean those statements cannot write its root or share its array, so it
reads the same when the call runs. lib/regex's Pike VM lends its program
beside `mut` boxes on every step, and the snapshots copied the whole
program on every step (`tests/programs/node-lent-beside-mut.lsc`). Without lending, a
loop that passes a long list to a helper on every step copied the whole
list each time: lib/ot's `transform` passes both ops to `cursorAt`,
`cursorDone`, `cursorLeft` and `cursorTake` on every component, which is
quadratic in the component count.

Two more stores skip the copy (`FnGen::is_fresh` and `FnGen::rebuild`):

1. An empty list, or the result of a direct call of a user function, is
   stored as is.
   1. Nothing else holds it: every `return` copies or moves.
   2. A list literal with items keeps its copy: that copy fixes the float64
      NaN bits that tests/node_packages.rs pins for `xs = [x]`.
2. A field write rebuilds the struct with its other fields carried over
   uncopied.
   1. No code changes a field's list in place: the checker allows `push`
      and an element write only on a binding, and a binding copies what
      it reads from a field.
   2. So the old and new struct values can share the list.
   3. Before, a loop of writes to one field of a struct copied every
      list field on every write.

3. A local that the function's own declaration bound (`FnGen::owned`)
   is handed over uncopied at its last use (`FnGen::returned`,
   `FnGen::moved_by`):
   1. a `return` of it;
   2. a field write `now x.f = n` in the block that declares `n`, when no
      later statement of that block mentions `n`.
   3. A parameter, a closure's capture and a `for` item are never moved:
      something else holds each of them.

The `mut out = self.out` read in a changing method still copies, as it
must: the old struct value can be held elsewhere. So lib/ot's
`Builder.flush` still copies its output once per flush on node. A
profile of lib/ot's vectors on node put that copy at under 1% of the
run once the copy itself was cheap (below).

The list and string helpers keep these costs low:

1. `$listCopy` is the captured `Array.prototype.toSpliced` with no
   arguments.
   1. It makes a fresh `Array` and defines each element as an own data
      property, so no setter runs, and it reads no `constructor` or
      `Symbol.species`, unlike `slice`.
   2. It reads each index with a plain get. A list the runtime made has
      no hole and no accessor, as `$listMap` and `for` loops already
      assume. The export boundary checks a host array element by element
      (`$listElem`) before any copy.
   3. `toSpliced` copies an array of doubles bit for bit, so each NaN in
      the copy is written again with `defineProperty`, as before. An
      array of doubles then holds V8's canonical NaN, which
      tests/node_packages.rs pins for `xs = [x]`.
   4. The old loop of `getOwnPropertyDescriptor` and `defineProperty`
      calls cost about 600 ns an element.
   5. Since Nov 9 the List helpers (`filter`, `join`, `pop`, `insert`,
      `remove`, `slice`, `concat`, `fold`, `enumerate`, `zip`,
      `reversed`, `take`, `drop`, `map` and the rest) and `Map(pairs)`,
      `Set(xs)` and `Bytes(xs)` read a list with a plain `arr[i]` too, on
      the same argument, which jsgen-runtime.js writes out in "Reading a
      list this runtime made". A helper that makes a new list makes one
      `toSpliced` or `toReversed` copy and writes over its elements in
      place where they differ, rather than a `$listSet` per element.
      Each read was a `$listElem`, which allocates a descriptor.
      `$listElem` stays where an array may be the host's (the export
      boundary, a value going out) and in the waiting forms, where other
      tasks run between reads.
2. `$listSet` writes an append (`i === arr.length`) with a bracket write
   when `arr` and `Array.prototype` have their load-time prototypes and
   `i in Array.prototype` is false. The checks run no host code, so no
   inherited setter can run. A NaN and every other write still use
   `defineProperty`. A push costs about 20 ns, not 400 ns.
3. `$listGet` converts a `bigint` index to a `number` before its bounds
   test, so the test compares two `number`s.
4. `$unitIndex` takes no record for a string of 64 code units or fewer: it
   scans it from the start. A hit stores the string it was given, since
   V8 compares two distinct equal strings by content.
5. `s.bytes()` keeps four strings of 64 code units or more, most recent
   first, and one shorter string, each with its `Bytes`. lib/json's `jcs`
   reads one document's strings while it encodes their keys, and the one
   entry before encoded the whole document again for each string.
6. `$bytesFits` and `$shiftRight` test ranges without making a `bigint`.
7. An index read `xs[i]` with a `bigint` `i` compiles to
   `xs[$Number(i)]`, as `$listGet` reads. A `bigint` key is converted to a
   string first, which made lib/regex's Pike VM several times slower. The
   checker proved the index in bounds, so the conversion is exact
   (tests/golden_node.rs,
   `a_list_index_read_at_a_bigint_reads_through_a_number`).

Together these cut the node run of lib/ot's vectors
(tests/ot_lsc.rs, `the_vectors_run_on_node_or_name_their_blockers`) from
177 to 42 CPU seconds on the Mac mini, measured one after the other under
the same load. Its output is byte for byte the same. About 40% of the
remaining time is lib/sha256, whose `int` counts are `bigint`s. tests/programs/node-list-copies-and-string-caches.lsc
checks each case in a few CPU seconds, plain and poisoned.

This rule was tightened during development after two representation bugs,
both from using the range-based (flow-sensitive) rule for a reference:

- `range-holes.lsc`: a loop variable's range at its `let` (`{0}`, which fits
  `number`) differed from its range inside the loop after widening (which
  does not), so a `now x = x + 1` read `x` as `bigint` while it was stored
  as `number`, and threw `TypeError: Cannot mix BigInt and other types`.
- `range-narrowing.lsc`: the same class of mismatch silently produced the
  wrong answer instead of throwing — `halfOrZero(7, 2)` returned `3.5`
  instead of the truncating-division `3` — because a `Div` operand's
  representation diverged from what the surrounding code expected.

**Known deviation**: a declared type's *own* range annotation (`int in
a..b`) does not narrow this choice; only a named width (`int8` .. `int128`,
`uint8` .. `uint128`) does. So a parameter such as `n: int in 0..100_000`
still renders as `bigint`, even though every value it can hold fits a
`number`. This is conservative (never wrong, sometimes more `bigint` than
necessary) and is a performance/style question, not correctness: no
`.lsc` test can even observe the difference, since `$print`'s `String(v)`
renders a `number` and an equal-valued `bigint` identically. Narrowing this
further is left to a later slice.

The runtime's bit-operation helpers (`$bitAnd`, `$bitOr`, `$bitXor`,
`$bitNot`, `$shiftLeft`, `$shiftRight`) are unaffected by any of this: each
normalizes both raw inputs through `$big()` before computing, so they never
perform a native `+`/`-`/`&`/etc. on a mismatched pair themselves. The
inline forms ("Integer fast paths" item 6) are emitted only where every
operand renders as a `number`. The
explicit-mode `add`, `sub`, `mul` and `to` no longer call a helper; see
"Integer fast paths", where a fresh value is also rendered straight in the
representation its storage site needs.

## Other deviations

- **Struct methods are not exported.** A struct method's name (`S.m`) is
  not a valid JS export identifier, so `write_export` only wraps a
  top-level `pub fn`; exporting a method is left to a later slice.
- **List aliasing across a function boundary is fixed.** Section 3.7's
  value semantics are enforced by one copy-on-write rule applied at every
  place a value escapes into independently-readable storage — `let`/`now`,
  a `return` (explicit or a function's own implicit tail value), a function
  argument, a struct field, or a list element (`FnGen::commit` in
  `src/jsgen.rs`) — regardless of what kind of expression produced the
  value (a bare name, a struct field read, an index, or a call/method-call
  result). `rebuild()` (a `now x.field = ...` struct rewrite) also copies
  any untouched sibling field of list type, so an old struct and its
  rebuilt replacement never share one mutable array. `tests/programs/list-
  escape-copies.lsc` proves this: a function returning a struct's list
  field, and a function returning its list parameter unchanged, both hand
  back a copy that mutating with `now` cannot trace back to the original.
- **String order** is section 3.9's UTF-8 byte order (equally, code-point
  order), matching native. `.compare()` (the built-in `Order` interface;
  `Method::OrderCompare`) on a `str` receiver calls `$strCmp`
  (`src/jsgen-runtime.js`), which walks both strings by Unicode code point
  via `String.prototype.codePointAt` captured at load time (section 5.2),
  advancing past a surrogate pair for any code point above `0xFFFF`. Plain
  infix `<`/`<=`/`>`/`>=` on a `str` is rejected by the checker on both
  targets (`check.rs` requires `Type::Int` for these operators), so
  `.compare()` is the only reachable path for string ordering on either
  target. `tests/programs/string-order-codepoint.lsc` proves this at a
  supplementary-plane character (U+1F600, an emoji) against a BMP
  character (U+FFFD) whose relative order differs between UTF-16 code-unit
  order and code-point order — node's `.compare()` result matches native's.
- **Node's call stack is far shallower than native's growable task
  stack.** `deep-recursion.lsc` proves a 100,000-frame recursion, which
  native runs successfully; node throws `RangeError: Maximum call stack
  size exceeded` at a much lower depth. This is a real, permanent platform
  difference, not a jsgen bug: the program is marked `// targets: native`
  (see below) and is skipped by the node golden test, while remaining a
  native-only regression test.
- **String interpolation rejects anything but `int`/`bool`/`str`.**
  `f'...${expr}...'` (`$interpolate` in `jsgen.rs`) matches what `print` and
  `.text()` (`Method::Text`) already accept on node: a struct receiver
  (even one with a native `Text` impl) is not yet supported at all on this
  target, so interpolating one fails to build with "not yet on the node
  target" rather than compiling and then crashing at run time. Unwrapping
  each piece unconditionally through `$String(v)` used to reach a struct
  value — a frozen, `null`-prototype object with no `toString`/`valueOf`/
  `Symbol.toPrimitive` — and node threw `Cannot convert object to primitive
  value` mid-`print` instead. `tests/programs/node-struct-interpolation-
  rejected.lsc` proves this fails to build cleanly.

- **A changing method on a field copies the field.** Natively `now
  w.bits.emit(1)` and `now self.out.push(b)` change the field where it is
  (docs/reference.md, "Values" item 8). On node
  no code writes a struct's field after its factory, and an older copy
  of it may share the field's array,
  so `place_method` (`src/jsgen.rs`) copies the field into a binding of
  its own, changes that and rebuilds the root, as the copy-out it
  replaces did. A loop of such changes is quadratic in the field's
  length: in the Nov 4 2026 review, 20,000 iterations of `now
  e.bits.emit(1)` and `now e.log.push(i)` took 8.9 s on node 24 and
  40,000 took 35.7 s. Binding the field once per loop, and assigning it
  back after, is the open follow-up; until then a program for node keeps
  that form by hand.

## The `// targets: native` directive

A program under `tests/programs/` that builds successfully for node but
cannot behave correctly there for a platform reason (not a missing
feature, which instead fails to build) carries a `// targets: native`
comment line. `tests/golden_node.rs` skips such a program outright,
without building or running it for node; `tests/golden.rs` (native) does
not look for this directive and runs the program as always. `deep-
recursion.lsc` is the only program that needs this in J1.

`lsc test` (`lsc doc testing`) reads the same lines: a test whose
`// targets:` lines leave out the target it would run on is skipped, so
`lsc test --target node` skips a `// targets: native` test.

A native `lsc check` and `lsc run` warn of each construct the node target
does not take yet only for a program whose `// targets:`
lines all name node, as `// targets: native, node`. Until November 2026
they warned for every program but a `// targets: native` one, which was
noise in native-only code such as a downstream project's. Only the root module's `// targets:` lines count: a module or a
dependency that declares node as its own target does not make the
program that imports it one. `lsc check --target node` refuses each of
those constructs as an error (`lsc::node_refusal`), planned as a node run
as the warnings are, after the program build's rule that a node program
has no exports (`jsgen::program_rules`; not with `--lib`), as `lsc run
--target node` meets them: a library's export boundary stays `lsc build
--target node`'s to report.

## Security: no ambient lookups on values (section 5.2)

The emitted code and the embedded runtime (`src/jsgen-runtime.js`) never
use a language feature that lets the engine call back into a value's own
(possibly patched) prototype: no `for...of`/spread/destructuring (the
iterator protocol), no `slice`/`map`/`filter`/`concat`/`splice`
(`Symbol.species`), no `JSON.parse`/`JSON.stringify` (`toJSON`), no
implicit `+`/template-literal conversion of an object (`toString`/
`valueOf`). Every struct and list has a prototype chain that never reaches
`Object.prototype`, and reserved field names (`then`, `toString`,
`valueOf`, `toJSON`, `constructor`, `__proto__`) are renamed with a `$`
prefix.

Every built-in the runtime needs (`Reflect.apply`, `Array`, `BigInt`,
`String`, `Number`, `Number.isInteger`, `Math.trunc`, `Object.create`/
`freeze`/`defineProperty`/`getOwnPropertyDescriptor`/`getPrototypeOf`,
`Object.hasOwn`, `TextEncoder` and its `encode`/`encodeInto`,
`String.prototype.codePointAt`/`isWellFormed`, `WeakSet.prototype.has`/
`add`, and the `%TypedArray%.prototype` `length` getter that `Uint8Array`
inherits) is captured once at load, before any generated or user code
runs, and every method is called only through the captured
`Reflect.apply` (never `.methodName(...)` again) or the captured accessor
itself, so patching a global or a prototype *after* the runtime has
loaded cannot change what the runtime itself does. `$strLen` counts a
string's UTF-8 bytes with the captured `encodeInto`, into a buffer of its
own that it reuses, and reads the count from the result's own `written`
property, so it allocates no byte array per call. A string longer than
65,536 UTF-16 units is encoded whole, and that array's length is read
through the captured `length` getter (`$byteLength`), not `u8.length`,
since that getter lives on a shared prototype one level above
`Uint8Array.prototype` and a patch to it would otherwise affect every
typed array in the process, not just one value. `s.bytes()` of a string
of at most 64 UTF-16 units allocates its array in JS rather than through
`encode`: ASCII text is copied one unit at a time through the captured
`codePointAt`, and other text is written by the captured `encodeInto`
into a buffer kept for this, then copied; a longer string is encoded
whole. Both give `encode`'s bytes exactly, a lone surrogate's U+FFFD
included.

A list write (`$listSet`/`$listPush`/`$listCopy`) always creates or
replaces the array's own data property directly via a captured
`defineProperty`, never consulting the prototype chain, and a read of an
array that may be the host's (`$listElem`) throws rather than invoking a
getter installed at an index. A list the runtime made has no hole and no
accessor, so a plain read of one of its indexes finds an own data
property and consults no prototype. That holds because the host never
holds one of these arrays: each list that goes out while the runtime may still
hold it goes as a copy. Since Nov 9 that includes a plain export's
result: a struct's freeze is shallow, so a plain export that returned a
struct which a handle still held used to give the host the handle's own
list arrays (review). Each list inside a struct, a union or a
list now goes out as a fresh copy, left unfrozen as before
(`plain_result_out`, lsc's `jsPlainResultOut`, `$copyOut`'s `open`); a
list result whose elements hold no list was already a copy.
Every property-descriptor literal the runtime builds (for a list write, or
in a struct's own field descriptors) is written `{ __proto__: null, ... }`:
a plain literal inherits `Object.prototype`, and the spec's own validation
(`ToPropertyDescriptor`, in `defineProperty`) checks for a "get"/"set" key
by walking the prototype chain (`HasProperty`), so a patched
`Object.prototype.get` makes an ordinary `{ value, writable, ... }`
literal look like it specifies both an accessor and a value, and
`defineProperty` throws on every list write. `$listElem` reads a
descriptor's value back through `Object.hasOwn` (`$hasOwn`), not the `in`
operator, since `Object.getOwnPropertyDescriptor`'s *result* object is
always a plain object with `Object.prototype` in its own chain (per the
spec's `FromPropertyDescriptor`), so `"value" in d` is true whenever
`Object.prototype.value` has been patched, even for a getter-only
descriptor that has no own `value`.

`tests/golden_node.rs` proves this holds against *data* and against
*benign* prototype patching: every passing program's node golden test runs
a second time after a prelude — inserted right after the runtime's own
built-in captures (the `// --- runtime ready ---` marker in `jsgen.rs`),
so the test matches the intended threat model of an attacker who can only
patch a global *after* the module has already captured its own built-ins —
sets `Object.prototype.then`, `Array.prototype[Symbol.iterator]`,
`Array[Symbol.species]`, `Object.prototype.toJSON`,
`Object.prototype.toString`, `WeakSet.prototype.has`/`add`,
`Function.prototype.call`, `TextEncoder.prototype.encode`, `Math.trunc`,
`globalThis.BigInt`/`String`, `Object.freeze`/`create`, `Number.
isInteger`, the `%TypedArray%.prototype` `length` getter `Uint8Array`
inherits, and `Object.prototype.value`/`.get` (the last patched after a
`process.stdout.write("")` warmup write, so Node's own lazily-required
`internal/streams/readable` module finishes its one-time setup, which uses
a plain descriptor literal itself, before the patch can break it; `.get`
is patched last of all, since once it is live any later plain-literal
`defineProperty` call anywhere in the process breaks the same way), and
`Array.prototype["0"]` through `["3"]` (numeric-index setter squats) to
throwing/leaking functions, and must produce identical output both times.
Slice 2 extends this prelude with every `Math.*`/`Number.*` built-in the
new float codegen captures once at load (`Math.sqrt`/`abs`/`floor`/`ceil`/
`round`/`min`/`max`/`fround`, `Number.isNaN`/`isFinite`, and, since the
fast path of Nov 8 2026, `Number.prototype.toExponential`, which
`$floatText` calls through `$apply`), proving
`$floatUnary`/`$floatBinary`/`$floatText`/`$checkFloat` call only their own
load-time captures. It also poisons what the runtime no longer uses at
all (`Math.sin`/`cos`/`tan`/`atan2`/`exp`/`log`/`log2`/`log10`/`pow`/
`hypot`), and, for `$floatText`'s exact
decomposition, `DataView.prototype.setFloat64`/`getUint32` and the
`DataView`/`ArrayBuffer` globals: the runtime builds its typed arrays at
load and makes no `DataView` call (Slice 5 replaced the `DataView`). Its digit
arithmetic is `bigint` operators, which make no property lookup, plus the
captured `$BigInt` (the `globalThis.BigInt` probe). `Math.PI`/`Math.E`
are not probed this way: both are non-configurable, non-writable own
properties of `Math` (`Object.defineProperty` itself throws "Cannot
redefine property" on either), so no patch could ever reach them
differently than a load-time capture would.

**Node's own objects.** The rules above cover what the
runtime builds and calls. Node's built-ins also build objects of their
own, and those reach `Object.prototype`.

1. Node copies an options argument into an ordinary object. `net.Socket`
   and `net.Server` copy theirs with `{ ...options }`, and `fs` turns a
   string option such as `"buffer"` into one. What the runtime passes
   now leaves node nothing to read through `Object.prototype`:
   1. Each name the copy reads is an own key, undefined unless set:
      `$sockCopiedNames` and `$serverCopiedNames` in
      `src/jsgen-runtime-net.js`. The names are from node v22.23.3's and
      v26.4.0's sources, so a later node release can add one. On any other
      release, `tests/node_net.rs`'s
      `the_copied_option_names_were_read_from_this_node` fails until that
      release's sources are read for new names.
   2. `$fsAsBuffer`, a frozen null-prototype `{ encoding: "buffer" }`, for
      `realpath` and `readdir`. Node uses an options object as it is.
   3. A null-prototype `{ key }` for `crypto.sign` and `crypto.verify`.

   `tests/node_net.rs`, `tests/node_fs.rs` and `tests/ed25519.rs` poison
   those names.
2. Node also builds objects that the runtime never sees before node reads
   them. These include an accepted socket's options, a child's pipes and
   stdio records, a stream's `ReadableState`, a stats object, the `ctx` of
   `fs.writeSync`, and node's own instances (`this.blockList` on a `Socket`
   or a `Server`). A value or a setter on `Object.prototype` reaches node
   through them. A check by the runtime at each call cannot rule this out:
   it comes too early or too late, the names differ between node releases,
   and a poison can hide from it.
3. A node library has no `fs` or `net` today: an export takes no
   capability. Once exports take capabilities, `fs.under`, `net.only`
   and the other narrowings will bind lsc code only there. They are not a
   boundary against other JS in the same realm. Host code, or any package
   the host loads, can call node's `fs` and `net` itself, and can poison
   what node builds for the runtime. For a boundary, the host runs the
   library in a process of its own, with only what that process may do
   (node's permission model, or the OS's).
4. A node program (`--target node --main`) has no other JS in its realm
   but node's own, and node's preloads (`--import`, `--require`,
   `NODE_OPTIONS`). So a program locks `Object.prototype`,
   `Function.prototype` and `Array.prototype` once the runtime is ready,
   before any generated code runs (`src/jsgen-runtime-freeze.js`):
   1. Each own data property becomes an accessor whose setter gives the
      object it is set on an own property, as node's `--frozen-intrinsics`
      does (`enableDerivedOverride`, from SES). So `obj.toString = f`
      still works on an object.
   2. Then each own key is made non-configurable, and the prototype takes
      no new key. `Object.isFrozen` is true for all three.
      `Object.freeze` itself is not used: after it, V8 runs every growing
      or holey indexed store (`a[i] = x`) on its slow path, 6 to 13 times
      slower.
   3. A poison after the lock throws in strict code. No new name
      (`write`, `mode`, `highWaterMark`, `readable`), no accessor and no
      replaced method reaches node's objects through the three. So item 2's
      routes through `Object.prototype` are closed in a program.
      `tests/node_frozen_intrinsics.rs` tries each kind.
   4. Not closed: a preload that poisons before the program starts, and
      node's own prototypes, which an object reaches before
      `Object.prototype` (`StatsBase.prototype`, `ReadableState.prototype`,
      `Socket.prototype`, `EventEmitter.prototype`). JS that can reach
      those can also patch node's classes directly. The other built-in
      prototypes that an object reaches first stay open too:
      `Error.prototype` (node's errors), `String.prototype`,
      `%ArrayIteratorPrototype%` and `%TypedArray%.prototype`.
     A setter on `Error.prototype` can
      write a node error's own `code` and `errno`, as one on
      `Object.prototype` can, so no link check may rest on them.
     `$byteLength` is a getter captured at load.
   5. A library does not lock. Its host owns the realm.
   6. A test's poisoned prelude goes in before the lock, at the
      runtime-ready marker, so the runtime's own defenses above stay
      tested.
5. A page (`--target dom`) locks only `Array.prototype` and
   `Object.prototype`, against new keys ("The `dom` target", item 8).
   `tests/node_frozen_intrinsics.rs` tries each refusal on a page, and
   reads `$chainLocked` after a clean lock and after a planted key.

## Tests

- `tests/golden_node.rs`: every `tests/programs/*.lsc` program, run
  through `lsc build --target node`. A build failure ending "not yet on
  the node target" is a clean skip; any other build failure, or any
  runtime output or exit-code mismatch against the program's `// expect:`/
  `// exit:` lines, is a failure. A passing program is also run a second
  time under the poisoned prelude above, with the same expected output.
  `unsupported_programs_get_a_clean_node_error` separately asserts every
  build failure (across the whole suite) ends with that exact message,
  proving the "clean error, never wrong output" rule structurally rather
  than only for the subset that happens to build. The whole file skips
  cleanly, with a message, when `node` is not on PATH.
- `tests/node_boundary.rs`: an exported function's argument checks
  (`$checkInt`, `$checkBool`, `$checkString`, `$check_<Name>`) each throw
  `TypeError` on `1.5`, `NaN`, a mismatched-kind `5n`, a `Proxy`, a getter
  object, and a lone unpaired surrogate (not well-formed UTF-16), naming
  the expected struct type in the error, and still run normally on a
  well-formed argument. `struct_list_field_is_revalidated_at_every_
  boundary_crossing` covers the same check's list-field re-validation
  against a corrupted element and a hostile index getter installed after a
  struct has already crossed one export boundary.
  `conversion_call_result_matches_its_declared_bigint_representation`
  checks a named-width conversion call's result carries the SAME runtime
  representation (`typeof`) its `.d.ts` promises, not just the same
  printed digits. `integer_division_normalizes_negative_zero` checks a
  truncating division that lands on zero from the negative side normalizes
  away the sign (`Object.is(v, -0)` is false, `1/v` is `Infinity`).
  `dts_declares_every_struct_type_it_references_including_transitively` is
  a pure text check that the `.d.ts` declares every struct type it names,
  including one only reachable through another struct's field.
  `float_values_are_checked_at_the_boundary` drives `$checkFloat` on
  exported float parameters and on a struct's float64 and float32 list
  fields: a string, a `bigint`, a `valueOf` object (which must never run)
  and a non-float32 `0.1` each throw `TypeError`, NaN and `Infinity` pass,
  and the `.d.ts` types the lists `number[]`, never `unknown`.
  `unsupported_boundary_struct_fields_fail_to_compile` checks that a
  nested-list field in a struct an export reaches fails the build, and
  that the same struct compiles when no export reaches it (a nullable
  field crosses since M2-types).
  `struct_check_rejects_a_different_struct_type` passes one exported
  struct type where another is declared. `new_value_kinds_cannot_cross_an_
  export` checks that exporting a tuple, map, generic function or `mut`
  parameter is a compile error (a union crosses since M2-types; see
  "Unions and `null` across a library export").
- `tests/node_blockers.rs`: checks that `lsc::node_blockers` agrees with a
  real build for every program, and prints the blocker tally tables (Slice
  3 above).
- `tests/node_parity.rs`: `x * x` (wrapping) across a wide range of `int`
  values — zero, small values, the `f64`-mantissa boundary near `2**53`,
  values near `sqrt(i64::MAX)`, and the i64 extremes (which overflow and
  must wrap) — produces byte-identical stdout on native and on node.
