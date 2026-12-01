---
kind: break
fix: none
pr: 20550
---

# `lsc run --os-sandbox` is stable, and refuses where the OS can't hold what the program was not granted

1. What changed. `lsc run --unstable-os-sandbox` is now `lsc run
   --os-sandbox`.
   The old spelling is refused, by every command, with the new one. And
   the flag no longer warns and runs where the OS can't hold the
   program's rules:
   1. On a host that is not Linux, `lsc run --os-sandbox` refuses
      before it builds, except on macOS, where it now confines the
      program under a Seatbelt profile by default
      (docs/upgrading/next/macos-confined-starts-use-seatbelt-by-default.md).
      There it refuses with `LSC_CONFINE_MACOS=refuse` in lsc's
      environment, the kill switch, and inside another sandbox (every
      run on our Mac CI hosts) or where `/usr/bin/sandbox-exec` is
      missing, naming the cause (`lsc doc sandbox`, item 6). `lsc build` and the other commands
      refuse the flag on every host: only `run` takes it.
   2. On a Linux kernel without Landlock (before 5.13, or without
      `landlock` in its LSMs) or without seccomp, the start fails and the
      program never runs.
   3. On a kernel whose Landlock has no signal scope (before Linux 6.12,
      ABI 6), a program without `proc` can now signal only its own
      process: its seccomp filter refuses `kill`, `tkill`, `tgkill`,
      `rt_sigqueueinfo` and `rt_tgsigqueueinfo` to any other pid, process
      group or every process (signal 0, which sends nothing, still goes
      through), `pidfd_send_signal`, and naming another process or group
      as a descriptor's SIGIO owner (`F_SETOWN`, `F_SETOWN_EX`,
      `FIOSETOWN`, `SIOCSPGRP`), with EPERM. Before, it could signal any
      process of the same user there. And on every kernel, a program
      without `proc` can change only its own limits, priority and
      scheduling: `prlimit64`, `setpriority`, `ioprio_set` and the
      `sched_set*` calls on another pid are EPERM (a limit set on another
      process, RLIMIT_CPU, could end it). This holds for every
      `proc.start(..., confine:)` child without `proc` too. Every
      confined program, whatever its grants, gets ENOSYS from the kernel
      keyrings (`keyctl`, `add_key`, `request_key`), as on a kernel
      without them, since its session and user keyrings hold other
      processes' secrets.
   4. A gap the program will hit, a move into another folder before
      Linux 5.19 (EXDEV), is a `note:` once the program started. Gaps
      that touch only what the program was granted, and the limits the OS
      rules have on every kernel, are in `lsc doc sandbox`; nothing is
      left unsaid.
2. What they see. On a host that refuses it (macOS with
   `LSC_CONFINE_MACOS=refuse`, or a host that is neither Linux nor macOS), or with
   the old spelling:

   ```
   error: `--os-sandbox` is turned off on this host (arm64-macos) by `LSC_CONFINE_MACOS=refuse`: unset it to confine the program under Seatbelt, or run without `--os-sandbox` to rely on the language's checks alone
   error: `--unstable-os-sandbox` is now `--os-sandbox`: write `--os-sandbox`
   ```

   On a kernel without Landlock:

   ```
   error: `--os-sandbox`: this kernel has no Landlock (Linux 5.13 or later, with `landlock` in its LSMs): run without `--os-sandbox` to rely on the language's checks alone
   ```

   Each exits with status 1, and the program does not run. On Linux 6.8
   (Landlock ABI 4), a program run with the flag and without `proc` that
   signals another process gets a `PermissionError` where it signalled
   before. `proc.sandboxWarnings` is unchanged, and `proc.start(confine:)` with
   `best_effort: true` still starts with the layers a system has; its
   children get the filter's new checks (Behaviour change, below).
3. Who it hits. Scripts that pass `--unstable-os-sandbox`, and runs with
   the flag on macOS with `LSC_CONFINE_MACOS=refuse`, inside another
   sandbox (our Mac CI) or without `/usr/bin/sandbox-exec`, or on a
   kernel without Landlock or seccomp, which
   ran with the language's checks alone and a warning. Our one tool that
   runs programs with the flag, a downstream agent harness's run command, runs its
   pinned lsc, and moves to `--os-sandbox` in the re-pin that takes this
   release. A native child of `proc.start(confine:)` without `proc` that
   signalled other processes, or set another process's limits or
   priority, gets EPERM, and so does a LightScript program run with the
   flag that is granted `proc.signal` but not `proc` and signals another
   process through `proc.attach` and `proc.sendSignal`, on a kernel before
   6.12 (as it already did from 6.12); and any confined native child, `proc` granted
   or not (an agent harness's confined shells and MCP servers among them), gets
   ENOSYS from the kernel keyrings.
4. What to do. Write `--os-sandbox`. Where the run is refused, run
   without the flag: the language's checks still hold, which is all the
   warning gave there before. A program run with the flag that must
   signal other processes lists `proc` in its `main`.

## Behaviour change

A child started with `proc.start(..., confine: grants)` whose grants
leave out `proc` can no longer set another process's limits, priority
or scheduling on any Linux kernel, nor, before Linux 6.12, signal
another process or make one a descriptor's SIGIO owner: those calls
return EPERM where they returned 0. And every confined child, whatever its grants, now gets ENOSYS from
`keyctl`, `add_key` and `request_key`, where they worked. A LightScript program sees the
signal part only through `proc.sendSignal` on an attached handle, granted
`proc.signal` without `proc`, before Linux 6.12, where it now behaves as
it already did from 6.12; the rest only a native child sees.

Not loud: ☑️ the calls are made by a
native child, at run time, through the kernel, so no compile error of
the program that starts it can reach them; `confine:`'s documented
contract (the child "can do no more than those grants") already said
they were refused, and the tests in tests/os_sandbox.rs hold the new
behaviour.
