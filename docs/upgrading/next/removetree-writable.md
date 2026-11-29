---
kind: new
fix: none
pr: 27655
---

# `fs.removeTree` takes `writable: true`, to remove folders of yours you can't write

1. What's new. `fs.removeTree(path, writable: true)`, and with the pin
   `fs.removeTree(path, device: d, inode: i, writable: true)`, removes a
   tree that holds folders of the caller's own it can't write, read or
   search, such as a read-only checkout (0o500) or a folder of mode
   0o000. Each such folder gets
   0o700 added before it is opened: on Linux from a checked descriptor,
   on macOS by name without following a link, so no link is followed out
   of the tree. A folder of another owner is left
   as it is, and a folder on another device than the target's stops the
   walk with `on another file system`. docs/m11-files.md, item 3, has
   the details, on Linux before 6.6 and on macOS too.
2. What stays. Without the label `fs.removeTree` is unchanged: a folder
   it can't write stops the walk, as `rm -r` does.
3. Who it hits. No one: the label is new, and `false` when left out.
   Node on macOS can't change a folder's mode without following a name,
   so there a folder that needs the change stops the walk, named; node
   on Linux matches native.
4. What to do. Nothing. A tool that made folders writable by path before
   removing a tree, as a CI build host's cleanup does, can pass `writable: true`.
