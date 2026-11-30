# Agent instructions

This file states LightScript's principles and goals, for the people and
agents who work on it. Files in this repository cite it by section and
number, such as "principle 4" or "example 10".

Principles come first, then the design goals they serve, then the
engineering goals for how we ship, then examples and tensions. The
examples are there to extrapolate from with judgement; they are not a
complete list. If a principle answers a question, it is already decided.

The language is on one page in [docs/lightscript.md](docs/lightscript.md).
Breaking changes and their migrations are in
[docs/upgrading/](docs/upgrading/). The reserved words and core rules are
also the [`lightscript` skill](.claude/skills/lightscript/SKILL.md).

## Principles

1. **Agents write the code, so explicit code and mechanical refactors are
   cheap.** Choose the explicit, safe form even when it is longer: rote
   code costs little now, and explicit code is safer and faster to work
   with. A rename that `lsc fix` can do is never a reason to keep a worse
   design, because refactoring is quick.
2. **A reader can see what each line does.** Everything explicit,
   nothing implicit, in the spirit of Python's "explicit is better than
   implicit"; tensions 2 and 5 say where convenience wins. IO, waits,
   errors and changes show at the call site; a log line shows its IO,
   and a line lost on standard output or standard error shows in the
   run's exit status (principle 3). The discouraged thing, such as
   mutation, takes more typing than the encouraged one.
3. **Nothing crashes and nothing changes silently.** Only SIGKILL or its
   equivalent can crash a program. In a test program's own files
   (`test_*.lsc`, `test-*.lsc`, `*.test.lsc`), an int `+`, `-` or `*`
   with no unit or money type that the checker can't prove stops the
   program that way on overflow, naming the site; `lsc build` and
   `lsc run` without `--dev` still refuse it. IO returns a union with an
   error type, except a log line (`log(x)`, which is `log.info(x)`, and
   `log.warn`, `log.error` and `log.debug`): it goes to the program's
   logging system, never fails or waits at the call, and a line lost on
   standard output or standard error fails the run. A program that
   compiles unchanged and then behaves differently is a bug.
4. **Move fast, break loudly, keep no legacy.** Ship breaking changes
   freely. Each one is a compile error that says what to write instead,
   with an `lsc fix` migration where possible and an upgrade-guide entry,
   one file in docs/upgrading/next/ (docs/upgrading/README.md, "Adding an
   entry"). There is no warning phase and no shims. Migrate off a system
   we are leaving and delete its code; git keeps it. Avoid legacy
   behaviour and expect developers to respond to a break quickly.
   tests/upgrade_guide_loud.rs fails when the upgrade guide lists a
   change that compiles unchanged without the error that makes it loud,
   or a recorded reason why none can.
5. **Own the whole stack.** Reimplement in LightScript rather than bind
   to C: any C we would want to interact with, we reimplement.
6. **Batteries included, one way to do each thing.** A robust standard
   library that makes LightScript more convenient than bash for nearly
   anything. One formatter and one string type.
7. **Small core.** Put features in names (the stdlib, capabilities and
   methods) rather than in keywords or sigils. Keep the reserved words as
   few as possible.
8. **Fast by default,** for the programs and for the edit-build loop.
9. **Learn from prior art, and argue with the design.** Pick familiar
   forms after looking at what other languages learned. Don't accept an
   idea blindly, whoever proposed it.
10. **Least authority.** A program can do only what its capabilities
    grant. A function names each capability it uses, and a caller can
    pass less. Add no way around this, so no FFI, no `unsafe` and no
    ambient authority, and close the gaps that remain (design goal 1).

## Design goals

1. **Security, the most important goal.** LightScript should be by far
   the world's safest programming language and environment, giving far
   greater peace of mind as cyber threats grow.
2. **Works everywhere, for everything,** so that everything you'd want
   to run could ultimately be built with LightScript. That means a
   JavaScript engine or output (not Node specifically); perhaps a
   WebAssembly interpreter; great bindings for other languages; running
   inside iOS and Android apps; and great support for ML and AI work,
   with great GPU programming. The direction is towards an operating
   system written in LightScript, with apps written entirely in
   LightScript wherever possible.
3. **Readable by technical humans.** For engineers, data scientists and
   the like, business logic should be at least as readable as Python,
   TypeScript or Go. Performance-sensitive code may be less readable.
4. **Token-efficient,** as token-efficient as possible without
   sacrificing readability. `tools/token-eval/` counts the tokens a
   model spends to reach a working program (docs/token-eval.md).
5. **Builds faster than Go.** A build should take less time than Go's
   for comparable work: a no-op build, a build after a one-function edit
   and a cold build. Measurements are in docs/compile-speed.md.
6. **Programs as fast as Rust.** Programs should run as fast as their
   Rust equivalents, measured over a set of benchmark programs, with none
   far behind. Measurements are in docs/runtime-speed.md.
7. **Never crashes apart from SIGKILL.** A test program's overflow stop
   is that SIGKILL (principle 3). A check confirms that no program the
   compiler generates contains a trap instruction, an exit or a kill
   other than SIGKILL outside `asm`. Programs have memory budgets. Where
   the OS or `--memory` refuses an allocation that cannot fail, the
   heap's emergency reserve carries the program to its next try form,
   which reports the shortage; a refusal the reserve cannot hold still
   stops it (SIGKILL).

## How we ship (engineering goals)

These serve the design goals.

1. **Many releases per day.** Every change lands straight on main, and
   each main commit that tests green becomes a release. There are no
   release trains.
2. **Consumers on the newest release.** Programs that use LightScript
   keep up with the latest release rather than pinning old ones.
3. **The same behaviour on native and node.** A program behaves the same
   on every backend. Known gaps, such as `proc.output(group:)`, which is
   native only, are bugs to close.
4. **Fast CI without a queue.** CI blocks merges by default, so its
   speed sets how fast we land. CI should never queue and should run
   fast; an overlong merge pause is treated as an incident.
5. **One compiler.** lsc2, the self-hosted compiler written in
   LightScript, replaced the earlier Rust implementation and ships as
   `lsc`. There is one compiler, and the old one's code is deleted.
6. **Reproducible builds.** The same source gives the same binary.
   lsc's own release binaries are reproducible; user binaries on macOS
   still change with the `-o` name.

## Examples

Each example names the principles behind it in brackets. Examples marked
*decided* have been decided but are not built yet.

1. *Decided:* a built-in wins over a program's own name. `lsc fix`
   renames a top-level type, function or constant that takes a
   built-in's name, with every use; locals and parameters may still
   shadow. A method call that used to reach your function becomes a
   compile error, never a silent switch, and `lsc fix` rewrites it.
   [1, 3, 6]
2. Few reserved words. `await:` became `tasks.all:` or `tasks.settle:`,
   a block call with no keyword. Scoped library forms are trailing
   blocks, as in `cpu.noYield:`, and any function whose last parameter
   is a block takes one, as in `each(xs): x =>`, so there is no `with`
   keyword. *Decided:* `fs.withTempDir("b-"): dir =>`. [7, 1]
3. Bit operations are methods, such as `bitXor` and `shiftLeft(n, wrap)`,
   not operators. [7, 2]
4. Waiting shows: `x <= h` waits and binds, and a call that does IO
   takes `<=` or `await`; a log line does not: `log("foo")`. [2, 3]
5. A function lists its capabilities, as in `fn save[fs.write]`, and a
   caller can pass less, as in `fs.under(dir)`. [10, 2]
6. `now` marks every change: `now x = ...`. [2]
7. Errors are union values, and `!` passes one up. [3, 2]
8. Overflow is proven safe or named: `a.add(b, saturate)`, `wrap` or
   `checked`. In a test program's own files, an int `+`, `-` or `*` with
   no unit or money type that the checker can't prove is checked at run
   time instead; `lsc build` and `lsc run` without `--dev` still refuse
   it. [3]
9. `print` works only in dev builds. `lsc run`, `check` and `build` make
   a prod build. [2, 3]
10. Text that isn't valid UTF-8 is an error, not replaced characters.
    [3]
11. Each break ships with a migration: `proc.pid()` became
    `proc.selfPid()` with an `lsc fix` rule and an upgrade-guide entry.
    [4]
12. Imports bind per file, switched in one go; `lsc fix` adds the
    missing imports. [4, 2]
13. A built-in wait's deadline always takes its `timeout_ms:` label.
    [4, 2]
14. `null` with `?:`, from Kotlin, rather than an Option type, which
    reads more simply than Option, Some and None. [9, 6]
15. `...` is spread, as in TypeScript, and `pass` is the empty
    statement. An earlier ruling the other way was reversed on second
    thought. [9, 4]
16. No FFI: SHA-256, regex and JSON are written in LightScript, and TLS
    is being written from scratch. [5, 10]
17. There is one formatter, a deterministic Wadler-style one, `lsc fmt`:
    use it everywhere. Every committed `.lsc` file here is formatted,
    apart from the exceptions tests/fmt_repo.rs lists, and that test
    fails a change that adds one that isn't. [6]
18. JSONPath, regex, CSV, flags and HTTP are in the stdlib, so a
    LightScript script beats a bash one. [6]
19. *Decided:* comptime runs with a CPU budget. [8]
20. When a strict rule causes friction, fix it with docs or `lsc fix`
    rather than loosening the rule. [1, 3]
21. A package lists the capabilities it uses in `package.lsc`, and the
    importer grants each one, so a dependency with no grant can do no
    IO. [10, 2]

## Tensions

Some principles pull against each other. Use judgement:

1. Built-ins win, so each new bare built-in name can break a program.
   Keep the set of bare names small and put the rest under modules.
2. Be explicit where it affects safety or what a line does. Be
   convenient, for example with optional commas or field defaults, where
   it doesn't.
3. Move fast and break things, but balance being meticulous in the
   foundations with being scrappy and building functionality just in
   time.
4. Fixing a silent behaviour can itself change what compiled code does,
   as bad UTF-8 becoming an error did. Make such a change loud where you
   can (a compile error plus `lsc fix`). Any that can't be is an
   upgrade-guide entry with `kind: behaviour`, which the release lists
   under "Behaviour changes that compile unchanged".
5. Save tokens where nothing is lost: familiar short forms, inference
   and a wide stdlib. Never save them by hiding IO, waits, errors,
   changes or capabilities. Readability and safety win over tokens.
6. Works everywhere, yet no FFI: reach a platform by owning it, as with
   raw system calls, our own GPU driver (planned) and a WebAssembly
   sandbox for foreign code. How to reach iOS and Android is not decided
   yet.

## How we work

- Aim high and build boldly. Prefer the design that is right over the
  one that is easy to keep.
- Ship and monitor. Land work when it is ready and watch what happens,
  rather than holding it back behind extra gates.
- Every change gets one independent review before it lands.
- Every fix comes with a test that fails without it.
- Keep main green. When main breaks, fixing it comes first.
- Break loudly. A breaking change is a compile error with a clear
  upgrade note and, where possible, an `lsc fix` migration, never a
  legacy path kept alive.
