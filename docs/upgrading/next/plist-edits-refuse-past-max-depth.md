---
kind: behaviour
fix: none
pr: 8094
---

# `plist.setPath` and `plist.removePath` refuse an edit past 512 levels

From a break-glass follow-up of `lsc/plist`, review
follow-up 10: one depth limit, `plist.max_depth` (512), for reading,
editing and writing.

1. What changed. `setPath(v, path, to)` gives a `PathError` when `path`
   has more than 512 keys, or when its dicts and `to` together would
   nest arrays and dicts more than 512 deep, as `setPath(v, [], deep)`
   with a value built 600 deep. `removePath(v, path)` gives one when
   `path` has more than 512 keys, even where the first key is missing
   (it used to give `v` back at once). Before, both followed any path,
   and a long enough one ran out of stack.
2. What they see. A `PathError`, as `a key path of 513 keys is deeper
   than 512, the most a plist nests`, or `setting the value at a path of
   512 keys would nest arrays and dicts more than 512 deep`.
3. Who it hits. Outside lib/plist's own tests, lsc/svc's `launchdPlist`
   calls `setPath` with one-key paths on a dict of strings (one level),
   which it then puts under `EnvironmentVariables`; the whole plist it
   writes nests at most three levels (a list of calendar dicts), far
   below the limit, so it never sees the error; no plist in the repo
   nests past 10 levels.
4. What to do. Nothing for a launchd job or a settings file. A program
   that builds deeper values can't write them as a plist either (`write`
   gives a `WriteError`), so keep such data out of plists.

## Behaviour change

`plist.setPath` and `plist.removePath` give a `PathError` for a path of
more than 512 keys, and `setPath` for an edit that would nest more than
512 deep (next release; point 1 above). Before, such a call succeeded or,
for a long enough path, ran out of stack.

Not loud: ☑️ the limit is on the length of a runtime list and the depth
of a runtime value, which no compile error can see; both functions
already returned `Value | PathError`, so callers already handle the
error, and the one caller outside its tests, lsc/svc's `launchdPlist`,
edits a one-level dict of strings (review follow-up 10).
