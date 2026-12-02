---
kind: behaviour
fix: none
pr: 21289
---

# Known issue in lsc releases before lsc-b043e5f4: a task's stack could overrun its segment and silently overwrite memory (fixed for hosted targets)

From the fix (merged Nov 24 2026 as 0c5fd5e7) and its follow-up.

1. What was wrong. A program with tasks could silently overwrite memory before it ever crashed: tests/programs/tasks-segment-release.lsc ran clean on arm64 Linux at every commit measured from 1b631bb6 (Nov 5) through Nov 15, while its counted stack work overran the reserve. When a task's stack grew past a segment, the runtime took and gave back a segment while it was still running on the caller's segment, in the 1,024 bytes it keeps free under a segment's limit. That work used more than 1,024 bytes, so it wrote below the segment's start, into whatever memory sat there.
   - Measured before the fix:
     - in a run, from a `--dev` build of the fix's own tree (not re-measured on a release): x86_64 1,184 bytes, arm64 Linux 1,488 bytes;
     - counted from frame sizes on the lsc-0e054288 release build: with `LSC_REUSE_VALUES=on`, x86_64 1,264 bytes, arm64 Linux 1,520, arm64 macOS 1,488; with its default, reuse off, arm64 Linux 1,472.
   1. Silent corruption came first. A program could overwrite memory below its stack segment with no crash and no error. From 1b631bb6 through Nov 15, tests/programs/tasks-segment-release.lsc did not crash in 60 of 60 arm64 runs at each commit measured, yet its counted stack work overran the reserve.
   2. Crashes came later, on arm64, from 0f08b48b (lsc2's value reuse, Nov 24 2026). Reuse made the stack-call path's frames 48 bytes deeper (1,472 bytes counted at its parent, which has no reuse pass, and 1,520 at it with reuse on, both built from source), which turned the silent overrun into a SIGSEGV. Under QEMU, tests/programs/tasks-segment-release.lsc crashed as follows (40 runs each):
      - lsc-50114873 and lsc-3516b440, before 0f08b48b: 0 (lsc-788658d2, the last release before it, was not run);
      - lsc-b5cfa311: 29; lsc-dfbbe96b: 26; lsc-e3ea49a9: 27; lsc-cb05ac53: 27, all with reuse always on;
      - lsc-0e054288, which turned reuse off by default: 0, and 25 with `LSC_REUSE_VALUES=on`;
      - the fixed lsc-90ee30e7: 0.

      lsc-ba59f35a, between lsc-dfbbe96b and lsc-e3ea49a9, was not run; it is expected to crash the same way. tests/programs/tasks-spare-dynamic.lsc crashed at exit in 60 of 60 runs on a host where the overrun landed in mapped memory.
   3. On x86_64, no crash was seen in 400 runs, and arm64 macOS was not run. The code overran the reserve on both, so it could still change memory silently.
2. Which releases. On hosted targets (Linux and macOS, x86_64 and arm64), every lsc release without the fix, 0c5fd5e7, whose programs use tasks. No release before it is known clean.
   - On x86_64 and arm64 Linux, the stack work first measured over 1,024 bytes at 1b631bb6 ("Runtime: workers keep spare segments, small worker calls run in place", Nov 5 2026), counted from frame sizes along direct calls:
     - x86_64: 880 bytes at its parent, 1,120 bytes at it;
     - arm64: 928 bytes at its parent, 1,168 bytes at it.

     Before it, the take and give-back already ran on the caller's segment, and with no spare segments every return took the deep release path. That path was 928 bytes on arm64, only 96 bytes under the reserve, and indirect calls are not counted. So releases from before 1b631bb6 are not cleared. lsc2 could not build a task program for arm64 macOS before a commit between Nov 5 and Nov 10. From then on, arm64 macOS is over the reserve (1,584 bytes at lsc-642a423a).
   - To check yours, run `lsc --version`, which prints its commit. Then, in a lightscript checkout, run `git merge-base --is-ancestor 0c5fd5e7 <that commit>`. If it fails, your release has the bug.
   - On bare metal (`none-arm64`), take every release as affected, lsc-b043e5f4 and later included (item 3). Its path differs from the hosted one, and was not measured.
3. Fixed in lsc-b043e5f4 and every later release for hosted targets: Linux and macOS, on x86_64 and arm64. The runtime now does that work on the worker's own stack.
   - Bare metal (`none-arm64`) still does it on the caller's segment and is not fixed. The maintainers own it, and it gets fixed when a bare-metal program uses tasks. Meanwhile, a bare-metal task whose calls all fit in its first stack segment never takes this path: the runtime only takes or gives back a segment when a call's frame doesn't fit (`stackCall`). How far the bare-metal path overruns has not been measured.
   - On hosted targets, `LSC_STACK_RESERVE_CHECK=1` checks a program's segment calls against the reserve, and stops it if one comes within 256 bytes (tests/stack_reserve.rs).
4. What to do. Move to lsc-b043e5f4 or later, then rebuild every program that uses tasks: `lsc update`, then rebuild. A program built with an affected release keeps the bug until it is rebuilt. On bare metal, rebuilding does not remove it.

## Behaviour change

Programs built with lsc-b043e5f4 or later for a hosted target no longer overwrite memory below a task's stack segment when a task's stack grows past a segment. Programs built with an affected release (item 2 has the check) can silently overwrite memory, and should be rebuilt.

Not loud: this is a memory-safety fix in the runtime, and a compile error cannot point at a program the old runtime corrupted (☑️ the maintainers asked for the affected releases to be marked).
