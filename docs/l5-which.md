# L5: the `lsc/which` package

`command -v name` for LightScript: the first executable named `name` on a
PATH-style string. It is written in LightScript, in `lib/which/`. The
bash-to-LightScript ports walked `PATH` with `fs.info` by hand; this
package replaces that loop.

## Scope

1. The package: `lib/which/package.lsc`, name `lsc/which`, version
   `0.1.2`, capability `fs.read`. Code imports it as `which`, with
   `Dep(name: "which", path: ..., grant: [fs.read])`.
2. `which.which(name: String, path: String) -> String | null` waits for
   I/O, as `fs.info` does: `found <= which.which("jq", path)`.
   1. `path` is a PATH-style string: entries separated by `:`. The caller
      passes it, so the caller decides which environment it means:
      `env.get("PATH")` for this program's, or the `PATH` a child will get.
   2. Each entry is tried in order. The result is the first `entry/name`
      that is a regular file this program may run, as `access(X_OK)` decides
      for `proc.start` and `command -v`: the owner's execute bit (`0o100`)
      when `info.mine`, else the group's or others' bit (`0o011`). `FileInfo`
      has no group, so a group bit counts for any file the user does not
      own. (The root user may run any file with an execute bit; `which`
      does not model that.) A trailing `/` on an entry adds no second `/`.
   3. An empty or relative entry is skipped, since it would search the
      working directory. `proc.start` skips it the same way
      (docs/m8-processes-sockets.md, "Ports from bash", item 5).
   4. A `name` that holds `/`, or is empty, is refused: the result is
      `null`, and no file is read. `command -v ./tool` would answer with
      the path itself; here the caller already has it.
   5. A folder, a file without an execute bit, a missing entry, and an
      entry that `fs.info` cannot read are passed over. `null` means no
      entry matched.
3. Symbolic links. `fs.info` does not follow a link (it is `lstat`), so a
   link's target is learned by trying `fs.list` on it.
   1. A link to a file (`fs.list` says `not a directory`) matches.
   2. A link to a folder, and a broken link, do not.
   3. Gap: the target's execute bit and kind (file, socket or other) are
      not checked, so a link to a non-executable file matches.
      `proc.start` checks both. Wanted, as in docs/l4-search.md "Language and runtime gaps"
      item 4: `fs.info(path, follow: true)`.

## Tests

`tests/l5_which.rs` builds a folder with entries named `tool`: an
executable file (0o755), a group-executable file (0o614), a file with no
execute bit (0o644), a folder, a link to the executable, a link to the
folder, a broken link, and an executable `rel/tool` under the working
directory. `lib/which/harness/main.lsc` runs 16 cases over PATH strings that
order them: the first match wins, non-executable files and folders are
passed over, empty and relative entries are skipped, names with `/` and
the empty name are refused, and links follow item 3. It takes that
folder as an argument, so it sits in `harness/`, which `lsc test` passes
over and build.rs does not embed, not in `tests/`.
