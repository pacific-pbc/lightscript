---
kind: break
fix: none
pr: 39143
---

# dom.page: `select` reads each part's last compound with a tokenizer, and `write attr` refuses the `data-*` names page frameworks act on

1. What changed. Two grants in a classic page script's `page_grants`
   (`x.script.lsc`) are read more exactly:
   1. `select <selector>` finds each part's last compound with a small
      tokenizer. White space, `>`, `+`, `~` and `,` count only outside
      `[...]`, `(...)` and quotes, and a class, id or attribute counts
      only at the compound's top level. So `[title='a b']` and
      `[class~=x]`, which were refused, now build. `a:not(.x)` and
      `div:has(.y)`, which were allowed, are refused: they still reach
      nearly every such element ("ends in a tag alone"). An empty part
      (`select a.b,`) is refused as "an empty part", an unclosed
      `[`, `(` or quote as "unclosed or stray", and a CSS comment
      (`a/*.x*/`), which the query skips, as "a CSS comment".
   2. `write attr` refuses the `data-*` names that htmx (`data-hx-*`),
      Turbo (`data-turbo*`), Rails UJS (`data-method`, `data-remote`,
      `data-url`, `data-params`, `data-confirm`, `data-disable-with`),
      Stimulus (`data-controller`, `data-action`,
      `data-<identifier>-target`, and `data-<identifier>-<name>-value`,
      `-param` and `-outlet`), Unpoly (`data-up-*`), Knockout
      (`data-bind`) and Bootstrap 5 (`data-bs-*`) act on: on a page that
      runs one of them, writing such a name loads a URL or runs code. It
      is a compile error, "is never writable", and the membrane refuses
      it at run time too. Every other `data-*` name stays writable.
      These are the frameworks we know of, not a proof: a page that runs
      another framework acting on `data-*` names, such as Datastar, is
      not covered.
2. What they see. A script whose grants named such a selector or
   attribute no longer builds, and the error names the grant.
3. Who it hits. A search on Dec 4 of every repo that bumps lsc found no
   `.lsc` file that names `dom.page` outside LightScript's own tests.
4. What to do. Give the selector's last compound a class, an id or an
   attribute outside any `:not(...)` or `:has(...)`
   (`a.reply:not(.x)`), or reach the element with `within` an element
   the script holds. Write a `data-*` name of your own in place of a
   framework's.
