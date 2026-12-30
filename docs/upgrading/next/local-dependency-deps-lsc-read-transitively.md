---
kind: behaviour
fix: none
pr: 41004
---

# Local dependency folders' `deps.lsc` files are read transitively

When a program depends on a local folder through `--dep` or `deps.lsc`,
adding a new dependency to that folder's own `deps.lsc` previously broke
every consuming root until every consumer copied the entry into its own
`deps.lsc`.

1. What changed. `folderDepGraph` / `commandPackagesFor`
   (`compiler/lsc/modules.lsc`) now reads each local dependency folder's
   own `deps.lsc` transitively across `lsc check`, `build`, `run`, `test`,
   `sources`, and `fix`, resolving each relative `Dep(path: ...)` from
   that dependency's folder and scoping its local bindings to that
   dependency package alone (never polluting the root or unrelated sibling
   packages). Root path bindings (`--dep` or a path row of the root
   `deps.lsc`) remain visible to every package and override a dependency
   folder's path binding for the same name, without reading the overridden
   path. A dependency's path row named like a root registry row, or its
   registry row named like a root path binding, is refused. Diamond
   dependencies, cycles, and self-aliases pointing to the same canonical
   directory share one compiled package and terminate cleanly; distinct
   dependency folders binding the same local name to different directories
   keep their own scoped bindings; dependency folders with both
   `package.lsc` and `deps.lsc` are refused; and registry rows in a
   dependency's `deps.lsc` require the same registry and a matching,
   version-compatible row locked in the root `deps.lsc`. Build and run
   caches and `lsc fix` snapshots track transitive `deps.lsc` files so
   edits invalidate warm caches cleanly.
2. What they see. Consumers no longer have to hand-copy transitive local
   dependencies into their own `deps.lsc`. Existing consumers that
   duplicate or intentionally override a dependency in their root
   `deps.lsc` or `--dep` keep working unchanged, and unrelated sibling
   subdirectories never clash with another dependency's private `deps.lsc`
   entries. If a dependency folder has a broken `deps.lsc`, mixes
   `package.lsc` and `deps.lsc`, or has an unmet registry row in its
   `deps.lsc`, commands now report that error directly.
3. Who it hits. Any multi-folder project using local `deps.lsc`
   dependencies.
4. What to do. Nothing for working setups. A root `deps.lsc` entry copied
   only so a dependency's files could import it, and not imported by the
   root's own files, can be removed when convenient. Keep an entry the
   root imports itself, or one that points at a different folder on
   purpose: a root path entry overrides the dependency's own.

## Behaviour change

`lsc` reads local dependency folders' `deps.lsc` files transitively,
scoping each dependency folder's local bindings to that package while
letting root path bindings override them (next release).

Loud: every newly refused case (a missing target directory, a syntax
error, a dependency folder mixing `package.lsc` and `deps.lsc`, a
dependency folder's own subdirectory clashing with its own `deps.lsc`, a
dependency's path row and a root registry row (or the reverse) sharing a
name, or a transitive registry row not satisfied by the root `deps.lsc`)
fails at load time with a compile error naming the file (and, for a
refused row, its line); root path overrides and scoped sibling
dependencies continue to succeed
(`tests/modules.rs` `transitive_deps_lsc_multi_hop_diamond_cycle_and_commands`,
`transitive_deps_lsc_sibling_clash_mix_and_registry_rules`).
