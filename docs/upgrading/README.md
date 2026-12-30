# Upgrading LightScript

Each release's breaking changes, and what to do about each, are in this
folder: [2026-11.md](2026-11.md) for the 2026-11 release and the changes
since, each of which is an entry in `next/`, one file per change
(`lsc run tools/upgrade-guide.lsc -- show` prints the changes since as
one section, as the next release will write it). Every break is a compile
error that says what to write instead.

## Run `lsc migrate`

When you move to a newer lsc, run `lsc migrate` in your project. It
reads which migrations your code has had from `lightscript.migrated` at
the project's root (and `--from`), and records the new lsc there, so each
migration is had once. This lsc makes no rewrite itself: the migrations,
and the edits they printed as before (`-`) and after (`+`), were made by
lsc's last Rust release, lsc-89a37e35 (compiler/lsc/migrate.lsc). So
where a migration is due (item 1), `lsc migrate` stops without rewriting
a source or writing the record, names the migrations and says to run
that release's `lsc migrate` first, then this lsc's; to find a whole
project's programs, it may already have read its standalone `.lsc`
files. Where none is due, it checks each build, prints `0 of <n>
migrations` and `changed 0 files`, and records the project only if every
build passes, no sources were named and `--check` was not given.

A normal run goes on when no migration or note that is not opt-in is
still due once `--from` and the record are applied. Six migrations in
[rules.json](rules.json) have no commit or time yet (item 5), so each is
due for any `--from` until the record lists it: they must be recorded
even with `--from`, and `--from` alone cannot clear them. A record that
lsc-89a37e35's `lsc migrate` wrote lists them, and `lsc migrate
--record` records them for code written for this lsc.

```
lsc migrate                              # the whole project, then record it
lsc migrate src/app                      # those sources; record nothing
lsc migrate --check                      # check; write nothing, not even the record
lsc migrate --json                       # the same, as one JSON object
lsc migrate --record                     # record the project; check nothing
lsc migrate --list                       # every rule, with its release
lsc migrate --list --json                # the same as data: rules.json here
```

1. **Where the code comes from.** `--from <version>` names the lsc your
   code was written for: a release tag (`lsc-0672d078`), a commit lsc
   knows, `2026-11`, a date (`2026-10-07`) or a UTC time. The record still
   counts with it: a migration or note that is not opt-in is due when it
   came after that version, or has no time yet, and the record does not
   list it. With no `--from`, the release that the project's `lightscript.pin`
   names stands for it, but only a release this lsc was built knowing (a pin
   at a local build, an unlisted commit or a release cut since says nothing).
   A pin at lsc's last Rust release, lsc-89a37e35, or after it has every
   migration done, as that release's rules refuse the old forms, whether the
   record lacks them or there is none; an older known pin is due the
   migrations after it, with no record. With no usable pin either, every one
   that is not opt-in is due. `--from` takes any release by its tag
   (`lsc-2ba86be0`): one after lsc-89a37e35 has none due. Either way, as above,
   this lsc stops
   while any is due, and names no release older than the code's own.
2. **The project.** Its root is the nearest folder, from the first source
   or the working folder up to the repository's root, that holds
   `lightscript.migrated`, else `lightscript.pin`, else `.git`. With no
   sources, `lsc migrate` checks each folder under it that holds a
   `package.lsc` and each `.lsc` file outside those folders that
   declares `fn main`, then records. With sources, it checks those (as
   `lsc fix` takes them, `--dep` and `--prod` too) and records nothing.
   `lsc migrate --record` records the project as migrated without
   reading a source, once you have migrated each of its builds by name.
3. **What a migration was.** A rewrite that kept what code written for an
   older lsc meant, which on code written today would be a guess: a
   method call of your own `join` that `List.join` now takes became the
   plain call `join(xs, ",")` it made before; a `json.JsonError` literal
   got the `path: ""` that was its default. lsc-89a37e35 selected the
   migrations the record did not list using `--from`, with the undated
   ones selected whatever that version was. A
   migration that the record or `--from` says is done, whose old form is
   still in the code, is new code: the compile error says what to write.
4. **What `lsc fix` does.** A rewrite whose error names one answer that
   means the same on code of any age: a renamed built-in (`proc.pid()` is
   `proc.selfPid()`), `...` as a statement (`pass`), a deadline's
   `timeout_ms:` label, `let mut` for a reassigned `mut` binding, a
   file's missing imports. lsc-89a37e35's `lsc migrate` made these too;
   this lsc's does not, so run `lsc fix`.
5. **The rules as data.** [rules.json](rules.json) lists every rule,
   oldest first: its id, `fix`, `migration` or `note`, the commit and UTC
   time of the main commit that made its old form an error (both `null`
   where the table has no release stamp, rules that have merged
   included), whether it is opt-in, and a summary. It is
   what `lsc migrate --list --json` prints
   (compiler/lsc/migrate.lsc, from the table in
   compiler/lsc/migrate_table.lsc, one line per rule, merged with
   `merge=union`; a rule is never deleted from it, only retired by adding
   its id to `migrateRetired` there), and
   tests/compiler_lsc_migrate.rs
   keeps the two the same.

The migrate design has the reasons: why the
record lists rule ids, how each rule is dated, and the stdlib `migrate`
library for app databases that comes next.

## Upgrade notes

A behaviour change that compiles unchanged, as an I/O error that now
prints `NotFoundError: not found` where it printed `IoError: not found`,
has no compile error to point at the code it reaches. Where a tool could
find the places it can show, `lsc migrate` of lsc's last Rust release,
lsc-89a37e35, wrote a comment above each, in the project's own files.
This lsc writes none: it lists the four note rules (`lsc migrate
--list`) but makes none of them. If a note is still due by `--from` and
`lightscript.migrated`, this lsc refuses, names lsc-89a37e35 and changes
nothing (compiler/lsc/migrate.lsc, `migrateRefusal`): run that
release's `lsc migrate` first, then this lsc's. The items below describe that
release's notes:

```
// lsc upgrade (io-error-names): an I/O error now prints as its member, as NotFoundError, not IoError; check this output, then delete this comment
```

1. **Finding them.** `grep -rn 'lsc upgrade ('` finds every one. Check
   each place, then delete its comment. `lsc migrate` prints how many it
   wrote, for which rules.
2. **Once.** A note is a rule of kind `note` (`lsc migrate --list`),
   dated as a migration is, by the commit that added it. `lsc migrate`
   makes it for code older than that (`--from`, or where the project's
   `lightscript.migrated` does not list it), and a whole-project run
   records it there. So a comment you deleted does not come back once the
   record lists the note or `--from` names a later lsc; a run on named
   sources with an older `--from` records nothing and marks the places
   again. A place that still has the comment gets no second one, and
   `lsc fix` writes none. The comment goes in a function's body, an `it`
   block's too; a place inside a multiline string takes its comment above
   the string's first line.
3. **Which places.** An entry's `callsites:` says (Adding an entry, item
   1), in the terms lsc-89a37e35's src/upgrade_notes.rs read, parted by
   `, `:
   1. `call <name>`: a call of the built-in function `<name>`, as
      `print` or `debugText`; of a capability's operation, as
      `log.debug`, on the capability itself; or of a function of one of
      lsc's own modules, as `ui.open` for lsc/ui's `open`, whatever the
      import calls the module, and called as a method too, as
      `app.openApi()` for `web.openApi`.
   2. `call <name>(<type>)`: such a call where an argument's type holds a
      `<type>`: is one, is a member of the family `<type>` (as
      `NotFoundError` of `IoError`), or is a union, tuple, list, set, map
      or struct that holds one at any depth, but not inside a `Secret`,
      which `print` shows as `(secret)`.

   A change whose places no term can find, as one in what a host's
   JavaScript passes or in which certificates a peer sends, has no
   `callsites:`, and the release's item says that `lsc migrate` marks no
   places for it, so you find them by hand.

## Adding an entry

Every break, and every change that compiles unchanged but behaves
differently, gets an entry here (AGENTS.md, principle 4). Each entry of
the next release is its own file in `next/`, so two branches never edit
the same lines or pick the same number.

```
lsc run tools/upgrade-guide.lsc -- new <slug> --kind break --fix "lsc fix" --pr <n>
lsc run tools/upgrade-guide.lsc -- check   # every entry, the block, every citation
lsc run tools/upgrade-guide.lsc -- show    # the section as the release writes it
```

1. **The file.** `new <slug>` writes `next/<slug>.md`: a front matter
   with `kind:` (`break`, `behaviour` or `new`), `fix:` (`lsc fix`,
   `lsc migrate`, `lsc fix, lsc migrate` or `none`) and `pr:` (the PR's
   number, or its branch until the PR is open, when the branch is
   `lsc/<x>`: `check` takes no other branch name, so on any other branch
   write the number once the PR is open); then a `# <title>` line
   and the entry's text, numbered points as in 2026-11.md. A
   `kind: behaviour` entry ends with a `## Behaviour change` section: the
   item the release adds to "Behaviour changes that compile unchanged".
   Any entry may have that section, and the release adds each one. It
   ends with a `Loud:` line naming the tests/errors or tests/help
   program, or the test, that holds the error the old code now gets, or a
   `Not loud:` line saying why no compile error can catch it, with the ☑️
   or ✅ call that accepted it (tests/upgrade_guide_loud.rs).
   Links are relative to `next/`.
   An entry with that section may also have `note:` and `callsites:` in
   its front matter: the id of the note rule that marks each place the
   change can show, and those places (Upgrade notes, above). The rule and
   its places were in the Rust lsc's src/upgrade_notes.rs `NOTES` and
   src/migrate.rs `RULES`, of kind `Note`; lsc2 lists those rules but
   makes none, so only an entry whose note lsc-89a37e35 made takes one,
   and `check` fails on a `note:` that is no rule of kind `note` in
   [rules.json](rules.json). The release adds a
   line to the item: `Where it shows:`, the comment that release's
   `lsc migrate` writes, or, with no `note:`, that `lsc migrate` marks no
   places.
2. **No number yet.** An entry gets its `N<k>` at the release, after the
   highest one given, in PR order; it has no `n:` until then. Cite it by
   its path in text, `docs/upgrading/next/<slug>.md`, not as a link: the
   release rewrites each such path to `N<k>` and deletes the file. A
   file outside `docs/upgrading/` is cited with its folder too, such as
   `./notes.md`: `check` refuses a bare `<name>.md` that is no file of
   docs/upgrading/, since the release leaves it as written. Text
   built into lsc, such as a compile error, cites neither: it says
   "(docs/upgrading)". An entry the public copy takes does not cite one
   it leaves out (the public copy's allowlist): the release refuses it
   (point 4).
3. **What stays put.** The entries numbered before the move keep their
   numbers, in files named `next/n<kk>-<slug>.md`. The lists in
   2026-11.md's "## Next release" sections are frozen: `check` fails when
   one gains or loses an item. A new change is a new entry, not a line in
   2026-11.md.
   A known issue of lsc releases, a bug that builds made with a range of
   lsc commits have, is named `known-issue-<slug>-before-lsc-<commit8>.md`.
   Its author also adds a row for it, with the commit that fixed it, to
   the agent tools' list of known lsc issues (`knownLscIssues`, in the
   agent tools' own repository, outside this one), so their
   pinned-build check warns of it on a pinned build made before that
   commit. That list left this repository with those tools in Dec 2026, so `check`
   here can't read it and does not refuse a note the list doesn't cite:
   adding the row is the author's step.
4. **The check.** `check` fails on an entry with a bad front matter, an
   unfilled title, an `n:` the release did not give or a `note:` that
   rules.json has no note rule for; on a block in
   2026-11.md that the files don't make; on a Markdown link to an entry's
   file; on a known-issue note the agent tools' `knownLscIssues` doesn't cite,
   only in a tree that holds that list, which this repository no longer
   does (point 3); and on a citation anywhere in the repository of an `N<k>`
   above the highest given, and on an entry that cites a file by its bare
   name (`foo-bar.md`), whether or not an entry of that name exists yet,
   which the release does not rewrite (point 2): write the path
   `docs/upgrading/next/foo-bar.md`. The repository's upgrade-guide test runs it. A citation of
   a file in `next/` that does not exist it prints, marked `release
   refuses:` with the entries it likely means, and passes: only the
   release refuses it (point 5). One PR that removes or renames an entry
   and another that cites it each pass alone, so failing every PR on
   such a line failed 22 PRs that touched neither file, Nov 23 to 24
   2026. The same goes for an entry, or another file, that the public
   copy takes and that cites an entry the public copy leaves out
   (the export allowlist): one PR's citation and another's `!`
   line each pass alone. Fix one when you see it.
5. **The release.** At the cut of the next named release, its owner runs
   `release`, which refuses a tree with any problem `check` prints, the
   `release refuses:` ones included. It numbers the new entries the
   public copy takes (by its allowlist), writes them and
   their list items into 2026-11.md's "## Next release" section, deletes
   their files, moves each entry the allowlist leaves out to `internal/`
   with no number, rewrites their citations, and leaves an empty block
   for the entries that come next.
   The release is cut only at a commit where
   `lsc run tools/upgrade-guide.lsc -- ready` passes, that is, where
   `next/` holds no entry; if an entry landed beside the release PR, merge
   main and run `release` again.

### A branch that still edits 2026-11.md

A branch that adds a `### N<k>.` entry or a list item to 2026-11.md
conflicts there when it merges main. Take main's guide and let `adopt`
move your changes into `next/`, where `<remote>` is the remote your clone
fetches main from (`origin` in a plain clone):

```
git merge <remote>/main
git show :1:docs/upgrading/2026-11.md > /tmp/base.md
git show :2:docs/upgrading/2026-11.md > /tmp/mine.md
git checkout --theirs docs/upgrading/2026-11.md
lsc run tools/upgrade-guide.lsc -- adopt /tmp/mine.md /tmp/base.md --pr <n>
lsc run tools/upgrade-guide.lsc -- check
```

If the merge went through with no conflict there (a branch that only
appended a list item), `check` fails on the frozen list instead. Take the
same three copies from the merge commit:

```
git show $(git merge-base HEAD^1 HEAD^2):docs/upgrading/2026-11.md > /tmp/base.md
git show HEAD^1:docs/upgrading/2026-11.md > /tmp/mine.md
git checkout HEAD^2 -- docs/upgrading/2026-11.md
lsc run tools/upgrade-guide.lsc -- adopt /tmp/mine.md /tmp/base.md --pr <n>
```

`adopt` turns each new entry, behaviour item or small-fixes item into a
file in `next/` with no number, makes an edit to an entry in its file, and
rewrites your citations of the number it dropped to the file's path. It
prints each change it cannot place, and exits 1: place those by hand.
Among them are the lines that cite a number main has since given another
entry, or an item number that main's list now uses, since only you know
which of those lines mean yours. Don't move an entry by hand with `new`:
your old `N<k>` citations would then name main's entry with no error.
Fill in the `TODO`s it leaves in `kind:` and `fix:`, then commit.
