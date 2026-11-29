---
n: 23
kind: break
fix: none
pr: lsc/shims-checker
---

# A local named `fs` cannot call the `fs` operations' names (S2-01)

1. What changed. The parser reads `fs.copyFile(...)`, `fs.walk(...)`,
   `fs.info(...)`, `fs.listInfo(...)`, `fs.makeTempDir(...)` and
   `fs.makeTempFile(...)` as the `fs` capability's calls, with their
   options, even where a local named `fs` hides the capability, as it
   always read `fs.open`, `fs.makeDirs` and `fs.writeAtomic`. S2-01 gave
   a local's method of one of the six names the call instead (N10, point
   2.5). Such a call on a local is now a compile error, for all nine, and
   for the new `fs.makeFifo`
   (docs/upgrading/next/small-stdlib-additions-friction-log.md).
2. What they see:

   ```
   error: `fs.walk(...)` is the `fs` capability's call, but `fs` here is a local `Tree`
     help: rename the local, as `files`: the parser gives `fs.walk(...)` the options of `fs.walk`, so it never calls a method of yours
   ```

   Where the local's method took another number of operands than the
   capability's, as `fs.info(a, b)`, the parser counts them first:

   ```
   error: `fs.info` takes 1 argument, found 2
     help: write `fs.info(path)`, or `fs.info(path, follow: true)` for the file a link at `path` leads to
     help: if `fs` here is a local of yours, rename it, as `files`: `fs.info(...)` is always the `fs` capability's call
   ```

3. Who it hits. No consumer: the locals named `fs` in project F and
   project Z are Lists, which have none of these methods.
4. What to do. Rename the local. lsc2 gives lsc's error for all nine
   names, with no stand-aside left, as for the fixture
   tests/errors/fs-local-walk.lsc.
