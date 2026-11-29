# P6: `lsc pkg add`, `lsc pkg update`, and the release's publish time

P6 builds on the design "LightScript: packages, the lock file and the registry".
The build calls, each ☑️ with an independent review, are in
that design's sections on `lsc pkg add`, `lsc pkg update` and the release's publish time.
P6 builds on the log of [P3a](p3-log.md), the yanks and blocks of
[P3b](p3b-owners.md), the URL client of [P3c](p3c-serving.md) and the
gates of [P4](p4-audit.md).

## Takeaways

1. Adding a dependency is one command: `lsc pkg add app lsc/json` writes
   one `Dep(...)` line into `app/package.lsc` at the newest release at
   least 3 days old, granted exactly the capabilities it declares, and
   locks. `lsc pkg add app lsc/json lsc/http` adds both in one edit and
   one lock. `lsc pkg update app lsc/json` raises the minimum within its
   line; `@2` moves to another line and refuses a release that asks for
   more than its grant.
2. A release younger than 3 days is never picked unless the command names
   it (`lsc/json@1.2.0`), as pnpm's `minimumReleaseAge` does. The
   hijacked releases of ua-parser-js were live for about four hours.
3. The log writer stamps each release with `published <unix seconds>`,
   after the owner's signatures. The owner's keys do not sign it, so a
   stolen owner key alone cannot make a release look old.
4. An older `lsc` refuses a log with the new line, loudly (`a log entry
   ends with sig lines`), so clients and witnesses upgrade before the
   first stamped release (docs/upgrading/2026-11.md, N31).

## The publish time

1. A release entry is its statement, its `sig` lines, then one line
   `published <unix seconds>`:
   ```text
   lightscript-release v1
   name lsc/json
   version 0.1.0
   tree sha256:…
   caps -
   sig <hex>
   published 1793900000
   ```
2. The owner's keys sign only the statement, as before. The log key's
   checkpoint covers the whole entry, so the time is the log's word.
3. The writer takes the time from its own clock, never from a command,
   a flag or an environment variable. Tests make old releases through
   `Publishing::append_release_at`, a library call no command reaches.
4. Times never go down along the log: the writer stamps the larger of
   its clock and the newest release's time, and a client refuses a log
   whose times go down:
   `` the log's release at entry 2 is stamped 100, before the release at entry 1 (200): the registry misbehaved ``.
5. The writer refuses to write when its clock reads more than a day
   before the newest release's time: `fix the clock, then publish`.
6. One byte form: decimal, no sign, no leading zero, last in the entry.
   A client refuses any other bytes, as for every entry.
7. A release written before P6 has no time. Its age is unknown, so `add`
   and `update` take it only by name. A registry with no log has no
   times at all.
8. What the age rule trusts: the writer's clock and the log key. Whoever
   holds both the owner key and the log key can stamp a new release as
   old as the release before it; that append is consistent, so fork
   detection does not object. Witnesses that check new entries' times
   against their own clock would close it (a follow-up).

## `lsc pkg add <dir> <owner/name>[@<version>|@<line>]...`

1. The registry is the manifest's `registry:`. A manifest that names none
   gets `registry: "https://pkg.lightscript.org"`, written into it.
2. The pick: the highest version that is not yanked, not blocked, not a
   pre-release, and at least 3 days old (259,200 seconds) by its
   `published` time. `@2` or `@0.4` picks within that line. `@1.2.0`
   takes that version at any age; a blocked one is refused, and a yanked
   one is taken with a loud warning. `@1.2` names neither and is refused.
3. When nothing is old enough, the error names the newest release, its
   age, and the command that takes it:
   `` no release of `lsc/json` is at least 3 days old: the newest, 0.1.0, was published 5 hours ago; to take it anyway, run `lsc pkg add app lsc/json@0.1.0` ``.
   An older release that is old enough is picked instead, with a note
   that names the newer one.
4. Before any edit, `add` prints where the release comes from (registry,
   log entry, owner, key fingerprint, age) and what it grants:
   `` GRANTED to lsc/tick: clock. These are the capabilities lsc/tick 1.0.0 declares; read the `grant:` in app/package.lsc before you commit it. ``
5. It writes `Dep(name: "json", pkg: "lsc/json", version: "1.1.0",
   grant: [])`: the name after the `/`, the exact version, and the grant
   equal to the declared capabilities (`[]` when none).
6. A package grants only what it declares itself (P1), so `add` refuses
   a release whose capabilities the root does not declare, before any
   edit, and says to declare them.
7. It refuses a local name or a package already in `deps`, and names
   `lsc pkg update`.
8. Then it runs what `lsc pkg lock` runs, gates included, and accepts
   `NewPackage` for the package it adds: the new line, with its explicit
   grant, is that review.
9. It takes several packages: `lsc pkg add app lsc/json lsc/http@1`.
   Each is picked and checked as above, and shows its origin and grant,
   before any edit. Then every `Dep` goes into package.lsc in one edit,
   in the order given, and one lock runs, all or nothing: if any pick or
   the lock fails, package.lsc and package.lock are unchanged. Two specs
   that name the same package, or the same local name (`lsc/json` and
   `acme/json`), are refused. Each exact `@<version>` skips the age rule;
   every other release new to the lock must still be old enough. When a
   pick fails for age, the command it names keeps the other specs as
   given: `lsc pkg add app lsc/json@1 lsc/yaml@0.1.0`.
10. Why several at once: the lock checks the whole program, so a program
    that imports two packages its manifest does not list yet
    (`import json` and `import http`) could never add them one at a
    time. Adding `lsc/json` failed at `import http`, adding `lsc/http`
    at `import json`, and each add put package.lsc back. This was found
    adding lsc/json and lsc/http from pkg.lightscript.org to a real
    program (Nov 5).

## `lsc pkg update <dir> <owner/name>[@<version>|@<line>]` and `--all`

1. With no `@`, the minimum rises to the newest release at least 3 days
   old on the dependency's own line. When every release on the line is
   younger, there is nothing to update, and `--all` goes on.
2. `@<line>` moves to another line; `@<version>` takes that version. Only
   a named version lowers a minimum, and says so; `@<line>` that would
   lower it is refused and names the version to write.
3. For each change it prints the design's diff:
   ```text
   lsc/json 1.2.0 -> 2.0.0
     capabilities: + clock       (not in grant: [])
     owner: lsc (unchanged)   key: unchanged   new deps: none
     source: 2 files changed, +2 -2    lsc pkg diff app lsc/json 1.2.0 2.0.0
   ```
   `from` is the version the lock selects on that line, else the
   requirement's minimum.
4. A release that asks for more than the dependency's grant is refused,
   on a new line and within one (a release that publish's surface check,
   [the publish check](p6-publish-check.md), refuses never widens within a line, but a
   registry may hold releases from before it):
   `` lsc/json 2.0.0 asks for `clock`, which its grant does not allow: add `clock` to the grant in app/package.lsc, or stay on 1.x ``.
5. `--all` updates every registry dependency within its line. When
   nothing moves, it says `nothing to update` and exits 0.
6. Then it runs what `lsc pkg lock` runs, every gate included.

## Both commands

1. After the lock resolves, every release that is new to the lock and
   comes from a log must be at least 3 days old too, dependencies of
   dependencies included, unless the command names that exact version:
   Minimal Version Selection can select more than the command picked.
   `lsc pkg lock` alone never applies the age rule.
2. All or nothing: they write package.lsc, lock, and put package.lsc back
   if the lock fails, then say `app/package.lsc and app/package.lock are
   unchanged`. Neither the edit nor the restore overwrites another edit
   made while the command read the registry: each first checks that the
   file holds what the command last saw.
   package.lock is written last, through a rename.
3. They work with a registry directory, a `file://` URL and an `https://`
   URL, through the client's `Location`; the network is read only
   through `curl`.
4. `lsc fmt` does not format a manifest yet (`expected fn, found
   Package`), so the edits keep the file's own style: a list written one
   item per line gets a new line at the items' indent; one written on a
   line gets `, Dep(...)`; commas and trailing commas follow the list.
   Every other byte, comments included, stays. Each edit is checked by
   parsing the result against the expected manifest.

## Not in P6

1. The surface check at publish is its own part of P6:
   [p6-publish-check.md](p6-publish-check.md).
2. A local name of one's own for a second line of a package (`--name`).
3. Witnesses that check a new entry's time against their own clock.
4. `lsc pkg update` of a path dependency.

## Tests

1. `pkg/src/pick.rs`: the age rule and its edges, a named version, lines,
   yanked, blocked and pre-release versions, no time, a time after the
   clock, and the spec syntax.
2. `pkg/src/registry.rs`: a stamped release and the statement it leaves
   unsigned; a clock that went back, within a day and beyond it;
   `releases`; times that go down, and each non-canonical form.
3. `src/manifest_edit.rs`: lists one per line, with commas, trailing
   commas, on one line, empty; missing `registry:` and `deps:`; comments;
   a version replaced in place; a manifest that does not parse.
4. `tests/add_update.rs`: the age rule, its error and its named escape;
   a line; a registry directory; an unknown package; no registry in the
   manifest; the file's style; the grant and the implied `NewPackage`;
   update within a line, by name, to a new line with and without
   widening; `--all`; yanked and blocked; a young dependency of a
   dependency; two packages in one `add` that neither locks alone; a
   package or a local name given twice; one bad spec, which leaves both
   files unchanged; two named versions younger than 3 days, both taken,
   and a young dependency still refused next to a named one.
