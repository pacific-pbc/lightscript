---
kind: break
fix: none
pr: 39328
---

# `proc.attach(s)` holds the process at the other end of a Unix stream; `proc.Handle.identity` is `str | null`

1. What changed.
   1. New: `h <= proc.attach(s)`, with `s` a Unix socket `Stream` (from
      `net.unix`, or a `listen.unix` listener's `accept`), gives a
      `proc.Handle` for the process that made the connection. It is held
      by the pidfd the kernel itself gives of that process (SO_PEERPIDFD,
      Linux 6.5), never by its pid, so it is never a later process at the
      same PID. It needs no capability, as `s.peer()` does not. On Linux a
      stream that is closed or given to a child gives `s.peer()`'s error,
      and any other that is no connected Unix stream socket the same
      kind, `UnsupportedError`, its message naming `proc.attach(s)`. A peer already reaped is `NotFoundError`; one
      that has exited but is not reaped yet is held, as a zombie. macOS,
      a Linux before 6.5, and a peer with no pid in this PID namespace are
      `UnsupportedError`. `--target node` refuses it at compile time, as it
      refuses every `proc.attach`.
   2. Break: `proc.Handle`'s `identity` field is `str | null`. It is null
      only from `proc.attach(s)` on Linux 6.5 to 6.8, whose pidfds are not
      on pidfs and so give no identity. `proc.attach(pid, identity: i)` and
      `proc.attach(p)` still need 6.9 and always give a string.
   3. A handle whose `identity` a program changed is still `InvalidError`
      on every read through it while its process is not reaped
      (`NotFoundError` once it is; a wait or send goes through the pidfd, so
      it reaches the held process whatever the fields say): null on a
      handle whose process has an identity, and a string on one whose
      process has none, among them.
   4. New: `proc.sendSignal(h, name, group: true)` through a handle on a
      Linux before 6.9 (only a `proc.attach(s)` handle can exist there)
      is, when it reaches the kernel (the process leads its group, or has
      been reaped), `UnsupportedError` ("this Linux sends no signal to a
      process group through a pidfd: 6.9 or later"); one whose process is
      alive and leads no group is `InvalidError`, as on any kernel.
2. What they see. Code that uses `h.identity` as a `str` fails to compile
   with the checker's error that the value may be null. Examples are
   `h.identity.startsWith("linux:")`, `"id " + h.identity`, or passing it
   where a `str` is expected. Passing it back as `proc.attach(pid,
   identity: h.identity)` still compiles, because that label takes
   `str | null`. For a `proc.attach(s)` handle on Linux 6.5 to 6.8 that
   identity is null, and a null there holds whatever runs at `pid` then:
   keep the handle instead.
3. Who it hits. Programs that read `h.identity` as text. In this repo
   these are lsc's resident build server (compiler/lsc/server.lsc, which
   records its own identity, and its test) and docs/reference.md's
   example, all updated here. The callers we know of in other
   repositories attach, signal, read `proc.info` and close, and never
   read `identity`.
4. What to do. Where the handle comes from `proc.attach(pid, ...)` or
   `proc.attach(p)`, write `h.identity ?: ""`, or narrow it with
   `if id := h.identity:`. Where it comes from `proc.attach(s)`, handle
   null as "no identity". You can't attach to such a process again later
   by identity, so keep the handle instead.
