# M5: capabilities

The design is
"LightScript v2: how capabilities reach the code that uses them"
(square brackets without names were chosen, Sep 25 2026) and the `<=` form
of "LightScript v2: the concurrency model".
M5 builds the capabilities and the single-task form of `<=`. M7 adds
tasks, `await:` blocks, services and the scheduler; the meaning of `<=`
does not change then.

## Capability lists

1. A function lists the capabilities it uses in square brackets after its
   name: `fn save[fs.write, log](order: Order)`. No brackets means no
   capabilities.
2. The root capabilities of M5: `fs`, `log`, `clock`, `random`. Later
   milestones add `task`, `proc`, `net`, `listen`, `args`, `env`,
   `stdio`, `signals`, `gpu`, `camera`, `arch`, `irq`, `cpu` (which
   holds `cpu.noYield`, Lane 6 L6.4) and `dom` (a page's DOM, M6), and
   S2-05 `keychain`, approved by the maintainers (item 7 under
   "Operations").
3. Narrowings of M5:
   1. `fs.read` and `fs.write` are inside `fs`.
   2. `log.stdout` and `log.stderr` are inside `log`.
   3. `fs.under("path")` is a value narrowing: the same kind as the `fs`
      it narrows, limited at run time to paths under the prefix.
   4. `fs.read.under("path")` and `fs.write.under("path")` narrow
      `fs.read` and `fs.write` the same way, so a function that holds only
      `fs.read` can pass a read-only capability confined to a prefix.
      The path may name a file not made yet, as `fs.write.under(path)`
      for the file a call then writes (docs/m11-files.md, "Narrowing",
      item 6).
      Added Sep 30 2026 for `apps/diagnostics-api`, now in a separate
      repository.
4. `fn main[fs, log, clock, random]()` receives the root capabilities it
   lists. `main` may list any subset.
5. The OS can hold a program to that list too, on Linux and macOS (`lsc doc
   sandbox`; `lsc build` refuses the flag, which only `run` takes). On macOS,
   `lsc run --os-sandbox prog.lsc` starts the program through
   `/usr/bin/sandbox-exec` with a deny-by-default Seatbelt profile built
   from the list (docs/reference.md, "Sandbox", item 6;
   `LSC_CONFINE_MACOS=refuse` in lsc's environment turns that off,
   and the flag is then refused). On Linux it applies a Landlock ruleset and
   a seccomp filter for `main`'s list before `exec`, and every child the
   program starts inherits them, so a patched binary, a runtime bug or a
   child gets EACCES, EPERM or EXDEV for most of what the list leaves out
   (runtime/sandbox.lsc's module comment lists the rules and what they do
   not cover;
   tests/os_sandbox.rs).
6. Whoever builds or runs a program can grant `main` less than it lists,
   native only: `lsc run --grant fs.read.under=./data --grant log
   prog.lsc` builds `prog.lsc`
   so that `main` gets `fs.read.under("./data")` and `log`, as if a
   caller had passed `main[fs.read.under("./data"), log]()`, and the
   runtime's checks of a narrowing hold the program to it.
   With grants,
   they are all `main` gets: each capability it lists must be granted,
   whole (`--grant fs.read`) or narrowed, of the same kind and
   once, or the build is a compile error, whose help offers `fs?`. An
   optional one, `fs?`, that no grant gives is absent instead
   ("Optional capabilities", item 7), and `--grant none`, which
   takes no other grant, turns grants on with nothing granted. A grant
   takes `fs.under=`, `fs.read.under=`, `fs.write.under=`, `proc.only=` and
   `net.onlyPath=` and `listen.onlyPath=` with a path, and
   `net.only=<host>:<port>`. `check`, `build` and `run` take it, before
   the first source; a built binary keeps its grants. The grants are an
   input of the build, as a source is, and `lsc run`'s cache keys them.
   lsc compiles them itself (the doc's follow-up 6,
   compiler/lsc/launch_grants.lsc): `main` makes a link for each
   narrowed grant in its own frame, and lsc's check, build, lowering and
   run caches key the grants. lsc's native cross targets, as `--target
   arm64-linux`, take them too. tests/launch_grants.rs has the cases.

## Calls

1. A call without brackets passes each capability the callee lists from
   the caller's own list.
2. A call with brackets passes the listed values instead:
   `checkout[fs.under("/tmp/test"), log.stdout](order)`. Each must be a
   capability the caller holds, or a narrowing of one.
3. The callee's list must be covered: for each capability the callee
   asks for, the caller passes (or holds, for a call without brackets) the
   same capability or a wider one. Otherwise:
   ``` `save` needs `fs.write`; `main` does not hold it ```.
4. A capability passed in brackets must not be wider than the one the
   callee asks for: passing `fs` where `fs.read` is asked is allowed (it is
   narrowed to `fs.read`); passing `fs.read` where `fs` is asked is an
   error, ``` `save` needs `fs`, but `fs.read` is narrower ```.
5. Methods: a struct method lists capabilities the same way, after its
   name: `fn persist[fs.write](self)`.

## Operations

1. `print(x)` needs no capability (Oct 11 2026): it is
   for dev code, and prints any value that holds data, in the form under
   "The printed form" below. Prod output goes through `log.out`.
   1. `log.out(x)` writes a number, a bool or a `String` and a newline to
      standard output, as `print` writes it; it needs `log` or
      `log.stdout`:
      ``` `log.out` needs `log`; `helper` does not hold it ```.
   2. `log.outBytes(b)` writes `Bytes` to standard output unchanged, with
      no newline, under the same capability.
   3. `lsc fix --prod` rewrites each `print(x)` to `log.out(x)`. When `x` is
      not a number, a bool or a `String`, it names the call and writes
      nothing. Where the function does not hold `log`, the held-capability
      repair lists it there and in each caller up to `main`, unless a
      function is set aside.
   4. `check`, `ir`, `build` and `run` make a prod build unless `--dev`
      comes before the first source. `lsc run` caches the two builds
      apart. A prod build refuses `print`, wherever the call is, a
      dependency's included, and its error names `log.out` and `--dev`.
      It came a release after `log.out`, once the code that printed had
      moved (the maintainers). A script that
      prints says so in its header, `#!/usr/bin/env -S lsc run --dev`.
2. `log.err(x)` writes a line to standard error; it needs `log` or
   `log.stderr`. `log.errBytes(b)` writes `Bytes` to standard error
   unchanged, with no newline, under the same capability (part of the ports from bash;
   docs/m8-processes-sockets.md, "Ports from bash").
   1. `log.debug(x)` (S1-15) writes any value that `print` takes, in
      `print`'s form, as a line on standard error, under the same
      capability. A prod build takes it, so a program can show a struct,
      a list, `Bytes` or a union while it is checked as it ships, with no
      `--dev` and no String built by hand. A handle, closure, task or
      channel has no printed form: `log.debug` refuses it as `print` does.
      An `IoError | Bytes | null` passed to `log.out` or `log.err` names
      `if v is Bytes: log.outBytes(v)` and `log.debug(v)` in its help.
3. `fs.readText(path) -> String | IoError` and
   `fs.writeText(path, text) -> null | IoError`. `IoError` is an error
   struct with a `message: String` field, from the prelude. Since S1-02,
   a file that is not UTF-8 is an `InvalidDataError`,
   "invalid UTF-8 at byte n" (as Rust's `fs::read_to_string` gives
   `InvalidData`), and `fs.readTextLossy(path) -> String | IoError`
   replaces each bad sequence with U+FFFD instead. A path outside
   an `fs.under(prefix)` narrowing gives an `IoError` whose message starts
   with "permission denied"; the check resolves `..` and symbolic links
   before comparing.
4. `clock.nowMs() -> int`, the wall clock in whole milliseconds; and
   `clock.monoNs() -> int in 0..9223372036854775807`, a monotonic clock in
   nanoseconds from the boot, shared by every native process on the host
   (docs/reference.md, `lsc/time`, item 5), for timing an interval; and
   `clock.monoMs() -> int in 0..9223372036854` (stdlib S2-13), the same
   clock in whole milliseconds, its reading divided by 1,000,000. Native
   asks `lsc_sys_clock_gettime` for clock 6 on macOS and clock 1 on Linux
   (`CLOCK_MONOTONIC`); sub-items 1 to 3 say what each target reads. A
   failed native reading is 0.
   1. On Linux, it does not count time the system sleeps.
   2. On macOS x86_64, libSystem's clock 6 counts time the system sleeps.
   3. On macOS arm64, `runtime/darwin.lsc` reads mach_continuous_time as
      libSystem makes it: the timer register
      that the commpage names, plus the commpage's timebase offset and its
      time slept. So it counts sleep and never goes back, as Apple's clock 6
      does. It turns the ticks into nanoseconds by mach_timebase_info (Mach
      trap 89), as libSystem does; CNTFRQ_EL0 made it about 42 times slow on
      the Mac mini. It makes a system call only for its first reading where
      the commpage lets user space read the timer, as on every Apple Silicon
      Mac. On the Mac mini at main f2a1cad7, one `sleepMs(300)` read 320 to
      328 ms on monoNs and 315 to 325 ms on nowMs, and tests/clock_mono.rs
      passed (Oct 12 2026).
   4. node reads `process.hrtime.bigint()`, which libuv takes from
      `mach_continuous_time` on macOS and `CLOCK_MONOTONIC` on Linux
      (`uv__hrtime` in libuv's `src/unix/darwin.c` and `linux.c`, read at
      libuv 1.48.0 and 1.52.1). So node counts sleep on macOS and not on
      Linux.
5. `random.int(lo, hi) -> int`, from `lo` to `hi`, both included. The
   bounds were integer literals until S1-09; now they are any ints the
   checker proves `lo <= hi` for. S1-09 adds `random.bytes(n)`,
   `random.token(bytes: n)`, `random.hex(bytes: n)` and the constant-time
   `a.equalSecret(b)` (docs/reference.md, "Random numbers and secrets").
6. `env` (S1-17) tells the host facts too: `env.cwd()`, `env.homeDir()`,
   `env.configDir()` and `env.hostname()` give `String | IoError`, and
   `env.tempDir()` a `String`, none of them waiting (docs/reference.md,
   "Host facts"; docs/m9-runtime.md, "Host facts"). `env.platform` and
   `env.machine` are String constants under the `env` name that need no
   capability, since the build fixes them: no new root capability and
   no `os` name, by the rule that host facts live under `env`. Each
   misuse names what to write: `env.home` or `env.homedir()` names
   `env.homeDir()`, `env.cwd` without `()` says to write `env.cwd()`,
   `env.platform()` says it is a constant, and `env.platform == "macos"`
   names `"darwin"`.
7. `keychain` (S2-05, proposed)
   is a root capability of its own, by C5 only with approval, which
   this branch asks for. `keychain.get(service, account)` gives
   `Bytes | null | IoError`, `keychain.set(service, account, secret)`
   `null | IoError` and `keychain.remove(service, account)` `bool | IoError`
   (docs/reference.md, "Keychain"). Each waits, as `fs` calls do, and so
   does a call of a function that holds `keychain`. Only native macOS
   builds them, through the `keychain` runtime unit and Security.framework;
   a native Linux build, `--target node` and `--target aarch64-none`
   refuse a program that names `keychain`. It is no part of `env`, which
   reads facts and never writes, nor of `fs`, since a keychain item is no
   file: holding `fs` must not reach the user's passwords, nor `env` the
   right to change them. It has no narrowings yet: `keychain.only(service)`
   is proposed, and `f[keychain.only("myapp")](x)` is an error until then.

## The printed form

`print(x)` writes the printed form of `x` and a newline. The same program
prints the same text on native and on node.

1. A `String` that is the whole value prints as it is, and so does the
   String a union holds when the union is the whole value. Inside a larger
   value it is quoted, with `\"`, `\\`, `\n`, `\t` and `\r` escaped:
   `["a", "b\"c"]`. Every other C0 control character (00 to 1f), DEL
   (7f), C1 control (U+0080 to U+009F) and bidi override or isolate
   (U+202A to U+202E and U+2066 to U+2069) is written as source spells it,
   the set docs/p4-audit.md escapes. So such a character
   read from a file is shown rather than sent to the terminal or used to
   reorder the line, and a NUL does not look like nothing:
   `["\u{0}\u{1b}[31m\u{9b}\u{202e}"]`. A top-level String is written as
   it is, every character of it; a terminal form is another task's.
   A `${` is written `\${`, as a plain String spells it: `["a\${b}"]`.
2. A number prints as `print` always printed it: `42`, `-1.5`. A bool is
   `true` or `false`; `null` is `null`; the unit value is `()`; `End` is
   `End`.
3. `Bytes` print as `Bytes(` then two lowercase hex digits per byte then
   `)`: `Bytes(6869)`.
4. A list is `[a, b]`, a map `{k: v}` in insertion order, and a tuple
   `(a, b)`.
5. A struct is its name, without the module path, then its fields in
   declaration order: `Point(x: 1, y: -2)`, `Empty()`.
6. A union value prints as the member it holds: `[Point(x: 3, y: 4),
   Empty()]`, `[null, 7]`. On node, a union with both an integer and a
   float member does not print yet, as `==` on it does not: the build
   fails with ``printing a `float64 | int` value: not yet on the node
   target``, and never prints wrong text. Node tells the two apart only
   by their JS type, which they may share.
7. A value with no printed form is a compile error, and so is a value that
   holds one: a handle (a stream, a process, a key), a closure, a task, a
   channel, a generator, a service or an interface value. An `Ed25519Key`
   is a secret, so it has no text form at all:
   ``` cannot print a value of type `Pipe`: it holds a `Channel<int>`, which has no printed form ```.
8. An `[irq]` function cannot call `print`: it allocates.
9. Not yet: a terminal form. The goal is for `print` to be "powerful and convenient
   and pretty" (Oct 11 2026); a form for a terminal comes with
   lsc-runtime's runtime-io.

## Waiting with `<=`

1. A call that waits for I/O is written `name <= call(...)`,
   `now name <= call(...)`, or `<= call(...)` as a statement. In M5 the
   waiting calls are `fs.readText` and `fs.writeText`, and any function
   that calls one (its list includes `fs`, `fs.read` or `fs.write`; since
   S2-05, also `keychain`).
2. A waiting call written with `=` or as a plain expression is an error:
   ``` `fs.readText` waits for I/O; write `x <= fs.readText(...)` ```.
3. `<=` on a call that does not wait is an error: ``nothing to wait for:
   `double` does not do I/O``.
4. `log`, `clock` and `random` calls do not wait.
5. In M5 a wait blocks the only task. M7 makes it yield to the scheduler.

## Unused capabilities

The question was why example functions held `[net]` and never used it (the
await review of Sep 27, answer 5). A list should say what a function
does, so `lsc check` warns of a capability that is listed and not used.

1. A function uses a capability of its list when an operation in its body
   needs it, as `log.out` needs `log`, or when it calls a function that
   holds it, with or without a list, as `task` does. A closure and a
   generator use their function's list the same way.
2. A capability that a function holds and never uses is a warning at the
   function, with the list to write instead:
   ``` `fetch` holds `fs` and never uses it: write `fn fetch[net](...)` ```.
   `main` is no exception: its list is the program's grant.
3. A capability that a call's list passes and the callee does not need
   is a warning at it:
   ``` `save` does not need `log`: remove it from the call's capability list ```.
   Passing it uses nothing, so a function that holds a capability only to
   pass it in such a list is warned of too.
4. Each item of a list is checked on its own: `[fs.read, fs.write]` warns
   of `fs.write` where only `fs.readText` is called. `[fs]` where only
   reads are made is not a warning.
5. Only the root package's functions are checked, not a dependency's or
   lsc's own hidden modules. An `[irq]` function keeps `irq`, which marks
   its kind, `main` keeps `signals`, which installs the signal handlers
   at start (docs/m13-signals.md), and a `gpu` function holds none. A method (a function with
   `self`) is not checked: its list is part of its type, which `fits`
   and an interface compare, so `Broad() fits MyWriter` turns true once
   `Broad.save` drops an `fs` that `MyWriter.save` does not allow
   (tests/programs/m22-capabilities.lsc). Nor is an `@op` function: its
   list sets the effects the catalog publishes for it (docs/c0-catalog.md).
6. `lsc fix` removes each of them, and then each that only passed one on,
   until none is left. It removes a list that is left empty, as
   `lsc fmt` removes `[]`. A function that holds `fs` or `signals` is
   called with `<=`, and one that holds `proc`, `net`, `listen`, `gpu` or
   `camera` may be. Where a removal leaves a wait on a call that no longer
   does I/O, the wait goes too: `x <= f()`
   becomes `x = f()`, and `await f()` becomes `f()`. A list with a
   comment in it, a call's item whose argument is computed, as
   `fs.under(pick())`, and a removal after which the program does not
   check, are left as they are, with a warning that says so.
7. `print` needs no capability, but it uses the `log` its function
   holds. A prod build refuses `print`, and `lsc fix --prod` makes it
   `log.out`, which needs that `log`.
8. A package must declare each capability it grants to a dependency, and
   a function must hold each capability the package declares, unless the
   package grants it to a dependency whose package.lsc declares it: then
   the grant is its use, and no function need hold it. So a
   function's hold of such a capability that it never uses is unused like
   any other: `lsc check` warns at it and `lsc fix` removes it, while
   package.lsc keeps declaring it for the grant. Where no
   function of the package uses a capability that a grant to a
   dependency that does not declare it needs, the functions that hold it
   keep it, with no warning. Where `lsc fix` removes the last function's
   hold on a capability the package grants nothing of, it takes that
   capability out of package.lsc too.

## Optional capabilities

1. `fn note[fs.write?, log](path: str)` lists `fs.write` as optional:
   `note` runs whether or not its caller holds it.
2. The function holds it only where it checked it: in the branch of `if
   fs.write != null:`, after `if fs.write is null: return null`, and in
   `fs?.writeText(path, text)`, which gives `null` where it is absent.
   The check names the item as the list writes it: `fs != null` for
   `fs?`, `fs.read != null` for `fs.read?`. A use outside a check is
   ``` `fs` is optional in `main`: check `if fs != null:` first, or write `fs?.writeText(...)` ```;
   `if fs:` and a check of a required capability are errors too.
3. A list names a capability once: `[fs?, fs.read]` and `[fs?, fs.write?]`
   are errors; `[fs.read?, fs.write?]` and `[fs.read, fs.write?]` are
   fine, each kind checked on its own.
4. Calls: a call without brackets passes the caller's own where it holds
   or checked it, its unchecked optional one as it is, or none where it
   lists none. A call with brackets must still cover each required
   capability; an optional one it leaves out is passed as none, so a test
   that holds `fs` reaches the absent path with `cache[log](...)`.
   `f[fs?](...)` forwards the caller's unchecked one; `f[fs.under(d)](...)`
   passes a narrowing; `f[fs.under(d)?]` is an error.
5. `fits`: an interface method's `[fs?]` is fitted by `[fs?]` or by no
   `fs`; `[fs]` does not fit.
6. At run time a function with an optional item takes one more hidden
   value after its capability values, a mask: bit i + 1 is its i-th
   optional item, and bit 0 is always set, so the mask never looks like a
   narrowing's link. `main`'s mask is -1, each present, but under grants
   (item 7). A program with
   any `?` passes capability values, as one that narrows does, and
   closures, tasks and generators carry the mask with them. An absent
   `fs`, `proc`, `net`, `listen`, `gpu` or `camera` holds a deny link
   (empty text, port -2), which each chain walk refuses, and an absent
   `mem` holds a `mem.split(0)`: never null, which would be the whole
   capability. A call through an interface's table passes the
   interface method's mask, and each implementation's entry gives its
   own method the bits it lists.
   On node, js and dom the mask is one more hidden argument too, bit i
   its i-th optional item (31 at most), and `main`'s is -1, since those
   builds take no grants. The mask decides every check there as well. An
   absent `fs`, `proc`, `net`, `listen` or `storage` holds null, which
   each operation refuses (node stops the program with an internal
   error; on a page, absent `net` and `storage` values grant no access:
   request and storage operations return a sandbox `IoError`, `net.take`
   and `net.close` return false, and `net.chunk` returns an invalid
   `IoError`), and an absent `mem` uses `$memDeny()`, never null, which
   is all of `mem` there: a zero-byte split in node program builds and a
   sentinel in library and page builds, where memory operations throw.
   A service method there takes its mask after its arguments, so
   `[log?]` works; one that lists a runtime-valued item,
   optional or not (`fs?`, `net`), is not yet built there, since a
   service method takes no capability values.
7. Launch grants: with no `--grant`, `main`
   gets each optional item present, mask -1. With grants, one no grant
   gives is absent: `main`'s mask is a build-time constant with its bit
   clear, its slot holds the deny link, and the program carries
   capability values as a narrowed grant's does, so each function,
   closure and task `main` reaches sees it absent. One a grant gives is
   present, whole or narrowed, under item 6 of the list above; a grant
   narrower in kind (`fs.read` for `fs?`) or wider is the same error as
   for a required one. `--grant none` grants nothing, alone; for
   a `main` with a required capability it is the missing-grant error.
   `lsc run --os-sandbox` gives an absent one no OS rule, on the
   run that builds the program (the build's `--main-grants` file) and on
   a cache hit (the sources' list under the run's grants), so a child of
   a `main[proc, log, fs.read?]` granted `proc` and `log` reads no file
   (tests/os_sandbox.rs). The absent set follows from the grants and
   `main`'s list, which every cache key that holds a build has already.
8. The unused-capability warning and `lsc fix` treat `fs?` as `fs`.
9. Tests: tests/programs/optional-capabilities*.lsc (native and node,
   but the three -grants programs, native only, since node takes no
   grants),
   tests/errors/optional-capability-*.lsc, tests/fmt/optional-capabilities,
   compiler/lsc/js_optional.test.lsc, tests/node_capabilities.rs,
   whose forced checks run seven `fs`, `proc`, `net` and `listen`
   operations and four of `mem`'s on an absent value, and a page in
   Chrome (tests/dom_target.rs) and a `--target js` library
   (tests/js_target.rs) that pass one. A package granted none of its
   declared `fs?` reads it absent on node, with nothing written
   (tests/node_packages.rs), and so does a page build's library's
   dependency granted none of its `log?`, which the page's own package
   set withholds (tests/js_page_build.rs).
10. Packages: package.lsc may declare `fs?`, and a
    function listing `fs` or `fs?` needs `fs` or `fs?` declared. A
    dependency's grant may give `fs` (the importer declares `fs`), `fs?`
    (it declares `fs` or `fs?`) or neither; part of it, `fs.read` for a
    declared `fs?`, is an error. Where any importer's grant gives
    neither, or an importer that never holds `fs` gives it, to a fixed
    point down the graph, the package never holds `fs`
    (`Program.withheld`, also in page builds): the
    checker records each of its checks and `?.` operations on `fs` as
    constant absent and each forward as absent, so no caller's mask,
    through a call, an interface's table or a bound, reaches it. A call
    from outside the package of its function that requires `fs` is the
    "does not hold" error naming the grant, and such a method fits no
    interface. A grant that gives `fs` to a package another importer
    withholds it from is a warning at that grant. `lsc check --lib` of a
    library that declares `fs?` also checks it with `fs` withheld, down
    its dependencies. The
    lock's capability words take a trailing `?`; a registry log entry
    records the plain word, `fs`, which every lsc reads; the surface check counts
    `fs` to `fs?` as a minor narrowing and `fs?` to `fs` as breaking; `lsc
    pkg add` and `update` read the `?` from the release's own
    package.lsc; `add` grants `fs?` where the root declares only `fs?`,
    and leaves out an optional capability the root does not declare.
    `require_review` and `lsc pkg audit` read `fs?` as `fs`. Tests:
    tests/packages.rs (optional capabilities), tests/m21_fix_modules.rs,
    tests/add_update.rs (publish, add, update), tests/audit.rs
    (`require_review` and the log's words),
    compiler/lsc/optional_caps.test.lsc, pkg_registry.test.lsc and
    pkg_surface.test.lsc.

## Removed

1. The `print` builtin available everywhere: it needed `log` from M5 until
   a later change, which made it a dev builtin with no capability.

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines.
   tests/programs/print-values.lsc prints each kind of value, on native and
   on node; tests/dev_prod.rs covers `--dev`, `log.out` and `lsc fix --prod`.
2. Every program in tests/errors/ fails with its `// error:` text.
3. `lsc fmt` prints capability lists and `<=`, and keeps its guarantees.
