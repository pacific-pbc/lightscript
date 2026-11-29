---
kind: behaviour
fix: none
pr: 34578
---

# deps.lock records each release's tar sha256, so its first `lsc pkg lock --check` says it is not current

For Bazel builds that fetch locked registry packages from a by-hash
mirror.

1. What changed. `lsc pkg lock` writes a `tar sha256:<hex>` line under
   the `tree` line of each release a deps.lock selects: the sha256 of the
   release's deterministic tar, which a Bazel build downloads from the
   mirror. New commands: `lsc pkg tar`, `lsc pkg verify` and `lsc pkg
   mirror`; and `lsc pkg lock --bzl` also writes deps.lock.bzl beside
   deps.lock, for a Bazel build to load.
2. What they see. A deps.lock written before this still reads and
   builds, but `lsc pkg lock --check` says it is not current. An older
   lsc refuses a deps.lock that has the line (`tar` is not a field).
3. Who it hits. A folder with a deps.lsc registry row whose CI runs `lsc
   pkg lock --check`, once. package.lock is unchanged.
4. What to do. Run `lsc pkg lock <dir>` and commit the diff, the `tar`
   lines alone.

## Behaviour change

`lsc pkg lock` adds a `tar sha256:<hex>` line to each selected release in
deps.lock; run it once and commit.

Loud: `lsc pkg lock --check` fails naming deps.lock as not current;
`tests/registry.rs` `a_deps_lock_records_each_release_tar` holds it.
