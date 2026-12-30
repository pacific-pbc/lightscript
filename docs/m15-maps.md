# M15: maps

The first prerequisite of stage two
(the self-hosted compiler): a compiler needs symbol tables. The syntax follows `List` (M4) and is
tentative, like the rest of the prerequisites; it can be overruled.

## Rules

1. `Map<K, V>()` is an empty map. Since [M22](m22-interfaces.md), `K`
   must fit `Key`. Strings, bytes, booleans, integers, conforming structs,
   and tuples whose parts all fit `Key` are accepted; other keys
   report `` a map key must fit `Key` ``. `V` is any type.
2. A map is a value with a copy-on-write buffer, like a list: assignment
   copies in O(1), and the first write through either name copies.
3. `m.length()`: `int in 0..2147483647`.
4. `m.get(k)` yields `V | null`; `m.has(k)` yields `bool`.
5. `now m[k] = v` adds the key, or replaces its value in place.
6. `now m.remove(k)` yields the removed value, or `null`.
7. Order is insertion order: `m.keys()` and `m.values()` yield lists in
   the order keys were first added; replacing a value keeps its place, and
   removing a key keeps the order of the rest. `for k in m:` visits the
   keys in that order.
8. `get`, `has`, `now m[k] = v` and `remove` take expected O(1) time.
9. As for lists, a changing call or index write needs a `mut` binding or
   a field of one: `now p.ages.remove(k)` and `now p.ages[k] = v` both
   change the field in place (Nov 4 2026; index writes Dec 18 2026).
10. Memory comes from the budget (M4); an allocation beyond it ends the
    process with SIGKILL, as `push` does.
11. `m.lookup(k)` (stdlib S1-07) yields `V | End`: the value, or `End`
    for a missing key, so it tells a stored `null` from a missing key,
    which `get` cannot. A map whose `V` can hold `End` is refused, since
    `lookup` could not tell a stored `End` from a missing key; the help
    names `m.has(k)`, then `m.get(k)`. The node target returns the
    runtime's `$End` (`$mapLookup`, `$kmapLookup`).
12. A value does not change in place: `now m[k].push(x)` is refused with
    `` `now m[k].push(...)` cannot change a map's value in place ``, and
    the help copies it out and back: `mut v = m.get(k) ?: []`,
    `now v.push(x)`, `now m[k] = v`. In-place update of a map's value is
    later work (stdlib S1-07).
13. `m.getOr(k, fallback)` (stdlib S2-08) yields a `V`: the value at `k`,
    or `fallback` when `k` is missing. A stored `null` is a value, as for
    `lookup`. The fallback must fit `V`, and is an argument, so it is
    computed before the call whether or not `k` is there; the result
    keeps `V`'s range. Native looks the key up once (`lsc_map_get`);
    node uses `$mapGetOr` or `$kmapGetOr`.

## Sets (stdlib S1-07)

The collections audit's top gap: a program that wants a set wrote
`Map<T, bool>` with `now seen[k] = true`. `Set<T>` is a builtin type,
with no new capability. An interim ruling makes it a type with a
constructor; a set literal is deferred.

1. `Set<T>()` is an empty set; `Set(xs)` holds the elements of the list
   `xs`, each at its first position. A `Set<T>` context types the list,
   so `s: Set<int> = Set([])` is empty. `T` must fit `Key`, checked as a
   map key is: a float is refused with `` floats are not set elements ``,
   and another type with `` a set's element must fit `Key` ``, whose help
   lists what a set holds, or, for a struct, names `impl Key`.
2. `now s.add(x)` yields `true` when `x` was not in the set;
   `now s.remove(x)` yields `true` when it was. Both need a local `mut`
   binding, as `push` and `remove` do. `s.has(x)`, `s.length()` (in
   `0..2147483647`), `s.isEmpty()` and `s.toList()` read the set.
3. `s.union(t)`, `s.intersection(t)` and `s.difference(t)` return a new
   set; the receiver and `t` are unchanged. `union` keeps `s`'s order,
   then adds `t`'s new elements in `t`'s order; the other two keep `s`'s
   order. `t` must be a set of the same type; for a list, the help names
   `s.union(Set(xs))`.
4. Order is insertion order, on both targets: an element added again
   keeps its place, and one removed and added again goes last. `for x in
   s:` visits that order over a snapshot, so adding inside the loop is
   not seen; `[...s]` and `[for x in s: ...]` read the same order, and
   `for a, b in s:` destructures a set of pairs (for another element its
   help says a set has no index or value). `print` shows `Set{1, 2}`.
5. A set is a value: assignment copies in O(1), and the first write
   copies (native), or the copy is made at assignment (node), as for a
   map. `==` is true for the same elements in any order, each found by
   the element's `Key`. A set is not itself `Key`, so `Set<Set<T>>` and
   a set as a map key are refused.
6. `s[i]` is refused: a Set has no index, and the help names `s.has(x)`
   and `s.toList()`. A method from another language (`contains`, `size`,
   `push`, `delete`, `addAll`, `retainAll`, `removeAll` and others) names
   the LightScript method; `HashSet` names `Set<T>`, and `set(xs)` names
   `Set(xs)`.
7. Native: a set is a map whose value is `unit`, on the map runtime
   (runtime/maps.lsc) with no slot for the value, so `add`, `has` and
   `remove` take expected O(1) time and a set holds no per-element value.
   `union` copies the receiver and adds `t`'s elements; `intersection`
   and `difference` walk the receiver and look each element up in `t`.
8. Node: a set is a frozen wrapper whose host `Map` (or, for a struct,
   tuple or `Bytes` element, a keyed map with the element's `Key.hash`
   and `Key.equals`) lives in `$setStore` (jsgen-runtime-values.js), so
   both targets find elements by the same `Key`.
9. `xs.unique()` on a list returns a new list of each element once, at
   its first position: `Set(xs).toList()` in one call, linear in the
   length. The elements must fit `Key`; for others, such as floats, the
   help names a loop with `contains`.
10. Deferred: a set literal, and in-place change of a map's value
    (`now m[k].push(x)`, rule 12 above).

### Set tests

1. tests/programs/sets.lsc, set-keys.lsc, list-unique.lsc and
   map-lookup.lsc, on both targets (golden.rs, golden_node.rs).
2. tests/help/set-*.lsc, list-distinct.lsc, list-unique-float.lsc,
   map-get-or-end.lsc, map-lookup-end.lsc, map-value-push.lsc and
   foreign-set-*.lsc: each error's help, and a fix that runs.
3. tests/set_collections.rs: the iteration order after 20,000 adds and
   removals equals a model's, on both targets; `unique`, `union`,
   `intersection` and `difference` of 200,000 elements take linear time;
   20,000 rounds of every method under a 64 KiB heap leak nothing.

## Tests

1. tests/programs/maps.lsc; tests/errors/map-key-type.lsc,
   map-needs-mut.lsc.
2. tests/m15.rs: 200,000 insertions, lookups and removals in under 1 s;
   copy-on-write independence; values that are strings, lists and structs
   (no leak: the budget holds across many rebuilds).
