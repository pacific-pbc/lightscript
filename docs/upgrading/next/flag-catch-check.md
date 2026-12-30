---
kind: break
fix: none
pr: 31868
---

# A `catch` after one of lsc/flags' getters is an error, counted per repo in `lsc-baselines.txt` as `flag-catch` lines

1. What changed. `lsc check`, `lsc build` and
   the builds `lsc run` and `lsc test` make stop on a `catch` after
   `getBool`, `getInt`, `getString`, `getList`, `optBool`, `optInt` or
   `optString` of `flags.Parsed`, in any file that is no test or fixture
   (the paths hand-json leaves out). A getter errors only on the program's
   own misread, so its `catch` turned a renamed flag into the fallback,
   silently. The checker finds the getters by their linked names: a
   method of your own with the same name is no site, and
   `flags.values(...) catch` is none, except `catch G()` with the values'
   own type (docs/upgrading/next/flag-catch-wide-sites.md). There is no allow comment. Existing
   sites are counted, a `flag-catch <path> <count>` line per file in the
   repo's `lsc-baselines.txt` (baselines.lsc, as hand-json's): more sites
   than the line errors at each, fewer errors once ("stale baseline").
   Since only the type-check finds the sites, `lsc fix --write-baseline
   flag-catch` counts them itself (each folder as a library, a folder of
   separate programs file by file), or writes the lines from
   `--site-counts` output (`--counts <out>...`); `--initial` writes the
   first lines, and a file no check or counts file measures keeps its line.
   With the switch on, `--site-counts` writes the file's `flag-catch`
   counts and a build or run given it takes no kept executable (off, it
   counts none, as hand-json).
2. What they see.
   ```
   main.lsc:19:39: error: flag-catch: main.lsc has 1 sites; lsc-baselines.txt allows 0; `getBool("verbose") catch ...` turns a misread of this program's own flags into the fallback; read the command's values with `flags.values` (docs/l8-flags.md), or drop the `catch` where the function returns FlagError
   main.lsc:1:1: error: flag-catch: stale baseline: main.lsc now has 1 sites; run lsc fix --write-baseline flag-catch to lower it
   ```
3. Who it hits. A program that `catch`es a getter's error: about 414
   sites outside tests at the decision's sample. The check is on by
   default; a repo without its `flag-catch` lines writes them as step 4
   says before it moves to this release.
4. What to do. Read the command's values with `flags.values` (docs/l8-flags.md),
   or pass the getter's error up with `!`; or count the sites:
   `LSC_FLAG_CATCH=on lsc check --site-counts <out> <program>` for each program, then `lsc fix
   --write-baseline flag-catch --initial --counts <out>...` at the repo's
   root. The check is on by default; `LSC_FLAG_CATCH=off` turns it off
   for a run.
