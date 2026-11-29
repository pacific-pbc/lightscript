---
kind: break
fix: lsc fix
pr: 964
---

# A top-level item of yours may not take a built-in name

A change to names (docs/reference.md, "Names: built-in names and your
own"; `lsc doc names`). RC3 let your item hide the built-in in its module
(item 3, `lsc/builtin-shadowing`), and main's Nov 4 draft of this
release kept that rule. It is gone: a built-in name means the built-in
in every module.

1. What you see. A struct, error struct, interface, type alias,
   function (a constant is one) or service of a built-in's name, in
   any module of the program, is an error that names the built-in:

   ```
   main.lsc:1:1: error: `Watch` is a built-in name, so your `service Watch` cannot take it: rename yours
     help: the built-in `Watch` is a type of the language, not a struct, and has no fields
     help: `lsc fix` renames yours to `MyWatch`, with a number after it where that name is taken, and every use of it; a local or a parameter may still take a built-in name (`lsc doc names`)
   the language reference on this error: `lsc doc names`; all topics: `lsc doc`
   ```

   The built-in names are the language's types, errors, interfaces
   and aliases, its free functions (`print`, `debugText`,
   `callerLocation`, `within`), its namespaces (`math`, `ed25519`,
   and the library namespaces `hash`, `hmac`, `hkdf`, `uuid` and
   `crypto`), the Stream's `Reader` and `Writer`, `random.seeded`'s
   `Rng`, `mem.request`'s `Budget` and `OutOfMemory`, `w.next()`'s
   `WatchEvent`, `p.stopOnExit()`'s `Cleanup`, `Secret(x)`'s `Secret`,
   M28's `Money`, S2-18's `Ticker` and `Semaphore`, and L7.4's `Port`.
   `lsc doc names` lists all of them. New since RC3, which let a
   program's own item take them: the five library namespaces (S2-16 and
   L8's `crypto`), `Reader`, `Writer`, `Rng`, `Budget` and `OutOfMemory`
   (N50), `WatchEvent` (S2-02), `Cleanup` (L3.5), `Secret`,
   `Money`, `Ticker` and `Semaphore`, and `Port`.
2. What to do. Run `lsc fix` (as in "Do this to upgrade", step 2).
   It renames each such item and every use of it, in every module:
   `Watch` becomes `MyWatch`, and a name that starts in lower case
   gets `my` and a capital, so `within` becomes `myWithin` and `uuid`
   `myUuid`. Where the item's own module already writes that name, it
   adds the first number from 2 that is free there (`MyWatch2`). Only
   that module's text decides, so a fix of your program and a fix of
   the package that declares the item pick the same name. A module
   that imports the item by name (`import m.{Watch}`) and already
   writes the new name is an error, and `lsc fix` changes no file:
   rename that module's own item, or write `m.Watch` there, and run
   it again. It prints each rename:
   ``main.lsc:1:1: lsc fix renamed your `service Watch` to `MyWatch`, with its 1 use: `Watch` is a built-in name``.
   Rename it again to a better name if you like: `lsc fix` only picks
   one that is free. The new name of a function is never a method of
   its first parameter's type, which a method call of it would then
   reach instead: `fn within(p: q.P)`, called `p.within()`, becomes
   `myWithin2` where `q.P` has a method `myWithin`. A method call in the
   root module that never reached the root module's own function, as
   `s.hash()` beside `fn hash(s: String)`, where every supported pin
   called `String`'s `hash` (docs/upgrading/next/builtin-methods-win.md, point 2), stays as it is, with
   its error; through a function imported by name
   (`import util.{hash}`), which five of the seven pins called, it
   takes the new name (`s.myHash()`).
   An import that binds a built-in name, as `import lsc/json as uuid`
   or `import util/hash`, is an error too, new where the name became a
   built-in name after RC3 (`hash`, `hmac`, `hkdf`, `uuid`, `crypto`):

   ```
   main.lsc:1:1: error: `uuid` is a built-in name, so this import cannot take it after `as`: write another name
     help: `lsc fix` renames it to `myUuid`, with a number after it where that name is taken, and every use of it
   ```

   `lsc fix` renames it as it does an item, with every use of the name
   in its module: `import lsc/json as myUuid` and `myUuid.quote(s)`,
   and `import util/hash as myHash`. It prints
   ``main.lsc:1:1: lsc fix renamed your import's name `uuid` to `myUuid`, with its 2 uses: `uuid` is a built-in name``.
   1. An item of a declared local dependency (`--dep` or the initiating
      root's `deps.lsc`) is renamed with its uses by ordinary `lsc fix`.
      `--root-only` instead leaves the dependency unwritten, saying
      `would rename ... (dependency; not written: ...)`; fix the dependency
      explicitly too in that mode. Manifest `package.lsc` dependencies,
      including local `path` dependencies, and registry packages remain
      read-only. Open that package's own checkout and run `lsc fix`, or
      copy in the release's lib package, which already has the new name
      (point 5). Source-only local repairs do not stale path-dependency
      locks, even where the folder holds `package.lsc`; no lock is refreshed.
      `--deps` was removed: use the local default or `--root-only`, not
      the old flag. Automatic build/check/run repair writes only the
      program's own folder and refuses a folder in another Git checkout; run a
      manual fix for a dependency.
      A program fixed after its dependency was renamed, by its own
      `lsc fix` or another program's default local fix, uses the old
      name, and `lsc fix` writes the new name there (point 5), so the
      fixes may run in any order, but one: where the dependency
      already had an item of the new name, as its own `MyWatch`
      beside its `Watch`, and its fix ran first (giving `MyWatch2`),
      your `util.Watch` stays an error that names both, and you
      write the one you mean. Fix the initiating program and its local
      dependencies together before fixing the dependency separately to
      avoid that ambiguity. So too for a folder that
      several programs join, as project F's
      `lsc check` of its mirror tool's lib
      folder and a test that joins it:
      after one program's fix renamed lib's `TimedOutError`, another's
      bare `TimedOutError`, which meant lib's before (RC3's folder item hid
      the built-in in the whole joined module), may mean either. So it
      is an error, in any file of the module but the item's own (docs/upgrading/next/bare-builtin-name-beside-renamed-item.md).
      That program's `lsc fix` writes it as `MyTimedOutError` where the
      program fails to check with the built-in's meaning and checks
      with the item's, as `hung is TimedOutError` where `hung` is
      `IoError | MyTimedOutError | Ran`. It weighs each name, and each
      function's uses of it, alone. Where both check, as `debugText(30)`
      beside lib's `myDebugText(ms: int)`, or only the built-in does, as
      a `TimedOutError(message: "x")` beside a `MyTimedOutError` with no
      `message`, `lsc fix` writes nothing and ends with the error: write
      `MyTimedOutError` where the file means lib's item, or, where it means
      the built-in, rename lib's `MyTimedOutError`. Fixing each program with
      every file that joins the folder in one run
      (`lsc fix lib tests/a.lsc`, then the next) is what the consumers'
      checks do, and leaves no such error in the nine (docs/upgrading/next/builtin-names-migration-proof.md).
   2. A renamed type prints under its new name: `debugText` of a
      value of your renamed `TimedOutError`, and the line that an uncaught
      error of it prints, now say `MyTimedOutError(...)`. Update a test or
      a log scraper that compares that text.
   3. A renamed `pub fn` of a library built for node
      (`lsc build --target node` of a package) is exported to
      JavaScript under its new name: `export function myWithin`, and
      `myWithin` in its `.d.mts`, where it was `within`. JavaScript that
      imports it must import the new name. None of the nine exports
      such a function.
3. Unchanged. A local, a parameter, a closure's parameter and a
   loop's binding may take a built-in name inside its own scope (but
   for a local named `print` or `debugText`, and a type parameter
   named as one of RC2's built-in types, as before). A method of your
   own struct, interface or service may take one, as
   `fn hash(self) -> int`.
4. Who it hits: seven of the nine consumers, at the copies of
   Nov 3 (two of them have no such item). No import in the
   nine binds a built-in name. `lsc fix` renamed
   32 items, with 356 uses, and wrote 26 files' uses of an item that
   an earlier fix in the same run had renamed (point 2.1 and point 5):
   1. Project C: one app's `struct Reader` (3 uses), and its
      copy of lib/json's `fn Writer` (15), whose `json.Writer()` in
      4 more files it wrote as `json.MyWriter()`, since that copy is
      a package of project C's own (point 5).
   2. Project F: four of its five `struct TimedOutError {}` (backup,
      mirror, probe and quota-watch); ci-run's
      `struct Watch`; record-host-probe's and sre-probe's
      `fn within`; retro-check's `struct Reader`; a reviewer tool's
      `fn uuid`; and a copy of lib/json. The fifth `TimedOutError`, in
      its export tool's lib folder, is in no program the checks build
      (they name main.lsc without lib); `lsc fix` of that lib folder
      and the tool's main.lsc
      renames it, and that program and its two tests then check, as
      they do before. The mirror's tests and retro-check's, which
      join the same lib folder as the program fixed first, had their
      bare `TimedOutError` and `Reader` written as the new name (point
      2.1): among them the mirror's run test's
      `hung is TimedOutError` and `stubborn is TimedOutError`, which the
      review's branch left as the built-in, always false (docs/upgrading/next/bare-builtin-name-beside-renamed-item.md).
   3. Project Z: two `struct Rng` (ci/btree_model_test and
      ci/wal_test), and two `fn within`: ci/parse_test/cases.lsc's,
      with 175 uses, and sqlite/gen/cte.lsc's, with 6, a module of
      the path dependency `sqlite` that no root module of that
      package imports. Ordinary `lsc fix` of a program that declares it
      as a local source dependency reaches it; a manifest path package
      still needs a manual fix in its own checkout.
   4. Project N: its web client's `fn within` (4 uses),
      a rules library's `fn within` (2) and its copy of lib/json.
   5. Project P: one app's `fn within`, three `struct Reader`
      (a controls app, a fixture, one tool)
      and a mass-cuts check's `struct Set`.
   6. Project Q: one source module's `fn hash` (30 uses, and 6 in a
      test that a later fix wrote) and an MCP tool's
      `struct Reader` (6). `Budget` (N50) and `Secret`,
      built-in names since these runs, take two more:
      the gateway runtime's `service Budget` and
      the extension runner's `pub struct Secret`, which `lsc fix`
      renames `MyBudget` and `MySecret`
      (docs/upgrading/next/builtin-names-migration-proof.md).
   7. Project E: apps/fix-replay's `fn hash` (4 uses) and five
      copies of lib/json.
5. lib packages. Two of lsc's own lib packages had a top-level item
   of a built-in name, and take a new name: lsc/json's `Writer()` is
   now `jsonWriter()`, named for the `JsonWriter` it makes, as
   lsc/http has `sseParser()` for an `SseParser` (not `writer()`:
   lsc links its hidden `stream` module for any call `x.writer()`,
   a Stream's method), and lsc/path's
   `within` is now `isWithin`. A `json.Writer()` of lsc/json is an
   error whose help says ``write `json.jsonWriter`; `lsc fix` writes
   it so``, and `lsc fix` writes it as `json.jsonWriter()` (once in
   the nine: project F's usage-report program), and
   `path.within` as `path.isWithin` (no project calls it). It prints
   one line for each such name in a file:
   ``main.lsc:7:20: lsc fix wrote `Writer` as `jsonWriter`, its module's new name for it, at 1 use in this file: `Writer` is a built-in name``.
   A copy of lib/json in your own project is a package of yours:
   `lsc fix` renames its `Writer` to `MyWriter`, and
   your `json.Writer()` to `json.MyWriter()`. If you later re-copy
   the release's lib/json over it, `lsc fix` writes each
   `json.MyWriter()` as `json.jsonWriter()`, the release's name, and the
   same for `myWithin` and lsc/path's `isWithin`.
   Re-copy and re-lock as item 17 says: the two
   packages' tree hashes changed, and so did those of the packages
   that lock them (lsc/catalog_server, lsc/crdt, lsc/jsonpath,
   lsc/ot).
