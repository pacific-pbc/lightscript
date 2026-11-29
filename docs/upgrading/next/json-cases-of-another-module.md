---
kind: behaviour
fix: none
pr: 7715
---

# `json.decode` and `json.encode` of a type of cases from another module use its own cases

1. What changed. The JSON codecs found a type of cases, as
   `type HeaderHow = .replace | .if_absent`, by the name its module wrote,
   so a type declared outside the root module had none, and the root's
   type took the cases of another module's type of the same name, where
   one was declared. Now each type of cases, in
   any module or package, is its own cases' names in `json.decode<T>`,
   `json.encode<T>` and `lsc schema`, as the root's always were.
2. What they see. A program whose json call reaches such a type, as
   `json.decode<front.FrontRules>` with a `HeaderHow` field, builds where
   it failed with an error at a line of lsc/json:

   ```
   lsc/json/doc.lsc:173:30: error: a case of `front.HeaderHow` has no field `case`
   ```

   A program whose root declares a type of cases that another module
   declares too, as `type Rank = .a | .b` beside a module's
   `pub type Rank = .b | .a`, and whose json call reaches the root's,
   built and decoded it by the other's cases: `"a"` gave the root's `.b`,
   the case of the number `a` has in the other type. Now `"a"` gives `.a`.
   Encoding was right. `lsc schema` writes a type of cases of another
   module as a string of its cases' names (`"enum"`), where it wrote an
   object with a field `case`.
3. Who it hits. The cloud agent's front/caddy.lsc, which reads its
   `HeaderHow` field as text until this lands; a program whose
   root declares a type of cases that another module declares too, and
   whose json call reaches the root's type, not the module's (one that
   reached the module's failed to build); and a schema `lsc schema` wrote
   for a type of cases of another module, which no longer matches the
   data.
4. What to do. Nothing to rewrite. Drop a workaround that decodes such a
   field as text; where the root's type of cases shares its name with
   another module's, check the values the program decoded as the root's
   type and anything it wrote back from them, as JSON or otherwise, which
   hold the wrong case; and run `lsc schema` again.

## Behaviour change

`json.decode<T>` of a type of cases, where another module declares a type
of cases of the same name, decodes by the type's own cases; it used the
other type's, so a JSON name gave the case of the number that name has
there. `lsc schema` of a type of cases of another module writes the cases'
names, not an object with a field `case`.

Not loud: ☑️ which case a JSON string decodes to is a run-time fact that
no compile error can reach, and the old reading was a bug that gave the
wrong case; tests/json_typed.rs, `a_case_of_the_roots_type_is_its_own`
and `a_case_of_another_module_is_its_name`, hold the new reading (the
json-case work, Nov 14, from a review).
