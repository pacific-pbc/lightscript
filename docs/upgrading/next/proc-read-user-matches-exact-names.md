---
kind: behaviour
fix: none
pr: 8366
---

# `proc.read.user(name)` matches an account's exact name: one that is not UTF-8 or holds U+FFFD matches no narrowing

1. What changed. `proc.read.user(name)` kept the processes whose `user`
   showed as `name`, and `user` shows an /etc/passwd name that is not
   UTF-8 with one U+FFFD for each maximal part of a bad sequence, as
   `b.textLossy()` does, so two accounts, `acct\xFF` and a real
   `acct\u{fffd}`, could pass as one. It now compares the account's
   exact name: a name whose bytes are not UTF-8, or that holds U+FFFD,
   matches no `.user(name)` narrowing, and nor does this program's own
   name where it is such a one (`lsc doc processes`, item 9.3). The
   names `user` shows are unchanged. `proc.inspect.user(name)`, new in
   the same PR (docs/upgrading/next/proc-inspect-args-cwd-files.md),
   matches the same way.
2. What they see. Under `proc.read.user(name)` with such a name,
   `proc.list()` and `proc.children(pid)` leave out every process (they
   kept that account's before), and `proc.info(pid)` of one is
   `SandboxError("permission denied")`. Every other narrowing, and
   `proc.read` whole, gives what it gave.
3. Who it hits. A program that narrows `proc.read` to an account whose
   name in /etc/passwd is not UTF-8 or holds U+FFFD. No program in this
   repository outside its tests uses `proc.read.user`. The tests
   (tests/proc_read.rs and tests/proc_inspect.rs) narrow to ASCII
   fixtures (`x`, `lsc-no-such-user`), to the running account's own name
   as `env.userName()` gives it, whatever that is on the host, and, in
   the test for this change, to synthetic names.
4. What to do. Nothing for a name that is UTF-8 and holds no U+FFFD.
   An account whose name is not UTF-8, or whose name holds U+FFFD,
   cannot be named by a narrowing: read `proc.read` whole and filter on
   `uid` instead.

## Behaviour change

`proc.read.user(name)` no longer keeps the processes of an account
whose /etc/passwd name is not UTF-8 or holds U+FFFD, though `user`
shows that account as `name` (next release; point 2 above). It keeps
fewer processes, never more.

Not loud: ☑️ the narrowing's name is a run-time string compared with
what /etc/passwd holds on the machine that runs the program, which the
compiler never sees, so no compile error can know which names are
exact; the change only narrows what a narrowing keeps (Astra
reviews, Nov 15).
