---
kind: behaviour
fix: none
pr: 9449
---

# An open of a leased file says the lease, not a bare `I/O failed`

1. What changed. On Linux, `fs.open(path)` (native and node), a
   `DirHandle`'s `d.open(name)` (native) and `fs.copyFile(from, to)`
   (native and node) of a regular file under another process's lease
   that conflicts with the access (fcntl `F_SETLEASE`, as nfsd and Samba
   take) failed at once with an `OtherIoError` whose message was `I/O
   failed`, which said nothing of why. Each such open is O_NONBLOCK, so
   the kernel refuses it with EWOULDBLOCK rather than wait. The error is
   still an `OtherIoError`, still at once, and its message is now `I/O
   failed: another process holds a lease (EWOULDBLOCK)`. On node under
   `fs.under`, `fs.readTextStrict` and `fs.readTextLossy`, and
   `fs.writeText` and `fs.writeBytes` called without `createNew:` or
   `mode:`, whose open is O_NONBLOCK there, give `file I/O failed:
   another process holds a lease (EWOULDBLOCK)` where they gave `file I/O
   failed`; the writes with options keep their existing behaviour. This
   change leaves macOS error handling unchanged.
2. What they see. A program that compares the whole message with `I/O
   failed` no longer matches; one that tests the member
   (`is OtherIoError`) or the prefix (`message.startsWith("I/O failed")`)
   is unchanged. On node under `fs.under`, a program that compares a
   read's or write's whole message with `file I/O failed` no longer
   matches either.
3. What to do. Match the member, or the new message. To wait for the
   holder, retry the call: the failed open starts the kernel's lease
   break, so it succeeds once the holder lets go, or after the kernel's
   lease-break time (45 s by default).

## Behaviour change

On Linux, `fs.open`, `d.open` and `fs.copyFile` of a regular file under
another process's conflicting lease give `I/O failed: another process
holds a lease (EWOULDBLOCK)`, an `OtherIoError`, where they gave `I/O
failed`; on node under `fs.under`, `fs.readTextStrict` and
`fs.readTextLossy`, and `fs.writeText` and `fs.writeBytes` called
without `createNew:` or `mode:`, give `file I/O failed: another process holds a lease (EWOULDBLOCK)`
where they gave `file I/O failed`.

Not loud: ☑️ whether another process holds a lease is a run-time fact no
compile error can reach, and the member and the `I/O failed` prefix are
unchanged (the process and OS team's call, Nov 16).
