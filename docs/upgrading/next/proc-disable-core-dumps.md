---
kind: new
fix: none
pr: 4736
---

# `proc.disableCoreDumps()` turns off core dumps

1. What is new (`lsc doc processes`): `proc.disableCoreDumps()` stops
   the system writing a core of the program, to a file or through a
   `core_pattern` pipe such as apport's, so no core can hold a secret
   from its memory. On Linux it marks the process not dumpable and sets
   its core file size limit (RLIMIT_CORE), soft and hard, to 1 byte,
   which a child it starts afterwards inherits; on macOS it sets that
   limit to 0 (docs/upgrading/next/proc-disable-core-dumps-stops-piped-cores.md
   says what changed from the first version, which set only the limit
   to 0). It gives `null | IoError` and does not
   wait. Under a `proc.only` narrowing it changes nothing and gives
   `SandboxError("permission denied")`, as `proc.umask` changes nothing
   there. It is native only: `--target node` refuses it at compile time,
   since node has no setrlimit.
2. What they see. Nothing that compiled changes: `proc.disableCoreDumps`
   was "unknown capability operation". A local or parameter named `proc`
   still hides the capability, so its own method of that name is still
   the one called.
3. Who it hits. No one. A fleet boot tool's execute-one calls it first, as
   the Python caller it ports called `resource.setrlimit(RLIMIT_CORE,
   (0, 0))`.
