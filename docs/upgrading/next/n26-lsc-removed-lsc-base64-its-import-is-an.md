---
n: 26
kind: break
fix: lsc fix
pr: lsc/shims-libs
---

# lsc removed `lsc/base64`: its import is an error, and `lsc fix` rewrites each call

From `lsc/shims-libs` (the survey's row 7). **This breaks every program
that imports `lsc/base64`, and every package that depends on a copy of
`lib/base64`, directly or through a vendored `lib/http`, `lib/jsonpath`
or `lib/catalog_server` from an earlier release.**

1. What changed. Since S2-10 each function of `lib/base64` was one call
   of the base64 that `Bytes` has built in (N13). lsc no longer carries
   the package, and refuses it by name: `import lsc/base64`, and a
   manifest dependency on a copy whose manifest names it `lsc/base64`,
   are errors that name each replacement. lsc's own `lib/http`,
   `lib/jsonpath` and `lib/catalog_server` call the builtins and no
   longer depend on it; `lsc fix` moved them. The replacements:

   | lsc/base64 | Built in |
   | --- | --- |
   | `base64.encode(b)` | `b.base64()` |
   | `base64.encodeUrl(b)` | `b.base64Url()` |
   | `base64.decode(s)` | `Bytes.fromBase64(s)` |
   | `base64.decodeUrl(s)` | `Bytes.fromBase64Url(s)` |
   | `base64.decodeLenient(s)` | `Bytes.fromBase64(s, lenient: true)` |
   | `base64.decodeUrlLenient(s)` | `Bytes.fromBase64Url(s, lenient: true)` |
   | `base64.Base64Error` | `ParseError`, with the same `at` and `message` values (below) |

   Each gives the bytes, the text and the refusal, at its offset and
   with its message, that the package gave: the package's own tests,
   moved by `lsc fix` to tests/l7_sha1_base64/base64.lsc, print the same
   counts. A refusal is a `ParseError` now, and shows as one wherever a
   program shows the value whole, on both targets: `debugText`, `print`
   and `log.debug` write `ParseError(message: "the length is not a
   multiple of 4", at: 3)`, with `message` first, where they wrote
   `Base64Error(at: 3, message: "the length is not a multiple of 4")`,
   and an error that `main` returns is reported as `ParseError: the
   length is not a multiple of 4` and its `at: 3` line, where it was
   `lsc::base64::Base64Error: the length is not a multiple of 4`. A test
   that compares that output, or a tool that reads it, sees the change.
   `r.message` and `r.at` are as they were.

   The two types differ where a program builds or writes one itself. A
   `ParseError`'s `at` is `int in 0..2147483647`, where a `Base64Error`'s
   was any `int`: a decoder's offset always fits, but a literal or an
   assignment whose `at` may not, as `base64.Base64Error(at: n, ...)`
   for an `n: int`, no longer checks. And a `ParseError` has no JSON
   form, where `lib/json`'s typed encoder wrote a `Base64Error` as
   `{"at":3,"message":"..."}`: `json.encode<base64.Base64Error>(r)` no
   longer checks. `lsc fix` refuses both (item 4.3).
2. What they see. At the import:

   ```
   newsfeed/mail-test.lsc:3:1: error: `import lsc/base64` names no module: lsc removed lsc/base64, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`
     help: `base64.encode(b)` is `b.base64()` and `base64.encodeUrl(b)` is `b.base64Url()`; `base64.decode(s)` is `Bytes.fromBase64(s)` and `base64.decodeUrl(s)` is `Bytes.fromBase64Url(s)`, each `Lenient` form with `lenient: true`; `base64.Base64Error` is `ParseError`, with the same `at` and `message`
     help: `lsc fix` rewrites each call and drops the import
   ```

   At a dependency on a copy, from `lsc check`, `lsc build` and
   `lsc pkg lock` alike, here through project E's vendored
   `lib/jsonpath`:

   ```
   lib/jsonpath/package.lsc:6:5: error: the dependency `base64` is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`
     help: (the same map of replacements)
     help: `lsc fix` rewrites each call, drops the import and this dependency; then run `lsc pkg lock`. A copy of another of lsc's packages that depends on it: copy it again from the release
   ```

   A `--dep` folder whose package.lsc names it `lsc/base64` is refused
   the same way, by `lsc check`, `lsc build` and `lsc run`:

   ```
   the dependency `b64` (`--dep b64=copy`) is lsc/base64, which lsc removed, since base64 is built in: `b.base64()` and `Bytes.fromBase64(s)`
     help: (the same map of replacements)
     help: `lsc fix --dep b64=copy` with the same files rewrites each call and drops the import; then leave out the `--dep`
   ```

   `lsc doc base64` leads to `lsc doc bytes`. lsc2 gives the same error
   lines.
3. Who it hits.
   1. Project P: 3 calls, in `newsfeed/mail/mail.lsc` (2) and
      `newsfeed/mail-test.lsc` (1), and their 2 imports. Proved on a
      `git archive` copy: `lsc fix newsfeed/mail-test.lsc` rewrote all
      3 and dropped both imports; `lsc check` passes, and the mail test
      prints "mail: all cases pass" natively and on node.
   2. Project Q: 5 calls, in `app/cli/entry/commands.lsc`
      (2), `app/tools/browser/runtime.lsc` (2) and
      `app/live/browser/main.lsc` (1), and 3 imports, the browser
      tool's in `app/tools/browser/config.lsc`. Proved on a
      `git archive` copy: `lsc fix app/main.lsc` and
      `lsc fix app/test_browser.lsc` rewrote the first four calls and
      two imports (and, as item 6 does, three `proc.pid()`), and
      `lsc fix` of the live browser program, from `app/` so that its
      modules resolve, the fifth; `lsc check` passes on `app/main.lsc`,
      `app/test_browser.lsc`, `app/test_cli_entry.lsc` and the live
      browser program. (The survey counted 8 at an earlier revision.)
   3. Both re-proved on Nov 5 with main at bd0973d2, whose `lsc fix`
      walks every generic instance (4.4.4): the same rewrites, and no
      refusal. Since an import applies only in the file that writes it,
      `lsc fix app/main.lsc` also adds the imports each file lacks,
      among them `import catalog_sources` in the browser tool's folder,
      so the live browser program now takes `--dep catalog_sources` and
      `--dep evals` as well, and `lsc fix app/test_cli_entry.lsc`
      rewrites its own `proc.pid()`. `lsc check` passes on the four
      programs, the mail test prints "mail: all cases pass" natively and
      on node, and `app/test_browser.lsc` passes natively.
   4. Project C vendors `lib/base64`, and `lib/http` and
      `lib/catalog_server` copies that depend on it: all six of its apps
      that build through them stop at the dependency error. Project E
      vendors `lib/base64` and a `lib/jsonpath` that depends
      on it: `bench/corpus/verify/common`, `bench/corpus/tools/ot-parse`
      and `bench/corpus/tools/ot-tree` stop the same way. Neither calls
      `lsc/base64` from its own code. Proved on the RC2 impact run's
      copies: with `lib/json`, `lib/sha256`, `lib/sha1`, `lib/http` and
      `lib/catalog_server` (project C) or `lib/jsonpath` and `lib/regex`
      (project E) copied from this branch, `lib/base64` deleted and
      each app locked again, every one of those packages checks.
4. What to do.
   1. Run `lsc fix` on each program, with the `--dep`s it builds with.
      It rewrites each call by what the call resolves to, an alias or a
      name brought in with `.{...}` included, adding parentheses where
      the argument needs them (`(a + b).base64()`) and dropping a comma
      after the argument (`base64.encode(b,)` is `b.base64()`), drops
      the import's lines, and drops the root `package.lsc`'s dependency
      on a copy once no file of the package imports it, as a module with
      an error it does not repair still may; then run `lsc pkg lock`. For
      a `--dep` folder that is a copy, it says to leave the flag out.
      `lsc fix --check` says what it would do. An import binds only in
      its own file (N17), so `lsc fix`
      rewrites `base64.Base64Error`, and a `Base64Error` that `.{...}`
      brings in, in the file of each import of the package, and not in
      another file of the module whose `base64` is a module of the
      program's own. A module at the path lsc/base64 that is the
      program's own, in an `lsc/` folder of its package or under
      `--dep lsc=dir`, is not the package lsc removed: `lsc run` builds
      it as it is, and `lsc fix` leaves it, its calls and its types as
      they are.

      A `--dep` folder of your own whose files import lsc/base64 is a
      dependency, whose files `lsc fix` never writes. So `lsc fix` of a
      program that uses it names each such file, says to run `lsc fix` on
      it once `lsc fix` of each program that uses it refuses no rewrite,
      and exits 1, since the program does not build until the folder is
      fixed:

      ```
      libs/util/u.lsc: would fix (dependency; not written)
      lsc fix: libs/util/u.lsc, a dependency's file, imports a package lsc removed, and lsc fix writes no dependency's file: once `lsc fix` of each program that uses it refuses no rewrite, run `lsc fix libs/util/u.lsc`
      ```

      Fixed alone, the folder's rewrite cannot see what a program does
      with its `Base64Error`: fix it last (item 4.4).
      The tool that bumps consumers' lsc pins keeps this order. A source whose
      `lsc fix --check` fails and names no file it would fix, as one that
      `lsc fix` refuses, is left as it is, and the report names it with
      its error (with `--old-lsc`, a source whose `lsc check` failed
      before the bump too is only logged). Once one is named, the tool
      fixes no dependency folder in that run, nor a library: a package
      folder with a `package.lsc` and no `fn main`, or a `--fix-file`
      line that names no program. The report names each
      folder it left, to fix by hand once `lsc fix` of each program that
      uses it refuses no rewrite, and it exits 1.
   2. A vendored copy of one of lsc's packages that depended on
      `lib/base64` (`lib/http`, `lib/jsonpath`, `lib/catalog_server`):
      copy it again from the release, as `VENDORED.md` says, rather than
      fix it in place, delete the vendored `lib/base64`, and
      `lsc pkg lock` each package that records them (N29). (A `--dep`
      folder of your own is item 4.1's.) `lsc fix`
      writes no dependency's files: on a package that reaches such a
      copy, it gives the build's error at the copy's dependency on
      `lib/base64`, says to copy it again from the release, and exits 1.
   3. Where `lsc fix` cannot rewrite a call, as where a function of the
      package is used as a value and not called, or where the rewritten
      call would not check, it names the call, says to write it by hand,
      and writes nothing. So it does where the rewritten method call
      would be N4's error, beside the program's own function of its name
      that takes the receiver: `b.base64()` beside a
      `fn base64(b: Bytes)` of the program's, or a `base64Url` that
      `.{...}` brings in, as a wrapper named `base64Url` around
      `base64.encodeUrl`. It names the call and says to rename the
      function. Rename it, or import its module by name rather than with
      `.{...}`, and run `lsc fix` again. Where the rewritten
      program does not check because of a `Base64Error` it wrote
      `ParseError`, as for the literal and the JSON encoder in item 1,
      it names that type at the line the program wrote, or, for an
      error on a line it did not change, the package, says how the two
      types differ, and writes nothing (a call it rewrote on the same
      line is named instead where the error is in that call's text):

      ```
      main.lsc:4:3: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError` here: the rewritten program does not check (cannot prove that the value fits in `int in 0..2147483647`: it is in -9223372036854775808..9223372036854775807); write it by hand
        help: a `ParseError`'s `at` is `int in 0..2147483647`, where a `Base64Error`'s was `int`, and a `ParseError` has no JSON form
      ```

      No consumer's call or type hit any of these.
   4. `Base64Error` becomes `ParseError`, so code that tells them apart
      would take the `ParseError` branch for a base64 error, with no
      error to say so. `lsc fix` refuses such a program, at the first
      place it finds, and writes nothing. It looks at:
      1. Each type that holds both, as `int | ParseError |
         base64.Base64Error` does, which would hold one type after the
         rewrite: the types of the program's expressions and of its
         functions' parameters and results, its structs' and
         interfaces' fields, and its aliases.
      2. Each `is` test and `| is` case whose target holds `ParseError`
         or `Base64Error`, at any depth, where the rewrite would change
         its answer for a value it may test. A test for `ParseError` of
         a value that may be a `Base64Error` would then hold for it, and
         so would a test for `Wrap<ParseError>`, `List<ParseError>`,
         `Map<String, ParseError>` or `(ParseError | int, String)` of a
         value that may be the same type with a `Base64Error` in it; a
         test for `Base64Error`, or `Wrap<Base64Error>`, would then hold
         for a value that was a `ParseError`, or a `Wrap<ParseError>`.
         The value may be of a type parameter, as `fn kind<T>(x: T)`
         given a `Base64Error` or a `Wrap<Base64Error>`; of a type built
         from a type parameter and a `Base64Error`, as a
         `Pair<T, Base64Error>` in a `fn outer<T>` given an `int`, which
         a test for `Pair<int, ParseError>` would then hold for; or of an
         interface: a value of an interface may be of any type that fits
         it, and where the target holds either type below its top,
         `lsc fix` refuses whether or not such a type fits. Where the
         value's type is known, as for `w: Wrap<base64.Base64Error>`
         tested for `Wrap<ParseError>`, the test is never true before the
         rewrite, which is N24's error: `lsc fix` prints it and rewrites
         no call of the function that has it.
      3. Each `fits` test, and each `is` test for an interface, whose
         answer the rewrite would change. These compare fields and
         methods: for `interface HasAt` with `at: int`, `r fits HasAt`
         held for a `Base64Error` and fails for a `ParseError`, whose
         `at` is `int in 0..2147483647`. They are refused, too, where the
         test compares a struct or interface of the program's whose
         fields or methods name `Base64Error`, which the rewrite changes.
      4. Each instance of each generic function and of each method of a
         generic struct, for the type arguments the program gives it,
         with its types and tests for those arguments, and the fields of
         each struct instance: an `outer<int>` or a `Box<int>`'s method
         too, whose own type arguments hold neither type. Instances that
         differ only in a range are told apart, as node tells them
         apart: `outer(1, e)` and `outer(7, e)` build a
         `Pair<int in 1..1, Base64Error>` and a
         `Pair<int in 7..7, Base64Error>`, which a test for
         `Pair<int in 0..5, ParseError>` answers otherwise for. A
         struct's method whose types build a bigger instance of the
         struct at each step, as `fn pair(self) -> Box<(T, T)>`, makes
         `lsc fix` refuse at the method: "cannot follow the program's
         generic instances to rewrite a removed package's types; write it
         by hand".

      At a type that holds both:

      ```
      main.lsc:5:1: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError` here: this type holds both, which would become one type; write it by hand
        help: after the rewrite, `is ParseError` would hold for a value that was a `Base64Error`, and code that tells the two apart would change what it does
      ```

      At a test, here in `fn kind<T>(x: T)` called with a `Base64Error`:

      ```
      main.lsc:4:8: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError`: this test for `ParseError` would then hold for a value that was a `Base64Error`; write it by hand
        help: the value tested here may be a `Base64Error`: its type is `lsc/base64.Base64Error`, in `kind`, where `T` is `lsc/base64.Base64Error`
      ```

      At a test whose target holds `ParseError` below its top, here
      `if w is Wrap<ParseError>` in `fn describe<T>(w: T)`, given a
      `Wrap(e: r)` of a `Base64Error`:

      ```
      main.lsc:7:8: error: cannot rewrite lsc/base64's `Base64Error` as `ParseError`: this test for `Wrap<ParseError>` would then hold for a value that was a `Wrap<Base64Error>`; write it by hand
        help: the value tested here may be a `Wrap<Base64Error>`: its type is `Wrap<lsc/base64.Base64Error>`, in `describe`, where `T` is `Wrap<lsc/base64.Base64Error>`
      ```

      Write that code by hand: keep a base64 refusal apart from a
      number's, as in an error struct of the program's own, then run
      `lsc fix` again. A program's own `ParseError` no longer hides the
      built-in one: `lsc fix` renames it `MyParseError` (docs/upgrading/next/builtin-names-reserved.md). No
      consumer's code hit any of these.

      These checks see only the program `lsc fix` runs on. A library
      whose functions give or take a `Base64Error`, as a `--dep` folder
      of your own may (item 4.1), cannot tell, fixed alone, what the
      programs that use it do with one: `lsc fix libs/util/u.lsc` alone
      rewrites a `fn dec(s: String) -> Bytes | base64.Base64Error`, and a
      program's `fn kind<T>(x: T)` that tested what `dec` gave for
      `ParseError` would then take that branch, with no error to say so.
      Fix such a library only once `lsc fix` of each program that uses
      it, with it as a dependency, refuses no rewrite.
