---
kind: behaviour
fix: none
pr: 4315
---

# A node library's export copies the lists its result holds

1. What changed. A `pub fn` of a library built with `lsc build --target
   node` that does not wait used to return its result as it was. A
   struct's freeze is shallow, so a struct that a handle still held went
   out with the very list arrays the library kept reading: a host that
   cut one short or put a getter on it changed what the library's next
   call read. Now each list inside a struct, a union member or a list in
   the result goes out as a fresh copy, unfrozen as before, so each call
   gives the host new objects. A waiting export's result already went out
   as a frozen copy and is unchanged. A list result whose elements hold
   no list was already a copy.
2. What they see. No error and the same values. Two calls that return
   the same stored struct now give two different objects:

   ```
   peek(h) === peek(h)          // was true, now false
   peek(h).xs.length = 0        // no longer reaches the library
   ```
3. Who it hits. Only hosts of a node library: a program built with
   `--main` and a page build have no exports. A host that caches on
   object identity (a `Map` keyed by the result, React's memoisation)
   sees a new object on each call.
4. What to do. Nothing for a host that reads the values. A host that
   relied on identity compares the fields instead, or keeps the first
   result.

## Behaviour change

A plain (not waiting) export of a node library returns, on each call,
fresh copies of the structs and lists in its result that hold a list
(next release), where it returned the library's own objects. A
host that compared results with `===`, or changed a returned list to
change the library's state, sees the difference.

Not loud: ☑️ the host's comparisons and writes are the host's own JS,
which no LightScript compile error can reach, and the old sharing was
the security hole the change closes (the review, Nov 9).
