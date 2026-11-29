---
n: 30
kind: break
fix: lsc fix
pr: lsc/lane4-decode
---

# `json.decode<T>` gives a `json.DecodeError` with every problem, and ignores unknown members

From the typed decode errors design.

1. What changed. `json.decode<T>(text)` gives `T | json.DecodeError`
   where it gave `T | json.JsonError`. The decode goes on past a problem,
   and the error holds each one (the first 100) with its JSON Pointer,
   its code and its message. A member that names no field is ignored,
   where it was an error; a struct that should refuse such members says
   `@wire(unknown: reject)`. `json.encode<T>` and the untyped API keep
   `JsonError`. A `DecodeError`'s `message` is its first problem's, with
   `(and 2 more problems)` after it when there are more, and it names a
   value's kind, never the value: `found a number out of range` where it
   said `found number 300`. So a message that code built from the old
   error's can change once `lsc fix` has rewritten the code (item 7 of
   "Behaviour changes that compile unchanged"). docs/l1-json.md, "Every
   problem, and unknown members ignored", has the details.
2. What they see. A compile error at each place that handled the old
   error:

   ```
   main.lsc:7:28: error: the function cannot return `lsc/json.DecodeError` from `json.decode<Config>(text)!`; add it to the return type
     help: make the function's return type hold `lsc/json.DecodeError`
     help: `json.decode<T>` gives `json.DecodeError`, with every problem, where it gave `json.JsonError`; it also ignores a member that names no field, unless the struct says `@wire(unknown: reject)` (`lsc doc json`)
   ```

   An `r is json.JsonError` test on a decode's result is "this test is
   never true" (N24), and a `| is json.JsonError:` case "unreachable
   case", each with the same help line. A decode's result passed where
   a type that holds `json.JsonError` is expected, as a parameter, and
   `e.path`, which a `DecodeError` has only in each problem, are errors
   whose help says what to write.
3. Who it hits. No consumer calls `json.decode<T>` (Nov 5: eight downstream projects, at
   their heads). In this repository, `lsc fix` rewrote one test each in
   CI (4 decodes), the release bot (1) and an agent tool (3 of
   its 13). The two bots' configuration structs now say
   `@wire(unknown: reject)`, so a misspelled key still stops them at
   start. The agent tool reads only files it writes itself, so it now
   accepts a member that a later version adds.
4. What to do. Run `lsc fix`: it adds `| json.DecodeError` to a return
   type that `!` passes the error up to, and names `DecodeError` in each
   test and case. Change a parameter's type by hand, and read a
   problem's `path` from `e.problems`. Add `@wire(unknown: reject)` to
   each struct that must refuse a member it does not name, as a
   configuration file's often should; item 6 of "Behaviour changes that
   compile unchanged" is the code to look for.
