---
kind: break
fix: lsc fix
pr: 1334
---

# A requirement that lists `task`, in an interface that takes a JS object, has an `IoError` member

From work on JS async interop.

1. What changed. An export of a library built with `lsc build --target
   node` takes a JS object as a value of an interface whose members cross
   the boundary (docs/j1-js-backend.md, "A JS object as an interface
   value"). Such an object's method may now return a promise for a
   requirement that lists `task`, and a host's promise can fail, so that
   requirement's result must have an `IoError` member: `T | IoError`, or
   `null | IoError` for no value. A rejection, or a throw from the
   method, comes back as that `IoError`. Without the member, the build is
   a compile error at the requirement: "`Host.fetch` can wait for a JS
   method, and a host's promise can fail: its result must have an
   `IoError` member", with a `help:` line that gives the declaration to
   write. Programs, and libraries for other targets, build as before. The
   `.d.ts` offers the method's success type or a promise of it:
   `fetch(path: string): string | Promise<string>`, and `void | null |
   Promise<void | null>` for `null | IoError`. A requirement that lists
   `task` with a union result of any other shape, as `String | null` or
   `String | null | IoError`, is no compile error yet: its interface then
   takes only the library's own values, so the `.d.ts` drops the JS
   object type and a JS object passed for it is a `TypeError` at the call
   (a known issue).
2. What to do. Write the declaration the `help:` line gives, as `fn
   fetch[task](self, path: String) -> String | IoError`, and handle the
   `IoError` where the code calls the requirement. An implementation in
   LightScript may keep its narrower result (`-> String`), but one of a
   requirement with no value, now `-> null | IoError`, declares `-> null`
   in place of no result. `lsc fix` writes the member, and an
   implementation's `-> null`, in a program built for node or js: a
   `.node.lsc` or `.js.lsc` source, or `// targets:` lines that name node
   or js (the `host-io-error` fix). The `IoError` where the code calls the
   requirement stays yours to handle, and so does a body of such an
   implementation that does not end in `null`, and a dependency's
   requirement.
