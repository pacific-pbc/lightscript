---
kind: behaviour
fix: none
pr: 8094
---

# `plist.parse` takes and refuses what CoreFoundation does

From review follow-ups on `lsc/plist`, checked against CoreFoundation's
CFPropertyList.c, which plutil and launchd use.

1. What changed. `plist.parse` now reads a DOCTYPE with an internal
   subset, `<?...?>` between elements, a `<real>` past float64's range
   (`1e400` is +infinity, as `strtod` gives it), entities and CDATA
   sections in a `<real>`, white space between an integer's sign and
   digits. It now refuses a comment inside `<string>`, `<key>` or
   `<data>`; an entity or CDATA section inside `<data>`;
   `<data/>`; white space inside `<true>` or `<false>`, as
   `<true> </true>`; white space after an integer or a real, before a
   named real (`<real> nan</real>`), or around a date; `-nan` and `+nan`; a
   real with no mantissa digit (`.`, `.e2`); a date that names no real
   date and time (`2026-13-99T99:99:99Z`, 29 February 2026), in
   `plist.Date(text:)` too; a character reference above U+FFFF; and a
   declared encoding other than UTF-8 (only `encoding=` with a quote
   right after it counts, as there). An attribute's quotes no longer
   hide a `>`: the tag ends at the first one, as there.
2. What they see. A file that read before may be a `ParseError`, as
   `line 3, column 1: the date "2026-13-99T99:99:99Z" has month 13: a
   month is 01 to 12`; one that was refused may read.
3. Who it hits. Every plist in this repo still reads the same (the PR's
   check over all of them). Outside lib/plist, lib/svc's tests read
   back a plist `write` made, and one program calls it:
   a Mac health-check tool's `launchd_bg` check (`parseAgentPlist`) parses
   each LaunchAgent plist on the Mac. A plist it newly refuses is
   converted with `plutil -convert xml1` and parsed again while the
   scan has time left. If that conversion fails with time still left,
   or its output is refused too, the check skips the file and keeps
   that job's previous reading; if the scan's time runs out first, the
   scan stops there and that file and the rest are not checked this
   run (`not_checked`), as for any file at the deadline.
4. What to do. Nothing for a file plutil wrote. For a hand-written one,
   do what the error says.

## Behaviour change

`plist.parse` refuses some plists it read before and reads some it
refused, to match CoreFoundation (next release; point 1 above). A
program that read a file with a comment inside a `<string>`, `<data/>`,
or white space after a number now gets a `ParseError` naming the line,
and one that relied on `<real>1e400</real>` being refused gets
+infinity.

Not loud: ☑️ the change is in what a file holds, which no compile error
can see; each refusal is a `ParseError` with the line and column, and
the one program that calls it, a host health check's `launchd_bg` check, tries
a refused plist again through `plutil -convert xml1` while its scan has
time left, and otherwise skips it (keeping that job's previous reading)
or, at its deadline, leaves it not checked.
