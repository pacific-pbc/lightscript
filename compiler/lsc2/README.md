# compiler/lsc2

lsc2, the self-hosted compiler that ships as `lsc` (AGENTS.md, "How we
ship", item 5). docs/lightscript.md has the language; docs/reference.md
has every built-in.

## Cites of the Rust lsc's sources

lsc2 was ported from the Rust lsc, whose sources went in 14f0e75ac9
("Delete the Rust lsc's sources", Nov 10 2026). Comments under
compiler/ and runtime/ still name its files, as "(src/check.rs,
`check_program`)" or "as src/codegen/maps.rs makes it", about 4,000 lines
(Nov 14 2026). Each such path names the Rust lsc's file as it was at
46bff09fc4, the last commit before the deletion. Read one with
`git show 46bff09fc4:src/check.rs`. The one exception (Nov 14 2026) is
compiler/lsc2/js_int_locals.lsc's src/jsgen/int_locals.rs: it reached
main in 59d8f2938a after the deletion's branch left main at
46bff09fc4, and went with the deletion's merge (312f6205dd), so it is not at
46bff09fc4; its comment names 72656e30ff, the one commit that changed
it. A cite of a file that is not at 46bff09fc4 names the commit it reads
at. Main's last commit before that merge, d6b0a859ad, holds every
cited file.

The same reading holds for such a cite outside compiler/ and runtime/,
in the Rust tests under tests/ and in tools/ (Nov 14 2026), and for a
pkg/src/*.rs path, the Rust registry crate, which went in the same
commit. Rule 1 below applies there too; the guard of rule 2 counts only
compiler/ and runtime/. Design records and PR descriptions are records
of their day and keep their cites as written (docs/ has not been swept
for present-tense claims yet), and a test that
uses a src/*.rs path only as a sample path, as some tool tests and
lib/search's harness do, cites nothing.

1. A cite says where lsc2's code came from, or what the Rust lsc did. A
   port's comment may describe that code in the present tense, as code is
   described ("as src/check.rs checks it"): read it as the code at
   46bff09fc4, or at the commit the cite names. A cite does not say that
   the file, or a test in it, runs, checks, links or renames anything in
   a build today: none does. A
   comment that says so is wrong, and should say what lsc2 does instead,
   naming lsc2's own file.
2. A new comment cites lsc2's own files, never a src/ path to a Rust
   file. compiler/lsc2/rust_cites.test.lsc fails when the number of lines
   with such a cite in the .lsc and .js files under compiler/ and runtime/
   is above a ceiling (other files, such as runtime/boot-aarch64.s, are
   not counted). It counts lines, so a second cite on a line that has one
   is not seen. It is
   a ceiling, not a ratchet: a change that adds a cite fails only once the
   count passes it, and nothing fails when the count falls below it. A
   change that removes cites should lower the ceiling to the new count,
   by hand; the test does not make it, since a strict count would fail
   main whenever another change removed one.
