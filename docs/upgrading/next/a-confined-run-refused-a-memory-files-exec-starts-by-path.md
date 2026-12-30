---
kind: behaviour
fix: none
pr: 40718
---

# A confined `lsc run` that the system refuses a memory file's exec starts the program by path, and says so

Found under Bazel's linux-sandbox, which gives EACCES on the exec of a
memory file on a host whose `vm.memfd_noexec` is 0.

1. What changed. A confined `lsc run --os-sandbox` starts the program it
   built from a sealed memory file of the bytes it checked. Where the
   system refused to make or execute that memory file (`vm.memfd_noexec`
   2, or a sandbox's policy on lsc's own process), the run refused with
   exit 1 ("image: this system refuses to execute a memory file (its
   vm.memfd_noexec setting); ... `LSC_RUN_START_IMAGE=off` starts it by
   path"). Now it starts the program by its path, after the same checks
   of the signed grants and the program's SHA-256, under the same
   confinement, and says so once on standard error, as a run whose
   own process is already confined does: `lsc run: starting the
   program by path, not from its checked bytes: <the refusal>`
   (compiler/lsc/run.lsc, `imageStartAnswer`). The refusal's own words
   now end "(its vm.memfd_noexec setting or a sandbox policy)". Every
   other `image:` refusal (a memory file that could not be made, filled,
   sealed or read back the same, a `#!` script, a missing loader) still
   refuses and names the kill switch.
2. What they see. Those runs run where they failed, with that one line
   on standard error.
3. Who it hits. Confined runs on a host with `vm.memfd_noexec` 2, or in a
   sandbox that refuses a memory file's exec, such as Bazel's
   linux-sandbox; a test there that wants standard error empty sees the
   line.
4. What to do. Nothing; `LSC_RUN_START_IMAGE=off` starts by path without
   the line.

## Behaviour change

A confined run that the system refuses a memory file's exec starts by
path and says so on standard error, where it refused (next release).

Not loud: ☑️ whether the system refuses a memory file's exec is a fact of
the host or sandbox at run time, which no compile error can see; a run
that worked before works the same, and one that failed now runs (found in
a large program's Bazel linux-sandbox test runs on a build host, Dec 12
2026).
