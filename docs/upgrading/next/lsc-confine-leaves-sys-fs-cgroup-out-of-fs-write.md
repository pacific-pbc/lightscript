---
kind: behaviour
fix: none
pr: 22877
---

# A confined child's `fs.write` leaves out /sys/fs/cgroup unless it has `proc`

1. What changed. `proc.start(..., confine: grants)` with `fs_write` and
   without `proc`, and so `lsc run --os-sandbox` with `fs` granted and
   `proc` not, now leaves /sys/fs/cgroup out of what the child may
   write, where the kernel has Landlock. It is left out the way lsc's
   own folder is (docs/reference.md, `proc.start` item 5.2). systemd
   delegates the user's own cgroups to the user (user@<uid>.service).
   Before this change, such a child could write `cgroup.kill` or
   `cgroup.freeze` there, and so end or freeze the user's services.
   With `proc`, nothing changes: that child can already signal any
   process of the user, and its own `proc.start(contain: true)` makes
   and writes cgroups.
2. What they see. A confined child with `fs.write` and without `proc`
   gets a `PermissionError` when it makes, removes or writes anything
   under /sys/fs/cgroup. Reads are unchanged: `env.limits()` and the
   scheduler still read the cgroup's limits, and `fs.read` still reads
   the files. A cgroup2 mount elsewhere is not left out. With
   `HOME` and `XDG_CACHE_HOME` both unset, a start with `fs_write`,
   without `proc` and without the switch, used to get writes everywhere; now entries directly
   in `/`, `/sys` and `/sys/fs` are refused, which matters only to a
   child run as root.
3. What to do. Nothing, unless a confined program without `proc`
   writes cgroup files. If one does, set `LSC_CONFINE_CGROUP_WRITE=1`
   in the environment of the program that starts it (the kill switch;
   any other value leaves the folder out). The child then writes there
   as before. Granting it `proc` does the same.

## Behaviour change

A confined child granted `fs.write` and not `proc` can no longer write
under /sys/fs/cgroup where the kernel has Landlock: it gets a
permission error (next release). The starter's
`LSC_CONFINE_CGROUP_WRITE=1` restores the earlier behaviour.

Not loud: ☑️ the paths a program writes are known only at run time, and
the refusal comes back as the `PermissionError` the program already
handles. A child without `proc` can't start anything, so `contain:` is
not affected (tests/os_sandbox.rs, `fs_write_leaves_out_sys_fs_cgroup`).
