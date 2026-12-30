---
kind: new
fix: none
pr: 39956
---

# A List takes `now xs.truncate(n)`, which gives a large buffer's room back

From the language team's goal of a smaller peak memory for lsc's own builds.

1. What changed. `now xs.truncate(n)` on a `mut` List keeps its first `n`
   elements and gives `true`, with the name and result of a `Bytes`'
   `truncate`. Where `n` is below 0 or past the length it gives `false`
   and changes nothing. Each element past `n` lets go of what it holds,
   as a `pop` of it would. A list that shares its buffer with another
   place takes its own copy first, as for any change, and the other place
   keeps its elements. Then, on x86_64 Linux with the growable default
   heap, a buffer that is 1 MiB or more at `n` elements is cut down in
   place to room for them, rounded up to a page, and its tail's pages go
   back to the operating system with no copy: a `List<int>` of 1,000,000
   elements truncated to 500,000 gives back about 4 MB of resident
   memory; one truncated to 1,000 keeps its room, since what stays is
   under 1 MiB. Under `--memory`, under `--checked-heap` and on other
   targets the list keeps its room, as after `pop`. A later `push`
   past the new room grows the list as it does any other. On the node
   target the call sets the array's length and gives the bool.
2. What they see. Nothing changes in a program that does not call it.
   `pop` and every other list operation work as before: none of them
   gives room back.
3. Who it hits. A program with its own function named `truncate` whose
   first parameter is a List, called as `xs.truncate(n)`: a built-in
   method always wins, so that call is now a compile error that names
   both (docs/upgrading/next/builtin-methods-win.md). The help says to call
   yours as a plain call, `truncate(mut xs, n)`, or `truncate(xs, n)`
   where yours takes the List without `mut`, and that `lsc migrate` does
   not rewrite it: lsc's last Rust release, whose migration that is, has
   no List `truncate`. A method of your own struct named `truncate` is
   not affected.
4. What to do. Write the plain call the help gives, or rename yours to
   call the built-in. To keep the room after cutting a list, use a loop
   of `pop`s, which gives none back.
