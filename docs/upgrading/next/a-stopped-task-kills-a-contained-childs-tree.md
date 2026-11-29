---
kind: behaviour
fix: none
pr: 5984
---

# A stopped task kills a contained child's whole tree, a released containment's folder goes once its tree ends, and what a task returned goes with its caller's last reference

From phase P2 of the process-containment design, on P1's `proc.start(..., contain: true)`, which releases
have had since lsc-bc7be057 (Nov 12), and from its review.

1. What changed (runtime/processes.lsc, `stopKill`, `reapContained`,
   `leftoverSweep`, `letGo`, `treeKillForced`, `signalMembers`,
   `outsideNamespace`):
   1. A task asked to stop now kills the whole tree of each child it
      started with `contain: true`, but a detached one: `cgroup.kill`,
      then SIGKILL to each member by pidfd. It used to kill the child
      alone, or its group with `group:`, as for any child, so a
      `setsid` grandchild outlived the stop.
   2. A contained child that has exited stays listed while its
      `Process` is held, as a group leader does, so a stop also kills
      what its tree left running, such as a grandchild that holds its
      pipes. Its exit watch, one descriptor, stays open until then too.
   3. A containment whose `Process` was released while its tree still
      ran kept its folder for good. Its folder now goes at the
      program's next contained start or release once nothing runs in
      it, 64 such folders at each.
   4. What a task returned, such as the `Process` of a child it
      started, contained or not, or a `Stream` or a file handle, now
      goes once the task has ended and its caller lets the last
      reference go: at the readiness thread's next pass (about 10 ms;
      32 handles a pass), not at the release itself. Each child
      held its task's handle, and so the task's whole result, until the
      child was reaped: a task's result lived on while any child it
      started ran, a returned `Process` with its pipes open, and when
      it held the `Process` of a group leader, which stays listed until
      its `Process` goes, it never went at all, nor did the leader's
      zombie or its descriptors.
   5. `now p.killTree(force: true)` walks the containment by pidfd
      again after its first pass, until a pass finds no member it had
      not signalled (16 passes at most), so it also ends what a member
      that took `cgroup.kill`'s signal on an exited first thread alone
      forked meanwhile; it used to walk once. Once `cgroup.kill` has
      taken the write it gives no error from the walk, where it gave
      the walk's own, such as `EMFILE`. Both forms open pidfds 256 at a
      time, so `now p.killTree()` reaches a tree of more members than
      the program may open files, where it gave an `IoError`
      (`EMFILE`); it still does where the program can open no pidfd at
      all. Both skip a `0` line, a member in another pid namespace,
      which made both fail with pidfd_open's `EINVAL`.
   6. A contained start that fails after the child has started, as
      when a pipe cannot be made nonblocking, kills the child's whole
      tree (SIGKILL), or, where the containment's `cgroup.kill` can't
      be opened or written, each of its members by pidfd (SIGKILL), the
      child among them, where it sent
      SIGTERM to the child alone. The start gives the same error as
      before.
   7. A program whose /proc/self/cgroup names its cgroup with a `/..`
      part, outside its cgroup namespace, gets `UnsupportedError` from
      `contain: true` that says so ("this process's cgroup is outside
      its cgroup namespace"), and nothing starts. The start used to
      build the containment's path with the `..` in it, and so failed
      with that path's own error, or made the folder somewhere else.
2. What they see. A task that holds a contained child's `Process` and
   is stopped (`h.cancel()`, `within`, or a wait for a task that
   stopped) no longer leaves the child's descendants running, whether
   or not the child itself has exited. A long-lived program's
   `lsc-<pid>-<n>` folders, under its own cgroup, no longer pile up
   for containments it let go while they ran. A child whose `Process`
   came back from a task and was let go while it ran reads end of
   file on its standard input within a pass, unless something else
   holds that pipe, and a later write to its standard output or error
   gets a broken pipe, as for a `Process` its caller started itself.
   A group leader returned so that has exited, and is not detached, is
   reaped then, and `proc.alive` reads `false` for it; a running one
   runs on, as releasing any `Process` leaves it. A returned `Stream`
   or file handle closes then too. `killTree` ends what it missed
   before, and gives fewer errors.
3. Who it hits. A program built with lsc-bc7be057 or a later release
   that starts a child with `contain: true`: in a task that is then
   stopped, whose tree has more members than the program may open
   files, or with its cgroup outside its namespace. And any program
   whose task starts a child and returns a `Process`, a `Stream` or a
   file handle, which its caller lets go while that child runs. No
   caller in this repository uses `contain:`, and a downstream project adopts it
   in the design's phase P4.

## Behaviour change

A task asked to stop now kills the whole tree of each child it started
with `proc.start(..., contain: true)`, not the child or its group alone,
and also after the child has exited while its `Process` is held. A
containment released while its tree still ran loses its folder at the
program's next contained start or release once its tree has ended.
`now p.killTree(force: true)` walks again until it finds no new member
and gives no error from the walk once `cgroup.kill` took the write; both
forms reach more members than the program may open files. A contained
start that fails late kills the tree, by pidfd alone where
`cgroup.kill` can't be written, and a cgroup outside the program's cgroup namespace
refuses `contain:` by name. What a task returned goes within a pass of
its caller letting it go, once the task has ended: a returned
`Process`'s pipes close then, and an exited group leader's zombie is
reaped then, where they lived while any child that task started ran,
or for good.

Not loud: ☑️ which processes a stop or a kill reaches, when a folder
goes, and when what a task returned is released are run-time events
that no compile error can reach; `contain:` has been in releases only
since lsc-bc7be057, the changes make a stop do what the design
says and release a task's result as the caller's own values
are, no caller in this repository uses `contain:` yet, and a search of
this repository's and a downstream project's mains on Nov 12 found no task that
returns a `Process`.
