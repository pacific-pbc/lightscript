---
kind: break
fix: none
pr: 20381
---

# Computed constants are on by default; `--unstable-computed-const` is refused

1. What changed.
   1. `const name: T = value`, a constant that names its type, is a
      computed constant in every build: its value is worked out at its
      first read and kept (docs/reference.md, "Values and bindings", item
      10). Before, it needed `--unstable-computed-const`, and without it
      was the error "a `const` takes no type".
   2. `--unstable-computed-const` is refused on every command, except as
      a word after `lsc run`'s source or in `lsc json`'s jq words:
      "computed constants are on by default: drop
      `--unstable-computed-const`".
2. What to do: drop `--unstable-computed-const` from each command line,
   script and CI step that passes it. A program needs no change.
