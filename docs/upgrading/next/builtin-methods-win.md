---
kind: break
fix: lsc migrate
pr: 964
---

# Every built-in method wins over your function of its name

The rule is in docs/reference.md, "Methods and your own
functions". N4 says what this means for the methods added since RC3;
this item covers every built-in method.

1. What changed. Before, `x.f(...)` where `x`'s type has a built-in
   method `f` and your own function `f` takes `x` called your
   function for the methods added since RC3 (N4), and was an error
   ("is both a method of ... and a function in scope") for most others
   (item 4). Now the built-in method wins,
   and since lsc will not switch such a call from your function to the
   method without a word, the call is an error that says so:

   ```
   main.lsc:5:14: error: `words.join(...)` is `List<String>`'s built-in method `join`, not your function `join`, which takes this receiver too
     help: a built-in method wins over your own function of its name, and lsc will not switch a call from yours to it unannounced: to call yours, write `join(words, ...)`; lsc-89a37e35's `lsc migrate` wrote it so in code written for an earlier lsc
     help: or, to call `List<String>`'s method `join` here, rename your function (`lsc doc names`, "Methods and your own functions")
   the language reference on this error: `lsc doc names`; all topics: `lsc doc`
   ```

2. What to do. Run `lsc migrate`: it writes each such call as a plain
   call of your function, `words.join(",")` as `join(words, ",")`, so
   the call keeps calling what it called, in every module; a function
   that changes its first parameter gets it as `mut`
   (`setBytes(mut b, 0, x)`), and a call whose `.f(` is on a line
   after its receiver keeps that line break inside the plain call.
   Where the plain call would not check, it leaves the call with its
   error. To call the built-in method instead, rename your function.
   It is a migration, not a fix, since on code written today the plain
   call would be a guess: `lsc fix` leaves the call, exits 1 and names
   the rule and the `lsc migrate` to run. Two rules make it, by when
   the call stopped reaching your function:
   1. `builtin-methods-win`, this release's: a method added since the
      2026-11 release (N4), and any call outside the root module, which
      named the module's own function until now. lsc-89a37e35's
      `lsc migrate` makes it for code of every earlier version
      (`--from 2026-11` too) until the rule is stamped with this release's
      commit. Not for String's `compact`
      (docs/upgrading/next/string-compact.md), a Map's `reserve`
      (docs/upgrading/next/a-map-takes-reserve.md), a List's `reserve`
      (docs/upgrading/next/a-list-takes-reserve.md), a List's `truncate`
      (docs/upgrading/next/a-list-truncate.md), a Bytes' `wipe`, a
      Stream's `peer` or `closeWrite`, a DirHandle's `listRaw`, a
      FileLock's `readText` or `writeText`, a Process's `killTree` or
      `waitTree`, a Listener's `port`, a FileHandle's `info`, `flock`, `unflock` or `setModifiedNs`, a call outside the root module of a DirHandle's methods, or a Process's
      `groupSize` (docs/upgrading/next/p-group-size-counts-a-groups-members.md)
      or `resizePty` (docs/upgrading/next/proc-start-pty.md): lsc's last
      Rust release, which makes this rule, has none of them, and lsc2
      makes no migration. Beside `compact`, `reserve`, a List's `truncate`, `wipe`, `peer`,
      `closeWrite`, `listRaw`, `readText`, `writeText`, `killTree`,
      `waitTree`, `port`, `info`, `flock`, `unflock`, `setModifiedNs` and those DirHandle calls the help says `lsc migrate` does not rewrite it; beside `groupSize` and `resizePty`, new in
      this release, `lsc fix`'s `own-group-size` and `own-resize-pty`
      write the plain call.
   2. `new-methods-plain-call`, main's (1f5e44d6): a root module's call
      of an older method, as `words.join(",")`, which the 2026-11
      release already refused, so `--from 2026-11` leaves it.
   It writes only a call that some supported pin sent to your
   function. A call in the root module of a method that every pin
   refused beside your function ("rename the function"), as
   `s.length()`, `xs.push(x)`, `xs.get(0)`, `m.has(k)` or `n.abs()`,
   never compiled, so which one you mean is not known: it is the same
   error, its help says `which no earlier lsc called here`, and
   `lsc migrate` leaves it. The list of such methods was measured with
   the seven pins' binaries (src/check/own_methods.rs,
   `NEVER_THE_FUNCTION`); a method added later is not in it.
   Two more shapes are left for you, each with its error:
   1. A changing call on a field, as `now buf.b.setBytes(0, s)`
      beside `fn setBytes(mut out: Bytes, ...)`: `mut` takes a
      binding, not a field. Copy the field to a `mut` binding, call
      `setBytes(mut b, 0, s)`, and store it back.
   2. A call through `?.`, as `x?.trim()` for an `x` that may be
      `null`, which your `fn trim(s: String)` does not take. The help
      says what to write: `if x != null: trim(x) else: null`.
3. Unchanged. Where the receiver's type has no built-in method of that
   name, `x.f()` still calls your `f(x)`. Where your function does not
   take the receiver, the built-in method takes the call, with no
   error. The methods that every supported pin called beside your
   function with no error, as `s.bytes()`, `b.get(i)`, `xs.map(f)`, a
   derived `compare`, `equals` or `hash`, and a handle's `close()`,
   keep their calls with no error (the reference lists them). A method
   of a struct of your own, and a function of a type's module called
   on that type, are unchanged.
4. Who it hits: none of the nine consumers. `lsc fix` (which, before
   main's `lsc migrate`, made the plain calls too) made no method call a
   plain call in any of their copies, and no check that passed before
   fails after `lsc fix` (docs/upgrading/next/builtin-names-migration-proof.md).
