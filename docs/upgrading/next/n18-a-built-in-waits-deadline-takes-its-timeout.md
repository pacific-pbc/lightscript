---
n: 18
kind: break
fix: lsc fix
pr: lsc/timeouts-named-only
---

# A built-in wait's deadline takes its `timeout_ms:` label, always

On main from `lsc/timeouts-named-only`.

1. What changed. `p.wait(5000)`, and a stream's `s.read(16, 5000)` and
   `s.write(b, 5000)` (as `p.stdout.read(16, 5000)`), compiled in the
   2026-11 release beside the labeled form, with no warning. They are
   now an error in `lsc check` and `lsc build`, on native and node
   alike, and in lsc2's check. No option keeps them. `ch.receive(5)`,
   and a bare deadline on the other waits of N3, point 1, were errors
   already.
2. What they see:

   ```
   main.lsc:4:21: error: `read` takes its deadline with the `timeout_ms:` label
     help: write `p.stdout.read(16, timeout_ms: 5000)`, or run `lsc fix`, which adds the label to every such call
   the language reference on this error: `lsc doc capabilities`; all topics: `lsc doc`
   ```

   The help line writes the call as it should be, with its receiver,
   its first argument and its deadline as written when each is a name,
   a path or a number, and a stand-in name otherwise
   (`p?.wait(timeout_ms: 5)` keeps the `?.`). A method of your own
   named `read`, `write` or `wait`, and a module's function of that
   name (`store.read(root, "automatic", 0, 100)`), keep their
   arguments, labeled or not.

   The last line is new for the S1-12 errors of the same text too, as
   `` `receive` takes its deadline with the `timeout_ms:` label `` on
   `ch.receive(5)`: their `lsc doc` rule now names `capabilities`, so
   they end with
   `` the language reference on this error: `lsc doc capabilities`; all topics: `lsc doc` ``
   in place of
   `` the language reference: `lsc doc`, and one topic of it: `lsc doc <topic>` ``.
   A test that compares that text needs the new line.
3. Who it hits. No consumer. A search of every `.lsc` file of the
   nine consumers (projects E, F, N, P, Q, S, T and Z, and project C's mirror),
   in `git archive` copies of their checkouts, for
   a `.read(` or `.write(` call with no label on its second argument,
   or a `.wait(` call whose one argument has none, whatever the
   receiver, finds 129 calls, none of them on a stream or a process:
   project Z's 69 call its own `read` and `write` methods
   (`now f.read(4096, 8)`), project Q's 49 call its `store` module's
   `read`, with four arguments, project C's 6 and project P's 3 call module
   functions (`groups.read(data, ...)`, `catalog.read(cat, pre)`), and
   project E's 2 call its own `self.write`. Project F, project N, project S
   and project T have none. The 114 deadlines that carry the label
   (project Q 95, project F 5, project C 4, project N 4, project P 4, project Z
   1, project T 1) compile as before. On the CI host, with release builds of
   e5cce286 and of this change:
   1. The 1,305 `lsc check` lines of the CI host's impact plans give the same
      exit and output with the change as without it, on every line (876
      pass).
   2. On copies with the label taken out of each of the 114 deadlines,
      which writes the older form, e5cce286 gives every line the
      unchanged copies' exit and first error. With the change, 131
      lines that passed fail with this error (project Q 125, project C
      2, project F 2, project P 2), and it is the first error of 2 lines
      that failed already (project F 1, project T 1). The line that
      reaches project N's 4 (a `mut` binding reassigned)
      and the one that reaches project Z's 1 (`ci`, `print` in a prod
      build) stop at their earlier error, as without the change.
   3. `lsc fix` with the change, on each package folder that holds
      such a file and then on the sources of each check line that
      reaches one, one at a time, puts back 110 of the 114 labels, and
      the 1,171 lines of these seven projects give the same exit and
      output over both fixed copies, none with this error. The other
      4 are in project Q's remote-client module (`server/runtime.lsc`,
      `client/https.lsc` and `test_client.lsc`), which the scan's
      lines reach only without the `--dep` modules that
      `BUILD.bazel` passes (`_REMOTE_MODULES`), so they stop first at
      an `import` that names no module. `lsc fix remote/main.lsc`
      and `lsc fix remote/test_client.lsc` with those modules put
      them back. Then the fixed copies equal the unchanged copies fixed
      the same way, byte for byte (`diff -r`), and both programs pass
      `lsc check`.
4. What to do. Run `lsc fix`, on the files, folders or package that
   `lsc check` takes, with the `--dep` modules your build gives them,
   so that it reaches every file (point 3.3). It writes no file of a
   path dependency, and lists each as
   `<file>: would fix (dependency; not written)`: run `lsc fix` on each
   path-dependency package it reports so, the nearest folder above the
   file that holds a `package.lsc`. It writes `timeout_ms: `
   before each such deadline wherever it starts (on a line of its
   own, inside parentheses, after `?.`) and changes nothing else:
   `p.wait(5000)` becomes `p.wait(timeout_ms: 5000)` and
   `s.read(16, t)` becomes `s.read(16, timeout_ms: t)`. lsc2 refuses
   the same calls with the same three lines, and has no `fix` command:
   run lsc's.
