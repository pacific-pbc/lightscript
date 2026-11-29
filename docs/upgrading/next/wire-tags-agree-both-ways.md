---
kind: break
fix: none
pr: 1320
---

# A union's tag agrees with the tags of the unions it holds, both ways; a `@wire(tag:)` union counts each member once and holds no `Secret`

From the codec catalog work.

1. What changed. A union's tag is its own `@wire(tag: "...")`, else the
   tag of the first union it holds that gives one, else `type`, as
   `json.encode` reads it. Each union it holds must have the same tag.
   Before, only a union with `@wire(tag:)` was checked, and only against
   a held union that gave a tag of its own. A held union with no tag
   reads its members by `type` alone, but by the outer tag inside, so
   one value had two JSON forms. lsc and lsc2 now refuse that. A
   `@wire(tag:)` union whose members are one struct through aliases,
   such as `A | B` where both are `Card | null`, is refused as having one
   member. A `Secret<T>` member is refused, as any member that is not a
   struct is.
2. What they see.

   ```
   error: union `Tender` has the tag "kind", and holds union `Payment`, which gives none, so its tag is "type": give `Payment` the tag too, with `@wire(tag: "kind")`
   error: union `Mixed` takes the tag "kind" from `Payment`, and holds union `Plain`, which gives none, so its tag is "type": give `Plain` the tag too, with `@wire(tag: "kind")`
   error: `Cards` has `@wire(tag:)`, and one member besides `null`: a tag tells two members or more apart, so leave it off
   error: `Login` has `@wire(tag:)`, so each member is a struct, and `Secret<String>` is not
   ```

3. Who it hits. A program with a union that holds another union where
   only one of them gives `@wire(tag:)`. The repository's programs and
   libraries have none.
4. What to do. Give the held union the same tag, as the error says.
   Leave `@wire(tag:)` off a union of one struct. Put a `Secret<T>` in a
   struct of its own and make that struct the member.
