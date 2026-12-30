---
kind: behaviour
fix: none
pr: 38422
---

# Long native Unix socket paths work on Linux

1. Native Linux `listen.unix` and `net.unix` accept a deep directory path
   even when its full spelling exceeds the 107-byte Unix socket address
   limit. The runtime opens the parent directory with `O_PATH` and binds
   or connects through `/proc/self/fd/<fd>/<basename>`. The basename and
   this short alias must still fit the kernel address limit. A system
   without a usable `/proc/self/fd` reports the operating-system error.
2. Capability narrowing still checks the caller's original path before
   opening a directory or socket. Final-component symlinks are still
   refused by listeners, stale sockets retain their inode checks, and
   closing a listener removes its original path. No process-wide working
   directory changes. A timed connect retains the parent descriptor only
   while retrying a full listen queue.
3. Native macOS keeps its 103-byte limit. Its error gives the path's byte
   count and says `try a shorter TMPDIR`. This change does not shorten a
   per-run temporary directory's random suffix. Node keeps its existing
   path-length limit and matches the macOS error advice.
4. Rebuild native programs with this compiler to take the runtime fix;
   no source rewrite is needed.

## Behaviour change

Long native Linux Unix socket paths that previously returned `InvalidError`
can now bind and connect when the parent exists and the short alias fits.

Not loud: ☑️ directory lengths depend on the machine at run time, so a compile
error cannot identify them (language-owner call, Dec 3 2026, item 9).
`tests/unix_long_paths.rs` covers the deep fixture path, capability refusal,
symlink refusal and original-path cleanup.
