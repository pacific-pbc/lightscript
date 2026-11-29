---
kind: behaviour
fix: none
pr: 29858
---

# A folder dependency that no repository names is named `<dep-name>/<path-in-dep>`, so a build gives the same bytes from any folder

From the dependency source names change (the path-free program places
design, amendment of Nov 27 2026).

1. **What changed.** A file of a folder dependency (`--dep name=folder`
   or a deps.lsc `Dep`) gets the name `<dep-name>/<path-in-dep>` when no
   repository names it: no `.git` above the program's folder, or the
   dependency outside that repository. This name shows in an error
   trace's places, `e.trace()`, `main`'s error report and the heap's stop
   lines.
   - Before, such a file was named from the deepest folder that held
     both the program and the dependency, or by its absolute real path,
     so the bytes changed with the folder the build ran in.
   - A deps.lsc dependency `m` at `../lib` with no `.git` above it used
     to show as `lib/m.lsc`. It now shows as `m/m.lsc`.
   - A file of the repository keeps its repository-relative name.
2. **`callerLocation()` too.** A folder dependency's file written as an
   absolute path is named the same way: by `--dep m=/abs/folder`, or a
   deps.lsc path reached through a link. A relative path stays as
   written. A page build of several libraries and a `--dev` build's
   codec notes name them the same way.
3. **Back to the host's paths.** `lsc build --absolute-source-paths`
   names those files by their absolute real paths in a native build; a
   JS target (node, js, dom, `--page`) refuses it. It is for debugging
   on one host, and it is off by default.

## Behaviour change

A folder dependency with no repository around it, or outside the
program's repository, is named `<dep-name>/<path-in-dep>` in error traces,
heap stop lines and, when written as an absolute path, `callerLocation()`.
Before, it was named from a shared folder, or by its host path. A test
that matches such a trace text (`lib/m.lsc:5`) now sees `m/m.lsc:5`.
`lsc build --absolute-source-paths` brings the host paths back.

Not loud: a trace's text is a string at run time, so no compile error can
see it. ☑️ The language lead, Nov 27 2026: an upgrade note, not
an error.
