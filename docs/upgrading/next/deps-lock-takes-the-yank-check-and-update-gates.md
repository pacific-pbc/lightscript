---
kind: new
fix: none
pr: 33893
---

# `lsc pkg lock` of a deps.lsc refuses a yanked release and gates new keys and capabilities, as for package.lock

1. What changed. `lsc pkg lock <dir>` over a deps.lsc with registry rows
   now applies package.lock's checks to deps.lock. A release the owner
   yanked is refused when the old deps.lock does not hold it, and kept,
   with a warning, when it does. A signing key new to a package, a package
   new to the build that holds capabilities, capabilities no locked
   version declared, and a signed package that now comes unsigned are
   each refused until the deps.lsc holds an acceptance for it: one
   `Accept(accept: [...])` entry of its list beside the rows, whose items
   are a package.lsc's `accept:` items (`NewKey(pkg: "owner/name", key:
   "SHA256:...")`, `NewPackage(pkg: "owner/name")`, `MoreCaps(pkg:
   "owner/name", caps: [net])` or `Unsigned(pkg: "owner/name")`), with
   their meaning there.
2. What they see.

   ```text
   error: the update needs review; each change below is accepted by one line in `Accept(accept: [...])` in app/deps.lsc:
     `owner/name` is signed by a key new to deps.lock, SHA256:...: if you accept it, add Accept(accept: [NewKey(pkg: "owner/name", key: "SHA256:...")]) to app/deps.lsc, or the item alone to its `Accept` entry
   ```

3. Who it hits. A deps.lsc with registry rows whose lock would newly
   select a release the owner yanked, even on a first lock; and one whose
   deps.lock is locked again after a release brings a new key, package or
   capability. The update gates compare with an old lock, so a first lock
   passes them and prints the audit of each package that holds
   capabilities, as for package.lock.
4. What to do. Review the change, then do what the error says: add the
   `Accept(accept: [...])` entry it spells beside the rows, or, when the
   deps.lsc already has an `Accept` entry, add the item alone inside that
   entry; then lock again. Once deps.lock records it, a warning says to
   remove the item from `Accept`.
