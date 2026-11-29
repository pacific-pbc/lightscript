---
kind: behaviour
fix: none
pr: 1314
---

# json.decode keeps the first 100 problems in text order, escapes names, and counts nothing inside a secret

1. What changed. A `json.DecodeError` keeps the first 100 problems in the
   order of the text, whatever order the decode finds them in. Before, a
   repeated key or a missing field, which the decode finds late, could
   push an earlier problem past the cap into `more`. A name in a
   problem's `message` (a member's, a field's JSON name or a tag value)
   now has its control characters, `"` and `\` escaped as JSON escapes
   them. Inside a `Secret<T>`, only the first problem in the text is
   told, and the rest in that secret are counted nowhere, not in `more`
   either. A secret's one problem counts as any other. For a type that
   holds a secret, a repeated key in an object the decode did not read
   is one placeless problem.
2. What they see. For a type that holds a secret, a repeated key in an
   object the decode did not read, such as the members of a union whose
   tag is missing:

   ```
   $: an object repeats a key (its type holds a secret, so no place in it is told)
   ```

   A field named with `@wire("a\rb")` shows as `a\rb` in a message, not
   as a raw carriage return.
3. Who it hits. A program or test that matches `e.problems`, `e.more` or
   a message text from a decode with over 100 problems, with a repeated
   key, with a name that holds a control character, or with problems
   inside a secret.
4. What to do. Nothing in code. Update a test that pins the old order,
   count or raw name.

## Behaviour change

`json.decode<T>` keeps the first 100 problems of a `json.DecodeError` in
text order, so a late-found repeated key or missing field no longer
pushes an earlier problem into `more`. Names in messages escape control
characters, `"` and `\` as JSON does. Problems inside a `Secret<T>` are
one per secret, the first in the text; the rest in that secret are not
counted in `more`. A repeated key in an unread object of a type that
holds a secret is one `duplicate_key` problem with no place. Find affected tests by searching
for `.more`, `.problems` and `duplicate_key` near `json.decode`.

Not loud: ☑️ the change is in runtime values (`problems`, `more` and
`message`), which no compile error can flag.
