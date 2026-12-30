---
kind: break
fix: none
pr: 39016
---

# dom.page: `write attr` takes an allow-list, and `select` refuses a selector that ends in a tag alone

1. What changed. Two grants in a classic page script's `page_grants`
   (`x.script.lsc`) are narrower:
   1. `write attr <name>` takes only `class`, `title`, `lang`, `dir`,
      `role`, `tabindex`, `alt`, `placeholder`, `disabled`, `readonly`,
      `required`, `open`, `aria-*` and `data-*` but not `data-lsc-*`.
      Any other attribute was writable unless it was on a short
      deny-list. It is now a compile error, "`<name>` is never
      writable", and the membrane refuses it at run time too. Examples
      are SVG's `fill`, `filter`, `clip-path` and `cursor`, which take
      `url()`, and `id`.
   2. `select <selector>` is refused when any comma-separated part ends
      in a tag alone after its last white space, `>`, `+` or `~`, as
      `body form`, `div.box > a` or `div.a + p`, as a bare `form` already
      was: "ends in a tag alone".
2. What they see. A script whose grants named such an attribute or
   selector no longer builds, and the error names the grant.
3. Who it hits. A search on Dec 4 of every repo that bumps lsc found no
   `.lsc` file that names `dom.page` outside LightScript's own tests.
4. What to do. Write a class or a `data-` attribute in place of another
   attribute. Give the selector's last part a class, an id or an
   attribute (`body form.composer`), or reach the element with `within`
   an element the script holds.

## Behaviour change

`write attr` in `page_grants` takes only an allow-list of attribute
names, and `select` refuses a selector whose last part is a tag alone
(`body form`). Each is a compile error naming the grant.

Loud: `tests/script_page.rs`, `a_wide_grant_is_refused`.
