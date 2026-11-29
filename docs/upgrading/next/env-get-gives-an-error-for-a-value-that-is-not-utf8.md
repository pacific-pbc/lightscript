---
kind: break
fix: lsc fix
pr: 5987
---

# `env.get` gives an error for a value that is not UTF-8, not U+FFFD

1. What changed. `env.get(name)` was a `String | null`, and gave a value
   that is not UTF-8 with U+FFFD in place of each bad part, so two values
   could read as one, and a path in one could name another file. It is
   now a `String | null | IoError`: such a value is an `InvalidDataError`
   (kind `invalidData`), "the value of NAME is not UTF-8", with no path.
   Text that is not UTF-8 is an error, not replaced characters (AGENTS.md,
   example 10; the strings design, "One
   type", item 3). It matches a name against each entry's exact bytes, as
   `env.getRaw` does, so an entry whose name is not UTF-8 matches no name,
   where its U+FFFD matched before. `env.getRaw(name)` is unchanged, and
   so are `env.list()` and `args.list()`, which still give U+FFFD.
   lsc itself and the tools here read their settings as before, U+FFFD
   and all (`env.getRaw(name)?.textLossy()`, for now); lib/tls_roots'
   `systemPem` fails on such an `SSL_CERT_FILE` or `SSL_CERT_DIR` rather
   than read a path with U+FFFD, and a PR host's Bazel guard refuses such a
   `BAZELRC` or `HOME`.
2. Who it hits. Every `env.get` whose value is used as a `String | null`:
   `env.get("HOME") ?: ""` is now a `String | IoError`, since `?:`
   replaces only `null`. A test such as `if env.get("X") is String:`,
   whose error nothing else takes, is an error too
   (docs/upgrading/next/an-env-get-whose-error-only-an-is-test-takes-is-an-error.md);
   `env.get("X") == null` compiles unchanged and reads such a value as
   not null, as before.
3. What they see.

   ```
   main.lsc:2:34: error: expected `str`, found `IoError | str`
     help: the value may be the error `IoError`, and `main` declares no return type, so `v!` cannot pass it up here: end the declaration with `-> null | IoError:` (and, if the body ends in a value, a closing line `null`) and write `v!`, or handle it first, as in `if v is IoError: return ...`; after that line, `v` is `str`
     help: `env.get` gives an `InvalidDataError` for a value that is not UTF-8: `env.getRaw(name)?.textLossy()` reads it as before, with U+FFFD, and `lsc fix` writes that
   ```

4. What to do. Choose what a value that is not UTF-8 means where you read
   one:
   1. Pass it up, in a function that returns an `IoError`:
      `env.get("HOME")! ?: ""`.
   2. Read it as unset: `env.get("HOME") catch null ?: ""`.
   3. Keep its bytes: `env.getRaw("HOME")`.
   4. Where the code must also compile with an lsc from before this
      change, as lsc2's own sources do for their bootstrap seed, write
      `env.getRaw(name)?.text() catch null`, which reads such a value as
      unset with either, or `env.getRaw(name)?.textLossy()`, which reads
      it with U+FFFD, as `env.get` did. On node `env.getRaw` reads the
      environment the process started with, so a value a `--require`
      preload set is not there.

   `lsc fix` writes each call that no longer checks the fourth way,
   `env.getRaw(name)?.textLossy()`, so the program reads every value as
   it did, U+FFFD and all (rule `env-get-lossy`): `env.get("HOME") ?: ""`
   becomes `env.getRaw("HOME")?.textLossy() ?: ""`. It rewrites a call
   that is the refused value itself, or reaches it within that one
   expression through the left of a `?:` and an `if` expression's
   branches, where `env` is the capability (no local, parameter or
   service field named `env`). It leaves every other call with its
   error, so write those by hand: one whose value goes through a name, a
   `return`, an operator or a call first, one under `!` or `catch`, and
   any `get` of another name or a field. Where a program means one of
   the other ways, write it after the
   fix: grep for `env.getRaw(` and `.textLossy()`. The error's help says
   so: "`env.get` gives an `InvalidDataError` for a value that is not
   UTF-8: `env.getRaw(name)?.textLossy()` reads it as before, with
   U+FFFD, and `lsc fix` writes that", under an error at the call or at
   its `?:`. `lsc fix` leaves the calls, and the error, of a program it
   fixes for node or js, which a file name marked `.node.lsc` or
   `.js.lsc`, a `// targets:` line that names `node` or `js`, or `lsc fix
   --target node` says, and of a library (a program with no `main`),
   which a node build may take: there `env.getRaw` is not the same read
   (above), so choose one of the ways by hand. The help leaves out its
   line where the check is for node or js or of a library, and `lsc
   fix`'s report of an error it left leaves it out too.

## Behaviour change

`env.get(name)` reads a value that is not UTF-8 as an `InvalidDataError`
and matches a name by its exact bytes. Every use of its value as a
`String | null` is a compile error (`tests/help/env-get-not-utf8.lsc`),
and so is a call whose error reaches only `is String` or `is null` tests
(docs/upgrading/next/an-env-get-whose-error-only-an-is-test-takes-is-an-error.md).
A comparison compiles unchanged: `env.get("X") == null` reads such a
value as not null, as it read the value with U+FFFD; and a name that is
not UTF-8 no longer matches by its U+FFFD.

Not loud: ☑️ a `== null` comparison takes the new member as it took the
old ones, and gives what it gave, so no compile error needs to reach it;
a name's bytes are not in the program's text (Nov 12, for an audit
finding; the `is` tests became an error of their own after the project
lead's Nov 13 call that a dropped value is a silent change).
