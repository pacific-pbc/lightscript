---
kind: break
fix: none
pr: 5476
---

# `fs.removeTree` takes `device:` and `inode:`, to remove only the file checked

1. What changed. `fs.removeTree(path, device: d, inode: i)` removes the
   tree only while `path` is the file `fs.info(path)` gave as `d` and
   `i`. A folder or a link put at `path` after the check stays,
   and the call gives `TreeError("not the expected file: its device or
   inode differs")` at `path`. Natively the folder is opened once and
   checked on its descriptor; node checks the folder its `chdir`
   reached. So on both the folder emptied is the folder checked
   (docs/m11-files.md, item 3, has the two one-step windows left, and
   what a late swap leaves). `device:` and `inode:`
   come together; either alone, or a `null` in either, is an error.
   Since the parser now gives every `fs.removeTree(...)` both options, a
   local named `fs` whose own `removeTree` method a program called is
   refused, as `fs.info` and `fs.walk` already were.
2. What they see. A plain `fs.removeTree(path)` is unchanged. These are
   new:

   ```
   error: `fs.removeTree` takes `device:` and `inode:` together
   error: `device:` takes an `int` from `fs.info`, not `null`
   error: `fs.removeTree(...)` is the `fs` capability's call, but `fs` here is a local `Store`
   ```
3. Who it hits. No one: a search of a downstream project and this repository's
   lib/, tools/ and compiler/ found no local named `fs` with a
   `removeTree` method.
4. What to do. To remove a folder you checked, pass its `fs.info`:
   `fs.removeTree(path, device: info.device, inode: info.inode)`. Rename
   a local named `fs`, as `files` (tests/errors/fs-local-remove-tree.lsc
   holds that error).
