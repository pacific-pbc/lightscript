# L10: the built-in test tool, `.test.lsc` files with `describe` and `it`

This page says what is built. The brief of Nov 5 asked for an
amazing built-in test tool, so `.test.lsc` files can have test blocks like
`describe 'some feature' { it '...' { expect … } }`.

## A test file

```lsc-fragment
// lib/path/path.test.lsc
import lsc/testing.{expect, expectEqual}

describe "path.clean":
  it "removes dot segments":
    expectEqual(path.clean("a/./b"), "a/b")!

  it "keeps a lone dot":
    expectEqual(path.clean("."), ".")!

describe "Counter" {
  mut c = Counter(count: 0)
  it "counts up" {
    now c.bump()
    expectEqual(c.count, 1)!
  }
}
```

1. A test file is named `x.test.lsc` and sits beside the code it tests.
   It builds with the other `.lsc` files of its folder, so it sees their
   private items, as a Go `_test.go` file does.
2. At the top level of a test file, and directly in a `describe` block, a
   line that starts with `describe` or `it` and a string literal opens a
   test block. Anywhere else `describe` and `it` are ordinary names. A
   block takes `:` and an indented body, or `{ ... }`.
3. A test's name is its blocks' texts joined with spaces:
   `path.clean removes dot segments`. Two tests of one folder with the
   same name are an error.
4. The lines of a `describe` block above its first `it` or `describe` are
   its setup. Each `it` runs alone, with every setup line above it run
   afresh, outermost first (Catch2's sections), so no test sees another's
   changes. A line below a block's first test is an error, and there is
   no teardown: each test build ends when its tests do.
5. `!` in a test passes up any error, and the test fails with it. A test
   declares no return type: lsc infers its errors from its `!`s, as Zig
   does for a test block. The checks are lsc/testing's `expect` and
   `expectEqual` (`lsc doc testing`).
6. A block names the capabilities its tests use after its text:
   `describe "Store" [fs.read]:`, `it "waits" [clock]:`. A test holds its
   own and its blocks' lists, and nothing else.
7. A test file has no `fn main`, and a `describe` or `it` block in a file
   that is not a test file is an error that says to rename it.

## Builds

1. `lsc test` builds a folder's `.lsc` files and its test files into one
   dev build, as `lsc build --tests` and `lsc check --tests` do. Every
   other build of a folder (`lsc run`, `build` and `check` without
   `--tests`, imports,
   the files the Rust lsc carries, and lsc's module folders) leaves `*.test.lsc`
   out.
   A test file named on the command line, as `lsc run x.test.lsc`, is
   still read: app B's `tools/*.test.lsc` are programs with a `fn main`
   and no test block, run that way. `lsc fmt`, `lsc fix` and `lsc
   migrate` read test files too.
2. In a test build the Rust lsc writes the program's `main`, and the folder's own
   `main` is set aside. Each `it` becomes a function. `main` runs every
   test in order, or only those that `--name <name>` (given once or more)
   picks, and exits 0, 1 when one failed, or 2 when it was given anything
   else. It holds `args` and `log`, which it uses itself, and each
   capability a test names, as the test names it: a test of `fs.read`
   gives it `fs.read`, not `fs`, so a package that declares `fs.read`
   and not `fs` can test with it. Where another test names `fs`, `main`
   holds `fs`, which covers `fs.read`. A test build takes no
   `--grant`: the Rust lsc writes its `main`. Its run logic is
   LightScript text that the Rust lsc parses with hidden names
   (src/parser/test_blocks.rs, `TEST_HELPERS`), so lsc can write
   the same text. `lsc build --tests <dir> -o <file>` writes that dev
   program without running it (on node, a program, as `--main` writes), so a build system can build a folder's tests as one
   action and run them (Bazel's `lsc_test`), and `lsc check --tests <dir>`
   checks it. For sharded CI runs on Linux that want `lsc test`'s runner
   (`--shard`, `--shard-times`, `--filter`, `--timeout`, `--memory`,
   `// lsc test: parallel`) without recompiling per shard or shipping
   `.lsc` sources into each shard sandbox, `lsc test --build-only -o <file>`
   builds that binary with embedded `.lsc_test` discovery metadata (for
   either a test folder or a single test program) and
   `lsc test --prebuilt <bin>` runs it directly (docs/reference.md,
   "Testing", item 9).
3. A passing test prints nothing. A failed one prints one block on
   standard error: its place and name, the place and message of its error
   (at the test's own `it` line when the error names no place), and the
   command that reruns it alone, by its exact name, so the command still
   works after an edit moves the lines. After a failure the last line
   counts the tests:

   ```text
   FAIL lib/path/path.test.lsc:5 path.clean removes dot segments
     lib/path/path.test.lsc:6: expected "a/b", actual "a/./b"
     rerun: lsc test lib/path --name 'path.clean removes dot segments'
   1 passed, 1 failed
   ```

## `lsc test`

```sh
lsc test lib/path                         # every test of the folder
lsc test --list lib/path                  # each test's place and name
lsc test lib/path --name 'path.clean removes dot segments'
lsc test lib/path/path.test.lsc           # one file's tests
lsc test lib/path/path.test.lsc:5         # the innermost block at line 5
lsc test --filter clean                   # paths or test names with "clean"
```

1. A folder holding a test file with `it` blocks is a test build, found
   as `lsc test` finds test programs; a folder whose `.test.lsc` files are
   all programs with a `fn main` and no test block is not.
2. `lsc test` reads each test file on its own for its tests' names and
   places: `--list` prints `file:line name` for each, `--name` and
   `--filter` pick by name, and `x.test.lsc:12` picks the tests of the
   innermost `it` or `describe` block that holds line 12, as RSpec does.
3. Each test build runs as one process with the deadline, process group
   and output capture of any test, and gets the picked names as `--name`
   arguments. The last line counts tests, not builds:
   `3 passed, 2 failed (4.4 s)`.
4. `--target node` builds and runs the same program with node, with the
   same blocks.

## Bazel

bazel/ is a Bazel module, `rules_lightscript`. Its bazel/lightscript.bzl
gives `lsc_test` and `lsc_binary`, and examples/bazel/ is a workspace that
uses them.

```starlark
# MODULE.bazel
bazel_dep(name = "rules_lightscript")
local_path_override(module_name = "rules_lightscript", path = "../lightscript/bazel")

# counter/BUILD.bazel
load("@rules_lightscript//:lightscript.bzl", "lsc_test")

lsc_test(
    name = "counter_test",
    srcs = glob(["**/*.lsc"]),
)
```

```sh
bazel test //counter:counter_test         # every test of the folder
bazel test //counter:counter_test --test_arg=--name '--test_arg=Counter counts up'
```

1. An `lsc_test` with no `main` builds the tests of its BUILD file's
   folder, or of `dir` below it, from `srcs`, the folder's `.lsc` and
   `.test.lsc` files and those of the folders it imports:
   `lsc build --tests <folder> -o <name>`, one cached action.
   `bazel test` runs every `it` in one process. The test passes when they
   all do, and the log of a failure
   (`bazel-testlogs/counter/counter_test/test.log`) holds its FAIL block.
   Bazel builds and runs it again only when an input changes.
2. `--test_arg=--name` and `--test_arg=<name>` run one test, as
   `args = ["--name", "'Counter counts up'"]` on the target does: Bazel
   splits `args` as a shell does, so a name with spaces takes quotes
   there. `--test_filter` does not pick tests yet.
3. With `main`, an `lsc_test` is a test program that passes when it exits
   0, built as `lsc_binary(name, main, srcs, module_args, memory, data)`
   builds a program: `lsc build [--memory M] [--dep name=dir]... <main>
   -o <name>`.
4. The compiler is the `LSC` environment variable, an absolute path, or
   else `lsc` on PATH. To pin it, the root module's MODULE.bazel adds the
   two lines below, and `lsc --version` must print the pin's
   `version_output`. The pin's folder needs a BUILD file, as any label's
   does:

   ```starlark
   lsc = use_extension("@rules_lightscript//:lightscript.bzl", "lsc")
   lsc.toolchain(pin = "//:lightscript.pin")
   ```
5. lsc refuses a source file in a package's folders that is a symbolic
   link, and Bazel's sandbox makes each input one (docs/upgrading/2026-11.md,
   "Symbolic links"), so lsc's actions run without the sandbox and read
   the files themselves through Bazel's execroot. lsc then reads a file
   of the folder, or of an imported folder, that `srcs` leaves out, and
   an edit to it does not rebuild: declare them all, as
   `glob(["**/*.lsc"])` does. The tests themselves run in the sandbox. A
   test folder sits below the workspace root, whose files the execroot
   holds as links. A CI that allows only `--spawn_strategy=sandboxed`
   adds `--strategy=LightScriptCompile=local`.
6. PATH, where lsc finds clang, is part of each lsc action's cache key.
   Bazel 9's strict action environment keeps it the same on every
   machine; `--action_env=PATH` gives that up.

## What is next

The runner work after this lands in LightScript, in lsc's `lsc test`,
once the port of today's runner is on main: the cut-over plan adds
no new tools to the Rust lsc, which freezes when the self-hosted lsc ships as `lsc`. In the order of the design's build
plan:

1. One process per test, from the build's `--name`; a seeded order with
   `--seed`; `--json`; `--failed` and `--fail-fast`.
2. The result cache keyed by each test's inputs, and `lsc test --watch`.
3. The migration: `test_*.lsc` programs and `tests/` folders become an
   error, `lsc fix --tests` moves them into `it` blocks, and lsc's own lib
   tests move to `.test.lsc`.
4. lsc runs test builds. It already parses `describe` and `it` with
   the Rust lsc's errors and writes the same `main` from a port of the same text
   (compiler/lsc/test_blocks.lsc, from the Rust lsc's `TEST_HELPERS` at
   46bff09fc4, changed since), infers each test's errors, applies the rules
   on test files, and builds a folder with its test files under
   `--tests` (`lsc build --tests`, `lsc check --tests`, `lsc --tests`,
   `lsc --target node --tests`), as the Rust lsc's `--tests` does: a dev build,
   on node a program, and an error with `--lib`. Since Nov 6 it checks
   and builds the written `main` and its helpers too (`debugText` and
   `Equal` came with that change), so `lsc test` runs a folder's
   tests, native and node, and prints what `lsc test` prints
   (tests/compiler_lsc_test.rs, `test_files_build_and_run_as_lsc_runs_them`).
5. In Bazel: `--test_filter` picks tests by name, `lsc_test` takes
   `target = "node"` and sharding via `lsc test --build-only -o` /
   `lsc test --prebuilt` (once `rules_lightscript` adds `shard_count` /
   shard-runner support), and each test runs in a process of its own, as
   `lsc test` will. lsc's actions go back into the sandbox, with an lsc
   flag that accepts its input links (docs/upgrading/2026-11.md's
   `--sandbox-links` shape) or inputs that a LightScript copier stages.
