# M9 runtime and compiler

M9 implements the five features in [the specification](https://github.com/pacific-pbc/steady-mirror/blob/main/docs/m9-steady-features.md) (now in a separate repository).
Existing fixtures and harnesses remain unchanged.

## Startup capabilities

The compiler passes native `argc`, `argv`, and `envp` to `lsc_startup_init`
after heap and stack initialization, before scheduler workers start. The runtime
copies argument strings after the executable name and the program's environment
into budgeted, immutable storage. It never reads those native pointers again.

The caller, not the program, chooses these bytes, so they get two rules:

1. Invalid UTF-8 becomes U+FFFD, one per maximal invalid subpart, as Rust's
   `String::from_utf8_lossy` does. Every `String` stays valid UTF-8.
2. If the copies do not fit the memory budget, the program writes
   `lightscript: the arguments and environment exceed the memory budget` to
   standard error, then stops with SIGKILL before `main` runs.

Programs that use neither capability keep the existing zero-argument LLVM
entrypoint. Only requested startup data is copied, so other programs retain
their previous memory requirements.

`args.list()` returns an owned reference to the copied list. Normal list
copy-on-write rules protect that snapshot. `env.get(name)` returns a new owned
string from the copied environment, or null, or an `InvalidDataError`
("the value of NAME is not UTF-8") for a value that is not UTF-8, never
U+FFFD (AGENTS.md, example 10): runtime/environment.lsc's `envGet`
matches the name against the exact entries, as `env.getRaw` does, and
fills an `IoResult`. Empty values remain present; empty names and names
containing `=` or NUL return null. Neither operation waits or writes the
environment. Child processes still receive only their explicit `env:`
list.

`env.getRaw(name)` (L2.4) is `env.get` with the value's exact bytes, as
`Bytes`. Startup keeps a second list beside the environment's copy, with
each entry's exact bytes: the copy's own buffer, retained, where the entry
was UTF-8, and a copy of its own where it was not, so a program whose
environment is UTF-8 pays one list. Its LSC_RUN_SCRIPT entries stay out
too. `env.getRaw` and `env.get` match the name against each entry's own
bytes, so an entry whose name is not UTF-8 matches no name. Node reads
the same bytes from /proc/self/environ on Linux, at the first call:
`env.getRaw` gives them, and `env.get` takes its value from the copy of
`process.env` made when the program loaded (so a value a `--require`
preload set reads as set) and uses the bytes only to tell a U+FFFD that
stood for bytes that are not UTF-8, the error, from a real one. Two gaps
remain there: a preload that sets a value to exactly the U+FFFD decoding
of its startup bytes reads as the error, since the two can't be told
apart; and where /proc/self/environ can't be read, as under node's
permission model, the bytes are the copy's own UTF-8, so such a value
reads with U+FFFD. Elsewhere node has only its decoded `process.env`, so
there a value that is not UTF-8 gives the UTF-8 of its U+FFFD to both
calls (`env.get` cannot see that it was not UTF-8), and a name that is
not UTF-8 matches no name, since node's `process.env` holds no entry for
it.

## Host facts (S1-17)

`env.cwd()`, `env.homeDir()`, `env.tempDir()`, `env.configDir()` and
`env.hostname()` each call `lsc_env_fact(out, code)`, which fills an
`IoResult` with the String or the error, on the calling thread (none of
them waits). On macOS it is `src/runtime-io.c`'s, built into
`src/runtime-io-macos.ll`; on Linux it is `runtime/io.lsc`'s. The code is
`src/check/capabilities.rs`'s `env_fact`: 0 for cwd, 1 for home, 2 for
temp, 3 for config and 4 for the host name.

1. The variables are read from the startup copy of the environment that
   `env.get` reads (`lsc.io.environment_copy` in
   `runtime/environment.lsc` on Linux), so they are the values the
   program started with. One counts when it is not empty and under 4096
   bytes; trailing slashes go, and `/` stays.
2. cwd is getcwd(2) into a buffer of the OS's PATH_MAX: 1024 bytes on
   macOS and 4096 on Linux, the size of node's uv_cwd buffer, so a longer
   path fails on both targets (ERANGE or ENAMETOOLONG, "I/O failed", kind
   `"other"`). Its errno is an OS error text and kind, so a removed
   directory is `"notFound"` (ENOENT).
3. With no `HOME`, the home is the account's: `getpwuid_r(geteuid())` on
   macOS, and on Linux the sixth field of the euid's `/etc/passwd` line,
   as `env.userName()` reads it. With none, home and config give the
   permanent texts at `ioTexts` 54 and 55 (compiler/lsc2/lower_io.lsc), of kind `"notFound"`.
4. config is an absolute `XDG_CONFIG_HOME`, else the home with
   `/.config`. Only a home of exactly `/` drops its slash, giving
   `/.config`; a one-byte home such as `~` or `a` keeps it (`~/.config`),
   as node does.
5. temp is `TMPDIR`, else `/tmp`, not resolved; `fs.makeTempDir` resolves
   its own.
6. hostname is gethostname(3) on macOS and uname(2)'s nodename on Linux.

`env.platform` and `env.machine` emit no call: the native build writes the
host's words (`env_constant`) as String constants. A native build is for
the host lsc runs on, which is macOS or Linux on arm64 or x86-64, so they
are always words the checker allows; node is the one target that can run
elsewhere (docs/j1-js-backend.md, "S1-17: host facts").

## Standard streams

`stdio.input`, `stdio.output` and (S2-06) `stdio.error` return retained
singleton Stream handles for descriptors 0, 1 and 2. Acquiring any of them
saves the three original descriptor modes before setting nonblocking mode;
a `log.err` line and main's error report on a nonblocking descriptor 2 wait
for room as `print` does on descriptor 1 (runtime/print.lsc). Reads and writes use the existing M8
readiness queue and its error, EOF, and partial-write behavior.

Close-on-exec duplicate descriptors preserve the original open descriptions
for restoration. Normal scheduler shutdown and the fatal SIGKILL path restore
their original modes. Explicit close restores and releases its saved
descriptor, closes the stream, and preserves nonblocking mode on any remaining
standard stream. This handles a terminal shared by stdin and stdout without
delaying EOF after stdout closes. Poller descriptors stay above descriptor 2,
so missing standard streams cannot refer to the poller. New sockets and
accepted connections also move above descriptor 2, so a program started with
descriptor 0, 1 or 2 closed never reads or writes a socket as a standard stream.

Explicit close never frees descriptor 0, 1 or 2. `print`, `log.err`, scalar
prints and spawned children use those numbers directly, so a freed number taken by the
next file or socket open would receive later `print` lines. Instead, close
uses `dup2` to put a close-on-exec `/dev/null` descriptor, opened when the
first standard stream is acquired, over the number. `dup2` releases the
original description as `close` would, so the peer still sees EOF or EPIPE.
After `stdio.output.close()`, `print` writes nothing and reports no error, as
for a closed pipe; after `stdio.error.close()`, `log.err` and main's error
report write nothing. If `/dev/null` cannot be opened, the standard streams are
unavailable and report `IoError`, as for a descriptor that started closed.
`stdio.error.close()` (S2-06) is the one language operation that closes
descriptor 2, and it too puts `/dev/null` over the number. If that `dup2`
fails with an error other than EINTR, the program stops on the fatal SIGKILL
path instead of closing the number.

A program can also start with descriptor 0, 1 or 2 closed. The first call in
the native `main`, `lsc_stdio_fill` in `src/runtime-io.c`, runs before signal
setup, the heap and any user code. It checks each descriptor with
`fcntl(fd, F_GETFD)` and opens `/dev/null` onto each closed one, read-only for
0 and write-only for 1 and 2, as setuid-safe C runtimes do. These descriptors
are not close-on-exec. So no later file, socket or pipe takes a standard number,
and `print` or `eprint` output to a closed stream is discarded. If `/dev/null`
cannot be opened, the program writes one line to standard error, if it is
open, and exits with status 1. A program that lsc2 builds and the tasks
unit's scheduler runs calls the same function, runtime/io.lsc's
`lsc_stdio_fill`, first after `lsc.start` (compiler/lsc2/heap.lsc,
`startOps`); tests/compiler_lsc2_n9.rs's `lsc2_start_fills_closed_stdio`
runs one with descriptors 0 and 2 closed.

Scalar `print` now uses the runtime's retrying descriptor writer, like string
output. Integer conversion uses bounded stack storage and no heap allocation.
This preserves call order with raw writes and prevents buffered scalar output
from disappearing when a nonblocking pipe fills.

Each `print` or `eprint` line, text plus newline, reaches its descriptor as
one unit. `lsc.write_line` (runtime/print.lsc) holds a mutex, pthread's on
macOS and runtime/heap.lsc's futex mutex on Linux, across the whole write
loop, including partial writes and the EAGAIN wait. There is one mutex for
stdout and one for stderr, so a stalled stdout reader never delays an `eprint`
or main's error report. The rules:

1. Lines to one descriptor never mix. Their order between tasks is unspecified.
2. If stdout and stderr share one pipe (`2>&1`), a stderr line can land inside
   a stdout line whose write is partial. On a blocking pipe that needs a line
   over `PIPE_BUF` (512 bytes on macOS, 4,096 on Linux).
3. Writes to the `stdio.output` Stream (`lsc_stream_write`, `src/runtime-io.c`)
   now take the same mutex as a printed line to that descriptor. The write
   runs under `io_guard`, the lock the process's one I/O readiness thread
   shares with every other descriptor, so taking this mutex must never wait
   on something unbounded.
   1. For a FIFO, socket or terminal: a non-blocking `trylock`. Its other
      holder here can stall for as long as its peer takes to drain it (a
      pipe reader that never reads, say), an unbounded wait `io_guard` must
      never take, so a busy mutex is instead treated like `EAGAIN` and
      retried on the descriptor's next readiness event.
   2. For every other type (a regular file, `/dev/null`, another device): a
      blocking lock instead, never a busy return. Measured concurrent writes
      to a shared regular file still interleaved without a lock here, so it
      needs the same protection as any other descriptor; but a busy return
      here would rely on the same retry as above, and `epoll_ctl` refuses a
      regular file, `/dev/null` and a block device (`EPERM`, "not
      epoll-capable") on Linux, turning that busy mutex into a hard failure
      instead of a retry (a reviewer found the `/dev/null` case).
      Other holders include printed writes and scrub releases; this
      classification does not prove that their waits are bounded or
      independent of another process. Scrub-on-write's
      release with a
      deadline holds the mutex and then wants `io_guard` to set its write's
      O_NONBLOCK (runtime/streams.lsc, `stdioWriteNow`); it sees this wait
      (`lsc.io.print_waiting`) and writes without `io_guard`, the Stream
      having made the descriptor nonblocking, so neither waits on the
      other.
   So a Stream write and a printed line to the same descriptor do not mix
   while either side is actively writing.
4. Known gap, for a FIFO, socket or terminal only: a stream write suspends
   its task between partial writes (when the descriptor's buffer fills), and
   no lock may straddle a suspension, so it holds no mutex while parked. A
   printed line started in that window, or another process writing to the
   same pipe, can still land inside the rest of a stream write once it
   resumes. Regular files and /dev/null do not normally return EAGAIN, but
   other descriptors in this branch, including eventfd, can.

## Terminals (S1-15)

`s.isTerminal()` asks whether a Stream's descriptor is a terminal:
`lsc.stream_is_terminal` in `runtime/capabilities.lsc` reads the descriptor
at the start of the handle's payload (-1 once closed, or for a child's stream
sent to a file) and asks for its settings with `ioctl` (TCGETS on Linux,
TIOCGETA on macOS), as `isatty` does. A socket and a pipe are not terminals.

`x <= stdio.readSecret(prompt)` runs `lsc.read_secret` on an I/O thread. It
reuses settings retained after a failed restore, or saves descriptor 0's
current settings otherwise, turns `ECHO`, `ICANON`, `ISIG` and `IEXTEN` off
with `VMIN` 1 and `VTIME` 0, writes the prompt under stderr's print mutex,
and reads one byte at a time, so no byte after the line's end is taken from
a later `stdio.input` read. Descriptor 0 may be nonblocking (a
`stdio.input` Stream made it so); `ioRetry` waits for it. The read attempts
restoration before anything else, whatever ended the line, then a newline
goes to standard error. If restoration fails with a non-EINTR error, it
wipes the line and returns an error without a newline or a synthesized
SIGINT or SIGQUIT, freeing its slot and keeping the saved settings for
`proc.exec` or the next read to restore: `proc.exec` tries the restore
again before the new program starts, and goes ahead even where that fails
too, as on main. ^C and ^\ arrive as bytes, since `ISIG` is off: the
settings go back first, then `kill(0, SIGINT)` or `kill(0, SIGQUIT)`
signals the process group, as the terminal would have. The line lives in a
16 KiB block from `rt.alloc`, zeroed with volatile stores before it is
released, and a String copy that is not UTF-8 is zeroed before it is
released too. Each failure's `IoError` kind is the runtime's to set, in a
slot the call passes, never read from the message (S1-01): `unsupported`
for a descriptor 0 that is no terminal, `invalid` for a second read while
one runs, `tooLarge` when the 16 KiB block does not fit the memory budget,
and `other` for the rest. Node sets the same kinds.

Four rules keep the settings right while the read waits, whatever else
the program does:

1. One read at a time. `secretBusy`, a process-wide flag taken with a
   compare-and-swap, covers the whole read, from saving the settings to
   putting them back; where they can't be put back (an error other than
   EINTR), the read fails with `IoError("I/O failed")` and frees it, and
   `proc.exec`, which takes the same flag, or the next read restores the
   kept settings, not the terminal's current ones. A second read meanwhile,
   from another task, is `IoError("another secret read is in progress")` at
   once, with no prompt and nothing read. It never waits for the first: a
   wait would hold one of the four I/O threads for as long as a person
   takes to type. Without the flag, the second read saved the first one's
   quiet settings as the terminal's own, put them back at its end, and read
   the same bytes.
2. A fatal stop. `lsc.must` (runtime/heap.lsc), the one path to the
   runtime's SIGKILL (out of memory, the stack budget, a deadlock), calls
   `lsc.terminal_hook` after the I/O module's `lsc.stop_hook`; rule 4's
   cleanup thread is its other caller. The first
   read sets that hook to `secretStop`, which puts the saved settings back,
   with SIGTTOU blocked in its thread from the `ioctl` on, on Linux and
   macOS arm64 (the fatal stop keeps it blocked through its diagnostic and
   SIGKILL), while `secretQuiet` says the terminal may hold the quiet ones.
   The saved settings live in a runtime global, `lsc.secret.saved`, for it.
3. A signal from outside. While the read waits, each of SIGHUP, SIGINT,
   SIGQUIT and SIGTERM whose action is the default gets `secretSignal`, with
   `SA_RESETHAND` and the other three and SIGTTOU masked, so its restore
   from a background process group is not stopped. It puts the settings back
   (an `ioctl`, safe in a handler) and sends the signal to the process
   again, which then takes the default action, so the exit status is the
   signal's as before. An action that is not the default stays as it is:
   the `signals` capture of SIGHUP, SIGINT and SIGTERM (that program takes
   the signal as an event and lives on), and a `terminal:` child's ignore
   or filter of SIGINT and SIGQUIT. After successful restoration, the
   read's end resets each signal whose handler is still its own to the
   default action; after restoration failure, it retains those handlers, so
   a signal tries the restore again until `proc.exec` or a later read puts
   the settings back.
4. A signal the cleanup thread catches. A hosted program without the
   signals capability starts the cleanup catcher when it registers
   cleanups, or when it is scheduled with scrub-on-write enabled;
   inherited ignored signals remain ignored, and a terminal child
   temporarily overrides SIGINT. Its handler on SIGHUP, SIGINT and
   SIGTERM is one that rule 3 leaves as it is. That thread, with SIGTTOU
   blocked, marks the program as ending (`lsc.terminal_ending`) and puts
   the settings back, through `lsc.terminal_hook`, under one lock, before
   its list, its release and the signal's end (runtime/cleanups.lsc,
   `catchMain`). That thread always waits for the lock, with no timeout;
   a read holds it only for its look at the mark and one TCSETS
   (TIOCSETA, which never waits for output to drain) with at most 64
   EINTR retries. Restoration retries EINTR without a bound, as on main.
   The signal handler and cleanup paths block SIGTTOU; `secretStop` does
   so on Linux and macOS arm64, and so does `proc.exec`'s retry
   (`secretExecRestore`), which then puts the thread's mask back, while
   `secretEnd` does not change the signal mask. A terminating path that
   fails otherwise tries once more, then goes on. A read applies its quiet
   settings under the lock and only while the mark is not set, so no read
   makes the terminal quiet again after the restore; one that finds the
   mark waits for the end.
   A ^C at the read sends a SIGINT, looked at and sent in one step
   under the signal action lock that a `terminal:` child's start and
   reap take: where the cleanup thread catches it, the read waits for the
   end rather than return "interrupted" to a program that is ending. The
   default action ends the program; an action that leaves it running,
   such as a signals capture or a terminal child's ignore, lets the read
   return interrupted.

Another signal that ends the program, such as SIGKILL, which no program
can catch, or SIGUSR1, leaves echo off, as for any program, and the shell's
`stty sane` or `reset` restores it. On node, one read at a time is
`$secretActive`; node's own handler restores the terminal for SIGINT and
SIGTERM, a listener that the read adds while it waits restores it for
SIGHUP and SIGQUIT, and the abort path (`$dieWith`) restores it before its
SIGKILL.

## Detached processes

The new named `detach:` argument defaults to false. Its omission does not
change M8 spawning or waiting. The compiler tracks literal `detach: true`
through local aliases, control-flow joins, narrowing, and task results. Waiting
on such a value produces `a detached process cannot be waited`.

Both supported platforms use `posix_spawn` with `POSIX_SPAWN_SETSID`, with all
three child standard descriptors opened on `/dev/null`. The I/O thread reaps
detached children like any other, so none stays a zombie while the parent
runs, but they contribute no scheduler activity. Dropping the
parent's handle does not stop the child. Their Process stream handles are
closed; a dynamic detached wait returns `IoError` instead of parking.

`detach:` requires its label. The existing positional argument forms and
their diagnostics remain unchanged.

## Framing and maintained sources

`Bytes.fromU64Be` writes eight bytes. `bytes.u64Be` returns `uint64 | null`,
with an unsigned bounds check before any load. Bytewise conversion supports
unaligned offsets and the full unsigned range without traps.

1. `src/runtime-io.c` remains the source for both platform I/O modules.
2. `lsc run tools/generate-runtime.lsc io` regenerates those modules.
3. `src/runtime-bytes.ll` contains the framing helpers. (They are now
   `runtime/bytes.lsc`, in LightScript.)
4. `runtime/print.lsc` holds scalar output, and `runtime/heap.lsc` the fatal
   restoration (until Oct 11 2026, both were in `src/runtime.ll`).
5. New tests live in `src/check/m9_tests.rs`, `src/m9_runtime_tests.rs`, and
   `tests/m9_review.rs`. The formatter needs no new production code.

# Meeting notes

September 26, 2026: M9 implemented.
Independent Codex review found a shared-descriptor close defect. Regression
tests now cover that defect, close-triggered EOF, and output backpressure.
See [the handoff](m9-handoff.md) for verification results and remaining checks.
