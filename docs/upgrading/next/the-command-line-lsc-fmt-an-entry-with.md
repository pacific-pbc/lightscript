---
kind: break
fix: none
pr: 850
---

# The command line: `lsc fmt`, an entry with its modules' files, node's gaps and `deps.lsc`

Four changes to the `lsc` command line that a downstream app asked for. No
program changes meaning; each change below is in what a command accepts
or prints.

1. `lsc fmt` formats each file on its own. `--write` no
   longer compiles the program: it parses each file before and after and
   writes it when the syntax tree is the same. A module file that uses a
   sibling's types, a library with no `main`, and a test that builds
   only with a dependency are now written; before, `--write` refused
   them.
   1. Breaks: `lsc fmt` refuses `--dep`, with
      ``error: `lsc fmt` formats each file on its own and reads no dependency: remove `--dep` ``.
      Drop `--dep` from any script or editor setting that passes it to
      `lsc fmt`.
   2. `--write` now formats a file that parses but does not type-check,
      and goes on past a file it cannot format, then exits 1. A script
      that ran `lsc fmt --write` as a check of the program should run
      `lsc check` for that.
2. `lsc check` and the other commands take an entry with its modules'
   files: a file that the entry's imports reach is read as
   its module's, so `lsc check app/messages_main.lsc app/messages/*/*.lsc`
   checks the program once, and an error in a module file is reported at
   its place. Before, such a file was in two modules, and the check
   failed with "is named twice" or a duplicate definition. The program's
   root folder, where its `deps.lsc` is read and its imports resolve, is
   the folder of the named files that are left: `lsc check
   app/messages/view/tests/test_render.lsc app/messages/view/*.lsc`
   checks the test from `app/messages/view/tests/`, as `lsc check` of
   the test alone does, and so does `lsc run`, whose `args.script()` is
   the test even where a module file is named first. An error in any of
   those files, a syntax error too, or in the test folder's `deps.lsc`,
   is the error that checking the test alone gives. A syntax error is
   reported in the file that has it: before, a file cut short, as by a
   missing `)`, reported its error at the start of the next file of its
   module. A path of `deps.lsc`
   that a shell glob names, as `app/messages/view/tests/*.lsc` does, is
   left out of the sources, for `lsc fmt` too; named alone, it is the
   error ``error: `<folder>/deps.lsc` is a folder's list of dependencies,
   not a source: ...``.
   1. Breaks: every refusal that is not at a place in a source is now an
      error line, `error: <message>`, as `error: \`a.lsc\` is named twice`
      or `error: cannot read x.lsc: No such file or directory (os error 2)`.
      The exit status is 1, as it was. A script that matched the old
      first line exactly should match on the message after `error: `.
3. Node's gaps. A native `lsc check` and `lsc run` warn of
   each construct the node target does not take yet only for a program
   that declares node as a target, with a line such as
   `// targets: native, node`; before, every program without a
   `// targets: native` line got them. `lsc check --target node`, which
   used to check as native does, now refuses each gap as an error.
   1. Breaks: `lsc check --target node` exits 1 for a program with a node
      gap, and for a program with a root `pub fn` or `pub service`, with
      the error `lsc run --target node` gives (a node program has no
      exports). That program already failed `lsc run --target node`;
      fix the gap, drop the `pub`, check it as a library with `--lib`, or
      check it natively.
   2. A program that runs on node and wants the warnings in a native
      check: add `// targets: native, node` near the top of a file of its
      root module (the files named on the command line). A module's or a
      dependency's own `// targets:` line does not count for the program
      that imports it. None of the consumer projects has one today;
      the downstream app's 118 `// targets:` lines all leave node out, so it loses
      no warning it kept.
   3. New: a `// allow: naming` line turns the naming warnings off for
      the code in its own file, as for fields that a wire format spells.
      The line is a comment that starts at column 1; a line of a
      multiline string is none. Another name on such a line is a
      warning, and so is any other comment that names a lint after
      `allow:` (`  // allow: naming`, `//allow: naming`, or one after
      code on its line), which turns nothing off. The naming rule itself
      is unchanged: the downstream app's six warnings in `app/messages/view/`
      (the fields `eventId`, `discussionId` and `csrfToken` in
      `types.lsc`; the parameters `bodyClass` and `extraHead` and the
      local `selectedClass` in `render.lsc`) are right under the
      reference's "Names" rule, so rename them to snake_case, or add the
      line to those two files.
4. `deps.lsc`. A file named `deps.lsc` in the folder of a
   program's sources lists its dependencies, as `--dep` flags do:

   ```text
   [
     Dep(name: "messages", path: "../..")
     Dep(name: "calendar", path: "../../../calendar")
   ]
   ```

   so `lsc test app` runs the tests that import `messages` as a
   dependency and the tests beside `app/messages/`, which `--dep
   messages=...` used to break, in one command, and `lsc run` of either
   needs no flag. `lsc doc libraries` ("A package outside lib/") has
   the rules.
   1. Breaks: `deps.lsc` is no longer a source file name. A `.lsc` file
      of that name in a source folder was code. In a program's root
      folder it is now read as this list, and anything else in it is an
      error at its place (``deps.lsc is a list of `Dep(...)` ``, or the
      parse error). In any other folder lsc reads, a module's or a named
      directory's, a `deps.lsc` that is no such list is the error
      ``error: `<folder>/deps.lsc` is no list of dependencies, and lsc
      reads a file named deps.lsc as one, never as source: rename it``.
      No consumer project has one. Rename such a file.
   2. A `deps.lsc` beside a `package.lsc` is an error: list the
      dependencies in the manifest. A `deps.lsc` beside a root source
      whose folder is not the program's root folder, as in `lsc check
      main.lsc other/helper.lsc` with an `other/deps.lsc`, is an error
      that names it, since lsc does not read it: name one folder's
      sources.
   3. Only the root folder's `deps.lsc` is read, and it covers the
      imports of the dependencies' files too: when `app/deps.lsc` lists
      `lib1`, and `lib1`'s files import `cal`, `app/deps.lsc` lists
      `cal` as well. `lib1/deps.lsc` serves `lsc check --lib lib1` only.
      The error under such an import says so, and names the line to add.
   4. A path in `deps.lsc` is relative to its folder as the file system
      finds it: through a symbolic link to the folder, `..` is the parent
      of the link's target, as for any file path, not of the link.
   5. For that app: put the `deps.lsc` above in
      `app/messages/view/tests/`, and drop `--dep messages=...` and
      `--dep calendar=...` from the runner; `lsc test app` then runs
      every test there.
5. lsc2 follows each of these where it can, and prints the same
   `error:` lines. `lsc2 check` of one source reads `deps.lsc`, for a
   file that imports nothing too, refuses what lsc refuses there, and
   honours `// allow: naming` and warns as lsc does. It refuses a named
   `deps.lsc` as lsc does, reads `// allow:` lines from its lexer's
   comments, and finds a `deps.lsc` path through a link as lsc does. Its
   `check --target node` builds a program as a node program and a
   library as a node library. It passes where that build passes, gives
   lsc's error for a program's `pub fn`, and stands aside where the
   build fails otherwise, since it does not plan a node run's gaps yet.
   Not in lsc2 yet:
   1. Given several sources, `lsc2 check` and `lsc2 build` read them by
      the old rules. A named `deps.lsc`, or an entry with its module
      files, is an error or a stand-aside there.
   2. `lsc2 build` and `lsc2 run` still print the naming warnings that
      `// allow: naming` turns off.
   3. lsc2 prints no `help:` line under an import that names no module.
   4. `lsc2 test` reads no `deps.lsc`: a test that needs a dependency
      still takes `--dep` there.
