# M8 runtime

M8 adds immutable bytes, shared process and descriptor handles, and scheduler
waits for streams, connections, child exits, and timers. The compiler embeds
LLVM runtime modules; generated programs link libc and pthreads.

## Maintained sources

1. The runtime units `io`, `resolver`, `environment` and `core`
   (runtime/io.lsc, resolver.lsc, environment.lsc, streams.lsc,
   signals.lsc and processes.lsc) implement processes, streams, sockets,
   timers and host name lookups in place of `src/runtime-io.c`, the C
   that did, which is gone (docs/runtime-in-lightscript.md). The resolver
   unit looks names up on Linux and on arm64 macOS alike
   (runtime/resolver.lsc). glibc's aarch64 ABI differs from
   x86_64 in `O_NOFOLLOW`, `O_DIRECTORY`, `struct stat` and
   `struct epoll_event`, so the units choose each with `@target`.
2. `lsc run tools/generate-runtime.lsc io` regenerates the committed
   `src/runtime-io-macos.ll` module. Its first line names the sha256 of the
   C and the clang that made it. `tests/runtime_regeneration.rs` checks it
   on every host, Linux CI included: the sha256 must be
   `src/runtime-io.c`'s (`io_runtime_llvm_names_the_checked_in_c`), and the
   LLVM that this host's clang makes of the C for arm64 macOS, which needs
   no macOS SDK, must have the checked-in file's exports, declarations,
   reached symbols and strings (`io_runtime_llvm_has_the_shape_of_the_c_compiled_here`).
   Where the clang that made it runs, it also compares the bytes
   (`io_runtime_llvm_matches_checked_in_c`).
   `.gitattributes` keeps git from merging the module as text: a merge
   that changes it on both sides conflicts, and the module is regenerated
   from the merged C.
3. `runtime/tasks.lsc` provides scheduler parking and wakeup operations,
   in place of `src/runtime-tasks.c` and its generated platform modules
   (docs/m7-runtime.md). lsc compiles the unit itself for each target.
4. `src/runtime-bytes.ll` implements byte conversion, validation, slicing,
   and big-endian integers (now `runtime/bytes.lsc`, in LightScript). Bytes
   use the existing reference-counted sequence representation and
   copy-on-write concatenation.
5. Both commands require lsc and clang, without additional packages.
   Compiler builds consume the committed LLVM without compiling C.

The I/O generator namespaces internal symbols to prevent collisions between
separate C translation units. It removes newer LLVM annotations and metadata
for LLVM 17 compatibility. It rejects forbidden failure instructions.

## ABI and ownership

A sequence is `{ ptr buffer, i64 length }`. Its pointer identifies the shared
forty-byte allocator header. Length counts bytes for strings and byte sequences,
and elements for lists. Public I/O functions receive sequence pointers, which
avoid platform-specific aggregate calling conventions.

An I/O result is `{ i64 tag, ptr handle, i64 number, sequence bytes }`.
Tag `0` means success, `1` means `IoError`, and `2` means end of stream.
A successful process wait writes the exit status to `number`. A successful read
writes its owned byte sequence to `bytes`. A failed operation writes its owned
error message there. Handle results carry one owned reference.

| Runtime function | Arguments after the result pointer |
| --- | --- |
| `lsc_process_start` | path sequence pointer, argument-list sequence pointer, environment-list sequence pointer, capability pointer |
| `lsc_process_wait` | process handle |
| `lsc_stream_read` | stream handle, maximum byte count |
| `lsc_stream_read_timeout` | stream handle, maximum byte count, timeout in milliseconds |
| `lsc_stream_write` | stream handle, byte-sequence pointer |
| `lsc_stream_write_timeout` | stream handle, byte-sequence pointer, timeout in milliseconds |
| `lsc_listener_accept` | listener handle |
| `lsc_socket_connect` | host sequence pointer, port, capability pointer |
| `lsc_unix_connect` | path sequence pointer, capability pointer |
| `lsc_listen_unix` | path sequence pointer, capability pointer |
| `lsc_listen_unix_backlog` | path sequence pointer, backlog, capability pointer |
| `lsc_listen_tcp` | port, capability pointer |
| `lsc_listen_tcp_backlog` | port, backlog, capability pointer |
| `lsc_listen_tcp_reuse` | port, backlog (0 for the default), whether to set SO_REUSEPORT (0 or 1), capability pointer |

`lsc_process_stream(process, index)` returns a retained stream; indices `0`,
`1`, `2` and `3` select stdin, stdout, stderr and the `pty:` terminal's master
(`p.pty`). `lsc_stream_close`,
`lsc_listener_close`, `lsc_process_close`, and `lsc_process_kill` return void.
`lsc_sleep_ms(milliseconds)` returns void after its timer expires. Zero or
negative durations complete immediately. A zero-byte read returns empty Bytes.

Copies share a reference-counted handle. Closing a stream or listener closes
the shared descriptor once; later closes do nothing. Closing a process closes
its four streams: the three standard ones and `p.pty`. Killing it sends SIGTERM while its child remains unreaped.
No handle operation requires a mutable binding.

## Scheduler and readiness

The first waiting I/O operation starts one readiness pthread. macOS uses
`kqueue`; Linux uses `epoll`. Descriptors use nonblocking mode and close-on-exec.
Linux combines the read and write interests of every pending request on each
descriptor. Completed interests are removed, so writable sockets do not spin
while a task waits to read.

A wait packet remains on the suspended task's segmented stack. The scheduler
runs its registration callback on the owning CPU worker's fixed system stack,
after it saves the task context. It counts the pending operation under the
scheduler mutex, then releases that mutex before the callback takes the
descriptor lock. The callback either completes the operation
immediately or adds the packet to the readiness queue. Completion publishes the
result before it enqueues the task on its owning worker. It decrements the
pending count and enqueues the task under the scheduler mutex, then signals the
owning worker's condition variable if that worker is asleep. M14 retains this
registration protocol; [M14 runtime](m14-runtime.md) describes targeted wakeups.

Reads return the first available bytes, bounded by the requested maximum and
64 KiB. The read buffer uses fallible allocation. A full arena returns
`IoError("out of memory budget")`. Shared error strings retain a permanent
reference in static storage, so reporting and releasing an error need no heap
allocation, even when the arena has no space for an allocator header.
Writes retry partial writes until every byte is written. EAGAIN suspends the
operation. Neither a stream wait nor a timer holds a CPU or I/O worker thread.
The readiness thread checks timers and child exits at intervals of at most
10 milliseconds when no descriptor event arrives.

A shared lock serializes descriptor operations, closes, and readiness-queue
changes. Closing a descriptor wakes its pending operations with `IoError`.
A connection also checks `getpeername` after `SO_ERROR`, so an old event for a
reused descriptor cannot report an incomplete connection as successful.

DNS resolution and process creation run in the existing fixed I/O worker pool.
A host name is looked up, and its addresses released, on a fixed system stack,
and each IPv4 or IPv6 address is tried after immediate or asynchronous
connection failures. On Linux and on arm64 macOS the lookup is the runtime's
own, `runtime/resolver.lsc` (plan item 5.6b), as glibc's is with
`hosts: files dns`: a numeric address; else each /etc/hosts line that names
the host; else DNS, A then AAAA over UDP to
/etc/resolv.conf's servers, and over TCP when an answer is truncated, with its
`search`, `domain`, `ndots`, `timeout` and `attempts`. With `options use-vc`
(glibc's word; `usevc`, the BSD resolver's, too) every query goes over TCP from
the first, to each server once, as glibc asks with RES_USEVC, so a server that
answers over TCP only resolves names. The addresses go in the order of RFC
6724's rules 1 and 6. What it does not do, which the C library did:

1. NSS modules other than files and dns: mDNS, so a `.local` name is not found;
   LDAP; systemd's `myhostname`.
2. inet_aton(3)'s short, octal and hexadecimal IPv4 forms, IPv6 scope IDs
   (`fe80::1%eth0`), and service names.
3. resolv.conf's `rotate`, `edns0`, `single-request` and `no-aaaa`, and the
   LOCALDOMAIN, RES_OPTIONS and HOSTALIASES variables (so `use-vc` given only
   in RES_OPTIONS is not honoured).
4. RFC 6724's rules 2 to 5 and 7 to 9, which need each source address, and
   /etc/gai.conf, which changes its table.
5. On macOS, what libSystem asked besides /etc/hosts and DNS: mDNS and the
   resolvers that macOS keeps per domain, such as a VPN's
   (docs/upgrading/2026-11.md, item 15).

libc never runs on a segmented task stack for these operations.

The scheduler invokes an optional shutdown callback after all tasks finish.
It stops and joins the readiness thread before joining its worker pools.
Programs that never use M8 waits do not start the readiness thread.

## Processes and cleanup

`posix_spawn` receives an absolute executable path and an argv array assembled
from the supplied strings. Its environment array contains only the optional
`env:` list, which defaults to empty. Entries require a nonempty name followed
by `=`; values can be empty or contain further `=` characters. Embedded NUL
bytes are rejected in the path, arguments, and environment. The runtime never
reads the parent's environment. Three pipes connect
the child's standard descriptors. Child pipe ends remain blocking; parent ends
are nonblocking. All original pipe descriptors are close-on-exec, and child
file actions close originals after duplication.

Linux creates pipes with `pipe2(O_CLOEXEC)`, sockets with atomic close-on-exec
flags, and accepted connections with `accept4`. M5 file reads and writes also
open descriptors with `O_CLOEXEC`, so a concurrent spawn cannot inherit them.
Low-numbered pipe descriptors
are relocated with `F_DUPFD_CLOEXEC`. macOS spawn attributes enable
`POSIX_SPAWN_CLOEXEC_DEFAULT`; only the explicit child file actions preserve
its standard descriptors. Concurrent process starts therefore cannot inherit
another task's pipe during descriptor setup.

On Linux, before the spawn, the runtime marks every descriptor above 2
close-on-exec, so a descriptor this process inherited without close-on-exec
never reaches the child: `close_range` with `CLOSE_RANGE_CLOEXEC` (Linux
5.11 and later), or else a walk of `/proc/self/fd` with `F_SETFD`. Any error
but `EBADF` fails the start, an `IoError`. The runtime opens each of its own
descriptors close-on-exec, so only inherited ones change. The C used
glibc's `posix_spawn_file_actions_addclosefrom_np` (2.34 and later), a weak
symbol, in the child; a runtime unit links no weak symbol. `cwd:` needs
`posix_spawn_file_actions_addchdir_np`, of glibc 2.29 and later: a program
that starts a process does not link against an older glibc.

The runtime ignores SIGPIPE so a failed stream write becomes `IoError`.
Spawn attributes restore the child's default SIGPIPE disposition.

The readiness thread calls `waitpid` (on Linux the `wait4` system call) with
WNOHANG. It reaps children even when no task explicitly waits. An ordinary
exit returns its status; a signal exit returns 128 plus the signal number.
Repeated waits read the stored result.

The reaper owns separate child state, without references to its streams.
Dropping the last Process reference therefore releases its four streams (the
three standard ones and `p.pty`) immediately. An independently copied stream remains valid until its own last
reference is released. This lets stdin close on process-drop and allows a child
such as `/bin/cat` to observe EOF.

Unix listeners first use `lstat` to reject a symlink at the bind path, including
a dangling symlink, with `IoError("the socket path is a symbolic link")`.
They then attempt bind. If a path already exists, the runtime checks
that it is a socket and probes it with a nonblocking connection. Only a refused,
stale socket is removed, after an inode check. Regular files, symlinks, and live
listeners are preserved. Listener cleanup removes its path only when its device
and inode still match, preserving a replacement file.

A TCP listener on port 0 listens on a free port the system picks, which
`l.port()` gives (Nov 24 2026; before, the runtime refused a computed 0 with
`IoError` and the compiler a literal one). The standalone `check_source` API remains a parse/type-check pass.

## Capabilities and platform ABI

Capability restrictions form an intersection chain of
`{ ptr parent, sequence value, i64 port }`. A null pointer is unrestricted.
Path restrictions store port `-1`; network restrictions store the exact port.
Every chain entry must match before a process starts or a connection or listener
opens. A rejected restriction returns a message beginning `permission denied`.
A host-and-port restriction does not authorize Unix socket connections, and a
listener-path restriction does not authorize TCP listening.

The C source declares the required native ABI without system headers, allowing
one clang host to regenerate both target modules. Platform branches select
errno values, fcntl flags, monotonic-clock IDs, socket options, sockaddr layouts,
addrinfo field order, and stat prefixes. macOS uses its arm64 ABI; Linux uses
its x86_64 SysV ABI. Epoll events use the Linux packed twelve-byte layout.
Spawn action and attribute storage is aligned and large enough for the native
opaque types on both targets. Runtime-owned handles, requests, and argv storage
use the language's budgeted arenas; the source adds no allocator dependency.

## Verification scope

The M8 integration tests cover byte values, process output and signals,
capability restrictions, copied handles, process-drop cleanup, and concurrent
stream waits that exceed the I/O pool size. Socket tests require permission to
bind local sockets. Platform LLVM generation and cross-assembly verify syntax
and ABI declarations; executing each platform's native tests remains necessary.

On September 26, 2026, both complete runtime modules cross-assembled with
`clang -O2 -Wno-override-module -c`. The targets were
`arm64-apple-macosx14.0.0` and `x86_64-unknown-linux-gnu`. Each combined module
included heap, capability, byte, task, channel, I/O, and bounded-copy definitions,
with one declaration per native symbol and the production heap/stack release
dispatcher. This checked both platform modules together, beyond C syntax checks.
It did not execute the Linux module or establish socket permissions on the host.

### M7 review merge verification

On September 26, 2026, the maintainers combined the M7
condition-variable scheduler with M8 readiness callbacks. Keyed waits retain
their notification-generation check. Readiness callbacks use a separate task
action and execute outside the scheduler mutex. External activity covers
readiness requests, timers, and unreaped children. Service shutdown and stack
segment reuse retain the M7 review fixes.

`cargo fmt` and `cargo clippy --all-targets -- -D warnings` passed. The complete
`cargo test --no-fail-fast` run passed 297 tests and failed four. All 188 library
tests passed, including three native anonymous-socket tests. All six M7 review
tests passed. Their measured idle CPU totals were 0.004245, 0.009244, and
0.012240 seconds, each below the unchanged 0.2-second limit.

The sandbox denied local socket binds with `EPERM`. The golden Unix-socket
fixture therefore produced no output. The three M8 TCP/Unix listener tests
failed in their Rust setup at `TcpListener::bind` or `UnixListener::bind`.
The other six M8 integration tests passed, including processes and stream
waits. Across three golden-suite runs, each passed two harness tests and failed
the output test on that same Unix-socket fixture. Tests and harnesses were
unchanged by the conflict resolution.

Both generators reproduced their outputs exactly, without forbidden failure
instructions. The combined task and I/O modules cross-assembled for macOS
arm64 and Linux x86_64. A separate process probe confirmed that an unawaited
one-second child postponed channel deadlock detection until reaping, at
1.094 seconds. Linux execution remains unverified on this macOS host.

Before the merge commit, the maintainers must rerun `cargo test` and three
golden runs with local socket binding permitted. This sandbox run does not
establish an all-pass result.

### Review fixes and handoff

On September 26, 2026, the maintainers addressed the
M8 review (#25 in the earlier tracker): bounded,
fallible read buffers; Unix bind-path symlink rejection; Linux M5 close-on-exec
flags; port-zero rejection; and explicit child environments that default to
empty. The Processes section of the M8 specification records the environment
decision and its capability rationale.

New regressions cover the five-byte child output with a 100,000,000-byte read
maximum under the default budget, 1,000 read failures with a completely full
arena, read limits, symlink preservation, environment isolation and validation,
and literal/computed port zero. A Linux-only native test checks both M5 open
flags and descriptor absence after child exec. Existing tests and harnesses
retain their previous assertions and behavior.

`cargo fmt`, `cargo fmt --check`, and
`cargo clippy --all-targets -- -D warnings` passed. The complete
`cargo test --no-fail-fast` run passed 308 tests and failed four. All 191 library
tests passed. The three new M8 integration tests and five new compiler tests
passed. The Linux-only descriptor test did not run on this macOS host.

The golden suite ran three times, once within the complete run and twice
separately. Each run passed two harness tests and failed the output test solely
on the existing Unix-socket fixture. All 50 program fixtures passed the no-trap
check; 49 produced the expected output. All 99 error fixtures passed.
The sandbox denied local TCP and Unix binds with `EPERM`, which also caused
the three existing M8 listener/connection integration failures. These results
do not establish an all-pass run.

Both generators reproduced their four modules exactly. The modules contain no
`initializes(`, `captures(`, or `range(` attributes, and no forbidden failure
instructions. The complete runtimes cross-assembled for macOS arm64 and Linux
x86_64 with Apple clang 21. Clang 18 and native Linux execution were unavailable.
An independent review found no actionable defects.

Next action for the maintainers: run the complete suite and three golden
runs where local socket binds are permitted, and execute the Linux descriptor
test on Linux. This worktree remains on `m8-processes-sockets`; no push is
authorized by this review-fix task.
The sandbox refused the worktree's Git index lock during staging, so the
requested commit could not run. The changes remain uncommitted in this worktree.
