---
kind: behaviour
fix: none
pr: 20201
---

# A narrowing whose last name is a link to a file is the link itself, and a narrowing may name a file not made yet

1. What changed. A narrowing (`fs.under(path)`, `fs.read.under(path)`,
   `fs.write.under(path)`) whose last name is a symbolic link to a file
   now narrows to the link's own path, not its target, on native and on
   node; one whose last name is a dangling link narrows to nothing. A narrowing whose last name is a link to a
   directory still resolves to that directory, as `fs.under("/tmp")` on
   macOS reaches /private/tmp. A narrowing whose last name does not exist
   yet now narrows to that one name, its parent's real path and the name,
   so `fs.write.under(path)` lets the first `fs.writeText(path, ...)`
   create it, and `fs.makeDir(path)` make it as a folder; it refused every
   call before (lib/svc's `install` under a grant of a LaunchAgents folder
   not made yet now makes it).
2. What they see. Under `fs.write.under("out/report.txt")`, where
   `out/report.txt` is a link to `/data/report.txt`, a write of
   `out/report.txt` follows the link to `/data/report.txt`, which is not
   under the narrowing, and is refused: "permission denied", kind
   `"sandbox"`. Natively it wrote `/data/report.txt` before; on node it
   was refused before too. With nothing at
   `out/report.txt`, the same write creates it; it was refused before.
3. Who it hits. A program that narrows to a link to a file and writes or
   reads through it. A search of this repo finds none. Whoever can write a
   narrowing's folder could plant such a link before a check and point the
   narrowing at any file the program may reach (the language team lead's
   option A).
4. What to do. Narrow to the file the link names, its real path, or to
   the folder that holds it.

## Behaviour change

A narrowing whose last name is a link to a file is the link's own path,
not its target, so a read or write through that link
is refused; a link to a directory still resolves. A narrowing whose last
name does not exist yet allows that one name, where it refused every
call.

Not loud: ☑️ what a narrowing's last name is, a link or a file or
nothing, is a fact of the file system when the program runs, which no
compile error can see (the language team lead's option A). The refusal is
"permission denied", kind `"sandbox"`, at the call; `tests/fs_under_new_file.rs`
holds each case natively and on node.
