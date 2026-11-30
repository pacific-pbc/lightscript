---
kind: behaviour
fix: none
pr: 6001
---

# A macOS program's ad-hoc signature names its file, as Apple's linker names it, so its bytes depend on its `-o` name

1. What changed. lsc signs every arm64 macOS program ad hoc. Its
   CodeDirectory's identifier was `lsc` for every program; it is now the
   program's file name, the part of `-o` after its last `/`, as Apple's
   ld64 and `ld64.lld` write it: `lsc build --target arm64-macos app.lsc
   -o build/app` gives `Identifier=app` in `codesign -dvvv`. lsc's own
   release binary, which carries lsc's files (`--home`), keeps `lsc`.
2. What they see. The identifier is part of the signed CodeDirectory, so
   a program's bytes and sha256 change once, and two builds of one source
   under different file names now differ in those bytes. The same name
   still gives the same bytes, in any folder and from the build cache.
   So on macOS, Toolchain 8's same bytes under any `-o` name
   (docs/upgrading/next/faster-builds-toolchain-8-to-11-runtime-2.md,
   item 2) hold for the same file name; on Linux they hold as before.
   How the program runs is unchanged. `lsc run` keeps each program as
   its build names it, `program`, whether `lsc build` kept it first or
   not.
   The keychain knows an ad-hoc program by its bytes (`lsc doc
   keychain`, item 5), so `./app` built with `-o app` and the same
   source under `lsc run` no longer share the keychain's items, as they
   did when both said `lsc`, and a rebuild under another name is a new
   program to it.
3. Who it hits. A check that compares the sha256 of a macOS program
   with a build of it under another file name. lsc's prebuilt programs
   are built under their own names (`-o pr`, published as
   `pr-aarch64-apple-darwin`), so a rebuild that checks one builds `-o
   pr` too, or `-o out/pr`.
4. What to do. Build under the name you compare with. Nothing in code.

## Behaviour change

A macOS program's ad-hoc signature names its file, as Apple's linker
names it, where it named every program `lsc` (next release): `-o
build/app` gives `Identifier=app` in `codesign -dvvv`. Its bytes change
once, and a build under another file name has other bytes; the same name
gives the same bytes. lsc's own release binary keeps `lsc`. Compare a
macOS program's sha256 only with a build under the same file name. To
the keychain, which knows an ad-hoc program by its bytes, a build under
another name, or the same source under `lsc run` (built as `program`),
is another program.

Not loud: ☑️ the identifier comes from the `-o` name, not the source, so
no compile error can see it, and the program runs as before (the
maintainers' design, Nov 12).
