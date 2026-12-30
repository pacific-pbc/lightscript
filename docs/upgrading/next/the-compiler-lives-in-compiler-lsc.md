---
kind: break
fix: none
pr: 36282
---

# The compiler's source lives in `compiler/lsc/`, not `compiler/lsc2/`

1. What changed. The compiler's directory in this repo is `compiler/lsc/`.
   Every file under `compiler/lsc2/` moved there, and every path that
   named the old directory names the new one, apart from records of the
   past (pull request and decision records, dated upgrade guides)
   and the few places that read or test the old name on purpose until
   their readers drop it.
   The installed program is `lsc`, as before; nothing on a host changes.
2. Who it reaches. Only something that names the path inside a
   LightScript checkout: a script, a test fixture, a build rule, a
   checked-out tree's reader in another repo, or an open branch with
   edits under `compiler/lsc2/`. A program that runs `lsc` sees no
   difference.
3. What to do. Write `compiler/lsc/` where you wrote `compiler/lsc2/`. For
   an open branch: `git fetch origin && git merge origin/main` (git's
   rename detection carries edits under the old directory to the new
   one); `git mv` any file the branch added under `compiler/lsc2/` to
   `compiler/lsc/`; then `git grep -n 'compiler/lsc2'` and change what the
   branch itself added.
4. What stays. The internal names that are not the directory kept `lsc2`
   in this change (`lsc2` packages, `LSC2_*` variables, the `//:lsc2`
   Bazel targets). The `tests/compiler_lsc2_*` files have since moved to
   `tests/compiler_lsc_*`, and `LSC_COMPILER=lsc2` has since been dropped
   in favor of `LSC_FRONT_DOOR=off`
   (docs/upgrading/next/lsc-compiler-drops-lsc2.md).
