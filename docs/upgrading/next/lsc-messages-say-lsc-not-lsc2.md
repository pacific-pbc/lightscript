---
kind: behaviour
fix: none
pr: 36162
---

# lsc's messages, usage lines and gap marks say `lsc`, not `lsc2`

The compiler has one name now, `lsc`, so the words it prints use it.

1. What changed.
   1. Errors, warnings and usage lines that named the compiler `lsc2`
      name it `lsc`: "lsc has no ...", "lsc found no ...", "usage: lsc
      ...", and the like.
   2. A gap the compiler does not support yet ends ` [lsc gap]`, where it
      ended ` [lsc2 gap]`.
   3. A stand-aside report reads `<path>: error: lsc stands aside: ...`,
      where it read `lsc2 stands aside`.
   4. `LSC_COMPILER=rust` and `LSC_RUST` still stop, as before; their
      messages no longer name `lsc2`.
   5. A mistyped `LSC_COMPILER` value is refused as before, and the
      refusal ends `or leave it unset for lsc, where a stand-aside is an
      error`, where it ended `or leave it unset for lsc2`. A switch
      refusal names the compiler `lsc` too: `is not a mode of lsc's check
      cache`, where it read `lsc2's`.
   6. Cache keys stay as they are for now (`compiler/lsc2/` has since moved
      to `compiler/lsc/` in
      docs/upgrading/next/the-compiler-lives-in-compiler-lsc.md, `lsc2-`
      release tags left `lsc update` and `lsc release-for` in
      docs/upgrading/next/the-old-name-lsc2-leaves-lsc-update-and-release-for.md,
      and `LSC_COMPILER=lsc2` is dropped in
      docs/upgrading/next/lsc-compiler-drops-lsc2.md).
2. Who it hits. A script or test that matches the old text, such as
   `[lsc2 gap]`, `lsc2 has no` or `lsc2 stands aside`.
3. The fix. Match the new text: write `lsc` where the old text had
   `lsc2`.

## Behaviour change

lsc's errors, warnings and usage lines name it `lsc` where they named it
`lsc2`, a gap ends ` [lsc gap]` and a stand-aside report reads `lsc
stands aside` (next release). `LSC_COMPILER=rust` and `LSC_RUST` stop
as before, with messages that no longer name `lsc2`, and the refusal of a
mistyped `LSC_COMPILER` says unset gives `lsc, where a stand-aside is an
error`, where it said `lsc2`.

Not loud: ☑️ the change is in text lsc prints, and its readers (a script
or a test's expected text) are outside the program, so no compile error
can catch one.
