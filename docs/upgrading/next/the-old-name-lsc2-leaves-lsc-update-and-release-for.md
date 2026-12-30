---
kind: break
fix: none
pr: 37054
---

# The compiler's old name `lsc2` leaves `lsc update` and `lsc release-for`, and its child marker is `LSC_FRONT_DOOR=off`

1. What changed. lsc is the compiler's one name, so three places that
   still took its old name, `lsc2`, take it no longer:
   1. `lsc update --check --version lsc2-<8 hex>` is refused, as any
      other tag but `lsc-<8 hex>` is: ``lsc update: --version takes 8 to
      40 lowercase hex of a commit, or a tag `lsc-<8 hex>`, not
      `lsc2-<8 hex>` ``. No `lsc2-` release has been cut since Nov 11 2026.
   2. `lsc update --verify-manifest` refuses a manifest tagged
      `lsc2-<8 hex>`: ``the release manifest's tag `lsc2-<8 hex>` is not
      lsc-<8 hex>``.
   3. `lsc release-for` has no `--stream`: it names only `lsc-<8 hex>`
      releases, and skips the `lsc2-` builds that older records hold.
      `--stream` is now an unknown option (its usage, exit 2).
2. The marker of a child lsc doing lsc's own work, which makes a
   stand-aside the raw report (its line, status 2) rather than lsc's
   error, is the new switch `LSC_FRONT_DOOR=off` (default `on`), where it
   was `LSC_COMPILER=lsc2`. lsc sets the new one on each child it starts.
   `LSC_COMPILER=lsc2` is dropped in this release
   (docs/upgrading/next/lsc-compiler-drops-lsc2.md) and now stops `lsc`
   before any work with exit 1.
3. Who it hits. Scripts that pass `lsc2-` tags to `lsc update`, run
   `lsc release-for --stream`, or set `LSC_COMPILER=lsc2` (which now
   stops `lsc` with exit 1 rather than turning off the front door:
   docs/upgrading/next/lsc-compiler-drops-lsc2.md).
4. What to do. Name a release by `lsc-<8 hex>` or its commit's hex,
   drop `--stream lsc`, and set `LSC_FRONT_DOOR=off` in place of
   `LSC_COMPILER=lsc2`.
