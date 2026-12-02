---
kind: behaviour
fix: none
pr: 37681
---

# `lsc version` names the release's semver; `lsc --version` is unchanged

1. What changed. `lsc version` (the word, not the flag) prints
   `lsc <semver> (<commit>)`, for example `lsc 0.46.61 (1a50a08f...)`,
   for a release installed by `lsc update` or lsc-install, or copied to
   `<prefix>/bin/lsc` with its manifest in `<prefix>/lib/lsc/lsc-<8>/`,
   whose manifest names a semver (every main release from Nov 28 2026;
   docs/update.md, "Which lsc runs", item 3). It printed `lsc <commit>`, as
   `lsc --version` does.
2. What stays. `lsc --version` prints `lsc <commit>` byte for byte. A
   pinned lsc, lsc-prebuilt's, a checkout's build and a release from
   before Nov 28 2026 print `lsc <commit>` (or `lsc 0.1.0`) for
   `lsc version` too.
3. What's new in the update checks. `lsc update` and lsc-install accept
   a new release whose `--version` prints `lsc <semver> (<commit>)` for
   the commit they install, as well as `lsc <commit>`, so a later release
   can move `--version` to that form.
4. What to do. Nothing, unless a script reads `lsc version` (the word)
   for the commit: read `lsc --version`, or take the commit from inside
   the parentheses.

## Behaviour change

`lsc version` prints `lsc <semver> (<commit>)` for an installed release
whose manifest names a semver, where it printed `lsc <commit>`;
`lsc --version` is unchanged.

Not loud: ☑️ it is lsc's own output, read by scripts outside any program,
so no compile error can catch it.
