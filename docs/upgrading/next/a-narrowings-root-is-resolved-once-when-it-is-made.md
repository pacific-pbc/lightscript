---
kind: behaviour
fix: none
pr: 20413
---

# A narrowing's root is resolved once, when the call makes it

1. What changed. A narrowing (`fs.under(path)`, `fs.read.under(path)`,
   `fs.write.under(path)`) resolves its path once, as the call that
   passes it runs, and keeps that real path; each file operation under it
   compares with the kept path and never resolves the narrowing again, on
   native and on node. A `--grant`
   narrowing is resolved as `main` starts.
2. What they see.
   1. A link swapped in at the narrowing's name, or anywhere on its path,
      after the call made it no longer moves it: an operation through the
      link is refused, "permission denied", kind `"sandbox"`. Before, it
      went wherever the link pointed at that moment.
   2. A narrowing whose path does not resolve when the call makes it (a
      missing parent, a folder it may not search, a loop of links)
      refuses every call, and stays refused after the folder appears.
      Before, it started working once the folder existed.
   3. A symlink-flip deploy (`current` pointed at a new release) reaches
      each narrowing made after the flip; a narrowed function already
      running keeps the release it started with until it is called
      again. A rename-over deploy, a new folder (not a link) renamed over
      the old path, reaches every narrowing, old and new.
   4. `fs.removeOnExit(path)` under a narrowing resolves the path's
      parent before it compares, its last name kept as written. A path
      through a link in its middle that leads outside the narrowing is
      refused at registration, kind `"sandbox"`; before, it was
      registered and its removal failed at the exit.
3. Who it hits. A program that narrows to a folder before it makes it,
   and a program that relied on a narrowing following a link changed
   while its narrowed function ran. One package server relied on the
   second: it is changed (item 4).
4. What to do. Make the narrowing after its folder exists, and to follow
   a flipped link, call the narrowed function again: each call narrows
   anew. A long-running program that narrows once to a path some deploy
   flips (a `current/`, `live/` or `active/` link, switched by rename or a
   new link) narrows anew for each request, or narrows to that path's
   parent and reads through the link, so each read resolves the link as it
   stands then, inside the pinned parent. That package server is the example: it served under
   `fs.read.under(<srv>/current)`, which a publish switches to a new
   snapshot. Pinned, it would have refused the new snapshot until it
   restarted. It now narrows to `<srv>` and reads `<srv>/current/...`
   (its `servedFolder`).

## Behaviour change

A narrowing's path is resolved once, when the call makes it, and later
changes to links on it do not move it; one that does not resolve then
refuses every call, even after its folder appears; and
`fs.removeOnExit` refuses at once a path through a link in its middle
that leads outside the narrowing.

Not loud: ☑️ whether a narrowing's path resolves, and where its links
lead, are facts of the file system when the program runs, which no
compile error can see. The refusal is
"permission denied", kind `"sandbox"`, at the call;
`tests/fs_under_pin.rs` holds each case natively and on node.
