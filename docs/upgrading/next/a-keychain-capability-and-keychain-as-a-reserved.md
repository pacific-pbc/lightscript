---
kind: break
fix: none
pr: 793
---

# A `keychain` capability, and `keychain` as a reserved import name (S2-05)

Branch `lsc/stdlib-keychain`. By C5 a new root capability needs explicit
approval; the lead took the "go ahead and build!" as that approval ☑️,
and it may be reversed.

1. What changed. A new root capability, `keychain`, reads, stores and
   removes the macOS login keychain's generic passwords:
   `secret <= keychain.get(service, account)` gives
   `Bytes | null | IoError`, `keychain.set(service, account, secret)`
   `null | IoError`, and `keychain.remove(service, account)`
   `bool | IoError` (`lsc doc keychain`). Each waits, and never shows a
   dialog. A native macOS program that names it links Security.framework
   and CoreFoundation, and imports libSystem's `pthread_create`,
   `pthread_detach` and `pthread_sigmask`: `main` starts the keychain's
   own thread with them before it leaves libSystem's thread state, and
   only that thread calls Apple's code, until a later change; a
   native Linux build, `--target node` and `--target aarch64-none` refuse
   it.
2. What they see.
   1. `keychain` joins the capability names, so an import may no longer
      take it as its name:

      ```
      error: `keychain` is a capability's name: import it with `as` and another name
      ```

      `import x/keychain as secrets` and `import x/keychain.{item}` still
      compile, and so do a local, a parameter, a field or a function of
      yours named `keychain`, which hides the capability as a local `fs`
      hides `fs`.
   2. An item that `/usr/bin/security` or another program made is not
      this program's: `get`, `set` and `remove` give an `IoError` of kind
      `"permission"` that names the status (errSecAuthFailed, -25293, or
      errSecInvalidOwnerEdit, -25244). So does an item an earlier build
      of the program made, unless both builds have the same code
      signature: the same bytes, or a signature with one identity and
      identifier (`codesign -s <identity> -i <id>`).
   3. A service or an account with a NUL byte is an `IoError` of kind
      `"invalid"`: "keychain: the account name contains a NUL byte".
      The keychain compares names as C strings, so such a name would
      reach another item.
   4. A program's keychain calls run one at a time, on a thread of their
      own: Security.framework deadlocks when two threads remove and read
      one item at once. `within` and `h.cancel()` end the task's wait at
      once; a call that still waits its turn then never runs, and a
      running one finishes on that thread, so a `set` or a `remove` may
      still take effect. A call that the keychain never answers holds
      every later keychain call of the process until it ends: put each
      call under `within` in a long-running program.
   5. `keychain` has no narrowings, so `f[keychain.only("myapp")](x)` is
      an error:

      ```
      error: `keychain` has no narrowings yet, so `keychain.only` is not one: pass `keychain`
      ```

   6. A program that must also build for Linux cannot name `keychain`,
      not even behind `if env.platform == "darwin":`; keep the keychain
      code in a macOS-only program (the design has an option to
      lift this).
3. Who it hits. No consumer imports a module named `keychain`, by a
   `git grep` of the `.lsc` files of six downstream projects, including
   project C's mirror, project S and project T, on Nov 4. One project's iOS
   release script and its CI agent tool have locals and fields named
   `keychain`; `lsc check` passes the agent tool and the script's test
   on this branch, and
   the script stops at an older error (a plain `"..."` with
   `${...}`, line 639) before them. One application's credentials, which run
   `/usr/bin/security`, keep working.
4. What to do. Rename a module import named `keychain` with `as`; no
   `lsc fix` rewrites it, since no consumer has one and the error says what
   to write (the design asks whether to add one). To move a secret from `security` to the program, remove the
   old item (`security delete-generic-password -s <service> -a <account>`)
   and `keychain.set` it again from a build signed as later builds will be.
