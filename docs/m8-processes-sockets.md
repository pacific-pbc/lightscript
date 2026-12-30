# M8: processes, byte streams, and sockets

Issue and pull request numbers here (#N) are from the project's earlier tracker, which is not public; they are not this repository's issues.

The plan is
"LightScript v2: the state, the plan, and the stage 1 choices",
milestone M7 item 2 ("C interop for libc: processes, pipes, sockets, Unix
sockets"), which this milestone completes so that app G, a downstream
app, can be written in LightScript. The capability design is
"LightScript v2: how capabilities reach the code that uses them".

## New capabilities

1. `proc`: starting programs. Narrowing: `proc.only("/usr/bin/ssh")`, a
   value narrowing to one executable path, checked at run time.
2. `net`: outgoing TCP connections. Narrowing: `net.only("host", Port(443))`.
   `net.onlyPath(path)` allows a Unix-socket connection (`net.unix`) to
   that path only, and no TCP connection.
3. `listen`: listening on a TCP port or a Unix socket path. Narrowing:
   `listen.onlyPath("/tmp/x")`.
4. `main` may list them: `fn main[proc, net, listen, log, task]()`.

## Bytes

1. `Bytes` is an immutable byte sequence with copy on write, like
   `str` (M4). `b.length()`, `b.get(i) -> uint8 | null`, `b[i]` with a
   proven index, `a + b`, `b.slice(from, to) -> Bytes | null` (`null` when
   the range does not fit),
   `s.bytes()` for a `str`, and `b.text() -> str | Utf8Error`.
2. `bytes.u32Be(offset)` reads four bytes as `uint32 | null`, and
   `Bytes.fromU32Be(n)` writes them; app G frames its messages with
   them.

## Streams

1. A `Stream`, a `Process` and a `Listener` are handles, like a channel
   (M7): copying one copies the handle. `now h.close()` and `now p.kill()`
   work on any handle, including a field such as `now child.stdin.close()`,
   with no `mut` binding.
2. A `Stream` is a readable and writable byte stream: a pipe, a socket,
   or a process's standard input or output.
3. `chunk <= s.read(max: n)` yields `Bytes | IoError | null`; `null` at
   the end of the stream. It returns as soon as some bytes are ready, at
   most `n`, with each read capped at 64 KiB. If its buffer does not fit
   the memory budget, it returns `IoError("out of memory budget")`.
   `s.read(max: n, timeout_ms: t)` yields `IoError("timed out")`, of kind
   `"timedOut"`, when no byte, end or error comes within `t` milliseconds
   (0 or less: no wait). A timed-out read takes nothing, so the next read
   gets every byte. A literal `IoError(message: "timed
   out")` has kind `"other"`: a program that makes its own timeout writes
   `IoError(message: "timed out", kind: "timedOut")`, or returns a
   `TimedOut` (docs/reference.md, "Built-in errors").
4. `<= s.write(bytes)` yields `null | IoError` and writes all the bytes.
   It waits until the last byte is written, so a peer that reads nothing
   holds the writing task once the buffers fill.
   `s.write(bytes, timeout_ms: t)` yields `IoError("timed out")`, of kind
   `"timedOut"`, when the write has not written every byte within `t`
   milliseconds:
   1. 0 or less: no wait. The write tries once; if that does not write
      every byte, it times out.
   2. Part of the bytes may be written when it times out: the peer gets a
      prefix of them, possibly empty. The error does not say how many.
      Natively the write stops at the deadline. On node the bytes that
      node already took go out later if the peer reads again, before any
      later write (docs/j1-js-backend.md, J2 slice C1, deviation 7).
   3. The stream stays open, and its reads go on as before. Its write side
      is in an unknown place: a later write follows an unknown prefix. So
      close the stream after a write timeout. Closing drops what is unsent.
   4. A write to a regular file never waits, so it never times out.
5. `now s.close()` closes it. Closing twice does nothing.
6. Every read and write waits with `<=` and yields to the scheduler
   (M7): the runtime uses non-blocking descriptors and the operating
   system's readiness API (`kqueue` on macOS, `epoll` on Linux), so a task
   blocked on a stream holds no thread.

## Time

1. `<= clock.sleepMs(n)` waits `n` milliseconds without holding a thread.

## Processes

1. `p <= proc.start(path, args: List<str>, env: List<str>)` yields `Process |
   IoError`. The process's standard input, output and error are `p.stdin`,
   `p.stdout` and `p.stderr`, each a `Stream`.
   `env:` is optional and defaults to `[]`, an empty environment. Each
   entry is a `NAME=value` string with a nonempty name. For example:
   `proc.start(path, args: [], env: ["HOME=/Users/x", "PATH=/usr/bin"])`.
   The parent's environment is ambient authority: it can contain tokens.
   Capabilities exist to prevent that authority from reaching code implicitly.
   A child therefore receives only the entries that `env:` supplies, unless
   a function that holds `env` passes `inherit: true` (see "Ports from
   bash").
2. `code <= p.wait()` yields `int | IoError`: the exit status, or 128
   plus the signal number. On Linux the wait returns as the child ends;
   on macOS, and on Linux before 5.3, within the runtime's 10 ms tick
   after it (each `p.wait()` and `proc.output` took 5 ms more on
   average before Nov 5 2026).
   1. `code <= p.wait(timeout_ms: t)` yields `IoError("timed out")` when
      the child has not ended within `t` milliseconds (0 or less: at the
      next check). The child runs on, and a later wait still yields its
      status. As for a timed read, the runtime checks the deadline on its
      10 ms tick, so the wait ends within about 10 ms of it. Native:
      `lsc_process_wait_timeout` (src/runtime-io.c on macOS,
      runtime/processes.lsc on Linux); node: `$procWait(h, ms)`.
      `proc.output` bounds its last wait with it.
   2. `code <= p.tryWait()` yields `int | null | IoError` and never waits
      (S1-12, Nov 3 2026): the exit status once the child has been reaped,
      or `null` while it runs. On Linux 5.3 and later the runtime reaps a
      child as it ends: each running child whose `Process` is still held
      has a pidfd in the readiness thread's epoll set (Nov 5 2026); one
      whose `Process` was released after it ended, or while its task was
      stopping, is reaped on the 10 ms tick. Elsewhere it reaps on its 10 ms
      tick, so `tryWait` can give `null` for up to about 10 ms after the
      child ends. A loop that polls it sleeps between calls. A
      detached process cannot be waited, so `tryWait` on one fails to
      compile, as `wait` does. It takes no `timeout_ms:`; the help says to
      write `p.wait(timeout_ms: t)`. Native: `lsc_process_try_wait`;
      node: `$procTryWait(h)`, which keeps node's event loop running
      until the child is settled, so that a program that polls between
      sleeps sees it end.
3. `now p.kill()` sends SIGTERM; it is not a trap in the calling program.
   `now p.kill(force: true)` sends SIGKILL, which also ends a stopped child
   (SIGTERM from `now p.kill()` ends it too when it neither catches,
   ignores nor blocks TERM; one it catches waits until it continues. A
   child being traced by a debugger waits until its debugger, not `cont`,
   resumes it; SIGKILL still ends it).
4. The executable path is absolute, relative with a `/`, or a bare name
   (item 5 of "Ports from bash"). Under `proc.only(path)`, another path
   yields an `IoError` whose message starts with "permission denied" and
   whose `kind` is `"sandbox"`; a bare name not on `PATH` is
   `"notFound"`. The empty path is `IoError("the path is empty")`, of
   kind `"notFound"`, as an `fs` call's is, under `proc.only` too: it
   names no program, so the call fails before the runtime sees it, after
   only the check of `inherit:` and `unset:` names (S1-01).
   1. A relative path with a `/` (`./x`, `sub/x`, `../bin/x`) resolves
      against this program's working directory, never against `cwd:`, as
      the redirect paths of task 1973 B do. Ruling: the maintainers, 12:26
      UTC Oct 7 2026.
   2. The resolution is lexical, on top of `getcwd`, which is a real path:
      `.` and empty components are dropped, and `..` removes the component
      before it. The result is the path that runs, so the check and the
      start see one file. A path that ends in `/`, or whose result is
      4,096 bytes or longer, yields "I/O failed".
   3. Under `proc.only(path)`, the comparison uses the resolved absolute
      path: `proc.only("/work/x")` holds `proc.start("./x", ...)` started
      in `/work`, and `proc.only("./x")` holds nothing.
   4. The child's `argv[0]` is the path as given.
   `proc.start("./build.sh", args: [], cwd: "out")` runs `build.sh` from
   this program's folder, in `out`.
5. The check of `proc.only(path)` runs when the program starts a child,
   not when it compiles: a function that lists `proc` cannot tell which
   `proc` a caller hands it. A refused path yields
   `IoError("permission denied")` from `proc.start` or `proc.output`, on
   both targets, and starts nothing. That makes it the sandbox for tests
   of code that runs programs: pass a narrowing to the code under test, as
   in `lookup[proc.only(fakeHelper)](...)`, and a call to the real
   program (`/usr/bin/security`, say) fails with "permission denied"
   rather than running it. tests/proc_output.rs checks this.
6. The default of each `proc.start` label. A child gets nothing of this
   program's own that a label does not give it:

   | Label | Default | What the default means |
   | --- | --- | --- |
   | `args:` | required | the arguments after `argv[0]` |
   | `env:` | `[]` | the child's whole environment: `HOME`, `PATH` and `USER` are unset unless listed |
   | `detach:` | `false` | the child can be waited and killed |
   | `inherit:` | `false` | `true` (needs `env`) starts from this program's environment |
   | `unset:` | `[]` | names to drop, only with `inherit: true` |
   | `cwd:` | `null` | this program's working directory |
   | `stdin:` | `null` | a pipe, `p.stdin` |
   | `stdout:` | `null` | a pipe, `p.stdout` |
   | `stderr:` | `null` | a pipe, `p.stderr`: never this program's own standard error, so a child's complaint reaches the terminal only if this program copies it |
   | `append:` | `false` | a redirect file is truncated |
   | `group:` | `false` | the child stays in this program's process group |
   | `terminal:` | `false` | pipes, not this program's descriptors |
   | `session:` | `false` | no new session |

   A pipe that nobody reads holds the child once it fills, about 64 KiB:
   read `p.stdout` and `p.stderr` (in two tasks, or with `proc.output`), or
   redirect them to `"/dev/null"`.

7. A start that fails for a cause the program can fix names the
   executable as given and the cause. Before,
   each was "I/O failed".
   1. The messages, for `proc.start(path, ...)`:
      1. `proc.start "true": not found: the child's environment has no PATH;
         give an absolute path, or env: ["PATH=/usr/bin:/bin"]`, for a bare
         name with no `PATH` in the child's environment (the default).
      2. `proc.start "jq": not found on the child's PATH`.
      3. `proc.start "/opt/x": not found`, for a path with a `/` that does
         not exist.
      4. `proc.start "/opt/x": permission denied (EACCES)`, for a file that
         is not executable, a folder, or a path through a folder that the
         program may not search.
      5. `proc.start "/opt/x": the file exists, but the interpreter it
         names was not found`, for a script whose `#!` line, or a binary
         whose loader, names a missing file.
      6. `proc.start "/bin/pwd": cwd: missing or not a directory`, for a
         `cwd:` that does not exist, is not a folder, or is empty.
      7. `proc.start "/bin/pwd": cwd: permission denied (EACCES)`.
   2. The message never holds an argument or an `env:` value, since either
      can hold a secret. It holds the path as given.
   3. Any other failure stays "I/O failed": a NUL, a path that ends in `/`,
      a bad `env:` or `unset:` entry, and an OS error with no fix in the
      program. The empty path is "the path is empty" (S1-01), and a
      narrowing's refusal stays "permission denied".
   4. Each error's `kind` (S1-01) is the cause's, as it was before the
      message named it: `notFound` for items 1-3, 5 and 6, `permission`
      for items 4 and 7, `sandbox` for a narrowing's refusal. A bare name
      also finds `PATH` with `inherit: ["PATH"]` (needs `env`).
   5. Linux native and node give the same bytes (tests/proc_env.rs,
      `a_failed_start_names_the_executable_and_the_cause`). The macOS C,
      src/runtime-io.c, has the same checks, and src/runtime-io-macos.ll
      is regenerated from it.

## Running a program for its output

Source: a downstream project's report of friction with the stdlib. Every
caller in one downstream project wrote the same loop:
`proc.start`, read `p.stdout` until its end with a per-read
`timeout_ms:`, `wait`, `close`, and kill, wait and close again on a
timeout. Review found two faults in that loop: a per-read timeout is not a
deadline, so a child that trickles output runs past it, and standard error
went unread, so a child that wrote more than a pipe holds to it blocked
until the timeout. Native and node behave the same.

1. `out <= proc.output(path, args: [...], timeout_ms: t)` yields
   `ProcessOutput | IoError`. `ProcessOutput` is a builtin struct with
   `status: int` (the exit status, or 128 plus the signal number, as
   `p.wait()` gives it), `stdout: Bytes` and `stderr: Bytes`.
   1. A program may build one, as a test's fake does, with its fields in
      any order, natively and on node.
   2. A node library (`lsc build --target node` without `--main`) holds
      no `proc`, and its runtime cannot build a `ProcessOutput`, so a
      `ProcessOutput(...)` literal in its code fails to compile:
      ``` `ProcessOutput(...)` in a node library (a build without `--main`): not yet on the node target ```.
      Before, it compiled and then failed with "internal error: a library
      holds no capability" when an export reached it. A library that only
      calls `proc.output` from `main`, which a library never runs, still
      builds.
2. The labels follow the path, each at most once and in any order, as
   `proc.start`'s do (S1-11): `args:`, `env:`, `inherit:`, `unset:`,
   `cwd:`, `input:`, `timeout_ms:`, `max_bytes:`, `group:` (S1-13, item
   5.6), `contain:` (item 5.8), `nice:`, `stop_grace_ms:` (item
   5.10). Their values run in
   the order written, as a struct literal's fields do.
   1. `args:` and `timeout_ms:` are required. A deadline is required
      because a child that never ends would otherwise hold the call
      forever.
   2. `env:`, `inherit:`, `unset:` and `cwd:` mean what they mean for
      `proc.start`, with the same defaults: the child gets only `env:`,
      unless `inherit:` (which needs `env`) is given. `inherit:` takes a
      bool or a `List<str>` of names, an allowlist, with
      `proc.start`'s rules: a literal entry must be a name, not
      `NAME=value`, and a list refuses `unset:`. A value that is not
      exactly a `bool` or a `List<str>`, such as a
      `bool | List<str>`, is refused with `proc.start`'s message:
      narrow it first and make the call in each branch, so `unset:`
      beside it is never dropped.
   3. `input: Bytes` is the child's whole standard input, written while
      the outputs are read, then closed. Without it, the child's
      standard input is closed at once. A child that exits without reading
      all of it is not an error, as `head` may; a write still unfinished
      at the deadline is a timeout.
   4. `max_bytes: n`, default 16 MiB (16,777,216), caps each of standard
      output and standard error.
   5. `timeout_ms:` and `max_bytes:` must each be at least 1. A literal
      below 1 fails to compile (``` `proc.output`'s `timeout_ms:` must be
      at least 1 ```); any other value below 1 yields
      `IoError("timeout_ms must be at least 1")` or
      `IoError("max_bytes must be at least 1")`, of kind `"invalid"`, and
      starts no child.
   6. Design choice: `input:`, not `stdin:`. On `proc.start`, `stdin:`
      names a file or takes a Stream; reusing the label for bytes would
      give one word a third type. `stdin:` on `proc.output` is a compile
      error that says to write `input:`.
3. Both output streams are read concurrently. Without a positive grace,
   the call reads standard output and a task reads standard error; with
   a positive grace, each stream has its own reader task (item 4.1).
   Either way a child that fills one pipe while the program reads the
   other never blocks.
4. `timeout_ms:` bounds normal collection, from before the start to the
   last wait (a positive stop grace, item 5.10, extends cleanup before
   the call returns): each read, and the last wait, `p.wait(timeout_ms:)`, waits
   only for what is left. A child that closes both pipes but keeps running
   is killed when that wait times out.
   1. Without a grace the call keeps no watchdog task and no polling
      timer. It starts two tasks: one reads standard error, and one
      writes `input:` and then closes the child's standard input
      (without `input:`, it only closes it). The call reads standard
      output itself. With `stop_grace_ms:` above 0 (item 5.10), the call
      starts three more tasks: `graceStop`, which makes the call's one
      stop and times its grace; `graceCut`, which says when that grace
      has run out, so that the call stops whatever part still runs; and
      one that reads standard output.
   2. Each timed read, the write and the last wait carry their own
      deadline: natively the I/O thread holds it with the request, and on
      node each arms a host timer while it waits and stops it when it
      ends.
   3. So a call that succeeds costs about what a hand-written
      `proc.start`, read loop and `p.wait()` cost (tests/proc_output.rs
      measures it against `proc.start` and `p.wait()`). An earlier draft
      polled a watchdog task every 10 ms and joined it on success, which
      doubled a short helper's time natively and made it ten times slower
      on node.
5. The errors, each with its `kind` (S1-01):
   1. Past the deadline: `IoError("timed out")`, of kind `"timedOut"`.
   2. More than `max_bytes` from either stream:
      `IoError("output too large")`, of kind `"tooLarge"`.
   3. A failed start: the error `proc.start` gives, such as "I/O failed"
      for a missing program or "permission denied" under `proc.only`.
   4. A failed read: that read's error.
   5. In each case but a failed start, the child is killed (SIGKILL, or
      SIGTERM and then SIGKILL after the grace with `stop_grace_ms:`,
      item 5.10), waited and closed before the call returns.
   6. Only the child is killed, as with `p.kill()`. A grandchild that the
      child starts in the background and that keeps the pipes, as in
      `sh -c "sleep 30 & echo started"`, holds the call until the
      deadline, or with `stop_grace_ms: n` until `n` ms past the
      SIGTERM of the call's stop: the call yields "timed out" (or the
      failure that stopped it), the child's own output is
      lost, and the grandchild outlives the call (its parent is then
      init). Redirect a background command's output
      (`sleep 30 >/dev/null 2>&1 &`), so the pipes end when the child
      does, or give `group: true` (S1-13, native only), or, where a
      grandchild may `setsid`, `contain: true` (item 8, Linux only).
      1. `group: bool`, default `false`, starts the child as
         `proc.start(..., group: true)` does, leading a process group of
         its own, and each kill above is `p.killGroup(force: true)`, or
         with `stop_grace_ms:` a `p.killGroup(force: false)` followed by
         `p.killGroup(force: true)` once the whole grace has passed: the
         grandchild dies with the child, the pipes end, and the call
         returns at its deadline, or, after any stop it makes (a timeout,
         too much output or a failed read), a graced group call waits out
         the whole grace before returning. A task stopped during the call
         (docs/m7-tasks.md, "Cancellation (S1-13)") kills the group too.
      2. Decided (the maintainers' ruling, Nov 3 2026, for RC2): `group:`
         stays opt-in until node has `group:` (S2-03), although S1-13's
         scope says a timeout or a stop kills the whole group. The reason
         is C7: node has no groups yet (item 3), so a default of `true`
         would kill a grandchild natively and leave it running on node, a
         silent difference that C7 forbids, and refusing every node
         `proc.output` instead would break them all. A second reason: the
         child in its own group no longer gets the terminal's ^C with
         this program. Once node has `group:` (S2-03), making it the
         default is one line (`parser::proc_output_default`), to be
         weighed then against that ^C.
      3. Node has no `proc.start(..., group:)` or `p.killGroup()` yet
         (S2-03). Node refuses any `proc.output` call whose `group:` is not
         the literal `false` where it is written (compiler/lsc/js.lsc,
         `jsFlaggedOutput`):
         ``` `proc.output` with `group:`: not yet on the node target ```.
         Node's `detached:` starts a child in a new session, which is not
         a process group of this session. The hidden `proc` module links
         unchanged across all programs; node codegen (`isHiddenProcOutput`
         in compiler/lsc/js_gen.lsc) allows `group: call.group` and lowers
         `killGroup` inside that module alone.
   7. `unset:` reaches `proc.start` with and without `cwd:`, so a name
      that `proc.start` refuses (`"A=B"`) fails the same way in both.
   8. `contain: bool`, default `false`, starts
      the child as `proc.start(..., contain: true)` does (item 3.5 of
      "Process groups"): the child and everything it starts, by any
      route, `setsid` and nested groups included, are in a cgroup of
      their own, on Linux.
      1. Each kill above is `p.killTree(force: true)`, which no
         `setsid` grandchild escapes; one that fails falls back to the
         kill `group:` gives. A grandchild that holds the pipes dies, so
         the call returns at its deadline.
      2. Before the call returns, by any road (a status, a timeout, too
         much output or a failed read), whatever still runs in the
         containment is killed and waited for, so nothing the child
         started runs after the call: a daemon the child left running
         ends with it (the call is the operation, and no
         handle is left to end it later). The wait takes up to 5 s past
         the deadline; a tree that has not ended then, such as a member
         stuck in the kernel, makes the call fail with
         `TimedOutError("timed out: something the child started still
         ran 5000 ms after it was killed")`, whatever else it met.
      3. A task stopped during the call kills the tree, as a stop kills
         any contained child (item 3.5.9), and does not wait for it.
      4. Where the system can't hold the tree, the call gives
         `proc.start`'s `UnsupportedError` and starts nothing. On
         `--target node`, `contain:` other than the literal `false` is a
         compile error at the call:
         ``` `proc.output` with `contain:` is native only: node has no cgroups, so it cannot hold everything a child starts ```.
         The hidden `proc` module links unchanged across all programs;
         node codegen (`isHiddenProcOutput` in compiler/lsc/js_gen.lsc)
         allows `contain: call.contain` and lowers its unreachable
         `killTree` and `waitTree` calls inside that module alone.
      5. It stays opt-in: making it the default is a later step, once
         every CI host can hold it.
   9. `nice: int | null`, default `null`,
      starts the child at that nice value, as `proc.start(..., nice: n)`
      does (`lsc doc processes`, item 1.7): set in the child before it
      runs, absolute, -20 to 19; a value below this program's needs
      privilege and is otherwise a `PermissionError` that starts
      nothing. On `--target node`, `nice:` other than the literal `null`
      is a compile error at the call; node codegen allows the hidden
      `proc` module's forwarded `nice: call.nice`.
   10. `stop_grace_ms: int`, default `0`,
      makes each kill above SIGTERM first, then SIGKILL once `n` ms have
      passed while the child runs (with `group:`, after the whole
      grace), as `proc.start(..., stop_grace_ms: n)` does (`lsc doc
      processes`, item 1.10): 0 to 600000, and a positive grace beside
      `contain: true` is an `UnsupportedError` that starts nothing. On
      `--target node`, `stop_grace_ms:` other than the literal `0` is a
      compile error at the call; node codegen allows the hidden `proc`
      module's forwarded `stop_grace_ms: call.stop_grace_ms`.
6. It needs `proc`, and `env` with an `inherit:` that is not the literal
   `false`. It waits, so it takes `<=` or `await`. It does not need
   `clock` or `task`, although it keeps a deadline and starts tasks: those
   are parts of the operation, as a timed read's clock is, and reach no
   authority beyond the child.
7. Each misuse fails to compile with what to write instead:
   ``` `proc.output` needs a deadline for normal collection, `timeout_ms: n` ```,
   ``` `proc.output` takes the child's standard input as `input:` Bytes, ... ```,
   ``` `proc.output` captures standard output and error itself, so it takes no `stdout:`; ... ```,
   ``` `proc.output` with `inherit:` needs `env`; `main` does not hold it ```,
   and a type error on a label names what the label takes, as in
   ``help: `input:` takes Bytes, the child's whole standard input: write `input: text.bytes()` ``.
8. Implementation: `proc.output` is LightScript, the hidden module
   `src/proc_output.lsc`, which `src/modules.rs` links into a program that
   calls it, as `src/ed25519.lsc` is for `ed25519`. The parser fills every
   label left out (`parser::PROC_OUTPUT_LABELS`); the linker turns the call
   into one of the module's `output` (no `inherit:`) or `outputInherited`
   (with `env`), on one `OutputCall` literal whose fields are the operands
   in the order written (`check::written_order`), so they run in that
   order on every back end and in a `task` too. The checker holds an
   `inherit:` operand to `proc.start`'s rules (`check::output_inherit`):
   exactly a `bool` or a `List<str>`, and a list without `unset:`. Only that module's functions may use `clock` and `task`
   without their callers holding them (`check/capabilities.rs`); on node,
   the entry grants the `clock` root for it (`jsgen/entry.rs`).
   1. lsc, the self-hosted front end, carries src/proc_output.lsc
      (compiler/lsc/carried.lsc) and links it as it links
      src/ed25519.lsc (compiler/lsc/modules.lsc, `hiddenModules` and
      `procOutput`): it rewrites the call to `output` or
      `outputInherited` on one `OutputCall` literal in the order written,
      lets the module's functions use `clock` and `task`, grants node's
      `clock` root, and names `proc.output` in the module's errors, with
      the Rust lsc's help line under each label's misuse (compiler/lsc/typer.lsc).
      Its parser reads `proc.output` as the Rust lsc's does (the same tree, with
      every default filled, and the same error and help line for each
      misuse). The module reads an `IoError`'s `kind`, which lsc's
      `IoError` has (`linksProcOutput`), so `lsc --check` says what the Rust `lsc
      check` said of each probe; a native build for x86_64 Linux, plain
      or `--scheduled`, runs as the Rust lsc's does; and `lsc --target node`
      builds the module's `ProcessOutput(...)` and `IoError(...)`
      literals with the Rust lsc's `$processOutputMake` and `$ioErrorMake`. A
      node library build stands aside at `ProcessOutput(...)`, as the Rust lsc
      refuses it there, and lsc's arm64 macOS build still refuses the
      capability `proc` (N5). The probes are
      tests/compiler_lsc_n7/probes/proc-output*.lsc
      (tests/compiler_lsc_n6.rs, and n7.rs's `lsc_links_proc_output`).
   2. The parser reads every `proc.output(` as this call, before names
      are resolved, so a local named `proc` cannot call a method named
      `output`: `proc.output(2)` on a local fails with
      ``` `proc.output` needs the program's arguments, `args: [...]` ```.
      Rename the local.
9. Tests: tests/proc_output.rs, natively, on node and on node poisoned
   (status, output, error, `input:`, `cwd:`, `env:`, `inherit:` and
   `unset:` with and without `cwd:`; a megabyte of standard error before
   standard output and a megabyte through `cat`; a trickling child, a
   child that closes its pipes and keeps running, and a killed child that
   never reaches its next command, all timed out; a child that leaves a
   grandchild on the pipes, and one whose grandchild's output is
   redirected; natively, `group: true` with a grandchild on the pipes,
   which dies at the deadline, and on node, the refusal of a `group:`
   that is not the literal `false`; `max_bytes:` on each stream and at
   the boundary; a `timeout_ms:` or `max_bytes:` below 1; `proc.only`; calls from several
   tasks at once and from an imported module; `p.wait(timeout_ms:)`; the
   success path's time against `proc.start` and `p.wait()`; each misuse's
   message; `input:` that the child exits without reading, which gives
   its status and not EPIPE; `input:` still unwritten at the deadline,
   which times out and kills the child; three hundred failed calls under
   a low open-file limit, then one that succeeds, with no zombie left; a
   `ProcessOutput` literal with its fields out of order; a node library
   that builds one). They pass natively on macOS (arm64) and on Linux
   (x86_64), where `lsc_process_wait_timeout` is runtime/processes.lsc's,
   and on node on both.
10. Follow-ups, not done here:
    1. Give node `group:` (S2-03), then `proc.output`'s `group:` there
       (item 5.6.3). S1-13 gave native `group:`, which kills the whole
       process group, but a timeout or too much output still loses what
       was read so far. The downstream helpers that kill a group and keep
       partial output (tools/testrunner/core.lsc `execute` and `capture`) can move to `proc.output` only
       with a way to keep partial output (flags, or an error that carries
       the bytes).
    2. lsc compiling `proc.output` on arm64 macOS (item 8.1): lsc
       links src/proc_output.lsc on x86_64 Linux and node; its arm64
       macOS build refuses the capability `proc` until N5 lowers
       `proc.start` there.

```
fn main[proc, log]() -> null | IoError:
  out <= proc.output("/usr/bin/git", args: ["rev-parse", "HEAD"], env: ["PATH=/usr/bin:/bin"], timeout_ms: 10000)
  o = out!
  if o.status != 0: return IoError(message: "git failed")
  head = o.stdout.text()
  if head is str: log(head.trim())
  null
```

## Ports from bash

Each item closes part of
#326. Native and
node behave the same; tests/proc_env.rs runs each on both.

1. `env.list() -> List<str>` returns every `NAME=value` entry of the
   program's environment, under `env`, in the environment's order. It
   does not wait. Native keeps a repeated name; node holds one value per
   name, the first.
   `for entry in env.list(): print(entry)`.
2. `proc.start` takes three more optional labels: `inherit: bool`,
   `unset: List<str>` and `cwd: str`. Each label may be left out, as
   `env:` and `detach:` may. Since S1-11 every `proc.start` label may come
   in any order after the path; `docs/reference.md`, "Capabilities", has
   the table of labels and their defaults.
3. `inherit: true` gives the child this program's environment, minus each
   name in `unset:`, with each `env:` entry replacing the inherited entries
   of its name, and then the `env:` entries in order. `inherit:` needs `env`
   as well as `proc`, since the environment can hold tokens:
   ``` `proc.start` with `inherit:` needs `env`; `main` does not hold it ```.
   The default stays `inherit: false`, so `env:` alone is still the whole
   environment. A name in `unset:` that is empty or holds `=` or NUL,
   built at run time, gives an `IoError` of kind `invalid` that names it,
   ``unset: "A=B" is not a variable name``, before anything starts and
   before any other check of the call. Without `inherit:`, `unset:`
   changes nothing.
   `proc.start("/usr/bin/env", args: [], env: ["LANG=C"], inherit: true, unset: ["AWS_PROFILE"])`.
   1. S1-11: `inherit:` also takes a `List<str>` of names, an
      allowlist: the child gets this program's value of each name listed
      that is set, then the `env:` entries, which replace one of the same
      name. `proc.start("make", args: [], inherit: ["HOME", "PATH"], env: ["LANG=C"])`.
      It needs `env`, as `inherit: true` does. A literal name with `=` or
      an empty one is a compile error that says what to write; any other
      such name gives kind `invalid`,
      ``inherit: "A=B" is not a variable name``, as one in `unset:` does. A list
      refuses a nonempty `unset:` at compile time: leave the name out of
      the list instead. Natively, the C runtime and runtime/processes.lsc
      take the list in `unset:`'s place, with `inherit:` mode 2, so their
      signatures stay as they were. On node, `$procStartOp` takes the list
      in `inherit:`'s own place and tells it from a bool by its type.
4. `cwd: path` starts the child in that folder
   (`posix_spawn_file_actions_addchdir_np`; libuv's `cwd` on node). A
   relative folder is relative to this program's working directory. A
   folder that does not exist, or the empty string, yields
   `proc.start "<path>": cwd: missing or not a directory` ("Processes"
   item 5); `cwd: null`, the default, keeps this program's working
   directory.
   `proc.start("/bin/pwd", args: [], cwd: "/tmp")`.
5. A bare name, nonempty with no `/`, is looked up on the child's `PATH`,
   as `execvp` does: the `PATH` that `env:` gives, or the inherited one.
   `proc.start("jq", args: [".a"], inherit: true)`.
   1. The program's own `PATH` is never read for the lookup: without a
      `PATH` in the child's environment, the name is not found. So a bare
      name needs no capability beyond `proc`, and `inherit:` stays the one
      way the parent's environment reaches a child.
   2. Unlike `execvp`, an empty or relative `PATH` entry is skipped, since
      it would search the working directory, and a candidate must be a
      regular file, after links, that the program may execute.
   3. A name that is not found yields `proc.start "<name>": not found on
      the child's PATH`; with no `PATH` in the child's environment, the
      message says so and gives the fix ("Processes" item 5). The child's
      `argv[0]` is the name as given.
   4. `proc.only(p)` holds a bare name when `p` is the name itself or the
      file that the lookup found. `proc.only("/usr/bin/jq")` holds
      `proc.start("jq", ...)` only when the lookup finds `/usr/bin/jq`.
   5. Design choice: the lookup is not behind a separate flag. Before
      this, a bare name always yielded "I/O failed", so no working program
      changes meaning, and a path with a `/` is never looked up on `PATH`.
6. `stdio.error.write(b: Bytes)` writes the bytes to standard error
   unchanged, with no newline, under `stdio.error`, as `log.error` writes a
   line: after standard output is flushed, and with no printed line inside
   them. `_ <= stdio.error.write(chunk)` passes a child's standard error
   through (a byte write of `log` until step B of the
   infallible-log-writes design).
7. Node on macOS: CoreFoundation sets `__CF_USER_TEXT_ENCODING` in node's
   own environment when node starts, so `env.list()`, `env.get` and
   `inherit: true` there see the value it set, which native does not.

## Redirects, process groups and background children (task 1973)

Source: task 1973 part B. `bench/corpus/verify/common.sh` (a wall-clock
supervisor that kills a whole process tree on timeout), `verify/lsc.sh` and
`apps/replay/bin/host.sh` (`<`, `>`, `>>` and `2>`) need these. Native
only: on `--target node`, each new label and `killGroup` is a compile
error that names it.

1. `proc.start` takes five more optional labels: `stdin: str` (or a
   `Stream`: `lsc doc processes`, item 1.8),
   `stdout: str`, `stderr: str`, `append: bool` and `group: bool`.
   Each may be left out, as the earlier labels may. They were fixed in
   this order, after `cwd:`, by the maintainers' ruling of 11:40 UTC
   Oct 7; since S1-11 every label may come in any order. The parser still
   fills the operands in that order, but each back end computes the values
   in the order written (`check::written_order`).
2. Redirects. `stdin:` names a file that the child reads as its standard
   input, or gives it a Stream this program holds (item 1.8 of `lsc doc
   processes`); `stdout:` and `stderr:` name a file that receives that
   stream.
   1. `null`, the default, keeps the pipe: `p.stdin`, `p.stdout` and
      `p.stderr` stay usable `Stream`s.
   2. `append: false`, the default, creates or truncates each `stdout:` and
      `stderr:` file (`>`); `append: true` creates or appends (`>>`). The
      new file's mode is `0o666` minus the umask, as the shell's.
   3. A redirected stream on `p` reads `End` (`null`) at once, and a write
      to a redirected `p.stdin` yields `IoError`.
   4. The path `"/dev/null"` needs only `proc`. Any other path needs `fs`
      as well: `fs.read` for `stdin:`, and `fs.write` for `stdout:` and
      `stderr:`. Without it, compilation fails:
      ``` `proc.start` with `stdout:` or `stderr:` needs `fs.write`; `main` does not hold it ```.
      Only a `"/dev/null"` literal skips the requirement; a computed path
      always needs `fs`.
   5. Each path is checked as the fs calls check theirs, with the same
      messages. Under `fs.under`, the parent is resolved and checked, and a
      path outside the narrowing yields `IoError("permission denied")`. A
      `stdout:` or `stderr:` file never follows a link at its last
      component (`is a symbolic link`), as `fs.writeText`; a `stdin:` file
      follows one, and under `fs.under` the fully resolved path is checked
      again, as `fs.list`'s is, and opened as `fs.readBytes` opens it,
      from a directory reached with no link followed (one `openat2`, or
      where that fails one directory at a time from the root, each with
      `O_NOFOLLOW`: docs/m11-files.md, "Narrowing", item 5), so a
      directory swapped for a link after the check is not followed. A missing `stdin:` file is `not found`.
   6. Each file is opened by this program before the child starts, so a
      relative path is relative to this program's working directory, never
      to `cwd:`. If one cannot be opened, no child starts.
   7. To send both streams to one file, as `>>log 2>&1` does, name it in
      both with `append: true`: each write then lands at the end. With
      `append: false`, the two would overwrite each other.
   8. A detached child (`detach: true`) gets its redirects too, in place of
      `/dev/null`.
   `proc.start(bin, args: [], stdout: "/dev/null", stderr: "/dev/null")`.
   `proc.start("/bin/sh", args: ["-c", "make"], stdout: log, stderr: log, append: true)`.
3. Process groups. `group: true` starts the child in a new process group
   whose id is its pid (`POSIX_SPAWN_SETPGROUP`, which is `setpgid(0, 0)`
   in the child before it executes). A detached child's new session is
   already a new group.
   1. `now p.killGroup()` sends SIGTERM to every process in that group
      (`kill(-pid, SIGTERM)`), grandchildren included;
      `now p.killGroup(force: true)` sends SIGKILL. Like `kill`, it does
      not wait, and needs `now`.
   2. For a child started without `group:`, `detach:`, `session:` or
      `pty:`, `killGroup` does nothing: the child is in this program's group,
      which it must not signal. Use `kill` for it.
      1. `session: true` starts the child in a new session, which it
         leads, so `killGroup` signals that session's group. It runs natively on Linux and macOS
         (tests/proc_session).
   3. Unlike `kill`, `killGroup` still signals after the child itself has
      exited, since the group lives on while any member does and a
      supervisor must stop what is left (`common.sh` does). A child
      started with `group:`, `session:` or `pty:` that has exited stays a
      zombie until its `Process` is released, so its pid, which is the group's
      id, is no other process's while `p` can still signal it: the signal
      reaches what is left of that group, or, once every member is gone,
      no process. Its `p.wait()` and `p.tryWait()` still
      give its status as it exits; `proc.alive(p.pid)` reads `true` until
      `p` is released, as for any zombie. A detached child is reaped as
      it exits, so once its group is empty, its id could be reused after
      the pid space wraps, as with `kill -- -pgid` in the shell.
      1. `n <= p.groupSize()` tells a stop when that group is empty: it
         counts the group's processes that have not ended, zombies not
         counted (the exited leader's included; a process whose leader
         thread alone has exited runs on and counts), so a stop sends
         TERM, waits while the count is above 0 up to its grace, and
         then sends `killGroup(force: true)` whatever the count: it
         reaches nothing in an empty group, and catches a member that
         joined by `setpgid` behind the scan.
         It is best-effort: a member that forks its successor and exits
         while the scan runs can be missed, so the runtime answers 0
         only after three scans in a row read 0, and a 0 means "no
         member seen", not proof; the KILL after it is what ends such
         a member. Where the exact answer matters, start the child with
         `contain: true` and wait with `p.waitTree` (item 5). It is
         read from `/proc` on Linux and sysctl
         `KERN_PROC_PGRP` on macOS, and it needs no capability beyond
         holding `p`. It gives `UnsupportedError` saying why, never a
         short count, for a child that leads no group this program
         holds (started without `group:`, `session:` or `pty:`, or with
         `detach: true`), for a `/proc` of another PID namespace, for a
         mountinfo that shows no single `/proc` mount on top, and for a
         `/proc` mounted with `hidepid=` other than `0` or `off`. The one
         exception: the mode is `1`, `2`, `noaccess` or `invisible` (not
         `ptraceable`), gid_map is the full identity map
         `0 0 4294967295`, or there is none (a kernel without user
         namespaces), and the program holds the mount's `gid=`
         group (0 when none is named) as its filesystem group or a
         supplementary one. Native only: `--target node` refuses it.
   4. `group:` needs no capability beyond `proc`.
   ```
   p <= proc.start("/bin/sh", args: ["-c", script], group: true)
   ...
   now p.killGroup()
   ```
   5. Containment. A process
      group is not a tree: a nested `group:` or `session:`, a shell's job
      control or a daemon's `setsid` leaves it, so `killGroup` misses
      what such a child starts, and a crash of a middle process skips its
      own cleanup. `contain: true` holds the whole tree on Linux.
      1. The runtime makes `lsc-<pid>-<n>` in this program's cgroup v2
         (the `0::` line of /proc/self/cgroup, under /sys/fs/cgroup) and
         starts the child in it with clone3 and CLONE_INTO_CGROUP, so the
         child never runs outside it. A name that exists already, a
         leftover of a process that had this pid, is never adopted: the
         start takes the next `n`.
      2. `now p.killTree(force: true)!` writes `1` to its `cgroup.kill`
         (Linux 5.14), which SIGKILLs every process in it and in every
         cgroup below it, forks included, and signals no pid. Then it
         sends SIGKILL by the walk below to each member still listed:
         Linux 6.8.0-146, on two build hosts, sends `cgroup.kill`'s
         SIGKILL to a process's first thread alone, so a process whose
         first thread has exited while others run survives it, and a
         pidfd's signal reaches the whole process. Such a survivor can
         fork while the walk runs, so the walk goes again until a pass
         finds no member it had not signalled, 16 passes at most.
         Once `cgroup.kill` has taken the write, an error the walk meets
         does not fail the call: the kernel's kill is the containment's.
         `now p.killTree()!` sends SIGTERM by pidfd to each pid that
         `cgroup.procs` lists, of the containment and of each cgroup
         below it, found by listing folders, and only to a pid that a
         later read still lists, so no process that took a pid
         meanwhile is signalled. A `0` line, a member in another pid
         namespace, is skipped. The walk opens the pidfds in batches of
         256 at most, each checked and closed before the next, and ends
         a batch early where the program may open no more files, so a
         containment of any size needs a few descriptors. It goes
         32 levels of cgroups below the containment's own at most;
         `cgroup.kill` reaches every level. Neither waits; each gives
         `null | IoError`, whose error cannot be dropped, and needs `now`.
      3. `r <= p.waitTree(timeout_ms: t)` gives `null` once
         `cgroup.events` reads `populated 0` (zombies don't count), woken
         by the readiness thread's epoll on that file, which signals a
         change as EPOLLPRI; or `TimedOutError` past `t` milliseconds,
         with the containment running on. `timeout_ms:` is required.
      4. A contained child's own `contain: true` makes a containment
         inside the outer one: the outer `killTree`, either form, reaches
         it.
      5. Releasing `p` removes the containment's folders, deepest first,
         when nothing runs in it. One still running keeps them, and its
         path joins the program's leftovers:
         each later contained start, and each release of a containment,
         looks at the first 64 leftovers, removes those whose trees have
         ended, and puts the rest at the end of the list. So a long-lived
         program that lets running containments go keeps one folder for
         each while its tree runs; once the tree has ended, the folder
         goes within the program's next starts and releases, one of them
         for every 64 leftovers. tests/proc_contain.rs measures it: 80 containments
         let go while they run keep 80 folders, still 80 once they have
         ended, and none after one more start and its release. At the
         program's end, the containments it still holds and the ended
         leftovers go where nothing runs in them, and a later contained
         start in the same cgroup removes the empty `lsc-<pid>-<n>`
         folders of a pid that no longer lives and whose holder's lock
         is free; what still runs stays, and a manager that removes a
         unit's cgroup tree when the unit stops takes it then. Each
         leftover holds its folder's path and 16 bytes, and no
         descriptor.
      6. Where it can't hold, the start gives `UnsupportedError`, names
         the cause and the fix, and starts nothing: no cgroup v2; a
         cgroup outside this program's cgroup namespace, which
         /proc/self/cgroup names with a `/..`; a cgroup folder, or
         its `cgroup.procs`, that this user can't write (run under a unit
         or scope with `Delegate=yes`, such as `systemd-run --user
         --scope -p Delegate=yes ...`); no `cgroup.kill` (Linux 5.14); a
         clone3 that refuses CLONE_INTO_CGROUP (Linux 5.7, or a seccomp
         filter), or that its new cgroup refuses (EACCES; EBUSY, for
         controllers enabled in the new cgroup's own
         `cgroup.subtree_control`; EOPNOTSUPP; each named); or macOS,
         which gives a program no cgroups, and whose kqueue cannot follow
         forks since 10.5. `confine:`'s seccomp filter allows clone3, so a
         confined start may be contained too. A written `confine: null`
         beside `contain:` is the error it is without `contain:`. A start
         that fails after its child began, as on a pipe end that can't be
         made nonblocking, kills the child's whole tree, or, where
         the containment's `cgroup.kill` can't be opened or written, each
         of its members by pidfd, the child among them.
      7. Its limits. A SIGKILL of this program itself leaves the
         containment running: only this program's own containment (its
         caller's `contain:`, or the unit that started it) covers that.
         A process of this user may move itself out of the cgroup on
         purpose; `confine:` without write access to /sys/fs/cgroup
         stops that. A writable scope without
         `Delegate=yes` passes the check, but systemd may move or trim
         what is under it.
      8. On `--target node`, `contain:` other than the literal `false`,
         `killTree` and `waitTree` are compile errors that name the gap,
         `proc.output`'s `contain:` too.
      9. A task asked to stop kills the tree of each contained child it
         started, but a detached one, as it kills a group: from the
         readiness thread's next pass, or at once when the stopping task
         lets the Process go first, while the containment is still open.
         A contained child that has ended stays on the children's list,
         as a group leader does, until its Process is released, so the
         stop still reaches its tree, as a grandchild that holds its
         pipes; its pid is never signalled after its reap. The stop does
         not wait for the tree to settle.
      10. `proc.output(..., contain: true)` ("Running a program for
          its output", item 5.8) starts the child contained, kills the
          tree on a timeout or too much output, and returns once nothing
          in it runs, whatever happened, killing what the child left
          running.
      ```
      p <= proc.start(wrapper, args: [job], contain: true)
      if p is UnsupportedError:
        log.error("no containment here: " + p.message)
      ...
      now p.kill()
      _ <= p.wait(timeout_ms: grace)
      now p.killTree(force: true)!
      p.waitTree(timeout_ms: t).await!
      ```
4. This program's pid and umask (task 1973 part C). Both need `proc`, and
   nothing else; neither waits, so neither takes `<=`. Unlike the labels
   above, both also run on `--target node`. Item 7, its core dumps, is
   native only.
   1. `proc.selfPid() -> int` returns this program's pid (`getpid(2)`;
      node's `process.pid`). A lock file can store it, and a later run can
      test that pid with `kill -0` through `proc.start`. It was
      `proc.pid()` until S1-11, which renamed it so that `pid` names a
      child's: `p.pid` on a `Process` is the child's pid, the one
      `posix_spawn` gave (node's `child.pid`), and stays after the child
      ends. `proc.pid()` is a compile error, as every renamed spelling
      is, and `lsc fix` rewrites it. `selfPid` is the
      adopted name (the maintainers' ruling, November 2026;
      docs/reference.md, "Built-in errors").
      1. `proc.parentPid() -> int in 0..2147483647` returns this
         program's parent's pid (`getppid(2)`; node's `process.ppid`),
         read on each call: once the parent has ended, the process the
         program was given to (init, or a subreaper), never the old pid.
         On Linux, 0 means the parent is outside this process's pid
         namespace. Like `proc.selfPid()`, it needs `proc`, does not
         wait, and is allowed under a narrowing.
   2. `proc.umask(mask: int in 0..0o777) -> int` sets the file mode
      creation mask and returns the previous one (`umask(2)`; node's
      `process.umask`). The mask is process-wide: it applies to every file
      this program creates afterwards, a `stdout:` or `stderr:` redirect
      file included, and to every child it starts afterwards.
      1. Call `proc.umask` once, at the top of `main`, before any task,
         child or file.
      2. Never set it and then restore it, for example to read the current
         mask: in that window another task or child can take the temporary
         mask.
   3. A literal mask outside `0..0o777` is a compile error:
      ``` `proc.umask` mask must be in 0..511 ```. Any other mask must be
      proven in range, as the argument of an `int in 0..511` parameter
      must, since the language has no traps. A value read at run time
      takes a check first, such as
      `if m >= 0 and m <= 0o777: old = proc.umask(m)`.
   4. `proc.umask` needs `main`'s own, unnarrowed `proc`. Since the mask
      is process-wide, a `proc.only(path)` narrowing must not change it.
      1. Under a narrowing, at any depth, `proc.umask` returns -1 and
         changes nothing, natively and on node. So its result is
         `int in -1..511`.
      2. The check runs at run time: a function that lists `proc` cannot
         tell at compile time whether a caller narrowed it.
         `f[proc.only("/usr/bin/ssh")]()` hands `f` a narrowed `proc`.
      3. `proc.selfPid()` stays allowed under a narrowing.
   5. Without `proc`, compilation fails:
      ``` `proc.selfPid` needs `proc`; `main` does not hold it ```.
   6. `proc.alive(pid: int) -> bool` is
      whether a process has the id `pid`: `kill(pid, 0)`, which checks the
      pid and sends nothing, true when it succeeds or fails with `EPERM`
      (a process of another user), false for `ESRCH`. A pid outside
      1..2147483647 is false without a call, since kill would read 0, a
      negative pid or a wrapped one as a process group. Node calls the
      binding that `process.kill` calls, captured at load. It does not
      wait, needs `proc`, and is allowed under a narrowing, as
      `proc.selfPid()` is: it signals nothing. A child of the program's
      that has ended reads alive until it is reaped, as a zombie does.
      Native reaps it on the scheduler's 10 ms tick. Node reaps only
      while its event loop runs, and an idle scheduler blocks in
      `Atomics.wait`, so the first `proc.alive` that finds an own child
      not yet reaped marks it as `p.tryWait()` does: node's loop then
      runs at the next wait and reaps it. A loop that sleeps between
      checks ends on both targets; a single check right after the exit
      may read `true` on node and `false` natively (the window is
      documented, not closed: closing it would mean native reporting a
      reaped child alive until `wait`, or node reading `/proc` for
      zombies). Once `p.wait()` has returned the pid may be another
      process's, so a program watches its own child with `p.wait()`,
      and a pid file's process with `proc.alive`.
   7. `proc.disableCoreDumps() -> null | IoError` stops the kernel
      writing a core of the program, to a file or through a
      `core_pattern` pipe (docs/reference.md, "Processes", item 7). On
      Linux it marks the process not dumpable (`prctl(2)`,
      `PR_SET_DUMPABLE` 0), then sets RLIMIT_CORE, the core file size
      limit, soft and hard, to 1 byte with `prlimit64(2)` on this
      process: a limit of 0, as Python's
      `resource.setrlimit(resource.RLIMIT_CORE, (0, 0))` sets, stops a
      core file but not a pipe helper such as apport, which got the
      whole memory (found Nov 12), while 1 stops both. Where
      the hard limit is already 0 it stays 0. On macOS, with
      `setrlimit(2)`, the limit goes to 0, soft and hard; macOS has no
      pipe pattern. A credential-holding program calls it before it
      starts any child, so that neither it nor a child it starts
      afterwards (each inherits the limit) leaves a core with its
      memory, except a child that lowers its own limit to 0, or any
      child where the hard limit was 0, on a host whose pattern pipes
      (docs/reference.md, "Processes", item 7.2). It is the smallest
      authority that does this: one mark, one limit, never above 1 and
      the hard one only ever lowered, never a general `setrlimit` or
      `prctl`. An unprivileged process cannot raise its hard limit
      again, and the runtime never makes the process dumpable again, so
      it is for good.
      1. It does not wait, and needs `main`'s own, unnarrowed `proc`, as
         `proc.umask` does: the limit is process-wide. Under a
         `proc.only(path)` narrowing it changes nothing and gives
         `SandboxError("permission denied")`.
      2. A failed prctl or setrlimit gives its error. The runtime reads
         the limit back afterwards, so a call that an outer policy
         answers with success without making it is an error too, never
         a `null`; the dumpable mark's read-back (PR_GET_DUMPABLE) cannot
         tell a faked prctl from a real one.
         `lsc run --os-sandbox`'s seccomp filter allows prctl, and
         prlimit64 on the program's own process (pid 0, as the runtime
         calls it; without `proc` another pid is EPERM,
         runtime/sandbox.lsc), and Landlock does not cover resource limits.
      3. It is native only. Node has no setrlimit, so `--target node`
         refuses the call at compile time ("`proc.disableCoreDumps` is
         native only: node has no setrlimit call"), and a native
         `lsc run` of a program whose `// targets:` names node warns of
         it.
   8. `proc.sessionOf(pid: int) -> int | IoError` is the id of the
      session process `pid` belongs to: `getsid(2)`, system call 310 on
      macOS, 124 on x86_64 Linux and 156 on arm64 Linux, made directly
      as the runtime makes its other calls. macOS's ps prints every
      session as 0, so this is how a program there tells which session
      a process is in (a merge
      attempt's processes are the members of its session).
      1. `ESRCH`, no process with that pid, gives
         `NotFoundError("not found")`, and so does a pid outside
         1..2147483647, without a call: getsid(0) would answer for this
         process, and a larger value is no `pid_t`. Another error gives
         the system's. A zombie may give either its session or
         `notFound`, by system. On Linux, a process whose session's
         leader is outside this process's pid namespace gives 0: its
         session isn't visible here, and 0 names no session a program
         started, so a caller never takes it for one.
      2. It does not wait, needs `proc`, and is allowed under a
         narrowing, as `proc.alive` is: it signals nothing and changes
         nothing.
      3. It is native only. Node has no getsid, so `--target node`
         refuses the call at compile time ("`proc.sessionOf` is native
         only: node has no getsid call").
      4. `lsc doc` and the checker's help lines list it among `proc`'s
         operations, after `proc.alive`.
   9. `proc.sendSignal(p: Process, name) -> null | IoError` (for a child this
      program started) sends SIGHUP (`"hup"`) or SIGINT (`"int"`) to the
      child `p`. SIGTERM and SIGKILL stay `now p.kill()` and
      `now p.kill(force: true)`, one way each: `"term"` and `"kill"`
      fail to compile with that help.
      1. The check and the send are one critical section with the
         reaper: under the runtime's lock, as `p.kill()` takes it, the
         call sends only while the readiness thread has not reaped the
         child, so its pid is still the child's, running or a zombie.
         A check before a send, as `p.tryWait()` then
         `/bin/kill -s HUP <pid>`, leaves a window in which the child
         can end, be reaped and its pid be taken by an unrelated
         process, which then gets the signal. `lsc run` forwarded
         SIGHUP that way until a later part moved it to this
         call.
      2. `null` says the signal went to the child before its reap, not
         that the child still ran: one that has exited and is not yet
         reaped, a zombie, takes it and ignores it. A child that has
         been reaped (or lost) gets `NotFoundError("not found")` and
         nothing is sent. A child that leads a group (`group:` or
         `session:`) and has exited counts as ended, though its zombie
         keeps its pid until its `Process` is released. A kill(2) that
         fails, as EPERM for a child that changed its user, gives the
         system's error.
      3. It needs `proc` and does not wait. Under any narrowing of
         `proc` it sends nothing and gives
         `SandboxError("permission denied")`, as `proc.disableCoreDumps`
         does. The `Process` overload requires unnarrowed `proc`;
         signaling a `proc.Handle` uses `proc.signal`, narrowed with
         `proc.signal.user(name)` ("A process held by its identity",
         below).
      4. The name is a string literal, so the build knows the signal: a
         name it has not got, or one only known at run time, is a
         compile error that says what to write.
      5. Node behaves the same. Its runtime checks that it has not
         settled the child as reaped and sends with kill(2), on the one
         thread that also reaps, so no reap comes between the check and
         the send (compiler/lsc/carried/jsgen-runtime-proc.js,
         `$procSendSignal`). Node reaps every child that has ended
         before it runs their `exit` callbacks, one by one, so no task
         runs until the whole batch is delivered (`$sliceHold`,
         compiler/lsc/carried/jsgen-runtime-tasks.js): a task never
         sees a child reaped and not yet settled.
   ```
   old = proc.umask(0o077)
   print(proc.selfPid())
   print(proc.alive(proc.selfPid()))
   ```
5. Background children. No new form is needed: an ordinary child
   (without `detach:`) already runs in the background.
   1. `proc.start` returns as soon as the child starts. Other work, and
      other tasks, run while it runs; `status <= p.wait()` later yields its
      status, whenever the program asks.
   2. A child that is never waited does not hold the program: when `main`
      returns, the program ends and the child keeps running. Dropping `p`
      neither stops the child nor makes the program wait for it; the
      runtime reaps every child, so none stays a zombie while the program
      runs.
   3. A child that outlives its `Process` handle loses the pipes the
      handle held: its writes to standard output then fail (`SIGPIPE`), and
      its standard input reads end of file. Give such a child `stdout:`,
      `stderr:` and `stdin:` files (or `"/dev/null"`).
   4. `detach: true` remains for a child that must leave this program's
      session; it still cannot be waited.
   ```
   p <= proc.start("/bin/sh", args: ["-c", "sleep 5"], stdout: "/dev/null")
   ... other work ...
   status <= p.wait()
   ```
6. Tests: tests/proc_parent_pid.rs (`proc.parentPid()` against the shell
   that started the program, whole and narrowed, then against its new
   parent once that shell has ended, natively and on node),
   tests/proc_pid_umask.rs (part C: `proc.selfPid()` against the pid
   that the harness started, natively and on node; `proc.umask` against a
   new file's mode and a child's `umask`; the capability, literal and range
   errors; `proc.disableCoreDumps()` against a child's `ulimit -S -c` and
   `ulimit -H -c`, its refusal under `proc.only` and on node;
   `proc.sessionOf` against a session child's reparented grandchild in a
   group of its own, missing pids, `proc.only` and node's refusal),
   tests/proc_send_signal.rs (`proc.sendSignal` against a running child,
   a reaped one, a narrowing and a child reaped in a batch with another,
   natively and on node, each name, and, under strace, that no signal
   reaches the pid after the reap, where `/bin/kill` after `p.tryWait()`
   does), tests/proc_contain.rs (item 3.5: a test for each case of the containment design, a confined start, and the leak bound,
   forking survivor and open-file limit; on Linux
   they need a cgroup v2 this user can write, and say so and pass without
   one unless `LSC_REQUIRE_CGROUP=1`), src/check/m9_tests.rs (types,
   `now`, the capability for each redirect direction, label order) and
   tests/m9.rs (`killGroup` stops a
   grandchild that holds the child's output open; it leaves a child without
   a group alone; redirects truncate, append, read `End` and refuse a
   write; a redirect outside `fs.under` and a missing `stdin:` file are
   refused; a child runs while the program works and is waited later; a
   child never waited lets the program end; a dynamic detached wait is an
   `IoError`).

## A child on this program's terminal

Source: bash's `exec "$cli" "$@"`, which ends a downstream
project's interactive CLI wrappers.
Native and node share the terminal streams and status behaviour; a
signal a process sends during a terminal child differs, as item 5.4 says.

1. `proc.start` takes one more optional label, after `group:`:
   `terminal: bool`. `terminal: true` gives the child this program's own
   descriptors 0, 1 and 2, with no pipe and no copy in between: a terminal
   stays a terminal, a pipe a pipe, and a file a file.
   1. Native: the inherit file action (`posix_spawn_file_actions_addinherit_np`
      on macOS, `adddup2(fd, fd)` on Linux). Node: `stdio: "inherit"`.
   2. `status <= p.wait()` yields the child's status, or 128 plus the signal
      number for a signal death, as for any child. `main` can return it,
      after a range check:
      `if status >= 0 and status <= 255: status else: 1`.
   3. `p.stdin`, `p.stdout` and `p.stderr` are not pipes: each read and
      write yields `IoError`, as for a detached child.
   4. Before the child starts, native flushes libc's buffered output, so
      every earlier line of this program comes first. `print` writes
      directly.
2. `terminal:` needs `stdio` as well as `proc`: the child reads this
   program's standard input and writes its standard output, the authority
   that `stdio.input` and `stdio.output` hold. This is the rule by which
   `inherit:` needs `env`.
   ``` `proc.start` with `terminal:` needs `stdio`; `main` does not hold it ```.
   It needs no `fs`: no path is opened.
3. `terminal:` with any of `stdin:`, `stdout:` or `stderr:`, or with
   `detach:`, is a compile error, since the child's streams are this
   program's:
   ``` `proc.start` with `terminal:` cannot also take `stdin:`, `stdout:` or `stderr:` ```.
   Only a literal `false` (or no label) skips the check. `cwd:`, `env:`,
   `inherit:` and `group:` combine with it as usual.
4. Design choice: `terminal:` stays a label on a child, not an
   `execve`, and costs one waiting parent process. An exec replaces this
   program and skips its own shutdown (its other tasks, its Writers' held
   bytes, its cleanups). Now a program that wants that trade
   takes it explicitly with `proc.exec`, native only, which refuses while
   a cleanup is armed (docs/reference.md, "Processes", item 11); node's
   `process.execve` aborts the process on a failed exec (status 134, as
   the note on node's exit status below says), so node refuses
   `proc.exec` at compile time.
5. Ctrl-C and Ctrl-\, as system(3) does. The child stays in this
   program's process group, so a terminal's `SIGINT` or `SIGQUIT` reaches
   both. While any terminal child lives, from just before its start until
   it ends, this program ignores `SIGINT` and `SIGQUIT`, so the signal
   reaches only the child. The child starts with default dispositions
   (`posix_spawnattr_setsigdefault`; libuv on node), so an interactive CLI
   handles its own Ctrl-C, and the shell does not take the terminal back
   while the CLI runs.
   1. The program survives and gets the child's status: 130 when `SIGINT`
      ends the child, or the child's own code when it traps the signal.
   2. When the last terminal child ends, the old dispositions come back,
      before `p.wait()` completes. A later Ctrl-C acts as it did before.
   3. The ignore is process-wide, so every task of this program is
      covered, as every thread is under system(3). `SIGHUP` and `SIGTERM`
      are unchanged.
   4. With `signals`, `terminal:` suppresses the terminal's own `SIGINT`
      as an event, natively and on node: while a terminal child lives, a
      Ctrl-C belongs to the child, and `signals.next()` never sees it.
      A `SIGINT` that a process sends is ignored meanwhile too, as
      system(3) does, unless the program asked with
      `signals.capture("int")`: from that call on, natively on
      Linux, one a process sends (`kill`, the kernel's `si_code`
      `SI_USER` or below, where a terminal's is `SI_KERNEL`) is still the
      event `"int"`, so a program that wraps an interactive child can pass
      it on with `proc.sendSignal(p, "int")`. A `SIGQUIT`
      that a process sends is `"quit"` the same way once
      `signals.capture("quit")` has run, the capture being the asking. A
      `kill` of this program's whole process group reaches both: the child
      directly, and this program as an event, so a program that passes the
      event on may give the child a second one. macOS gives a terminal's signal and a `kill` the same
      siginfo (xnu's `pgsignal` and `kill` both end in `psignal`), so
      there both are ignored meanwhile; a sender that must reach the
      wrapper there sends `SIGTERM` or `SIGHUP`, and so does one on node,
      whose listener passes both by. Capture comes back in full when the
      last child ends. `SIGHUP` and `SIGTERM` still arrive as events
      meanwhile. `signals.stop()` ends event delivery at once; while a
      terminal child remains, `SIGINT` and a captured `SIGQUIT` are then
      ignored, and their default actions come back at the last reap, with
      a signal the program started with ignored, and a secret read's
      protection, kept.
   5. Native: `sigaction` with `SIG_IGN`, or on Linux, where the saved
      action is the `signals` capture and the program asked for the
      signal (item 4), a handler that takes `SA_SIGINFO`
      and passes on only a signal a process sent, the old actions saved by
      the first terminal child and restored at the last one's reap. At
      that reap, a pending terminal-generated signal is discarded, and one
      a process sent stays an event while the capture is in force: where
      the handler has the signal, the reap takes each one still pending
      (`rt_sigtimedwait`, no wait, at most 16) and sorts it as the
      handler would, queueing one event however many it took;
      elsewhere it sets `SIG_IGN` once more, which discards one still
      pending (Linux keeps an ignored signal pending while the main thread
      blocks it, as it does under `signals`). Node: a no-op `SIGINT` and
      `SIGQUIT` listener, added at the first start and removed at the last
      exit.
6. Limits.
   1. `group: true` takes the child out of the terminal's foreground
      group, and it then stops on its first terminal read (`SIGTTIN`).
   2. Descriptors 0 to 2 share their open file description with the
      child. If this program used `stdio.input` or `stdio.output` before,
      those descriptors are in non-blocking mode, and the child gets them
      so. Start a terminal child before any use of `stdio`.
   3. A served catalog operation may not take `terminal:` (it would hand a
      child the server's streams).
   ```
   fn main[proc, stdio, env]() -> int in 0..255:
     p <= proc.start("gemini", args: [], inherit: true, terminal: true)
     if p is IoError: return 127
     status <= p.wait()
     if status is IoError: return 1
     if status >= 0 and status <= 255: status else: 1
   ```
7. Tests: tests/proc_terminal.rs (natively, on node and on node poisoned:
   the child reads the test's stdin and writes to its stdout and stderr in
   order with the parent's lines; status 7, 0 and a SIGTERM death as 143
   pass through `main`; `[ -p /dev/stdout ]` and `[ -f /dev/stdout ]` see
   the pipe or file that the test gave the parent; SIGINT to the program's
   group while the child sleeps returns 130, and 42 when the child traps
   it; SIGINT to the program alone is ignored while the child runs; after
   the terminal child, SIGINT ends the program again; natively with
   `signals`, and on Linux also with M13's signal thread held in a ptrace
   stop across the reap, a Ctrl-C during the child neither ends the
   program after `signals.stop()` nor becomes a `signals.next()` event; on
   Linux, a `SIGINT` sent to the program alone during the child is no
   event unless the program asked with `signals.capture("int")`; once it
   asked, before the child or during it, such a `SIGINT`, or a captured
   `SIGQUIT`, is an event the program passes on to the child, and still
   one when the signal thread is held across the reap, a waiting task's
   included; one sent after `signals.stop()` is ignored; and a ^C or captured ^\ typed on a
   pty that is the program's controlling terminal, while a trapping child
   lives on, is no event) and
   src/check/m9_tests.rs (the `stdio` requirement, the type, and each
   refused combination).

## A process held by its identity

Motivation: a reaper or supervisor that signals a pid it read from a file
or the process table can hit another process once the first ended and
its PID was reused. A pidfd names one process and never a later one.

1. `h <= proc.attach(pid, identity: i)` (`proc.read`) opens a pidfd for
   `pid` and gives a `proc.Handle`, with `h.pid` and `h.identity`. On
   Linux the identity is `linux:<boot id>:<pidfs inode>`: the pidfd's own
   inode on pidfs (Linux 6.9 and later; `fstatfs` checks PIDFS_MAGIC),
   which the kernel never gives a second process in one boot, and
   /proc/sys/kernel/random/boot_id. An older kernel's pidfd is an anon
   inode with no such number, so attach is `UnsupportedError` there,
   naming the kernel.
   1. `identity: null` holds the process at `pid` now; a string holds
      only that process and is `NotFoundError("not found: pid N is
      another process now")` for any other. A string of another form, or
      a pid outside 1 to 2147483647, is `InvalidError`.
   2. First, /proc must be this program's own PID namespace's: its
      /proc/self/status `NSpid:` line holds exactly one pid, getpid's;
      else attach is `UnsupportedError`, naming the namespace. Then the
      pidfd is opened, and its /proc/self/fdinfo `Pid:` line must still
      be `pid`: -1 says the process has been reaped, which is
      `NotFoundError`. Liveness is read there, never by a signal 0,
      whose EPERM a seccomp filter can fake: a faked error can make the
      read fail, never pass.
2. `proc.attach(p)` holds this program's own child `p`. The pidfd is
   opened under the reaper's lock, so the child cannot be reaped and its
   PID reused between the check and the open; once `p.wait()` reaped it,
   attach is `NotFoundError("not found: the child has been reaped")`. It
   needs no capability: the program started the child.
   1. The stream form: `proc.attach(s)`, with `s` a Unix socket `Stream`, holds the
      process that made the connection by the pidfd the kernel gives of
      it, getsockopt SO_PEERPIDFD (Linux 6.5), under the stream's lock and
      after `s.peer()`'s checks, so a closed or given stream gives
      `s.peer()`'s error and any other that is no connected Unix stream
      the same kind, `UnsupportedError`, its message naming
      `proc.attach(s)` (on macOS `proc.attach(s)` is `UnsupportedError`). It
      is never SO_PEERCRED's pid opened again with pidfd_open,
      which a later process at that pid would answer. `h.pid` is the
      pidfd's fdinfo `Pid:`: -1, a peer reaped before the attach (a kernel
      from about 6.16 gives a pidfd for one; before, getsockopt's EINVAL),
      is `NotFoundError`, and 0, a peer in a PID namespace this one can't
      see, `UnsupportedError`. ENOPROTOOPT, before 6.5, is
      `UnsupportedError`. On 6.5 to 6.8 the pidfd is an anon inode, so
      `h.identity` is null and nothing is made up from the anon inode,
      which every pidfd shares; the handle still names that one process,
      and item 3's checks match a null identity only to a pidfd with none.
      It needs no capability: the stream is one, as for `s.peer()`.
3. Reads. `proc.info(h)` (`proc.read`), and `proc.args(h)`,
   `proc.cwd(h)` and `proc.files(h)` (`proc.inspect`) read /proc/<pid> as
   their pid forms do, then check that the pidfd's process has not been
   reaped: one reaped during the read is `NotFoundError`, so the facts
   are never another process's; a process that ended but is not yet
   reaped still reads, as a zombie (`proc.info` gives state `"zombie"`).
   A handle whose `pid` or `identity`
   a program changed is `InvalidError` while its process is not reaped
   (`NotFoundError` once it is): each read checks both against the
   pidfd.
4. `proc.sendSignal(h, name)` (`proc.signal`) is one
   pidfd_send_signal(2) through the pidfd. `name` is a string literal of
   `hup`, `int`, `quit`, `term`, `kill`, `usr1`, `usr2`, `stop` or `cont`;
   another, or a name known only at run time, is a compile error. `proc` holds
   `proc.signal`, as it holds `proc.read` and `proc.inspect`, and none of
   the three holds another, so a reaper can hold `proc.read` and
   `proc.signal` and still start nothing.
   `proc.signal.user(name)` bounds it to that user's processes (every
   user ID, as `proc.inspect.user` reads them, before the send); another
   user's is `SandboxError`. `proc.only(path)` holds no `proc.signal`.
   `--grant proc.signal` and `proc.signal.user=NAME` narrow
   `main` the same way. A `Process`'s own `proc.sendSignal(p, ...)` is
   unchanged.
5. `h.wait(timeout_ms: t)` waits on the pidfd's readiness: `null` once
   the process ended, `TimedOutError` past `t`. It reaps nothing: a
   child's status still comes from `p.wait()`. `now h.close()` closes the
   pidfd, and a call through a closed handle fails. The pidfd is a
   Stream of its own kind that no child is given as standard input or
   output (`EBADF`, as a closed Stream's).
6. Sandbox. Under `lsc run --os-sandbox` on Linux, with
   Landlock active and no file system grant permitting the /proc reads
   attach needs, attach fails closed with `PermissionError`, as
   `proc.inspect`'s calls do; `fs.read` can permit attachment (a process outside the sandbox that a /proc mounted with hidepid hides from it is still `NotFoundError`, as for `proc.info`). Without
   `proc`, Landlock ABI 6 or later keeps the signal scope even when
   `proc.signal` is granted. A /proc file of the program's own that is
   missing (/proc mounted with `subset=pid` hides /proc/sys) is an
   `OtherIoError` that says so, never `NotFoundError`.
7. macOS (Apple Silicon): the handle is a kqueue holding an EVFILT_PROC
   NOTE_EXIT watch of the process, and the identity is
   `macos:<kern.bootsessionuuid>:<p_uniqueid>:<start s.µs>`: sysctl
   `kern.bootsessionuuid` as the kernel gives it, the decimal
   `p_uniqueid` of proc_pidinfo's PROC_PIDUNIQIDENTIFIERINFO (flavor
   17), which the kernel takes from a per-boot counter at each fork and
   keeps across `exec`, and the start time of the public kern.proc
   sysctl (`kp_proc.p_starttime`, seconds and six digits of
   microseconds), which the kernel sets once at fork and keeps across
   `exec`. runtime/io.lsc, `macIdentity`, gives the calls, their
   numbers and the records' layouts.
   1. `proc.attach(pid, identity: i)` registers the watch, then reads the
      identity, then checks that no exit is pending on the queue, so the
      identity read is the watched process's. ESRCH at the registration
      (no such process, or one that has exited and is not reaped) is
      `NotFoundError`; a read that finds no live process, or an exit
      pending, closes the queue and tries again, up to 16 times, then is
      `OtherIoError` ("the pid kept naming a new process at each try"),
      which is no verdict on any identity. As on Linux, `identity: null`
      holds whatever process is live at `pid` and gives its identity; an
      ended process's identity is `NotFoundError` at a later process at
      its pid, since a unique id is never given twice in a boot; and an
      omitted `identity:` is a compile error.
   2. `proc.attach(p)` runs under the reaper's lock, as on Linux. A child
      that has exited and is not reaped yet (macOS refuses the watch and
      reads the identity only by its zombie flavor) is held as an ended
      handle, a queue whose user event has fired, so `h.wait` gives
      `null` at once; a reaped one is `NotFoundError`. `p.identity`,
      read under the same lock when `proc.start` lists the child, has
      the same form, so `proc.attach(p.pid, identity: p.identity)`
      matches it while the child runs.
   3. Reads through a handle (`proc.info(h)` and the others) check the
      queue after reading: a process that has exited, reaped or not, is
      `NotFoundError`, never a zombie's facts.
   4. `proc.attach(s)` is `UnsupportedError("proc.attach(s) is not
      supported on macOS: it gives no handle that pins the peer")`, and
      `proc.sendSignal(h, name)` is `UnsupportedError` (macOS has no
      send bound to a held process yet). Node: `--target node` refuses `proc.attach`
   and a held process's `proc.sendSignal` at compile time: node has no
   pidfd. Tests: tests/proc_attach.rs and tests/proc_attach_peer.rs.

## A child on a terminal of its own

Motivation: a downstream app's
interactive CLIs, which need a terminal they can be
typed at, sized and interrupted, not this program's own (`terminal:`).
Native Linux and macOS; on `--target node` a compile error.

1. `proc.start` takes `pty: proc.Pty(rows: r, cols: c)`. On Linux
   the runtime opens /dev/ptmx, unlocks and sizes the new terminal, and
   opens the terminal through its master (TIOCGPTPEER), never by a
   /dev/pts path. On macOS it opens /dev/ptmx, grants and unlocks the
   terminal (TIOCPTYGRANT, TIOCPTYUNLK), opens it by the name
   TIOCPTYGNAME gives, then sizes it. The child
   gets it as descriptors 0, 1 and 2, starts a session
   (POSIX_SPAWN_SETSID) and takes it as its controlling terminal
   (TIOCSCTTY, a child setting after the file actions,
   runtime/processes.lsc `childSettings`).
2. `p.pty` is the master, a `Stream`: a write is typed at the child
   (with the default terminal settings a 0x03 generates SIGINT for its
   foreground group; the child can change those settings, and in raw
   mode the byte arrives as input), a read gives what it
   writes, and the end comes once nothing holds the terminal (Linux's
   EIO, read as the end). `now p.resizePty(rows: r, cols: c)!` is
   TIOCSWINSZ on the master (SIGWINCH). Closing `p.pty`, `now
   p.close()`, or releasing the Process and every `p.pty` Stream taken
   from it hangs up the terminal: the child's session gets SIGHUP.
3. `p.stdin`, `p.stdout` and `p.stderr` have no descriptor, as a
   redirect's: a read gives the end, a write fails.
4. This change adds no pty grant to the OS sandbox. On
   Linux, where this program itself runs under the sandbox and its
   Landlock rules refuse /dev/ptmx's open (any grants without
   `fs.write`) or the terminal's open through its master, the start is
   a `SandboxError` and starts nothing; grants of the whole filesystem
   allow it. Granting /dev/ptmx alone does not grant its terminal;
   granting /dev/pts broadly would expose the terminals that already
   exist. A `pty:` child's own `confine:` never refuses its terminal:
   this program opens it before the child exists (`ptyOpen` runs in the
   parent, before the clone). The confined child may open that terminal
   again by its path (the stdio rules, runtime/sandbox.lsc
   `stdioRule`), and another terminal only as its grants reach files
   (`fs.read` reads any of them, `fs.write` writes them), so with
   neither it opens none.
5. Tests: tests/proc_pty.rs (Ctrl-C, sizes, closed stdio, the sandbox
   for this program, under narrow grants and under the whole
   filesystem, a narrowly confined child's terminals, the checker, node
   and the macOS cross-build).

## Sockets

1. `s <= net.connect(host, port)` yields `Stream | IoError`. A port is a
   `Port`, as in `net.connect(host, Port(443))` (L7.4, Nov 5 2026).
   1. `s <= net.connect(host, port, timeout_ms: t)` yields
      `IoError("timed out")`, of kind `"timedOut"`, when no connection is
      made within `t` milliseconds (S1-12, Nov 3 2026). The deadline
      covers the whole call: the name lookup, then each address's connect,
      which gets what is left. Past the deadline the call gives "timed
      out", the same on every target: a lookup that ends later counts for
      nothing, whatever it found, the socket in progress closes, and no
      other address is tried. A deadline of 0 or less has passed before
      the lookup starts, so the call gives "timed out" once its arguments
      (the port, the host's text, `net.only`) are checked. The label is
      required: `net.connect(host, port, 5)` is an error.
      1. macOS: `getaddrinfo` cannot be cut short, so a host name is
         looked up on a detached thread of its own, which the task waits
         for until the deadline (`lsc_io_poll_wait`); the thread writes to
         the wake pipe when it is done, so the task wakes at once. A task
         that gives up leaves the thread to free what it found. Until
         `getaddrinfo` returns, a given-up lookup keeps its thread and any
         descriptors the system resolver opened for it (libinfo connects
         to mDNSResponder for each call). At most 32 lookup threads run
         at once (`IO_LOOKUP_THREADS`); past that, a timed connect to a
         host name waits for one to end, within its own deadline, and
         gives "timed out" if none does. A numeric address is read at
         once, with no thread (`AI_NUMERICHOST`).
      2. Linux: the lookup is runtime/resolver.lsc's, which takes the
         deadline as its limit (`lsc_getaddrinfo_by`): it asks no server
         after it, and no DNS wait goes past it. Nothing runs on after the
         call.
      3. node: a timer destroys the socket in progress at the deadline,
         and a lookup that answers after it is dropped. The lookup is
         `dns.lookup`, which reads the hosts file as native does; node
         runs it on a thread of libuv's pool and can neither cancel nor
         unref it. libuv runs at most half of its pool's threads on slow
         work such as a lookup: 2 at once, with the default 4 threads
         (`UV_THREADPOOL_SIZE`). So a given-up lookup holds one of those 2
         places until the system resolver answers, and later lookups,
         timed or not, queue behind it: with 2 such lookups running, a
         timed connect to `localhost` gives "timed out" where native
         connects. File I/O is not held up by them. node's own exit
         would wait for them too: it joins the pool's threads, even in
         `process.exit` (measured on node 24.16: `process.exit()` at
         104 ms, the process gone at 5065 ms). So while given-up
         lookups run, an unref'd timer checks every 10 ms whether they
         are all that keeps node's event loop alive (no task to run, no
         host operation, no ref'd timer, no other request, no handle but
         the standard streams'). Then the process ends as node's exit
         would, without the join: `beforeExit`'s deadlock check, standard
         output drained, the `exit` event (which removes open Unix
         listeners' paths), the standard streams' descriptors made
         blocking again, and the exit status, through
         `process.execve("/bin/sh", ["/bin/sh", "-c", "exit <status>"])`,
         which replaces the process (node 22.15 and 23.11; `lsc run`
         already needs 22.18 or 24.2). The process thus ends when `main`
         does, as native's does, give or take 10 ms.
         1. `execve` skips node's `ResetStdio`. On a pipe or a socket,
            libuv made standard output non-blocking, and that flag
            belongs to the open file that every writer of the pipe
            shares: left on, the next command that writes the same pipe
            (`(prog; cat big) | tee log`) gets `EAGAIN`. So each standard
            stream node opened is made blocking first
            (`uv_stream_set_blocking`). `ResetStdio` restores the flags a
            descriptor had when node started; one that was already
            non-blocking then is left blocking.
         2. An `execve` that fails after node has started it does not
            throw: node aborts the process (status 134, a stack trace on
            standard error). So the runtime first checks that `/bin/sh`
            can be run (`access(X_OK)`). With no `/bin/sh` (a distroless
            image), or under node's permission model, which refuses that
            read without `--allow-fs-read` for it and refuses `execve`
            itself without `--allow-child-process`, the process takes
            node's own exit, which waits for the lookups (about 5 s for a
            `.local` name that no one answers). `lsc`'s suggested
            `node --permission` command for a program without `proc` is
            such a case.
         `$netEndNow` and `$netExecExit` in src/jsgen-runtime-net.js.
      Native: `lsc_socket_connect_timeout` (src/runtime-io.c on macOS,
      runtime/streams.lsc on Linux); node: `$netOpConnectTimeout`.
2. `l <= listen.unix(path)` yields `Listener | IoError`; it removes a
   stale socket file first. A symlink at the bind path returns
   `IoError("the socket path is a symbolic link")`.
   `l <= listen.tcp(port)` listens on localhost. `Port(0)` listens on a
   free port the system picks, and `l.port()` gives it (Nov 24 2026; a
   literal `Port(0)` was a compile error and a computed 0 an `IoError`).
   1. Each listens with a backlog of 4096, or the `backlog: n` it is given,
      `n` proven in 1..32767 (Nov 12 2026; it was 128): the most
      connections its queue holds that no accept has taken
      (docs/reference.md, "Capabilities", item 6). Native:
      `lsc_listen_unix_backlog` and `lsc_listen_tcp_backlog` in
      runtime/streams.lsc, which `lsc_listen_unix` and `lsc_listen_tcp`
      call with `defaultBacklog()`; node: `$listenOpUnix` and
      `$listenOpTcp`, which also hold at most 128 accepted connections
      (`$listenHeldMax`).
   2. `listen.tcp(port, reusePort: true)`, with or without `backlog:`,
      sets SO_REUSEPORT before the bind, so listeners of the same user
      share the port (Dec 6 2026: a server's old and new process
      overlap on one port while it restarts). Native: `lsc_listen_tcp_reuse`, a TCP
      listen of mode 4 (runtime/streams.lsc, `tcpListenShared`); on
      macOS and node an `UnsupportedError` (docs/reference.md,
      "Capabilities", item 6.5).
3. `c <= l.accept()` yields `Stream | IoError`.
   1. `c <= l.accept(timeout_ms: t)` yields `IoError("timed out")`, of kind
      `"timedOut"`, when no client connects within `t` milliseconds
      (S1-12, Nov 3 2026); the label is required. The listener stays open, and the next accept
      takes the next client. As for a timed read, the deadline is checked
      on the 10 ms tick. Native: `lsc_listener_accept_timeout`; node:
      `$listenerAcceptTimeout`, whose timer stops when a client comes.
4. `s <= net.unix(path)` connects to a Unix socket, under `net` (a Unix
   socket connection is outgoing).
   1. `s <= net.unix(path, timeout_ms: t)` yields `IoError("timed out")`,
      of kind `"timedOut"`, when no connection is made within `t`
      milliseconds, and closes the socket (Nov 14 2026, for a
      caller with no `task` to bound it with `within`); the label is
      required, as for `net.connect`. A deadline of 0 or less, or one
      that has passed once the narrowing and the path are checked, gives
      it before any socket opens; a narrowing's refusal and a path's
      error come first. A Unix connect never waits for an accept, but on
      Linux a listener's queue that is full (its backlog, plus one, of
      connections no accept has taken) refuses one at once with EAGAIN,
      where a blocking connect(2) would wait for room. `net.unix(path)`
      fails there at once, as before; the timed connect waits for room,
      trying again every 10 ms, so it connects within about 10 ms of an
      accept that makes some, and gives "timed out" at the deadline. No
      try starts past the deadline, and each runs on a system stack, as
      the first does, never under the readiness thread's lock. macOS refuses a connection to a full
      queue as it refuses one to a socket no one listens on
      (ECONNREFUSED), so there both fail at once. A stop ends the wait,
      as it ends a sleep. Native: `lsc_unix_connect_timeout` in
      runtime/streams.lsc; node: `$netOpUnixTimeout`, which tries a full
      queue (libuv's EAGAIN) again every 10 ms and destroys the socket in
      progress at the deadline, as `$netOpConnectTimeout` does.
   `net.unix("")` and `listen.unix("")` give `IoError("the path is
   empty")`, of kind `"notFound"`, as an `fs` call does, under
   `net.onlyPath` and `listen.onlyPath` too: the call fails before the
   runtime sees it (S1-01).
   A path longer than the system's `sun_path` takes fails on macOS
   (103 bytes; 104 with the NUL) and on node (103 on macOS, 107 on Linux)
   before any socket opens, after the narrowings' check, with
   `IoError("unix socket path is 136 bytes; the limit is 103; try a shorter TMPDIR")`
   (the hint on macOS only), of kind `"invalid"`. Native Linux instead
   resolves a deep path through its parent's `/proc/self/fd/<fd>/` alias
   and fails when the basename cannot fit that alias, or when opening
   the parent or using the alias fails. See docs/reference.md, net.unix.
   Native: `unixPathTooLong` in runtime/streams.lsc; node:
   `$netUnixTooLong` in compiler/lsc/carried/jsgen-runtime-net.js.
5. `now l.close()` closes the listener and removes its socket file,
   where the file is still the socket it bound and the process closing
   it is the one that bound it: a `proc.fork()` child's copy closes only
   its own descriptor (runtime/streams.lsc, `unlinkClosed`).
6. A call that the operating system refuses names the error (Oct 12 2026), as "I/O failed: " the error's text, then its name:
   `IoError("I/O failed: operation not permitted (EPERM)")`.
   1. It holds for `net.connect`, `net.unix`, `listen.tcp`, `listen.unix`,
      `l.accept()`, and a `Stream`'s `read` and `write`, a pipe's and a
      standard stream's included. On node, `l.accept()` gives no
      `IoError`: node drops a server's accept errors, and the call keeps
      waiting (src/jsgen-runtime-net.js, `$serverOn`'s "error").
   2. The names: EPERM, ENOENT, EIO, ENOMEM, EACCES, ENOTDIR, EINVAL,
      ENFILE, EMFILE, EROFS, EPIPE, ELOOP, EPROTONOSUPPORT, EAFNOSUPPORT,
      EADDRINUSE, EADDRNOTAVAIL, ENETDOWN, ENETUNREACH, ECONNABORTED,
      ECONNRESET, ENOBUFS, ENOTCONN, ETIMEDOUT, ECONNREFUSED and
      EHOSTUNREACH. The texts are glibc's `strerror` texts in lower case,
      but EAFNOSUPPORT's, "address family not supported", which is cut to
      fit a message in 64 bytes. They are the same on Linux, macOS and
      node.
   3. Any other error stays "I/O failed", as do the failures that have no
      error: a closed handle, a host name that does not resolve.
   4. A refusal by a narrowing (`net.only`, `net.onlyPath`,
      `listen.onlyPath`) stays "permission denied". The operating system's
      own refusal reads "I/O failed: permission denied (EACCES)" or "I/O
      failed: operation not permitted (EPERM)".
   5. Before, every such failure was "I/O failed". A program in a sandbox
      that refused Unix sockets could not tell that from any other failure
      (seen in a rerun on a cloud host).
   6. The `IoError`'s `kind` names each case without reading the
      message: `"sandbox"` for a narrowing's refusal, `"permission"` for
      the system's, `"refused"`, `"timedOut"`, `"hostNotFound"` and the
      others of docs/reference.md, "Built-in errors".

## Tests

1. Every program in tests/programs/ prints its `// expect:` lines. The
   M8 programs use only local resources (`/bin/cat`, `/bin/echo`, Unix
   sockets under `$TMPDIR` or a per-run directory), so they pass on the CI
   machines.
2. Every program in tests/errors/ fails with its `// error:` text.
