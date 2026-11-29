---
kind: behaviour
fix: none
pr: 9833
---

# `proc.read.user(name)`: the overflow user ID matches no narrowing on Linux, and macOS refuses a name it cannot place; `proc.inspect.user(name)` names an unreadable overflow file

1. What changed. On Linux, `proc.read.user(name)` now refuses every
   process that shows the overflow user ID
   (/proc/sys/kernel/overflowuid, 65534 by default), whatever
   /etc/passwd calls that ID. A user namespace shows that ID for every
   user it does not map, so before this, `proc.read.user("nobody")` in
   a namespace kept root's processes. A narrowed call now also
   reads that setting, and fails where it can't be read or parsed. On
   macOS, a `.user(name)` this program cannot place (not in
   /etc/passwd, and not its own session's user, since ordinary
   accounts live in Directory Services) used to keep nothing, silently,
   and is now an `UnsupportedError` that says so. `proc.inspect.user`
   already behaved this way; `proc.read.user` now matches it
   (`lsc doc processes`, item 9.3). On Linux, `proc.args`, `proc.cwd`
   and `proc.files` under `proc.inspect.user(name)` now name
   /proc/sys/kernel/overflowuid in read errors and return
   `OtherIoError` instead of `NotFoundError` when that file is
   missing.
2. What they see. On Linux, under a `proc.read.user(name)` naming the
   overflow ID's account (`nobody` on most systems), `proc.list()` and
   `proc.children(pid)` leave out every process, a real `nobody`'s
   included, and `proc.info(pid)` of one is
   `SandboxError("permission denied")`. A narrowed call returns an error
   naming /proc/sys/kernel/overflowuid if it cannot be read
   (`PermissionError` where the open is refused, else `OtherIoError`;
   never `NotFoundError`), and
   `InvalidDataError` naming the file if its contents do not parse as a
   nonnegative integer. On macOS, all three calls
   under a narrowing to a name this program can't place are
   `UnsupportedError`, where they gave an empty list or
   `SandboxError`. On Linux, `proc.args(pid)`, `proc.cwd(pid)` and
   `proc.files(pid)` under `proc.inspect.user(name)`, where
   /proc/sys/kernel/overflowuid cannot be read, give
   `PermissionError("/proc/sys/kernel/overflowuid: permission denied")`
   where the open is refused (it was a bare
   `PermissionError("permission denied")`), and otherwise
   `OtherIoError("/proc/sys/kernel/overflowuid: cannot be read (…)")`,
   where a missing file was `NotFoundError("not found")`. Every other
   narrowing, and `proc.read` whole, gives what it gave.
3. Who it hits. A Linux program that narrows `proc.read` to the
   overflow ID's account, such as a daemon running as `nobody` that
   narrows to its own name: it now sees no process, itself included. A
   Linux program narrowed by name on a system where
   /proc/sys/kernel/overflowuid can't be read. A macOS program that
   narrows to a name this read cannot place through /etc/passwd or its
   own session's user name. A Linux program that handles a
   `NotFoundError` from `proc.args`, `proc.cwd` or `proc.files` under
   `proc.inspect.user(name)` as a process that ended: where
   /proc/sys/kernel/overflowuid is missing, it now gets an
   `OtherIoError` naming that file. No program in this repository
   outside its tests uses `proc.read.user` or `proc.inspect.user`. The tests (tests/proc_read.rs) that narrow to the
   made-up `lsc-no-such-user` now expect the `UnsupportedError` on
   macOS.
4. What to do. On Linux, to see the processes of the account that the
   overflow ID belongs to, read `proc.read` whole and filter on `uid`,
   knowing that in a user namespace that ID also covers every unmapped
   user. On macOS, narrow only to this program's own session's user,
   or to an account in /etc/passwd. Otherwise, handle
   `UnsupportedError` from the narrowed call. If the caller can grant
   whole `proc.read`, another option is to read the whole table and
   filter on `uid`; this does not trigger the unknown-name guard. Under
   `proc.inspect.user(name)`, handle an `OtherIoError` naming
   /proc/sys/kernel/overflowuid as a failure to establish the
   narrowing, rather than evidence that the target process ended.

## Behaviour change

On Linux, `proc.read.user(name)` keeps no process that shows the
overflow user ID, and a narrowed call fails where that ID can't be
read. On Linux, `proc.read.user(name)` keeps fewer processes, never
more. On Linux, `proc.args`, `proc.cwd` and `proc.files` under
`proc.inspect.user(name)` now name /proc/sys/kernel/overflowuid in
read errors and return `OtherIoError` instead of `NotFoundError` when
that file is missing. Handle this as a failure to establish the
narrowing, rather than evidence that the target process ended. On
macOS, a narrowing to a name this read can't place is an
`UnsupportedError`, not an empty list (next release; point 2 above).

Not loud: ☑️ the narrowing's name is a run-time string, and which
account holds the overflow ID, and which accounts a Mac can place,
depend on the machine that runs the program. The compiler never sees
either, so no compile error can tell these narrowings apart. The
change removes processes from narrowed results or returns an error for
an unreadable or invalid overflow setting or an unplaceable macOS name.
