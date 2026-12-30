# M4: strings, lists, proven indexing, and the memory budget

Issue and pull request numbers here (#N) are from the project's earlier tracker, which is not public; they are not this repository's issues.

The plan is the LightScript v2 stage 1 plan, milestone M4. The memory
model is LightScript v2's memory model;
M4 builds on its Option 3 (mutable value semantics), which was approved on Sep 27 2026.

Types below use today's spellings: `List<T>` (angle brackets since M3c)
and `T | null` where M4 first had `Option[T]`.

## Open choices, built on the marked default

1. A method that changes its receiver is called with `now`:
   `now orders.push(order)`. `now` already marks every write,
   and the method declares `mut self`, so the mutation is marked at both
   ends. The alternative is `push(mut orders, order)`.
2. Native heaps grow on demand by default through stable OS mappings.
   `lsc build --memory 64_mib` opts into one fixed arena and a 64 MiB cap.
   A size takes the source's units: `64_mib` is 64 x 2^20 bytes, and
   `64_mb` is 64,000,000.
   The stack budget is separate. See [growable heaps](growable-native-heap.md).

## Strings

1. `str` is an immutable sequence of UTF-8 bytes. Literals: `"text"`,
   with `\n`, `\t`, `\r`, `\"`, `\\` and `\u{...}` escapes (M23, "String operations" item 11).
2. `s.length()` is the byte count, `int in 0..2147483647`.
3. `a + b` concatenates two strings and allocates from the budget. If
   the budget runs out, the process stops with `SIGKILL` (the answer on memory). `a.tryConcat(b)` returns `str | null`.
4. `print(s)` prints a string. From M5 it needed `log` in the function's
   capability list; since `print` became a dev-build call it needs none, and prod code writes
   with `log(s)` ([M5](m5-capabilities.md)).
5. `n.text()` converts an integer to a `str`.
6. `a == b` compares bytes.

## Lists

1. `List<T>` is a value with a copy-on-write buffer. `[1, 2, 3]` is a
   literal; `xs: List<int> = []` is empty.
2. `xs.length()`: `int in 0..2147483647`.
3. `xs[i]` compiles only if the compiler proves `0 <= i` and
   `i < xs.length()`:
   1. `0 <= i` comes from the range analysis of M2;
   2. `i < xs.length()` comes from a branch or loop condition on the same
      unchanged list, for example `while i < xs.length():` or
      `if i < xs.length():`, or `xs.length() > 0` for index 0. A call that
      can shorten the list (`now xs.pop()`, `now xs.remove(i)`, a `mut`
      argument) or a `now` on `i` ends the fact. `now xs[j] = v`,
      `now xs.push(x)` and `now xs.insert(j, x)` keep it: they never
      shorten the list (the maintainers, Oct 14 2026).
      A constant `n = xs.length()` stands for `xs.length()` in a condition
      and in `n - k`, until `xs` changes; a `let` binding does not. A copy, `mut out = xs` or `now out = xs`, keeps
      each fact on `xs` for `out`, until `out` or the index changes: the
      copy has the same length when it is made (item 8).
   3. Otherwise: ``cannot prove that `xs[i]` is in bounds``.
   4. Facts are conservative: `xs.length() > 0` proves `xs[0]`, but
      does not prove `xs[k]` even after `let k = 0`. A named index needs
      its own comparison, such as `k < xs.length()`. This rule is unchanged,
      but for a binding whose declared range ends at or below the fact's
      constant: `n: int in 0..3` is proven under `xs.length() > 3`, or
      after `xs = [1, 2, 3, 4]`. An immutable `k = 0` is
      proven by its value; `let k = 0` declares all of `int`.
4. `xs.get(i)` returns `T | null` for any `int`.
5. `for x in xs:` visits each element; no index, so no proof needed.
6. `now xs.push(x)` appends; `now xs.tryPush(x)` returns `unit | null`
   instead of ending in `SIGKILL`. `now xs.pop()` returns `T | null`.
7. `now xs[i] = v` needs the same proof as a read, and `mut xs`.
8. Assignment copies in O(1): the buffer is shared, and the first write
   through either name copies it.
9. Changing methods require a `mut` binding, or a field of one. Since
   Nov 4 2026 (friction log, Compiler 8) a list inside a struct changes in
   place: `now self.items.pop()` (also `push` and `tryPush`) in a `mut
   self` method, under `now p.f = v`'s rule (reference, "Values", item 8).
   `insert` and `remove`, whose index needs a proof about a binding, still
   take one. Copy the field to a mutable local, change it, then replace
   the whole field:

   ```lsc
   mut items = self.items
   now items.insert(0, 1)
   now self.items = items
   ```

10. Since Dec 18 2026, direct field indexing, `b.items[i]` and
    `now b.items[i] = v`, works when `0 <= i < b.items.length()` is proven
    (and for indexed lists `grid[r][c]`). For any other expression (such as
    `itemsOf(b)[i]`), first copy to a local with `items = itemsOf(b)`, then
    prove `i < items.length()` (and `0 <= i`) before using `items[i]`. The
    copy shares the buffer until a write requires a separate buffer.
11. `xs.contains(x)` returns `bool`: `x == e` for some element `e`, with
    M26 structural `==`. A float `NaN` never matches. If the element type
    does not support `==`, the error is `` `contains` needs elements that
    support `==` ``.
12. `now xs.remove(i)` removes the element at `i`, shifts the later
    elements down, and returns the element as `T`.
    1. It needs the same proof as `xs[i]` (item 3), and a `mut` binding
       (item 9).
    2. It ends the list's facts, as `pop` does.
13. `now xs.insert(i, x)` inserts `x` before index `i` and returns unit.
    `i == xs.length()` appends.
    1. It needs a proof of `0 <= i` and `i <= xs.length()`. The proof comes
       from `i` being `0` or `xs.length()` itself, from a fact that proves
       `xs[i]`, or from a condition `i <= xs.length()` or
       `i == xs.length()` on the same unchanged list.
    2. Otherwise: ``cannot prove that `xs.insert(i, ...)` is in bounds: it
       needs `0 <= i` and `i <= xs.length()` ``.
    3. The index is read before `x` runs. If `x` changes the index binding,
       the error is ``the arguments of `xs.insert` change the index `i` ``;
       if `x` changes `xs`, it is ``the arguments of `xs.insert` change
       `xs` ``. `now xs[i] = v` rejects the same programs.
    4. It needs a `mut` binding, and keeps the list's facts (item 3.2). Above
       2,147,483,647 elements the process stops with `SIGKILL`, as `push`
       does.
14. `xs.slice(from, to)` returns a new `List<T> | null` with the elements
    from `from` up to, not including, `to`, as `str.slice` does.
    Negative, reversed, or out-of-bounds offsets return `null`; equal valid
    offsets return `[]`. `xs.slice(from)` runs to the end, as
    `xs.slice(from, xs.length())` does and as a `str`'s and Bytes'
    `slice(from)` do. It needs no proof, because the compiler cannot
    yet prove a relation between two indexes.
15. `xs.concat(ys)` returns a new list with the elements of `xs`, then of
    `ys`. Both lists keep their values. Above 2,147,483,647 elements the
    process stops with `SIGKILL`, as `push` does. Today's self-hosted
    compiler does not append `now xs = xs.concat(ys)` in place (the old
    Rust `lsc` did, and that optimization was not ported when
    `compiler/lsc` replaced it): every `concat` copies both inputs into a
    new list, so repeated appends take quadratic time. To build a list in a
    loop in amortized linear time, use an unshared `mut xs` with
    `now xs.push(x)`.
16. `xs.sorted()` returns a new list with the elements of `xs` in
    ascending order. `xs` keeps its value.
    1. The order is the element type's `Order.compare` (M22 item 6): every
       integer type, `str` and `Bytes` (byte order; for `str` that
       is code-point order, so U+FFFF sorts before U+10000), `bool`
       (`false` first), floats (`-0.0` before `0.0`, NaNs equal and last,
       M24, on every target), tuples, and structs that
       `impl Order`.
    2. Another element type is rejected: `` `sorted` needs elements that
       fit `Order`: ...; use `sortedWith` with a comparator ``.
    3. The sort is a stable merge sort: elements that compare equal keep
       their order. It takes O(n log n) comparisons and allocates the
       result and one scratch buffer.
17. `xs.sortedWith((a, b) => ...)` (`sortWith` until the release after
    2026-11) returns a new list sorted by a
    comparator: a closure of two elements that returns a signed integer,
    negative if `a` sorts first, zero if they tie, positive if `b` sorts
    first. `(a, b) => a.age.compare(b.age)` and `(a, b) => b.name.compare(a.name)`
    are comparators.
    1. It works for any element type, structs included. It is stable, as
       `sorted` is.
    2. A comparator that returns another type is rejected:
       `` `sortedWith` needs a comparator that returns a signed integer ``.
       A comparator cannot wait, as a `sortedBy` projection cannot.
    3. `xs.sortedBy(x => key)` (M22 item 9) sorts by a projected
       `Order` key, and runs the projection once per element.
    4. The node target runs the same merge sort step for step
       (`$sortWith`), so both targets give the same order. It never uses
       JS's default sort, which orders strings by UTF-16 code unit.
18. `xs.isEmpty()`, `xs.first()`, `xs.last()`, `xs.indexOf(x)` and
    `xs.join(sep)` (stdlib S1-06) read a list and leave it unchanged.
    1. `first` and `last` return `T | null`, as `get` does: `null` for an
       empty list. The result keeps the element's range, so
       `(digits.first() ?: 0) + 1` needs no mode on a
       `List<int in 0..9>`. Like `get`, they cannot tell an empty list
       from a stored `null` in a `List<T | null>`.
    2. `indexOf(x)` returns the first index whose element `==` `x`, or
       `null`. It needs elements that support `==`, as `contains` does;
       otherwise the error names `findIndex` with a closure.
    3. `join(sep)` takes a `List<str>` and returns one `str`: the
       elements in order, with `sep` between each pair, so `[]` gives `""`
       and `["", "a"]` gives `",a"` for `","`. Native sums the lengths,
       then allocates the result once; above 2,147,483,647 bytes the
       process stops with `SIGKILL`, as a `+` does. Another element type
       is rejected, and the help names `xs.map(x => x.text()).join(sep)`.
       The node target builds it with `+`, never `Array.prototype.join`.
    4. `isEmpty()` is `xs.length() == 0`. It is not a proof fact: write
       `if xs.length() > 0:` before `xs[0]`, or use `xs.first()`.
19. `xs.filter(f)`, `xs.find(f)`, `xs.findIndex(f)`, `xs.any(f)`,
    `xs.all(f)` and `xs.count(f)` (stdlib S1-06) take a closure of one
    element that returns `bool`, checked and specialized as `map`'s is.
    1. They return `List<T>` (the accepted elements, in order),
       `T | null`, `int | null`, `bool`, `bool` and `int` (in
       `0..2147483647`). An empty list gives `[]`, `null`, `null`,
       `false`, `true` and 0.
    2. The closure runs on the elements in order, in the calling task.
       `find`, `findIndex` and `any` stop at the first element it
       accepts, and `all` at the first it rejects; `filter` and `count`
       run it on every element. Like `map`'s, the closure may wait; the
       node target then takes the generator forms (`$listFilterWaiting`
       and the rest), so the order of the waits matches native.
    3. `filter` grows its result as `push` does, so the result holds room
       for the elements it keeps, not for the whole input.
    4. A closure that returns another type is rejected with
       `` `filter` needs a closure that returns `bool` ``; an argument that
       is not a closure, with `` `find` takes a closure that tests one
       element ``, and a help line names `contains` or `indexOf` for one
       value. A list of tasks is rejected, as for `sortedWith`.
20. As for `contains` and the other list methods, a function with one of
    these names, in any module, cannot also be called with method syntax
    on a List: `` `count` is both a method of `List<int>` and a function
    in scope; rename the function ``. A function of another module
    is refused too, and lsc-89a37e35's `lsc migrate` (`lsc fix`
    from RC3 to 2026-11-05) rewrote each such call in code written
    before the method to a plain call of the function,
    `count(xs, 1)`.
21. `xs.unique()` (stdlib S1-07) returns a new list of each element once,
    at its first position, so `[3, 1, 3]` gives `[3, 1]`. The elements
    must fit `Key`, as a set's do (docs/m15-maps.md, "Sets"); a float list
    is refused with `` `unique` needs elements that fit `Key` ``, and the
    help names a loop with `contains`. It builds a set of the elements
    and lists it, so it takes linear time, and `xs` is unchanged.
22. `xs.fold(start, f)` (stdlib S2-08) calls `f(total, x)` on each
    element in order, starting from `start`, and returns the last total
    (`start` for `[]`).
    1. The total's type is the one `start` gives a binding with no
       annotation, or the one the call's context names, so
       `ys: List<int> = xs.fold([], ...)` folds into a `List<int>`. The
       closure's value must fit it: `fold(null, ...)` is refused with
       `` expected `null`, found `int` ``, and the help names a
       `start: int | null = null` binding. The closure is checked and
       specialized as `map`'s is, takes two parameters, may wait, and runs
       in the calling task; the node target then takes
       `$listFoldWaiting`.
    2. A total cannot hold a task, and a list of tasks is refused, as for
       the predicates.
23. `xs.sum()` and `xs.sum(mode)` add a list of numbers; `0` for `[]`.
    1. For integers, the result has the element type. With no mode the
       checker must prove that every total fits: the element range times
       `0..2147483647`, the most elements a List holds. A
       `List<int in 0..9>` passes, and its sum keeps that range, so
       `xs.sum() + 1` needs no mode. Otherwise the error is
       `` cannot prove that `sum` does not overflow `int` ``, and the help
       names `sum(wrap)`, `sum(saturate)` and `sum(checked)` and, for
       `int32` and narrower, `xs.map(x => int(x)).sum()`, which no
       list can overflow.
    2. A mode applies to the exact total, as `a.add(b, mode)` applies to
       the exact sum, so the result does not depend on the order:
       `[max, 1, -5].sum(saturate)` is `max - 4`, where saturating each
       step would give `max - 5`. `checked` yields `T | null`. Native
       keeps the wrapped total in the element type and, for `saturate`
       and `checked`, a signed count of its wraps, which together are the
       exact total; node adds `number`s exactly up to 2^52, then a
       `bigint`, and rounds the exact total once (`$listSumInt`).
    3. A float sum takes no mode. It adds in order from the first element,
       each step rounded to the element type (float32 too, with
       `Math.fround` on node), so `[-0.0].sum()` is `-0.0`, and
       `[]` gives `0.0`.
    4. Any other element type is refused with
       `` `sum` needs a list of numbers ``; the help names `join("")` for
       Strings, `count(x => x)` for bools, and `map(...).sum()` otherwise.
24. `xs.min()` and `xs.max()` return `T | null`, `null` for `[]`, by the
    element type's `Order.compare`, as `sorted()` orders: `min` is the
    first least element and `max` the last greatest, so they are
    `sorted().first()` and `sorted().last()`, in linear time. Floats take
    `compare`'s total order: `-0.0` before `0.0`, NaN after everything.
    Elements that do not fit `Order` are refused, and the help names
    `minBy(x => ...)` (item 28). `a.min(b)` on two numbers is unchanged.
25. Copies (stdlib S2-08): each returns a new list and leaves `xs` as it
    is. `reversed` and `sortedBy` follow C2's rule, a past participle for
    a method that returns a changed copy; `take`, `drop`, `enumerate` and
    `zip` keep the names other languages give them.
    1. `xs.reversed()`: the elements, last first.
    2. `xs.take(n)` and `xs.drop(n)`: the first `n` elements, and the
       ones after them. `n` is an `int`, clamped to `0..xs.length()`, so
       a negative `n` takes none and drops none, and neither ever fails.
       Each result holds room only for what it keeps.
    3. `xs.enumerate()`: `List<(int, T)>`, each element with its index
       from 0, for `for i, x in xs.enumerate():`. The index is in
       `0..2147483646`; it proves no list index, `xs[i]` on the receiver
       included.
    4. `xs.zip(ys)`: `List<(T, U)>`, as long as the shorter list. Its
       argument must be a List: `` `zip` takes another List ``.
    5. `xs.sortedBy(x => key)` is `sortBy`, under C2's name for a copy.
       Since the release after 2026-11, `sortBy` is an error that `lsc
       fix` rewrites, and `sortWith` became `sortedWith` the same way
       (docs/m21-lsc-fix-and-naming.md).
26. A built-in method wins over a program's own function of its name
    (a design decision). Beside a function named `fold`, `sum`, `min`, `max`,
    `enumerate`, `zip`, `reversed`, `take`, `drop`, `sortedBy` or
    `sortedWith` that takes the List, or `getOr` that takes the Map, the
    method call is an error that names both, and lsc-89a37e35's
    `lsc migrate` wrote the plain call, which calls the function as the
    2026-11 release did; one that does not take the receiver leaves the
    built-in method, with no error (docs/reference.md, "Methods and your
    own functions"; docs/upgrading/2026-11.md, N4; tests/own_methods.rs).
    A plain call is unchanged.
27. The tests of items 22 to 26 and Maps' `getOr` (docs/m15-maps.md):
    1. tests/programs/list-fold-sum.lsc, list-fold-waiting.lsc,
       list-reshape.lsc and map-get-or.lsc, on both targets (golden.rs,
       golden_node.rs).
    2. tests/errors/list-sum-*.lsc, list-min-*.lsc, list-fold-*.lsc,
       list-zip-not-list.lsc, list-take-not-int.lsc,
       list-enumerate-index-bounds.lsc and map-get-or-*.lsc: each
       refusal. tests/own_methods.rs: item 26's own functions, which
       take the receiver or leave the method. tests/help/list-sum-*.lsc,
       list-fold-*.lsc, list-min-*.lsc, list-zip-not-list.lsc,
       list-reverse.lsc, list-reduce.lsc, list-skip.lsc,
       map-get-or-default.lsc and foreign-sum.lsc: each help line, and a
       fix that runs.
    3. tests/list_methods_more.rs, on both targets: a million elements
       through each method in linear time, `take` and `drop` results that
       hold room only for what they keep, and 20,000 rounds of every
       method under a 64 KiB heap, which a leak would exhaust.
    4. lsc checks each method as the Rust lsc does (tests/compiler_lsc_compare.rs)
       and its node target wrote the Rust lsc's module while compiler_lsc_n13.rs compared them (that test is gone). Its
       native target lowers `sortedBy` and `sortedWith` with `sorted`'s
       merge sort (compiler/lsc/lower_order.lsc, `lowerSort`), and the
       others as src/codegen/list_methods.rs and maps.rs do
       (compiler/lsc/lower_list_reshape.lsc, and `mapGetOr` in
       lower_maps.lsc), so the four programs build the same with lsc
       (tests/compiler_lsc_compare.rs).
28. Flattening and the extremes by key (stage 1):
    each returns a new value and leaves `xs` as it is.
    1. `xs.flatMap(x => ys)`: `List<U>`, the lists the closure gives,
       joined in order. The closure returns a `List<U>`; any other type is
       refused with `` `flatMap` needs a closure that returns a List ``,
       and the help names `map`. It calls the closure once for each
       element, in order, and checks the running length after each call,
       so past 2147483647 elements it stops right after the call that
       takes it past, as a `concat` loop does.
    2. `xs.flatten()`: `List<T>` for a `List<List<T>>`, one level deep;
       `` `flatten` needs a list of lists `` otherwise. Its result is
       sized once, and a result past 2147483647 elements stops the program
       as `concat` does.
    3. `xs.minBy(x => key)` and `xs.maxBy(x => key)`: `T | null`, `null`
       for `[]`. The key fits `Order`, compared as `sortedBy` compares it.
       On a tie each keeps the first element: `minBy` the first with the
       least key, `maxBy` the first with the greatest, as Kotlin, Ruby
       and Python choose and as a loop that tests `key > best` does, so
       such a loop can be written as `maxBy` with the same result. The
       closure runs once for each element. A list of tasks is refused, as
       for `any`.
    4. Each closure runs on the elements in order, in the calling task,
       and may wait, as `map`'s may. A program's own function of one of
       these names that takes the List is item 26's error, and
       lsc-89a37e35's `lsc migrate` wrote the plain call
       (docs/upgrading/next/).
    5. `lsc fix --fluent` (stage 1b) rewrites the loops these replace,
       and `lsc fix --fluent --check` notes each loop with its rewrite or
       the condition it fails, exiting 3 only when it would rewrite one
       (docs/reference.md, Commands, item 9.14). A loop whose one
       statement is `now out = out.concat(e)`, or an inner
       `for y in e: now out.push(y)`, becomes `out = xs.flatMap(x => e)`,
       or `out = xs.map(x => v)` where `e` is a list of one value, `[v]`.
       A best-so-far loop becomes `best = xs.maxBy(x => key)`, or
       `minBy`, only where the first element always replaces, the test
       is strict, the key is an integer or a `str` that ends and does
       nothing else, and no key binding of the loop is read after it, so
       the rewrite keeps the first element on a tie as item 28.3 says.
       The rules are rows of one table (`flRules` in
       compiler/lsc/fix_fluent_rules.lsc), and each rewrite is checked
       again before it is written. Tests:
       tests/compiler_lsc_fix_fluent.rs.
    6. Tests: tests/programs/list-flat-min-by.lsc and
       list-flat-min-by-waiting.lsc on both targets and both compilers;
       tests/errors/list-flat-map-not-list.lsc, list-flatten-not-lists.lsc,
       list-min-by-*.lsc and list-max-by-*.lsc; tests/help/list-min-struct,
       list-flat-map-foreign and list-max-by-foreign, each with a fix that
       runs.

## The memory budget

1. The build command rejects budgets above the build machine's physical
   memory. At startup, the executable checks its host's physical memory
   and `RLIMIT_AS` soft limit before it reserves or touches any arena page.
   A budget above either limit produces a message on standard error and
   status 1, without entering user code. A failed limit query also refuses
   startup. Physical memory comes from `hw.memsize` on macOS and
   `sysconf(_SC_PHYS_PAGES) * sysconf(_SC_PAGESIZE)` on Linux.
2. The runtime reserves the process budget with `mmap` at start and
   touches no page of it. If reservation fails, the program does not
   start. The budget is a cap, not a commitment: the OS supplies each
   zero-filled page on its first write, so resident memory follows what
   the program uses. A `print(1)` built with `--memory 2_gib` peaks at about
   2.4 MB resident on an arm64 Mac (it was about 2.2 GB when every page
   was written before `main`; issue #353, item 4). The `--stack`
   reservation works the same way. A program can therefore start on a
   machine with too little free memory for its whole budget and meet
   memory pressure later, at a first touch; the runtime does not pin
   pages, before or after this change.
3. Allocation uses a bump pointer and an address-ordered tree of free blocks
   inside the budget; no call to `malloc`. Allocation splits larger free blocks,
   and release merges adjacent free blocks. List capacity grows to
   `max(needed, 2 * capacity)`. Fresh string concatenation requests exactly
   the result length, with the allocator's eight-byte alignment and free-block
   remainder rules. A consumed, uniquely owned left buffer reuses capacity;
   growth requests `max(needed, 2 * capacity)` and copies the prefix once.
   `now s = s + t` transfers the replaced reference after both operands finish
   evaluation. Repeated unaliased appends take amortized linear time. An alias
   forces an exact-size copy, preserving every other value's bytes.
4. A buffer carries a count of the values that share it; the count is
   not visible to programs. The last release frees the buffer. The
   reference-count increment remains an unchecked 64-bit add: overflowing
   it would require more simultaneous references than a practical process
   budget can hold. It has no overflow trap.
5. Before an infallible allocation failure sends `SIGKILL`, the runtime
   flushes the standard output and standard error buffers. This preserves
   pending output when a pipe receives it.
6. The stop names its cause (Oct 10 2026; before, it wrote
   nothing). When the heap allocator refused a request, the runtime writes
   one line to standard error after the flush and the terminal restore,
   then sends `SIGKILL`:

   ```
   lsc: out of memory: the heap budget (64 MiB) ran out in fill (grow.lsc:8); build with a larger --memory
   ```

   Without `--memory`, an allocation refused by the OS reports
   `lsc: out of memory: the operating system refused a heap allocation in fill (grow.lsc:8)`.

   1. The budget is the build's explicit `--memory`, in binary units. A budget that
      no unit divides shows in bytes. `lsc run --memory <size> <source>`
      sets it too ([script mode](script-mode.md), "Arguments", item 6).
   2. The line is a constant in the executable, with the place copied into
      a buffer on the stop's stack, written with one `write(2)`; it
      allocates nothing. If two threads stop for this cause at once, one
      writes the line and the other waits for its `SIGKILL`.
   3. The exit is still `SIGKILL`, the abort of
      the crashes design: the parent sees a death by signal 9.
      1. A shell shows status 137 (128 + 9).
      2. `lsc run` exits 1, as for any death by a signal
         ([script mode](script-mode.md), item 8.1).
      3. A deadlock and the stack budget also end in `SIGKILL`. The line on
         standard error, not the status, tells the causes apart.
   4. The stack budget's stop writes its own line in the same place (L3.4,
      Nov 5 2026; before, it wrote nothing), when a task's stack cannot
      grow or a new task finds no room for its first segment:

      ```
      lsc: out of memory: the stack budget (16 MiB) ran out; build with a larger --stack
      ```

      Without `--stack`, each segment is the operating system's mapping,
      and a refused one reports
      `lsc: out of memory: the operating system refused a stack segment`.
      The stack's line wins over a refused heap request, which may be an
      old one that the program handled. The function and line of the stop
      come later, from the location table of error traces (L3.3).
   5. The heap's line names the place, ` in <function> (<file>:<line>)`,
      where the budget ran out (L3.4, Nov 5 2026).
      It comes from the same location table as error traces, so it costs
      nothing until the stop.
      1. An allocation that the program's own code makes, such as a
         list's growth, a string, a map or a closure, names its function
         and its own line.
      2. An allocation inside the runtime, such as a `Bytes` method, names
         the program function that called it, with the line of its `fn`.
         On arm64 this works only where LLVM inlined the runtime's code
         into that function.
      3. When the runtime cannot be sure of the place, the line has no
         ` in ...`, as before. It reads only exact return addresses, never
         the stack. Only a program that holds the markers' constant in its
         own code can make it name a wrong place there (a known gap).
   6. Known gaps:
      1. A refused fallible request (`tryPush`, `tryConcat`,
         `Bytes.tryWithCapacity`, an I/O call
         that returns "out of memory budget") also marks the heap as
         refused, and only a deadlock clears the mark. A later stop for
         another cause, such as a failed unmap of a stack segment, then
         writes this line too.
      2. Arguments and environment that do not fit at start write their own
         line ([M9](m9-runtime.md)), then this one.
      3. The place is missing for a stop on an I/O thread, a runtime
         helper reached through a tail call or another helper, and a
         program built by lsc.
   7. `--target node` has no heap budget, so no such line: it has no
      `--memory` (a CLI error). Node's V8 heap has
      its own limit (`--max-old-space-size`), and lsc does not change what
      happens at it: node prints `FATAL ERROR: ... JavaScript heap out of
      memory` with a native stack trace and aborts with `SIGABRT`. A shell
      shows status 134 (node 26.4.0, macOS arm64, Oct 10 2026), and
      `lsc run --target node` exits 1. A JavaScript `RangeError`, such as a
      string over V8's length limit, takes the node runtime's abort path
      instead: `lsc: runtime error on the node target: ...`, then `SIGKILL`.
   7. `--target aarch64-none` is unchanged: the freestanding
      `lsc_sys_kill` (`runtime/freestanding.lsc`; `src/runtime-freestanding.c`
      until Oct 13 2026) prints `bare-metal: panic memory budget exhausted`
      and `bare-metal: exit 101` on the console, then powers off.
   8. Tests: tests/heap_exhaustion.rs; for the stack's line,
      src/codegen/stack_tests.rs and tests/compiler_lsc_n9.rs
      (`lsc_scheduled_stack_stop_writes_the_rust_lsc_line`).

## Code generation

1. A `str` or a `List<T>` value is `{ ptr buffer, i64 length }`; the
   buffer holds the count, the capacity, and the bytes or elements. A
   string literal's buffer is a global with a static count, 2^62 +
   2^61, which retain and release leave alone, so evaluating a literal
   allocates nothing and tasks that share it never write it (since Nov 5
   2026; lsc builds its literals as data items too, with 2^62 references).
2. The runtime (allocation, release, copy on write) is LLVM IR that `lsc`
   emits into every module; there is no libc allocator. When M4 landed
   there was no C runtime at all. Since then, later milestones added C
   runtime files (strings, maps, I/O, tasks, Ed25519, bare metal), kept
   as checked-in LLVM. The ruling of Oct 11 2026 removes that C
   again: decided, not built yet.
3. No trap: every index is proven. Failure paths return a value, reject
   startup with status 1, or use the documented `SIGKILL`.
4. String output retries `write` after EINTR. After EAGAIN, it waits in
   `poll()` for `POLLOUT` before retrying, preserving the offset of bytes
   already written. An interrupted poll waits again. Zero progress, poll
   errors, or a closed descriptor ends the write attempt.

## Review verification, September 25, 2026

Task 1060, owner the maintainers. Measured on this arm64 Mac
(Darwin 27, Apple clang 21, optimized native code):

1. `tests/programs/many-pushes.lsc` pushes 1,000,000 integers and prints
   length `1000000` and sum `1000000`. The arena high-water mark is
   16,777,944 bytes (16 MiB plus 728 bytes), measured by reading `lsc.used`
   after `lsc.main` in a temporary instrumented module. Peak resident
   memory is 270,336,000 bytes (257.8 MiB), measured with `wait4`, including
   the pre-faulted 256 MiB reservation (before pages stopped being written ahead of `main`).
2. An empty program with the pre-faulted 256 MiB budget (before that same change)
   takes 18.6 ms median from process launch to exit across ten runs; the
   maximum is 84.2 ms (the first run). Timed with `CLOCK_MONOTONIC`
   around fork/exec and `wait4`, including teardown. These measurements
   used the former 256 MiB default; the re-review below lowers it to 64 MiB.
3. `tests/m4.rs` appends a ten-byte string 100,000 times under 64 MiB and
   verifies the final length and unchanged source string. Runtime tests
   verify split/merge reuse, page residency including a partial final
   page, and write retries. `tests/m4_limits.rs` covers the documented
   struct and index-fact restrictions and their workarounds.
4. `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`
   pass: 81 tests, zero failures. The three golden tests cover 31 programs,
   their trap scans, and 72 expected compiler errors. Existing golden
   fixtures and `tests/golden.rs` are unchanged.

## Re-review fixes, September 26, 2026

Task 1060 remains owned by the maintainers. The re-review
identified unsafe startup budgets, excess default residency, lost buffered
output, immediate EAGAIN retries, and excess string capacity.

The implementation now checks host limits before reservation, defaults to
64 MiB, flushes before `SIGKILL`, waits for writable output, and allocates
string results by length. Regression tests cover each finding, including
safe rejection before `mmap`, buffered stdout and stderr, poll interruption
and errors, and unchanged geometric list growth. The `RLIMIT_AS` test uses
a real reduced child limit on Linux and an injected query result on macOS,
where the OS rejected the small limit during this run.

Validation on macOS: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
and `cargo test` passed. All 89 tests passed: 58 library, 2 CLI unit,
3 CLI integration, 3 golden, 11 M4, and 12 M4 limits tests. No tests failed
or were ignored. The golden tests still cover 31 programs and 72 expected
compiler errors; their fixtures and `tests/golden.rs` are unchanged.
The Linux runtime path was not executed on this host.
