---
n: 42
kind: behaviour
fix: none
pr: lsc/lane5-macos-noc
---

# macOS programs' I/O makes raw system calls; x86_64 macOS is dropped

From two macOS changes (programs' I/O, and threads).

1. What changed. On arm64 macOS, a program's files, processes, sockets,
   signals, environment and name lookups run on the same LightScript
   runtime units as on Linux, over runtime/darwin.lsc's raw system calls.
   `src/runtime-io.c` and the macOS LLVM files are deleted, so no C is
   left in the compiler's runtime. Since the threads change a program's threads are
   raw Mach threads too, so it imports nothing from libSystem, and lsc2
   builds programs that use tasks for arm64 macOS. The Rust `lsc` no
   longer builds on x86_64 macOS.
2. What they see. Programs compile and behave as before, apart from
   items 15 to 18 of "Behaviour changes that compile unchanged". Building
   `lsc` on an Intel Mac stopped with (the Rust lsc's message; its last
   release is lsc-89a37e35):

   ```
   error: lsc runs on arm64 macOS only: x86_64 macOS was dropped as a host of programs. Build lsc on an Apple Silicon Mac, or on Linux.
   ```

3. Who it hits. No x86_64 macOS `lsc` was ever published
   (the release hash list names only `aarch64-apple-darwin`), and no
   Mac in the fleet is an Intel Mac. Items 15 to 18 hit a macOS program
   that looks up a `.local` name or a name only a VPN's DNS knows, that
   reads the home directory or user name with `HOME` unset, or that copies
   files (large ones, or ones whose extended attributes or ACLs matter).
4. What to do. Nothing for most programs. Use an Apple Silicon Mac or
   Linux to build `lsc`. For a `.local` host, use its address or an
   /etc/hosts line, and set `HOME` where a program needs its home.
