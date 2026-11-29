---
kind: behaviour
fix: none
pr: 8807
---

# `lsc/search` skips a `.gitignore` that is a symbolic link, as git does since 2.32

From a report in a downstream agent harness, where a `.gitignore` linked to a
credential file steered which files its file search listed.

1. What changed. `search.walk`, and `search.search` through it, open each
   `.gitignore` without following a link at its name, and open only a
   regular file. A `.gitignore` that is a symbolic link, a folder, a FIFO
   or another special file is skipped: it contributes no rules, and
   inherited `.gitignore` rules and all other walk filters still apply.
   Before, the walk followed a link there and applied the linked file's
   lines. A regular `.gitignore` applies as before.
2. What they see. When a `.gitignore` is a symbolic link, its exclusion
   and `!` reinclusion rules stop applying, so files can enter or leave
   the listing and search results. Nothing fails to compile and no error
   is given.
3. Who it hits. Programs that call `lsc/search`, such as an agent
   harness's file search and a downstream test runner (`grepTf`), on a
   tree with a linked `.gitignore`. That harness and this repository track
   no `.gitignore` that is a link (`git ls-files -s`, mode 120000);
   the test runner's project was not checked, and a tree a program searches may have one.
4. What to do. Make the `.gitignore` a regular file, a copy of the rules
   it linked to, as git also asks since 2.32.

## Behaviour change

`lsc/search` skips a `.gitignore` that is a symbolic link, or a folder,
FIFO or other special file, as git does since 2.32 (next release).
Before, the walk followed the link and applied the linked file's lines,
so a link to a file outside the tree, such as a credential file, decided
what a walk listed. A tree that kept its rules in a linked `.gitignore`
can gain or lose listed and searched files; copy those rules into a
regular file to preserve them.

Not loud: ☑️ whether a `.gitignore` is a link is a fact of the tree at
run time, which no compile error can see (the project lead's spec for
that report, Nov 15).
