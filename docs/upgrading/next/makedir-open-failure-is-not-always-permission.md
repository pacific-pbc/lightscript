---
kind: behaviour
fix: none
pr: 6104
---

# `d.makeDir`'s failed open is a `PermissionError` only for EACCES or EPERM

1. What changed. When `d.makeDir(name, mode: m)` makes the directory but
   the openat after it fails, the error was "the directory was made, but
   could not be opened", a `PermissionError`, for every errno but
   ENOENT, ENOTDIR and ELOOP (the name no longer holds a directory,
   unchanged). It still is for EACCES and EPERM, as for a mode without
   the owner's read bit.
   Any other errno, as EMFILE when the program holds every descriptor
   its limit allows, or ENOMEM, is now "the directory was made, but
   opening it failed", an `OtherIoError`. The directory
   stays either way.
2. Who it hits. A program that handles such a failure by its member, as
   `if made is PermissionError:`, now sees an `OtherIoError` when the
   cause was not a permission.
3. What to do. Nothing, unless the program told the user to fix a
   permission for every such failure: match `OtherIoError` too, or read
   the message.

## Behaviour change

`d.makeDir`'s failed openat after the mkdirat is an `OtherIoError`,
"the directory was made, but opening it failed", for an errno other than
EACCES or EPERM (and ENOENT, ENOTDIR and ELOOP, unchanged), where it was
a `PermissionError`.

Not loud: ☑️ which errno an openat meets is a run-time fact no compile
error can reach; the member now says what failed (the lsc2 UTF-8 team, Nov
12).
