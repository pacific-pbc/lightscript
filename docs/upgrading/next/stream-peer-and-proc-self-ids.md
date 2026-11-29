---
kind: break
fix: lsc fix
pr: 7283
---

# `s.peer()` reads a Unix stream's peer, and `proc.selfIds()` this process's ids

1. What is new (`lsc doc capabilities`):
   1. `s.peer()` on a Stream from `net.unix(path)` or from a
      `listen.unix(path)` listener's `accept` gives a `StreamPeer | IoError`:
      the peer's `pid`, `uid` and `gid`, its effective ids, as they were
      when the connection was made (SO_PEERCRED on Linux, LOCAL_PEERCRED
      and LOCAL_PEERPID on macOS, where the pid is the process that last
      used the peer's socket). No failure ever gives a `StreamPeer`, so
      no uid is a default 0. It does not wait and needs no
      capability: holding the stream is enough. A TCP stream (with a
      peer or not, a listening one included), a pipe, a
      file, or standard input that is one of those, gives
      `UnsupportedError` with a message, never zeros, and so does a
      Unix datagram or seqpacket socket, connected or not (standard
      input that is a Unix
      stream socket, as one launchd passes, answers); a closed stream
      `ClosedError`.
   2. `proc.selfIds()` gives a `ProcessIds`: this process's `uid`,
      `euid`, `gid`, `egid` and `groups`, its supplementary groups as
      getgroups(2) gives them. It needs `proc`, does not wait and has no
      error member: without an outside seccomp filter, getuid(2) and its
      kin never fail, and getgroups(2) is asked again when the groups
      change under it until its count and its list agree, so `groups` is
      never short or empty for a process that has groups. Under an
      outside filter, a refused id reads 4294967296 minus the error
      number and a refused getgroups(2) gives empty `groups`
      (`lsc doc capabilities`). A narrowed `proc` may ask, as
      it may ask `proc.selfPid()`.
   3. Both are native only: `--target node` refuses each at compile
      time, with help.
2. What they see. `StreamPeer` and `ProcessIds` are new built-in names.
   A program's own top-level item of either name is an error, and
   `lsc fix` renames it `MyStreamPeer` or `MyProcessIds`
   (docs/upgrading/next/builtin-names-reserved.md); a type parameter of
   either name is refused too, as one named `ProcessOutput` is: rename
   it. A program's own
   function `peer` whose first parameter takes a `Stream`, called as
   `s.peer()`, is now an error that names `Stream`'s built-in method
   (`lsc doc names`, "Methods and your own functions"): write
   `peer(s)` to call yours, as the error's help says, or rename it to
   use the built-in. Nothing else that compiled changes: without such
   a function `s.peer()` was "unknown method `peer` for `Stream`", and
   `proc.selfIds` an unknown capability operation. A local or
   parameter named `proc` still hides the capability.
3. Who it hits. No one on main declares a `StreamPeer`, a `ProcessIds`
   or a function `peer` that takes a `Stream`.
