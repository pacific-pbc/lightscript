---
kind: behaviour
fix: none
pr: 5608
---

# A listing keeps each entry that stays while the directory changes

1. What changed. `fs.list`, `fs.listRaw` and `fs.listInfo` read a
   directory once (runtime/io.lsc, `listInto`). They counted its entries,
   then read it again and kept that many, so an entry added between the
   two reads pushed the last one out of the listing, though it was there
   throughout. /proc lists processes in pid order: on one host (Nov 11 2026)
   its listing left out a sandbox user's user manager, then the highest of
   that user's pids, and a sandboxed PR runner took it as hidden (as under
   /proc's hidepid) and refused jobs.
2. What they see. A listing of a directory that other programs change
   while it is read, such as /proc, now holds every entry that stayed in
   it; whether one added or removed meanwhile is there is open, as with
   readdir(3). A directory that doesn't change lists as before. node's
   listing (`readdirSync`) did not have the bug.
3. Who it hits. Programs that list /proc or a busy folder: a
   sandboxed runner's leftover sweep and gate lock, a disk check of which
   processes use a folder, a mail tool's readers. Each now sees a process it
   could miss before.
4. What to do. Nothing.

## Behaviour change

`fs.list`, `fs.listRaw` and `fs.listInfo` of a directory that changes
while they read it no longer leave out an entry that stayed there
throughout (an entry added meanwhile pushed the last one out). Each
listing of /proc now names every process that ran throughout.

Not loud: ☑️ which entries a listing returns while other programs change
the directory is a run-time event that no compile error can reach; the
change is a fix that makes a listing hold what readdir(3) promises.
