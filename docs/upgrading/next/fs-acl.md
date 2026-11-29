---
kind: break
fix: lsc fix
pr: 11555
---

# `fs.acl(path)` reads a macOS ACL, every failure an error

1. What is new (`lsc doc fs`, item 19): `entries <= fs.acl(path)` gives
   the ACL of what is at `path` itself as `List<FsAclEntry> | IoError`,
   one `FsAclEntry` for each entry in the order macOS stores and checks
   them: its `guid` (the GUID it applies to, as `dscl` prints a
   `GeneratedUID`), its `kind` ("allow" or "deny"), its `rights` and its
   `flags` (the inheritance ones among them), each a list of names,
   chmod(1)'s spellings where chmod has one. A link is never followed,
   so a link's own ACL is read. The list is empty only where the file
   has no ACL: every failure to read one is an `IoError`, never an empty
   list, a volume that keeps no ACLs (an `UnsupportedError`) and an
   answer the runtime cannot read (an `InvalidDataError`) among them. It
   needs `fs.read`, and runs natively on macOS; elsewhere, and on node,
   it is an `UnsupportedError`. It replaces `ls -le`, which shows a
   failed read as no ACL.
2. What breaks: `FsAclEntry` is now a built-in name. A program with a
   top-level type or function of its own named `FsAclEntry` gets a
   compile error; `lsc fix` renames it, with its uses. The name has the
   `Fs` so that it takes no name a program here uses: two of the host
   tools each declare their own `AclEntry`. And `fs.acl(...)` is always
   the capability's call, as `fs.diskSpace`'s is: on a local or a
   parameter named `fs` with a method `acl` it is a compile error that
   says to rename the local, as `files`.
3. Who it hits: programs with their own `FsAclEntry`, or with a local
   `fs` whose type has an `acl` method; none in this repository.
