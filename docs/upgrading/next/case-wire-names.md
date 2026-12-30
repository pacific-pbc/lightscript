---
kind: new
fix: none
pr: 38341
---

# A case may give its JSON name: `.pr_merged @wire("pr-merged")`

A case of a type of cases may say its JSON name after it, `type Status
= .open | .pr_merged @wire("pr-merged") | .closed`, on one line or after
any `|` of the multi-line form. `json.encode` writes that name and
`json.decode` reads it, and not the case's own name; `lsc schema` lists
it in the `enum`, so a model reply's enum such as `pr-merged` or
`missing top item` can be a type of cases. A case with no `@wire` is its
own name, as before, and nothing that compiled before changes.
`@wire` with anything but one string, two cases with one JSON name, and
a JSON name that is another case's own name are compile errors
(docs/l1-json.md, "A case's JSON name").
