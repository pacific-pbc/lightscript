---
kind: behaviour
fix: none
pr: 11545
---

# `fs.info(path, follow: true)` crosses /proc's links to objects with no path

1. What changed. On Linux, `fs.info(path, follow: true)` of a /proc link
   whose text is no path, a namespace in /proc/<pid>/ns (`net:[N]`) or a
   pipe, socket or anonymous inode in /proc/<pid>/fd (`pipe:[N]`), or of
   a path whose links lead to one (`/dev/stdout` on a pipe), is now the
   object the link leads to, as stat(2) gives it. Native builds gave the
   link's own `FileInfo`; node builds failed with "not found", or a
   refusal under a narrowing. exe, cwd and root links, whose text is a
   path, were already followed. Without `follow:`, the link's own
   `FileInfo` as before. macOS has no /proc, and nothing changes there.
2. What they see:

   ```
   fs.info("/proc/self/ns/net", follow: true)
     before (native): kind "link", the link's own inode
     before (node):   IoError "not found"
     now (both):      kind "file", inode 4026531840, the namespace's,
                      the same in every process that shares it
   fs.info("/proc/self/fd/1", follow: true), standard output a pipe
     before (native): kind "link"; before (node): IoError "not found"
     now (both):      kind "other", the pipe's inode, as /dev/stdout's
   ```
3. Who it hits. Scripts that compare /proc ns or fd identities with
   `follow: true`: a process supervisor's install, which found the bug
   (two processes in one namespace looked different).
4. What to do. Nothing: the answer is now the one docs/reference.md
   already described ("the file a link leads to").

## Behaviour change

`fs.info(path, follow: true)` of a /proc link whose text is no path (a
namespace, pipe, socket or anonymous inode), or of a path that leads to
one, is now the object it leads to on Linux, natively and on node (next
release; this entry's item 1). Native builds gave the link's own
kind (`link`), inode and device; node builds failed with "not found" (a
refusal under a narrowing).

Not loud: ☑️ the change is in the result of a call that compiles and runs
unchanged, read from /proc at run time, which no compile error can see;
the old answers were wrong against the documented behaviour (Nov 17, on a
review).
