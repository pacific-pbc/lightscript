---
kind: behaviour
fix: none
pr: 24869
---

# A trace names a file beside the program's folder from its repository's root, so a build's bytes are the same by any path

Amended Nov 25 2026.

1. What changed. A file outside the program's folder, such as a
   dependency reached by `../` in deps.lsc or `--dep`, is named in an
   error trace, `main`'s error report, the heap's stop lines and the run
   cache's key by its real path from the nearest folder at or above the
   program's folder that holds a `.git`, and by its absolute real path
   when it is outside that folder; with no `.git`, from the deepest
   folder that holds the program's folder and every such file.
   Before, it kept its path as the command line or deps.lsc wrote it.
   Files under the program's folder, carried packages and registry
   snapshots are named as before.
2. What they see. A trace line from CI's leak scanner, a package beside
   CI's folder, names the scanner's file from the repository's root
   whether CI is built by a relative path or by `$PWD/` and that path;
   the `$PWD/` build named it by its absolute path,
   `(/home/.../cli.lsc:94)`.
3. Why. Those absolute names made one program's bytes depend on how its
   path was written: CI built at one commit gave 0c0430c7 one way and
   7b127b04 the other.
4. What to do. Nothing, unless a test compares a trace's file for a
   dependency beside the program with the path as written: compare it
   with the name from the repository's root.

## Behaviour change

An error trace names a file beside the program's folder from the
repository's root that holds it (absolute when outside it), or with no
`.git` from the deepest folder that holds the program's folder and every
such file, not as written (next release).
A program built by `lsc build $PWD/<path>` names such a file from the
repository's root, where it named the absolute path.

Not loud: ☑️ a trace's text is what a program prints at run time, which
no compile error can reach; the change makes a program's bytes the same
however its path is written (the language team lead, Nov 25 2026).
