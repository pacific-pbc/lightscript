---
kind: behaviour
fix: none
pr: 22090
---

# On arm64 macOS, every program's `main` runs on the scheduler's growing stack segments, as on Linux

From the Mac stack-segments change.

1. What changed. A Mac program that starts no task ran `main` on the
   operating system's stack (8,176 KiB under the default `ulimit -s`),
   so a recursion deeper than that died by SIGSEGV with no output, and
   `--stack` did nothing. Now every arm64 macOS program runs `main` as
   the scheduler's first task on stack segments that grow, as every
   Linux program has since an earlier release: the recursion runs, and one deeper
   than `--stack` stops with the budget's line, then SIGKILL (status
   137).
2. What they see.

   ```
   lsc: out of memory: the stack budget (16 MiB) ran out; build with a larger --stack
   ```

   where they saw `Segmentation fault: 11` (status 139) before. A program
   that `lsc2`'s checker stands aside at, or whose typed lowering has no
   code yet, is now refused on a Mac as it is on Linux; before, a Mac
   build fell back to lsc2's N5 path.
3. Who it hits. Mac users of a program that recursed past 8 MiB of
   stack (lib/jsonpath's 600-deep jq `down` among them), and any test
   that counted on the SIGSEGV. Mac programs that start no task also
   start the scheduler's threads now, as on Linux. A Mac program whose
   recursion never ends now grows its stack until memory runs out, as on
   Linux, unless it is built with `--stack`.
4. What to do. Nothing; to cap a Mac program's stack, build it with
   `--stack`, as on Linux.

## Behaviour change

On arm64 macOS, a program that starts no task runs `main` on the
scheduler's growing stack segments, as on Linux (next release):
a deep recursion that died by SIGSEGV runs, and `--stack` now bounds it
with the budget's line and SIGKILL.

Not loud: ☑️ how deep a program recurses is decided at run time, which no
compile error can see; the change turns a crash into the Linux behaviour
(language team, Nov 24; tests/compiler_lsc2_n9.rs,
`lsc2_runs_main_on_stack_segments_on_this_machine`).
