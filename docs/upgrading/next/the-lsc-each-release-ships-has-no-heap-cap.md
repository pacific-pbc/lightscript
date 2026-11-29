---
kind: new
fix: none
pr: 2137
---

# The lsc2 each release ships has no heap cap, so it starts on small machines and under a low `ulimit -v`

1. What changed. The release tool built every stage of lsc2 with a
   heap budget, 4 GiB and then 8 GiB from Nov 6, and the budget is baked
   into the `lsc2-<target>` binary each release ships. A program refuses
   to start when its budget is more than the machine's memory or its
   RLIMIT_AS, so that lsc2 refused to start on a machine with less than
   8 GiB, or under `ulimit -v` below it. Now no stage gets a budget: the
   shipped lsc2 has the growable heap every program gets without
   `--memory`, so it starts wherever there is room for its code, its
   stacks and its first heap segment. Programs it builds are unchanged.
   The Rust `lsc-<target>` never had a heap budget.
   The measurements show the same build time and peak memory with and without
   the cap.
2. What they see. Where the old one refused, the new one runs. On Linux,
   where `lsc` is lsc2:

   ```
   $ ulimit -v 4194304; lsc --version
   lsc: memory budget exceeds RLIMIT_AS        # an 8 GiB release
   lsc <commit>                                # now
   ```

   A command that outgrows the memory the OS will give lsc2 now stops with `lsc: out of memory: the operating system refused a
   heap allocation`, or by the OOM killer, rather than at `the heap
   budget (8 GiB) ran out`.
3. Who it hits. Anyone who runs an `lsc2-<target>` release: our own
   machines, where an install tool puts it in place as `lsc`, and a person
   who installs one. The consumers pin `lsc-<target>`, the Rust lsc,
   which never had a cap.
4. What to do. Nothing. To bound a compile on Linux, run it under
   `ulimit -v <KiB>` or in a cgroup, as in
   `systemd-run --user --scope -p MemoryMax=8G lsc build ...`. macOS has
   no `ulimit -v`.
