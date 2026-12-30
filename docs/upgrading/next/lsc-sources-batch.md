---
kind: new
fix: none
pr: 39123
---

# `lsc sources --batch` answers many queries in one process

1. What changed. `lsc sources --batch` reads queries from standard input,
   one a line, each a JSON array of strings: the words after `lsc
   sources`, as `["--tests","ci"]` or `["--dep","a=lib","x.lsc"]`. For each
   it writes one line on standard output, in input order,
   `{"exit":0,"stdout":"...","stderr":""}`: the exit status, standard
   output and standard error that `lsc sources` with those words gives in
   the same folder. Blank lines get no answer. A line that is not a JSON
   array of strings gets exit 2 and its reason, a line holding `--batch`
   exit 1, and neither stops the lines after it. The process starts once
   and keeps module texts and learned imports across queries, including
   immutable carried libraries, in memory only for its own life.
2. What they see. Nothing changes for `lsc sources` without `--batch`.
   `--batch` with any other word is a usage error, exit 1.
3. Who it hits. CI that lists the sources of many targets, with one
   `lsc sources` a target.
4. What to do. Nothing; a tool that runs `lsc sources` many times may send
   its queries to one `lsc sources --batch` instead.
