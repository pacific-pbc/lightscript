# M26: recursive types through `List` and `Map`

> Note, Oct 13 2026: this design cites `src/runtime.ll`,
> `src/runtime-services.ll`, `src/runtime-concurrency.ll`,
> `src/runtime-maps.ll` and `src/runtime-maps.c` by line. Those files are
> gone since Oct 11 2026, and their code is LightScript
> (`docs/runtime-in-lightscript.md`): the allocator, `lsc.retain` and
> `lsc.release` are in `runtime/heap.lsc`, `lsc.unique` in
> `runtime/sequences.lsc`, services in `runtime/services.lsc`, channels in
> `runtime/channels.lsc`, and maps in `runtime/maps.lsc`. A line number
> holds at the commit that wrote its passage: find it with
> `git log -p docs/m26-recursive-types.md`, then read the file with
> `git show <commit>:src/runtime.ll`.
>
> Note, Oct 13 2026: `src/runtime-tasks.c`, cited here by line too, is
> gone: the scheduler, `task_allocate` and the stack arena, whose free
> list M26 made `lsc_stack_free_list`, are `runtime/tasks.lsc`, on the hosted
> targets since Oct 12 2026 and on bare metal since Oct 13 (plan items 5.7
> and 5.8.1). `tools/generate-runtime.lsc task` is gone with it. Read a
> cited line the same way, with `git show <commit>:src/runtime-tasks.c`.

[L1](l1-json.md) needs a JSON value that holds other JSON values. The
language refuses that type, so `lsc/json` stores a document as a flat tape
of records. Each record carries a span, a subtree end and a child count.
The parser keeps an explicit stack and limits nesting to 512 (L1, Language
gaps item 1). The replay runner (A1, now kept in a separate evals project) reads and writes JSONL
through that tape, and walks it by index. M26 lets a struct or a union
reach itself through a `List` or a `Map`:

```lsc
struct Node:
  name: str
  children: List<Node>

struct JsonNull {}
struct JsonBool:
  value: bool
struct JsonNumber:
  value: float64
struct JsonText:
  value: str
struct JsonItems:
  values: List<Json>
struct JsonFields:
  values: Map<str, Json>

type Json = JsonNull | JsonBool | JsonNumber | JsonText | JsonItems | JsonFields
```

A first sketch wrote `Json` as an `enum`. [M3c](m3c-unions.md) removed
`enum`, and the parser now refuses it with ``
`enum` was removed; use structs and a union type `` (src/parser.rs:136-141).
The member names carry a `Json` prefix: `Text` is a builtin name
(src/types.rs:681), and `null` is reserved.

## Research: the current compiler and runtime

File and line references in this section and in the implementation notes
are as of M26's design. Since the runtime port, `src/runtime-maps.c` and
`src/runtime-strings.c` are `runtime/maps.lsc` and `runtime/strings.lsc`,
runtime units that `lsc` compiles itself, so there is no `.ll` to
regenerate with `tools/generate-runtime.lsc`.

1. The check. After field resolution, every definition runs
   `env.contains(ty, name, ..)`. A hit reports
   `` struct `X` contains itself `` (src/types.rs:656-661).
   1. `contains_field` descends through `List` elements, both halves of a
      `Map`, and union and tuple members (src/types.rs:789-801). The comment
      at src/types.rs:787-788 states the rule: lists keep M3's ban.
   2. A `seen` list plus `type_size` stops the search at a repeated,
      non-shrinking instance (src/types.rs:771-785, 803-813). So
      `Box<Box<int>>` passes, and a growing instance is refused at its own
      definition.
   3. The unit test `recursive_layouts_follow_nested_generic_payloads`
      expects `struct Node: children: List<Node>` and
      `struct Grow<T>: children: List<Grow<Grow<T>>>` to fail
      (src/types.rs:122-134).
   4. A recursive alias fails separately:
      `` type alias `X` contains itself `` (src/types.rs:1100-1101).
2. Layout. It is already finite for `List` and `Map` recursion.
   1. `str`, `Bytes` and `List<T>` are `%lsc.seq = { ptr, i64 }`, and a
      `Map` is one `ptr` (src/codegen.rs:157-186; src/runtime.ll:1-4).
   2. `layout` gives a list (16, 8) and a map (8, 8), and does not look at
      the element type (src/codegen.rs:259-293).
   3. Structs, tuples and unions are inline. A union is
      `{ i8 tag, [N x i64] payload }` ([M3c](m3c-unions.md)). So
      `next: Node | null` has no finite size.
   4. `define_type` keeps an emitted set, so a named struct that refers to
      itself through `%lsc.seq` terminates (src/codegen.rs:194-246).
3. The heap and refcounts.
   1. Native heaps grow through stable OS mappings by default. An explicit
      `--memory` selects one capped arena. Allocation reuses blocks through
      an address-ordered free tree. A failed infallible allocation sends
      SIGKILL. See [growable heaps](growable-native-heap.md).
   2. Each buffer has a 40-byte header:
      `{ refs, capacity, free-link, drop-callback, length }`
      (src/runtime.ll:1-4). `lsc.alloc(bytes, drop)` stores the callback
      and sets `refs` to 1 (src/runtime.ll:155-226).
   3. `lsc.retain` is a monotonic atomic add (src/runtime.ll:228-237).
      `lsc.release` is an `acq_rel` atomic subtract (src/runtime.ll:245). At
      zero, it calls `drop(data, length)` before it takes the allocator lock
      (src/runtime.ll:257, 260). Under the lock, it walks the
      address-ordered free list from its head to the insertion point, and
      merges neighbours (src/runtime.ll:262-284). So one free costs
      O(free-list length).
   4. There are two arenas. The production `lsc.release` is a dispatcher
      (src/runtime.rs:82-103).
      1. A buffer inside the task-stack arena goes to `lsc_stack_release`
         (src/runtime-tasks.c:113-135). Task handles live there
         (`task_allocate`, src/runtime-tasks.c:461-462).
      2. Every other buffer goes to the heap release, renamed
         `lsc.heap_release`.
      3. `lsc_stack_release` repeats the pattern. It does an `acq_rel`
         subtract, calls `block->drop(block + 1, length)` directly, then
         walks its own address-ordered list under `stack_lock`
         (src/runtime-tasks.c:116-134).
   5. Header index 2, the free-link, is used only on free blocks.
      1. Heap: `lsc.alloc_unlocked` reads and writes it on free-list blocks
         (src/runtime.ll:180, 195). `lsc.release` and `lsc.merge_next`
         write it when a block joins the list (src/runtime.ll:271-275,
         293-311).
      2. Stack arena: the `Header.next` field (src/runtime-tasks.c:55) is
         used by the free list (src/runtime-tasks.c:106-134, 142-171), and
         cleared at allocation (src/runtime-tasks.c:179).
      3. I searched every other runtime file for header index 2: the
         `.ll` files, runtime-io.c, runtime-strings.c, runtime-maps.c and
         runtime-tasks.c. Each `i32 0, i32 2` there indexes a different
         struct (`%lsc.channel`, `%lsc.service.request`, `%lsc.pollfd`).
         Each C `next` is a data field after the header (`IoChild`,
         src/runtime-io.c:184; `IoRequest`). The static `IoErrorText`
         headers set it to 0 (src/runtime-io.c:386-387).
      4. So no code reads the free-link of a live buffer.
4. Copy. Copy-on-write is already shallow.
   1. Assignment retains the buffer: O(1) ([M4](m4-strings-lists.md)
      Lists items 8-9).
   2. `lsc.unique` reuses a buffer if `refs == 1` and the capacity fits.
      Otherwise it allocates, copies the bytes, and calls
      `clone(data, length)`. That callback retains each element's buffers,
      one level down (src/runtime.ll:338-384).
   3. `map_writable` copies the entries buffer and calls `key_clone` and
      `value_clone`, one level down (src/runtime-maps.c:259-287).
   4. runtime/copy.lsc holds only bounded `memcpy`, `memmove`, `memset`
      and `bzero`. No deep copy exists anywhere.
5. Drop. It recurses through native calls.
   1. `emit_ownership` emits `lsc.keep.T`, `lsc.drop.T`,
      `lsc.clone.elements.T` and `lsc.drop.elements.T` from a worklist with
      an emitted set (src/codegen/ownership.rs:199-265).
   2. `walk_fields` walks one level of a value. It calls `lsc.retain` or
      `lsc.release` on each buffer, and switches on a union tag
      (src/codegen/ownership.rs:91-196).
   3. `map_drop` loops over the entries, calls `key_drop` and `value_drop`,
      then releases the entries and index buffers
      (src/runtime-maps.c:199-210).
   4. So a chain of depth d runs
      `lsc.release -> drop.elements.Node -> drop.Node -> lsc.release`
      d times. The native stack grows with d.
   5. Some code calls a drop callback directly, outside `lsc.release`.
      Implementation note 4.6 lists every site.
   6. Drop callbacks can park the task. `lsc.service_drop` calls
      `lsc.channel_close` (src/runtime-services.ll:7-13). That calls
      `lsc.channel_lock`, which calls `lsc_task_yield` while the lock is
      contended (src/runtime-concurrency.ll:26-38, 240-249).
6. The stack budget.
   1. `--stack` is 16 MiB by default (src/memory.rs:4). Each task starts on
      an 8 KiB segment ([M7](m7-tasks.md), [M7 runtime](m7-runtime.md)).
   2. Generated functions get a `lsc_stack_fits` check and a
      `lsc_stack_call` slow path (src/codegen/stacks.rs:247-345). The body
      goes through `segmented_with_inlines` (src/codegen.rs:422). The
      runtime IR goes through `system_stacks` (src/codegen.rs:63).
   3. A frame reserves at least 512 bytes plus twice the largest packet,
      plus 32 bytes per SSA operation (src/codegen/stacks.rs:229-245).
   4. So a deep drop does not overflow the native stack. It exhausts the
      stack budget and ends with SIGKILL. At roughly 1.5 KiB per level
      (an estimate from item 3, not a measurement), 16 MiB covers about
      10,000 levels.
7. Other walkers terminate for `List` recursion.
   1. `managed()` has no `seen` set, but returns `true` at once for `List`
      and `Map` (src/codegen/ownership.rs:6-29). It would loop on inline
      union recursion, which stays refused.
   2. `map_key_types_inner` has a `seen` list by ADT name
      (src/types.rs:1209-1254).
   3. The checker's `float_key_fields` (src/check/interfaces.rs:423),
      `contains_hasher` (455), `value_safe` (163),
      `generators::contains_seq` (src/check/generators.rs:11) and
      `must_use::contains_task` (src/check/must_use.rs:14) all use `seen`
      sets, or do not enter ADT fields.
   4. `type_name` names `List<...>` and `Name[args]` without expanding
      fields (src/codegen.rs:137).
8. Equality, hash, print and map keys.
   1. `==` and `!=` accept integers, floats, `bool`, `str`, `Bytes`
      and tuples of those (src/check.rs:2338-2370;
      src/check/collections.rs:38-51). Any other type reports
      `` cannot compare values of type `T` ``. So structs, lists and maps
      have no `==` today.
   2. `print` takes `str`, floats, integers and `bool` only
      (src/codegen.rs:1479-1500). Other types report
      `` cannot print a value of type `T` `` (src/check.rs:2801).
   3. A map key must fit `Key` (src/types.rs:1193-1205). A derived `Key`
      needs every field to conform, else
      `` cannot derive `Key` for `T`: field `f`: ... ``
      (src/check/interfaces.rs:304-313). A `List` field does not conform
      (src/check/interfaces.rs:43-161). So a recursive type cannot derive
      `Key` today.
   4. Derived `hash`, `equals` and `compare` recurse per field through
      `key_call` (src/codegen/keys.rs:12-114).
9. The COW alias pattern.
   1. A list or map in a struct field could not change in place
      ([M4](m4-strings-lists.md) Lists item 9; [M15](m15-maps.md) item 9).
      Since Nov 4 2026 `push`, `pop` and `remove` do (friction log,
      Compiler 8); an index write and a list's `insert` still do not.
   2. Code moves the field to a `mut` local, changes it, and stores it back.
      `lsc/json` clears the field first. Otherwise the field and the local
      share the buffer, and each append copies (L1, Language gaps item 7).
   3. Trees make this pattern common: every edit of a child list needs it.
10. Cycles.
    1. `contains_field` returns `false` for every type except ADTs, lists,
       maps, unions and tuples (src/types.rs:799). So `Channel`, `Service`,
       `Task` and closure fields are not followed.
    2. So a handle can close a cycle today. Example: `struct S: c:
       Channel<S>`, then send `s` into `s.c`. The channel's ring holds `s`,
       and `s` holds the channel. Neither count reaches zero, and both leak.
       I did not compile this example.
    3. `List` and `Map` edits cannot form a cycle. The new element is
       evaluated, and so retained, before the write. The write then sees
       `refs > 1` on a shared buffer and copies it (`lsc.unique`,
       src/runtime.ll:354-364; `map_writable`, src/runtime-maps.c:262).
11. Unknowns. The doc marks these where they matter.
    1. I found no worker-local storage in src/runtime.ll. The scheduler
       runs several worker threads ([M14 scheduler](m14-scheduler.md)).
    2. A closure environment that holds a `Node` can already build a deep
       chain. I did not test its drop depth.

## Scope

1. A definition may reach itself through a `List<T>` element, or through a
   `Map<K, V>` value. The path from the definition to itself must pass
   through at least one of these.
   1. `struct Node: children: List<Node>`.
   2. `struct Dir: entries: Map<str, Dir>`.
   3. `struct Wrap: kids: List<(str, Wrap)>`, a tuple inside the list.
   4. `Json` above: a union whose members hold `List<Json>` and
      `Map<str, Json>`.
2. A cycle with no `List` or `Map` on it stays refused. That covers struct
   fields, tuples, unions and `| null`. The size would be unbounded. The
   diagnostic keeps its current prefix, so tests/errors/recursive-struct.lsc
   and tests/m20_types.rs:66 still match:

   ``struct `Node` contains itself without a `List` or `Map` between; its size would be unbounded``

3. Mutual recursion is allowed on the same terms. The cycle through all
   the definitions must pass a `List` or a `Map`.

   ```lsc
   struct Dept:
     staff: List<Person>

   struct Person:
     name: str
     dept: Dept          // inline; the cycle still passes List<Person>
   ```

   A cycle `A -> B -> A` with only inline fields reports the diagnostic for
   the first definition in source order. That is the current behavior of
   the loop at src/types.rs:656.
4. Generics.
   1. A self-reference whose arguments do not grow is allowed.
      `struct Tree<T>: value: T; kids: List<Tree<T>>` needs one instance
      per `T`.
   2. `struct Swap<A, B>: kids: List<Swap<B, A>>` needs two instances. It
      is allowed, because the argument size does not grow.
   3. A self-reference with larger arguments is refused. It would need
      unbounded instances:

      ``struct `Grow` needs unbounded instances: `Grow<T>` holds `Grow<Grow<T>>` ``

   4. The size test is the existing `type_size` (src/types.rs:803-813).
5. Map keys.
   1. A recursive type may be a map value.
   2. A recursive type cannot derive `Key` or `Order`. Its `List` or `Map`
      field does not conform, and the existing error stays:
      `` cannot derive `Key` for `Node`: field `children`: ... ``.
   3. A hand-written `hash` and `equals` still make it a key (see Open
      question 3).
6. Type aliases. The recursion must pass through a named struct.
   `type Json = JsonNull | List<Json>` stays refused with
   `` type alias `Json` contains itself `` (src/types.rs:1101).
7. `==` and `!=` gain structs, unions, `List` and `Map`, when every part is
   comparable (Open question 2). This is new for all such types, not only
   recursive ones. Without it, no test can compare two trees. A type with a
   hand-written `equals` compares with that method (Semantics item 3.4).

## Semantics

1. Values and copies.
   1. A recursive value is a value. Assignment copies in O(1), as for any
      list. `b = a` on a 1,000,000-deep chain retains one buffer.
   2. The first write through a name copies one level: the buffer that the
      write touches. Deeper levels stay shared until a write reaches them.
      This is the existing `lsc.unique` and `map_writable` behavior.
   3. No change of these rules is needed. No deep copy exists, and M26
      adds none.
   4. Editing a child uses the M4 move pattern. Clear the field before the
      edit, so the edit does not copy:

      ```lsc
      fn addChild(mut node: Node, child: Node) -> Node:
        mut kids = node.children
        now node.children = []
        now kids.push(child)
        now node.children = kids
        node
      ```

2. Drop and free order.
   1. Dropping a value releases its buffers. A buffer whose count reaches
      zero releases its elements, then returns to the free list.
   2. M26 makes this iterative. The native stack depth of a release is
      bounded by a constant per type, not by the nesting depth. This holds
      on every path that drops a value: scope exit, a map `set` that
      replaces a value, a map `remove`, and a channel dropped with queued
      values (Implementation note 4.6).
   3. The order in which a tree's buffers return to the free list is
      unspecified. Programs cannot observe it, except through resource
      handles (`Stream`, `Process`, `Listener`) inside the tree. Their
      close order is unspecified too.
   4. Memory is freed before the outermost release returns. A program that
      drops a large tree and then allocates can use the freed memory.
   5. Freeing n buffers costs O(n log n), not O(n) times the free-list
      length (Implementation note 4.5).
   6. A cycle through a handle leaks (Research item 10.2). M26 does not
      collect it (Out of scope item 3).
3. Equality.
   1. `a == b` is structural. Two lists are equal if they have the same
      length and equal elements in order. Two structs are equal if every
      field is equal. Two unions are equal if the members match and their
      values are equal.
   2. Two maps are equal if they have the same keys, and equal values for
      each key. Insertion order does not count (Open question 4).
   3. Floats compare by IEEE rules, as today. `NaN != NaN`, so a list that
      holds `NaN` is not equal to itself.
   4. A type with a hand-written `equals` compares with it. `==` on that
      type calls the method, and does not look inside the value.
      1. This matches map keys. `Map<ForeignId, str>` treats two
         `ForeignId` values with the same `seq` as one key, because the
         hand-written `equals` ignores `note`
         (tests/programs/m22-key-custom.lsc:12-13). `==` gives the same
         answer.
      2. A derived `equals` (`impl Key`) is structural already, so `==`
         and the derived method agree.
      3. The method is user code. Its recursion uses one frame per level,
         bounded by `--stack` (Open question 3).
   5. The walk uses a work stack in the arena, not native recursion. It
      holds one cursor per open list or map: a frame for a list is popped
      before its last child is pushed. A chain and a wide list each need
      O(1) frames. An allocation failure sends SIGKILL, as `push` does.
   6. The walk stops at the first difference.
   7. The walk remembers buffer pairs that it already compared.
      1. A triple `(a_buffer, b_buffer, length)` goes into a set when
         either buffer has `refs > 1`. A repeated triple is skipped. The
         length is part of the key, so two views of one buffer with
         different lengths never share an entry.
      2. This is correct with floats. A pair in the set either compared
         equal or is still in progress. If it turns out unequal, the whole
         walk returns `false`, so a skip never changes the answer. `NaN`
         makes a pair unequal, and so ends the walk.
      3. `a == a` still walks once, because `NaN != NaN` must hold. The
         set makes each shared buffer cost one visit, not one per path.
      4. Example: `mut x = JsonNull()`, then 50 times
         `now x = JsonItems(values: [x, x])`. Without the set, `x == x`
         visits 2^50 nodes. With it, the walk visits 50 pairs of buffers.
   8. Cost. Time is O(distinct buffer pairs + elements compared). Memory is
      O(open frames + remembered pairs). A tree with no sharing adds nothing
      to the set, because every `refs` is 1.
4. Stack depth.
   1. Drop, copy and `==` on a recursive value take native stack bounded
      by the type, not by the value. A 1,000,000-deep chain passes all
      three under the default 16 MiB `--stack`.
   2. User code that recurses over a tree still uses one frame per level.
      It is bounded by `--stack`, and exhaustion sends SIGKILL, as today.
      Deep inputs need a loop with an explicit `List` stack.
5. Memory. Each level of `Node` costs about one list buffer: a 40-byte
   header plus 32 bytes per element (my estimate from the layouts above).
   A 1,000,000-deep chain needs about 80 MB, above the 64 MiB default. Such
   programs need `--memory`.

## Implementation notes

1. The type check (src/types.rs).
   1. Split `contains` into two walks.
      1. `contains_inline` follows struct fields, tuple members, union
         members and enum payloads. It returns `false` at `List` and `Map`.
         A hit gives the "without a `List` or `Map` between" diagnostic.
      2. `grows` follows all fields, `List` and `Map` included. It reports
         a reached instance of the definition whose `type_size` is larger
         than the template's. It keeps the current `seen` and `type_size`
         stop rule (src/types.rs:771-785), so it terminates.
   2. Change the comment at src/types.rs:787-788.
   3. Update the unit test at src/types.rs:122-134:
      `struct Node: children: List<Node>` moves to accepted.
      `Grow<T>: children: List<Grow<Grow<T>>>` stays refused, with the new
      text.
   4. `check_map_key` and `map_key_types` need no change
      (src/types.rs:1193-1254).
2. The checker (src/check.rs, src/check/).
   1. Extend the `==` rule at src/check.rs:2356-2370 with a `comparable`
      predicate. It accepts the current scalars, tuples, `List<T>`,
      `Map<K, V>`, structs and unions whose parts are comparable. It needs
      a `seen` set by ADT name, since the type is now cyclic.
   2. Types that are not comparable: `Task`, `Channel`, `Service`,
      closures, `Seq`, `Iterator`, `Stream`, `Process`, `Listener`, and
      interfaces. They keep `` cannot compare values of type `T` ``.
   3. `derived_signatures` covers structs only
      (src/check/interfaces.rs:380-415). No change.
   4. src/check/recursion.rs rejects polymorphic recursion in functions.
      No change: `fn size<T>(t: Tree<T>)` calls itself at `Tree<T>`.
3. Monomorphization and layout (src/codegen.rs).
   1. No layout change. `layout`, `payload_words` and `define_type`
      already terminate (src/codegen.rs:194-293).
   2. Verify that instance collection reaches a fixed point for
      `Tree<int>` and `Swap<int, bool>`. I did not trace the instance
      worklist itself; the emitted set in `define_type` suggests it does.
4. Ownership (src/codegen/ownership.rs, src/runtime.ll, src/runtime.rs,
   src/runtime-tasks.c, src/runtime-maps.c, src/runtime-concurrency.ll, and
   the files in item 4.6).
   1. A pending list.
      1. Add `lsc.release_into(ptr buffer, ptr pending)`. It does the same
         `acq_rel` subtract as `lsc.release` (src/runtime.ll:245;
         src/runtime-tasks.c:116). At zero, it links the buffer into
         `*pending` through the free-link, header index 2, and returns. It
         calls no callback. Research item 3.5 shows that the field is
         unused on a live buffer, in both arenas.
      2. Every drop callback that a header, a map or a channel stores takes
         a third argument: `drop(ptr data, i64 length, ptr pending)`. Clone
         callbacks keep two arguments.
      3. `lsc.release(buffer)` keeps its signature. It does the subtract. At
         zero, it pushes the buffer onto a pending list `P` in its own
         frame. It then loops: pop a buffer from `P`, call its callback with
         `&P`, and push the buffer onto a freed list `F`. When `P` is empty,
         it frees `F` (item 4.5).
      4. The dispatcher at src/runtime.rs:82-103 gets the subtract and the
         loop. The loop replaces the callback calls at src/runtime.ll:257
         and src/runtime-tasks.c:117. `lsc.heap_release` and
         `lsc_stack_release` become free-only functions that take a list.
         The loop splits `F` by `lsc_stack_contains`.
      5. Add `lsc.drop_now(ptr fn, ptr data, i64 length)` for code that must
         drop elements outside a release. It makes a local `P`, calls
         `fn(data, length, &P)`, then drains `P` as item 1.3 does.
   2. Callbacks, locks and parking.
      1. Callbacks run outside the allocator lock and `stack_lock`, as
         today (src/runtime.ll:257, 260; src/runtime-tasks.c:117-118).
      2. Some callbacks call `lsc.release` themselves: `service_drop` and
         `service_runner_drop` (src/runtime-services.ll:7-23), and
         `task_drop` through `drop_packet` (src/runtime-tasks.c:513-516).
         Generated packet drops end in `lsc.release` too
         (src/codegen/tasks.rs:206). A nested `lsc.release` has its own `P`
         and `F` in its own frame. It does not touch the outer lists.
      3. A callback can park the task (Research item 5.6). `P` and `F` are
         in the task's own frame, no other task can reach them, and no lock
         is held across the callback. So parking is harmless.
      4. So M26 needs no worker-local state.
      5. Each nested `lsc.release` adds native frames. The nesting grows
         only through a `Task` or `Service` handle inside the value. A value
         that recurses through such a handle is out of scope (Out of scope
         item 2).
   3. Per-type helpers (src/codegen/ownership.rs).
      1. Emit `lsc.drop.into.T(value, pending)`. It is `walk_fields` with
         `lsc.release_into` in place of `lsc.release`.
      2. `lsc.drop.elements.T(data, length, pending)` calls it per element.
         Today it is emitted with two arguments (ownership.rs:240-262).
      3. `lsc.drop.T` stays for ordinary scope exits.
      4. `callback()` (ownership.rs:55-61) returns the new
         `drop.elements.T`. So every codegen store site in item 4.6 gets the
         three-argument form with no other change.
   4. Maps (src/runtime-maps.c).
      1. `MapElements` (line 5) types both clone and drop callbacks. Split
         it into `MapClone(void *, MapU64)` and
         `MapDrop(void *, MapU64, void *)`.
      2. `map_drop` takes `pending`. It forwards it to `key_drop` and
         `value_drop`, and releases `entries` and `index` with
         `lsc.release_into` (lines 199-210).
      3. Regenerate src/runtime-maps.ll with `lsc run tools/generate-runtime.lsc map`.
   5. Batch free.
      1. Today each free walks the address-ordered free list from its head
         (src/runtime.ll:262-284; src/runtime-tasks.c:119-121). The stack
         arena also walks to the list tail on every free
         (src/runtime-tasks.c:126-127).
      2. A 1,000,000-deep chain frees 1,000,000 buffers. If the freed
         blocks do not merge with neighbours, the free list grows by one
         block per free. The total is then about n^2 / 2 = 5 * 10^11 steps.
         Adjacent blocks do merge, so the real cost depends on the
         allocation pattern. I did not measure it.
      3. The fix: sort `F` by address with a merge sort on the linked list.
         It costs O(n log n) and allocates nothing. Then merge the sorted
         list into the free list in one pass under the lock.
      4. Hold the lock for at most 4,096 buffers per pass, then unlock and
         continue. Other workers can then allocate between passes.
      5. Total cost: O(n log n + (n / 4,096) * free-list length). The stack
         arena tail check runs once per pass.
      6. Runtime test 3.1 bounds the time (Tests).
   6. Every site that calls or stores a drop callback. I searched all
      src/runtime*.ll and src/runtime*.c files for calls through a drop
      pointer, and src/codegen/ for `callback(`.

      | Site | Today | M26 |
      | --- | --- | --- |
      | `lsc.heap_release`, src/runtime.ll:257 | calls `drop(data, length)` | moves into the loop of item 1.3 |
      | `lsc_stack_release`, src/runtime-tasks.c:117 | calls `block->drop` | moves into the loop of item 1.3 |
      | `channel_drop`, src/runtime-concurrency.ll:99, 103 | calls the stored element drop (slot 7) on the ring | forwards its `pending`; releases the ring with `lsc.release_into` |
      | `channel_new`, src/runtime-concurrency.ll:110, 140-141 | stores the element drop | stores the three-argument form |
      | `map_drop`, src/runtime-maps.c:205-206, 208-209 | calls `key_drop` and `value_drop`; releases two buffers | item 4.2 |
      | `lsc_map_set`, src/runtime-maps.c:312-313 | drops the duplicate key and the old value | calls `lsc.drop_now` |
      | `lsc_map_remove`, src/runtime-maps.c:346 | drops the key | calls `lsc.drop_now` |
      | `lsc_map_list`, src/runtime-maps.c:371 | stores `value_drop` or `key_drop` in a new list header | no change: the stored form is already the header form |
      | `lsc_map_new`, src/runtime-maps.c:216, 225-228 | stores `map_drop` and the four callbacks | the new types of item 4.4.1 |
      | `task_drop`, src/runtime-tasks.c:513 | calls `drop_packet(packet)` | takes and ignores `pending`; `drop_packet` is a packet drop, not a header drop, and keeps one argument |
      | `service_drop`, `service_runner_drop`, src/runtime-services.ll:7, 15 | call `lsc.release` | take and ignore `pending` (item 2.2) |
      | `io_strings_drop`, `io_handle_drop`, `io_process_drop`, src/runtime-io.c:272, 880, 1180 | two arguments | take and ignore `pending`; regenerate with `lsc run tools/generate-runtime.lsc io` |
      | `drop_strings`, src/runtime-strings.c:81 | two arguments | takes and ignores `pending`; regenerate with `lsc run tools/generate-runtime.lsc string` |
      | task-arena headers, src/runtime-tasks.c:55 | `void (*drop)(void *, u64)` | three arguments; regenerate with `lsc run tools/generate-runtime.lsc task` |
      | closure environment drop, src/codegen/closures.rs:79, stored at 132 | `(ptr %data, i64 %len)` | takes `pending`; releases captures with `lsc.drop.into.T` |
      | `lsc.cap.drop_data`, src/codegen/tasks.rs:28, stored at 51 | `(ptr %node, i64 %length)` | takes and ignores `pending` |
      | service state drop, src/codegen/services.rs:65-71 | `(ptr %data, i64 %ignored)` | takes and ignores `pending` |
      | codegen stores: collections.rs:83-84, 246-249; keys.rs:213-214; closures.rs:200-201, 255-256; interfaces.rs:106-107, 137-141; tasks.rs:261-262, 450-451; maps.rs:13-15, 118-119; generators.rs:457-458 | `callback(ty, false)` | item 3.4 |
      | `lsc.unique`, src/runtime.ll:529, 555 | stores its `drop` argument in the new header; never calls it | no change: the caller passes the three-argument form |
      | `stack_allocate_range` fallback, src/runtime-tasks.c:151 | passes `drop` to `arena_alloc` (`lsc.alloc`) before the stack arena starts | no change: the header form is the same in both arenas |
      | `io_alloc`, `io_new`, `io_startup_new`, src/runtime-io.c:11, 263, 308 | store `io_strings_drop`, `io_handle_drop` or `io_process_drop` in a header; never call it | no change: those callbacks take the three-argument form |

      1. Packet drops `(ptr %packet)` (src/codegen/tasks.rs:210, 354;
         closures.rs:336) and generator frame drops (generators.rs:227,
         279, 454) are not header callbacks. They keep one argument.
      2. No codegen site calls a drop callback directly. Each one passes the
         symbol to `lsc.alloc`, a map, a channel or a task.
   7. `iterator_drop` for `Seq` and `Iterator` fields stays as it is. A
      recursion through a generator frame is out of scope.
   8. Clone needs no change. `clone.elements.T` retains one level
      (src/runtime.ll:338-384).
5. Equality (new, src/codegen/equality.rs).
   1. Emit `lsc.eq.T(a, b, work) -> i1` per comparable type. Scalars and
      strings compare inline, as src/codegen.rs:966-1006 does now.
   2. A `List` or `Map` field whose element type lies on a cycle does not
      recurse. It compares the lengths, then pushes one cursor frame onto
      `work`:
      `{ ptr eq.step.T, ptr a_buffer, ptr b_buffer, i64 next, i64 length }`.
      A field off the cycle compares directly; its depth is bounded by the
      type.
   3. The top-level `==` allocates `work` in the arena, runs `lsc.eq.T`,
      then runs the top frame until the stack is empty or a comparison
      fails.
      1. A list step compares element `next` and adds one to `next`.
      2. If `next` then equals `length`, the step pops its frame before it
         compares the last element. So a chain holds one frame, and a list
         of 1,000,000 leaves holds one frame.
   4. A map step does the same over entries. It looks up the key of entry
      `next` of `a` in `b`, with the key's existing hash and equals
      callbacks (src/codegen/keys.rs:148-187). A missing key ends the walk
      with `false`. Map lengths are compared before the frame is pushed.
   5. The pair set (Semantics item 3.7).
      1. Before it pushes a frame, `lsc.eq.T` reads both `refs` with an
         atomic load. If either is above 1, it looks up the key
         `(a_buffer, b_buffer, length)` in an open-addressing table in the
         arena.
      2. If the pair is present, the step is skipped. If not, the pair is
         added and the frame is pushed.
      3. The table is freed with `work` when `==` returns.
   6. A struct or union with a hand-written `equals` compares by a call to
      that method (Semantics item 3.4). The walk treats it as a leaf. The
      checker resolves the method with the existing `Key` lookup
      (src/check/interfaces.rs:397). The implementer confirms that a
      hand-written method is told apart from a derived one by
      `is_derived_method` there.
   7. `keys.rs` keeps its per-field recursion. A type with derived `Key`
      has no `List` or `Map` field, so its depth is bounded by the type.
6. Printing and hashing. No change. `print` does not take structs or lists
   (src/codegen.rs:1479-1500).
7. The formatter and `lsc fix`. No change; M26 adds no syntax.

## Tests

1. Accepted programs, in tests/programs/ or tests/m26.rs.

   | Program | Point |
   | --- | --- |
   | `struct Node: name: str; children: List<Node>` | list recursion |
   | `struct Dir: entries: Map<str, Dir>` | map-value recursion |
   | `Json` as a union of six structs (intro) | union through list and map |
   | `Dept: staff: List<Person>`, `Person: dept: Dept` | mutual recursion |
   | `struct Tree<T>: value: T; kids: List<Tree<T>>`, used at `int` and `str` | generic, one instance per `T` |
   | `struct Swap<A, B>: kids: List<Swap<B, A>>` | generic, two instances |
   | `struct Wrap: kids: List<(str, Wrap)>` | tuple inside the list |
   | `Map<str, Node>` in `main` | recursive type as a map value |
   | `print(a == b)` on two equal and two unequal trees | structural `==` |
   | `print(m1 == m2)` with the same entries in a different insertion order | map `==` ignores order (Open question 4) |

2. Refused programs, in tests/errors/.

   | Program | Diagnostic |
   | --- | --- |
   | `struct Node: next: Node` | ``struct `Node` contains itself without a `List` or `Map` between; its size would be unbounded`` |
   | `struct Node: next: Node \| null` | the same |
   | `struct Node: next: (bool, Node)` | the same |
   | `struct A: b: B` and `struct B: a: A` | the same, for `A` |
   | `type Expr = Num \| Add` with `struct Add: left: Expr; right: Expr` | the same, for `Add` |
   | `struct Grow<T>: children: List<Grow<Grow<T>>>` | ``struct `Grow` needs unbounded instances: `Grow<T>` holds `Grow<Grow<T>>` `` |
   | `type Json = JsonNull \| List<Json>` | ``type alias `Json` contains itself`` |
   | `Map<Node, int>()` where `Node` has `children: List<Node>` | ``a map key must fit `Key`: `Node` is missing method `equals` required by `Key` `` (the implementation confirmed this text) |
   | `a == b` where `Node` holds `inbox: Channel<int>` | ``cannot compare values of type `Node` `` |

   The two `Grow` and `Node` rows change existing unit tests at
   src/types.rs:122-134. tests/errors/recursive-struct.lsc and
   tests/m20_types.rs:66 keep matching, because they check the prefix.

3. Runtime tests, in tests/m26.rs. Build with `--memory 512_mib` and the
   default `--stack`. Each test builds the chain in a loop, not by
   recursion:

   ```lsc
   fn chain(depth: int, leaf: str) -> Node:
     mut node = Node(name: leaf, children: [])
     mut i = 0
     while i < depth:
       now node = Node(name: "", children: [node])
       now i = i + 1
     node
   ```

   1. Drop. Build `chain(1000000, "x")`, let it leave scope, print `1`.
      The program exits 0. Today it ends with SIGKILL from the stack budget
      (Research item 6.4; I expect this, and did not run it). Then build and
      drop the chain 3 times in one process. The budget must hold, which
      shows that the memory returns. The drop of one chain finishes in
      under 1 s. Without the batch free (Implementation note 4.5), the
      free-list walk can make it O(n^2).
   2. Copy. `b = a` on the chain, 1,000 times in a loop, in under 10 ms.
      Then `now b.name = "top"`. Print `a.name` (still empty) and
      `a == b` (`false`).
   3. Equality. `chain(1000000, "x") == chain(1000000, "x")` prints
      `true`. A chain with leaf `"y"` prints `false`. `a == a` prints
      `true`. All under the default `--stack`.
   4. A 1,000,000-deep `Map<str, Dir>` chain: drop and `==`, as items 1
      and 3.
   5. A wide tree: one root with 1,000,000 leaf children. Drop and `==`
      stay within the budget. This checks the work-stack bound.
   6. Tasks. Build and drop 1,000 small trees across 8 tasks. The budget
      holds, and the result is the same as a single task.
   7. Shared substructure. `mut x = JsonNull()`, then 50 times
      `now x = JsonItems(values: [x, x])`. `x == x` prints `true` in under
      10 ms. A second value built the same way with a `JsonBool` leaf
      compares `false`. Without the pair set, each takes 2^50 steps.
   8. A channel. Send `chain(1000000, "x")` into a `Channel<Node>`, then
      drop the channel without a receive. The program exits 0. This covers
      `channel_drop` (Implementation note 4.6).
   9. Map writes. In a `Map<str, Node>`, set key `"a"` to a
      1,000,000-deep chain, then set `"a"` again to a leaf. Then set `"b"`
      to a deep chain and remove it, and let the removed value leave
      scope. The program exits 0. This covers `lsc_map_set` and
      `lsc_map_remove`.
   10. Hand-written `equals`. A struct whose `equals` ignores one field
       compares `true` with `==` when only that field differs.

4. The JSON-tree example, tests/programs/json-tree.lsc. It turns an
   `lsc/json` tape into a `Json` tree with an explicit stack, then counts
   the nodes. The tape API is `lib/json/doc.lsc`; the exact child-walk
   calls are for the implementer to fill in.

   ```lsc
   // expect: 6
   fn count(root: Json) -> int:
     mut total = 0
     mut pending: List<Json> = [root]
     while pending.length() > 0:
       value = pending.pop() ?: return total
       now total = total + 1
       if value:
         | is JsonItems:
           for item in value.values:
             now pending.push(item)
         | is JsonFields:
           for key in value.values:
             item = value.values.get(key) ?: JsonNull()
             now pending.push(item)
         | else: now total = total
     total

   fn main[log]():
     mut f = Map<str, Json>()
     now f["a"] = JsonNumber(value: 1.0)
     now f["b"] = JsonItems(values: [JsonBool(value: true), JsonNull()])
     root = JsonItems(values: [JsonFields(values: f)])
     print(count(root))
   ```

   The count is 6: the outer list, the object, `1.0`, the inner list,
   `true` and `null`. I did not compile this sketch. The statement form of
   the `| else:` arm and the list literal of mixed members may need small
   changes.

## Open questions, with tentative choices

1. Should a nullable or union self-reference work without a list?
   `next: Node | null` and `left: Expr` are common in linked lists and
   syntax trees, and the self-hosted compiler will want them.
   1. Tentative: no, not in M26. The layout is inline, and a fix needs a
      new indirection, such as a builtin `Box<T>` (a one-element COW
      buffer). Until then, write `List<Node>` with at most one element.
      `Box<T>` is a candidate for the next milestone.
2. Should M26 add structural `==` for structs, unions, lists and maps?
   1. Tentative: yes. Without it, no test can check a tree's contents, and
      tests are the main use. The alternative is to defer equality and test
      with hand-written walks.
3. Can a recursive type be a map key?
   1. Tentative: not by derivation. A hand-written `hash` and `equals`
      make it a key. Their user code recurses once per level, and
      `--stack` bounds it. M26 does not make user code iterative.
4. Does map equality count insertion order?
   1. Tentative: no. Equal keys with equal values are equal maps. The cost
      is one hash lookup per key. The alternative, a pairwise walk in
      order, is cheaper but calls two maps different when only their build
      order differs.
5. How does `==` handle shared buffers?
   1. Tentative: a set of compared buffer pairs, used only when a buffer
      has `refs > 1` (Semantics item 3.7). It is correct with floats, and
      it bounds `==` by the number of distinct pairs.
   2. The alternative, a skip when both sides are one buffer, is wrong with
      `NaN` and does not fix the 2^50 case.
6. How does a drop callback reach the pending list?
   1. Tentative: an explicit `pending` argument on every drop callback. The
      list lives in the frame of the `lsc.release` call, so it is safe when
      a callback parks.
   2. The alternative is a worker-local list. I found no worker-local
      storage in src/runtime.ll, and a callback that parks would leave a
      shared list in use.
7. Should `lsc/json` switch from its tape to `Json`?
   1. Tentative: no, not in M26. The tape is compact, and A1 reads it by
      index. A `Doc.tree()` that returns `Json` can come later.
8. Should the 512 nesting limit in `lsc/json` stay?
   1. Tentative: yes. It limits the parser's stack and a hostile input's
      cost, independent of M26.
9. Does `==` call a hand-written `equals`?
   1. Tentative: yes, and it treats the type as a leaf. Map keys already
      use the method, so `==` and map lookup agree.
   2. The alternative, always structural, makes `a == b` differ from map
      lookup for types such as `ForeignId`
      (tests/programs/m22-key-custom.lsc).

## Out of scope

1. Recursion through `| null`, a union, a tuple or a struct field alone
   (Open question 1).
2. Recursion through `Seq`, `Iterator`, closures, `Task` or `Service`.
   Their drop paths call `lsc.release` with a new list, so each level adds
   native frames (Implementation note 4.2.5). A `Channel` forwards
   `pending`, so a deep value in a channel ring drops iteratively.
3. A cycle collector. A handle field can close a cycle, and the cycle leaks
   (Research item 10.2). This is true today and M26 does not change it.
   `List` and `Map` edits cannot form a cycle (Research item 10.3).
4. Printing of structs, lists and maps.
5. Derived `Key` or `Order` for a recursive type.
6. Iterative user recursion. A recursive user function uses one frame per
   level, bounded by `--stack`.
7. A deep copy. A write copies one level only, as today.
8. Changing `lsc/json` or `apps/replay`.

## Implementation record

1. Settled facts (the review of this doc asked for them).
   1. The drain loop lives in `lsc.release` itself, in src/runtime.ll. So
      a module from `runtime::emit()` without the arena dispatcher still
      drops iteratively. Only `lsc.free_batch` dispatches by arena: the
      dispatcher in src/runtime.rs splits the freed list with
      `lsc_stack_contains`, and hands each half to `lsc.heap_free_batch` or
      `lsc_stack_free_list`.
   2. The freed list is sorted and freed every 4,096 buffers, and once more
      when the pending list is empty. A 1,000,000-deep drop so never holds
      more than 4,096 freed buffers off the free list.
   3. `lsc_lock` never parks a task. In the retired src/runtime.ll
      (lines 36-49) it was a pure spin, an `xchg` loop with a relaxed load.
      Since the lock wait was added (runtime/heap.lsc, `lockWait`), a waiter
      that finds it held on Linux or arm64 macOS spins and then naps the
      thread, unless LSC_LOCK_SPIN=pure. The allocator's own lock
      (`lsc.allocator_acquire`) spins and naps the same way. Neither parks a
      task, so no drop callback runs while a task that holds the allocator
      lock is parked.
   4. The IO drops allocate nothing. `io_handle_drop` closes the descriptor
      on the system worker (`io_close_locked`: `close`, `kevent` or
      `epoll_ctl`, and request completion) and releases one path buffer.
      `io_process_drop` releases its three streams and its child with
      `lsc.release_into`. Neither calls `lsc.alloc`.
   5. The `==` pair set keys by `(a_buffer, b_buffer, length)`.
   6. A cycle through a handle (`Channel`, `Task`, `Service`) still leaks,
      as Research item 10.2 says.
2. Departures from this doc.
   1. The per-type helper is `lsc.into.T`, not `lsc.drop.into.T`.
   2. `lsc_stack_release` and `lsc.heap_release` no longer exist as release
      functions. `lsc.release` does the subtract and the drain for both
      arenas; the arena test moved into the batch free (item 1.1).
   3. The merge sort (`lsc.sort_blocks`) is bottom-up: bin i holds a
      sorted run of 2^i blocks. It uses 16 bins, which keeps the frame small
      on a task segment; a batch of 4,096 blocks reaches bin 12, and the
      last bin absorbs any longer list. It allocates nothing. The stack
      arena reuses it through `lsc_stack_free_list`.
   4. Service, string and process drops call `lsc.release_into` with the
      pending list, rather than ignoring it. `io_handle_drop` ignores it,
      because it releases only a `str` buffer.
   5. The `==` walk pushes a cursor frame for every `List` and `Map`, not
      only for those on a cycle. The result is the same, and the code does
      not need a cycle analysis.
   6. The `==` work record is a stack `alloca` of six words. Its frame
      stack and pair table are arena buffers, freed by `lsc_eq_finish`.
   7. The `==` runtime (`lsc_eq_push`, `lsc_eq_top`, `lsc_eq_pop`,
      `lsc_eq_finish`, and the map walk helpers) lives in
      src/runtime-maps.c, which every module links (since the runtime port,
      `runtime/maps.lsc`).
   8. The right operand of a structural `==` may be any type that fits the
      left one (a member of a union, for example). It is converted to the
      left type first.
   9. A tuple pair that the old rule accepted (a tuple with a `null` part)
      keeps the old path.
   10. The implemented chain in `tests/m26.rs` declares its counter with
       `let`; the historical sketch in Tests item 3 still uses `mut i = 0`.
       `mut` is for a value changed in place, such as a struct or a List,
       and an `int` is not one (as the compiler's message says). The `addChild` sketch in
       Semantics item 1.4 takes `mut node` and returns `Node`.
   11. The refused-program row for `==` uses a `Channel<int>` field, not a
       closure field: LightScript has no source syntax for a closure type.
   12. tests/programs/json-tree.lsc builds the `Json` tree directly, as the
       sketch in Tests item 4 does. The golden runner compiles one file with
       no package, so it cannot import `lsc/json`.
   13. The 1,000,000-deep `Map<str, Dir>` runtime test builds with
       `--memory 2_gib`. One map level holds three buffers (the map record,
       8 entries and 8 index slots), about 600 bytes, so two live chains
       need about 1.2 GB.
   14. The drop test runs 8 rounds, not 3. Eight chains of about 80 MB
       exceed 512 MB, so the test proves that the memory returns.
   15. A tuple with a `List` or `Map` part now compares, because its parts
       compare. tests/m20_types.rs listed `([1], 2) == ([1], 2)` as a
       refusal; it is now an accepted program, and the refusal test
       uses a tuple with a `Channel` part.
3. Timing (tests/m26.rs on the Mac mini, release build, run time only,
   Sep 28 2026).

   | Test | Time |
   | --- | --- |
   | build and drop one 1,000,000-deep `Node` chain | 0.13-0.15 s |
   | build and drop 8 such chains in one process | 0.47 s |
   | 1,000 copies of a 1,000,000-deep chain, a write, `==` | 0.14-0.17 s |
   | build 4 chains, 4 deep `==` | 0.31-0.33 s |
   | 1,000,000 leaves in one list: build 3, 2 `==` | 0.21-0.25 s |
   | 1,000,000-deep `Map<str, Dir>`: build 3, 2 `==` | 0.72 s |
   | 50 doubled levels of shared `Json`, 3 `==` | 0.07-0.10 s |
   | 1,000 trees of depth 200, 8 tasks / 1 task | 0.35 s / 0.12 s |

   The 8-task run is slower than the serial one. I did not profile it. The
   allocator lock is one spin lock for all workers, which is a candidate
   cause.
4. Language gaps found while writing the tests.
   1. A generic struct literal infers its parameter from a refined literal.
      `Tree(value: 1, kids: [Tree(value: 2, kids: [])])` fails with
      ``cannot prove that the value fits in `int in 1..1`: it is in 2..2``.
      No syntax gives the type arguments (`Tree<int>(...)` parses as a
      comparison). The test uses a helper function with a declared return
      type.
   2. A `[]` inside a nested generic literal cannot infer its element type.
      The test binds it to an annotated local first.
   3. A call with named arguments parses as a struct literal, so a helper
      function is called with positional arguments only.
   4. No source syntax names a closure type, so a struct cannot declare a
      closure field (item 2.11).
