# lsc/sourcelines

One reader of the lexer's comment and docstring rules, for a tool that
scans `.lsc` source by line:
`codeLines`, `codeText`, `endMode`, `openLine`, `entryModes`, `openAtEnd`
and `strTypes`. A syntax change moves this file, not every scanner.

- Promoted unchanged from a tool's own copy, which is gone: every tool
  imports `lsc/sourcelines`.
  A test in the tools tree refuses a new byte copy of the reader.
- The Rust twin is tests/support/code_lines.rs. Both pass
  tests/corpus.txt: `lsc test lib/sourcelines/tests` and
  `cargo test --test sourcelines_corpus`. A new rule or a fixed bug adds a
  case to the corpus, which both readers then pass.
