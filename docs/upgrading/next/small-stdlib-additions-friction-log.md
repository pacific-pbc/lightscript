---
kind: new
fix: none
pr: 792
---

# Small stdlib additions

A set of small stdlib, runtime and docs additions (`Bytes.indexOf` was
done in RC3). Each is
new, the same on native and node unless it says so, and no program that
compiled before changes what it does, but for the field in item 2.

1. What is new (`lsc doc strings`, `lists`, `files`, `processes`,
   `capabilities`, `commands`, `libraries`):
   1. `s.repeat(n)` and `xs.repeat(n)`; `s.charCount()`,
      `s.takeChars(n)`, `s.sliceChars(from, to)` and `s.lastChar()`,
      which count code points, as `codePoints()` does, and never cut one.
      The helpers projects wrote for them (project F's five `repeat`,
      `repeatText` and `repeated`, project N's and project C's test `repeat`s)
      can go.
   2. `fs.setModifiedMs(path, ms)` and `fs.touch(path)`, which never
      follow a link at `path`; `FileInfo.modifiedMs`, the modified time
      in the unit of `clock.nowMs()`. Both set times as numbers, not as
      touch(1)'s "now", so both need the user to own the file:
      `fs.touch("/dev/null")` is `permission denied`. A path that ends in
      `/` must name a directory: `fs.touch("new/")` is `not found` and
      makes no file `new`, and `fs.touch("file/")` is `not a directory`.
   3. `fs.makeFifo(path, mode: m)`, native only: `--target node` refuses
      it at compile time, since node has no mkfifo.
   4. `proc.alive(pid)`, kill(2) with signal 0, where a process of
      another user (EPERM) is alive. A child of the program's that has
      ended reads alive until it is reaped: natively within about 10 ms,
      on node at the program's next wait after the first check, so one
      check right after the exit may differ between the two.
   5. `env.cpuCount()`: on Linux the smaller of the CPU affinity and the
      cgroup CPU quota (a container's `--cpus`, systemd's `CPUQuota=`),
      read as Rust's `available_parallelism` reads it, the same on node.
   6. `lsc build --stamp name=value` (and `check`, `ir`, `run`), which
      `build.get("name")` reads as `String | null`. A stamp is an input of
      the build, as a source is, and `lsc run`'s cache keys on it.
   7. `import lsc/css` and `css.quote(text)`, for a String inside CSS.
   8. `s.takeBytes(n)`: the longest start of `s` of at most `n` UTF-8
      bytes that cuts no character, for a byte budget such as a log
      line's.
   9. `s.repeat(n)` or `xs.repeat(n)` past 2147483647 bytes or elements
      stops the program with one line on stderr, as
      `lsc: String.repeat: the result would be longer than 2147483647
      bytes`.
2. What a program that compiled sees:
   1. `FileInfo` has one more field, `modifiedMs`, last. Printing a
      `FileInfo`, as `print(info)` or a `main` that returns one inside an
      error, writes `, modifiedMs: <n>` after `modifiedNs`. A literal,
      as a test's fake `FileInfo(kind: "file", ...)`, may leave it out:
      it is then `modifiedNs` in milliseconds, rounded down, so a fake
      with `modifiedNs: 1700000000000000000` reads `modifiedMs`
      1700000000000. (N22 makes such a literal give `modifiedNs`.)
   2. A function of yours named `repeat`, `charCount`, `takeChars`,
      `takeBytes`, `sliceChars` or `lastChar` that takes a String, or
      `repeat` that takes a List, does not get the method call: a
      built-in method wins ("Names" in docs/reference.md), so
      `"-".repeat(3)` beside `fn repeat(s: String, n: int)` is an
      error that says to call yours as `repeat("-", 3)`. No consumer
      calls one as a method (item 3).
   3. A local or module of yours named `build` keeps the name:
      `build.get(...)` is the stamp only where no `build` is in scope.
      `fs.makeFifo(...)` is always the `fs` capability's call, as N23
      makes the other `fs` operations that take options: on a local
      `fs` of yours with a `makeFifo` method it is a compile error that
      says to rename the local, as `files`. No consumer has a
      `makeFifo`.
   4. `modifiedMs` is `int in -9223372036855..9223372036854`, which holds
      `clock.nowMs()`'s `0..9223372036854`
      (docs/upgrading/next/the-checker-proves-more-and-catch-is-new.md),
      so `clock.nowMs() - info.modifiedMs > 10000` compiles with no
      overflow check.
   5. Help lines grew: an unknown `env.` operation lists
      `env.cpuCount()`, `fs.stat`'s help names `modifiedMs`,
      `fs.utimes`, `fs.mkfifo`, `env.nproc` and their kin say what to
      write here, `s.truncateBytes(n)` and its kin name `takeBytes`, and
      the error for an unknown `import lsc/...` lists `css` among the
      packages lsc carries. `s.count()` no longer suggests `charCount`.
3. Who it hits. No consumer, by a `git grep` of projects F, P, Q, N, S and
   T, project C's mirror and project E on Nov 4: none writes a `FileInfo` literal or `modifiedMs`,
   calls `.repeat(` or the character methods, or names a local `build`
   with a `get` method. Their `fn repeat(s: String, n: int)` helpers
   (in project F's and project N's tests) are called
   plainly and `lsc check` passes them unchanged.
4. What to do. Nothing. A test that compares a printed `FileInfo` line
   needs the new field. On node, `modifiedNs` after `fs.setModifiedMs`
   may read up to a microsecond past the millisecond, since node passes
   times to the system as a float of seconds; `modifiedMs` reads back
   exactly on both.
