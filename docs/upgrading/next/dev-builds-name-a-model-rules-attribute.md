---
kind: behaviour
fix: none
pr: 21084
---

# `--dev` and test builds name a model rule's attribute in its problem

1. What changed. In a `--dev` build, and in every build `lsc test`
   makes, the message of a decode problem that a model's rule gives (a
   `@check`'s `check_failed`, `omit:`'s `written_default`, `group:`'s
   `partial_group`, `absent: reject`'s `missing_field`, and a cap's
   `too_large` or `too_deep`) ends with the attribute and where it is
   written, as `$.attempt: is written out at the value it is left out at
   (@wire(omit: default) at main.lsc:10)`. `DecodeError.message`, the
   first problem's, carries it too. The path is as the build was given
   the file, so it changes with the folder the build runs in. A prod
   build (`lsc run`, `lsc build` without `--dev`) adds nothing, so a
   response names no source.
2. Who it hits. A test that compares such a problem's `message`, or a
   `DecodeError`'s, with a fixed text. Its `path`, `code`, `expected`
   and `got` are unchanged.
3. What to do. Compare `code`, `path` and `expected`, which name no
   source, or the message up to ` (@`.

## Behaviour change

In `--dev` and `lsc test` builds, a model rule's decode problem message
ends with its attribute and place, as ` (@wire(omit: default) at
main.lsc:10)`, and `DecodeError.message` with it (next release).
A test that compares those messages with a fixed text sees the note;
compare `code`, `path` and `expected`, or the message up to ` (@`.

Not loud: ☑️ the note is text a program builds at run time from a
problem it may compare anywhere, which no compile error can see, and
only programs that use slice 1a's model rules meet it
(first review).
