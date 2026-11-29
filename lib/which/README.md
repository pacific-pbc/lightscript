# lsc/which

`which(name, path)` finds where `command -v name` would: the first
executable `name` on a PATH-style string you pass in.

Depend on it with `Dep(name: "which", ..., grant: [fs.read])` in your
package.lsc, then:

```
found <= which.which("git", "/usr/local/bin:/usr/bin:/bin")
```

It waits for I/O, as `fs.info` does.

- `path` is entries separated by `:`. An empty or relative entry is skipped,
  since it would search the working directory.
- A `name` that is empty or holds `/` is not looked up: the result is null.
- A file counts when this program may run it (the owner's execute bit for a
  file you own, else the group's or others').
- A symbolic link counts when it leads to something other than a folder.
- The result is the matching `entry/name`, or null when nothing matches.

It needs `fs.read`. More: docs/l5-which.md.
