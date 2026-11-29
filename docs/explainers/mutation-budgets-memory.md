# Three LightScript decisions, with full context

This page explains one decision and two tentative team defaults.
Each section gives the problem, examples, and the tradeoffs. Only a quoted
or cited answer records the decision; the other defaults remain overridable.

1. A `mut` field can change through a binding without `mut` (decided).
2. How does a program stay inside its memory and stack budget?
3. The memory model: how does a program own and share memory?

The decisions live in two docs:
"LightScript v2: the state, the plan, and the stage 1 choices"
(the `mut`-field and memory-budget questions) and
"LightScript v2: the memory model".
The `mut`-field question is decided. Work continues on the tentative defaults for the memory budget and the
memory model; they can be overruled. Historical alternatives are labelled
as pseudocode, not examples of the current compiler.

## Background: what is already decided

1. `a = 1` is a constant. `let count = 1` can be reassigned. `now` marks
   every write: `now count = 2`, `now order.status = 1`.
2. `mut foo = {...}` makes the direct fields of `foo` writable; the
   binding itself cannot be reassigned. `mut` is shallow: a nested
   struct's fields need their own `mut`.
3. A field can be marked `mut` in the struct declaration.
4. A function that changes its caller's value takes a `mut` parameter,
   and the call says so: `ship(mut order)`.
5. Structs are values: `backup = order` copies.
6. The design principle: a discouraged thing takes more typing,
   never less.

# 1. Can a `mut` field change through a binding without `mut`?

## The problem

A field can be marked `mut` in its struct, and a binding can be marked
`mut` where it is declared. When a field is `mut` but the binding is a
plain constant, the language must decide whether `now binding.field = x`
compiles.

## The program

An order moves from "new" to "paid". `status` is the only field that
ever changes, so the struct marks it `mut`.

```lsc
struct Order:
  id: int
  total_cents: int in 0..100000000
  mut status: int in 0..2         // 0 new, 1 paid, 2 shipped

fn pay(mut order: Order):
  now order.status = 1

fn main[log]():
  order = Order(id: 7, total_cents: 4999, status: 0)
  now order.status = 1            // (A) plain binding, `mut` field

  mut draft = Order(id: 8, total_cents: 100, status: 0)
  now draft.status = 1            // (B) `mut` binding, `mut` field
  pay(mut draft)                  // (C) `mut` argument

  backup = order
  now backup.status = 2           // (D) changes the copy only
  print(order.status)             // prints 1
```

## ✅ Option 1 (decided): yes, the field's `mut` is enough

1. (A) compiles. The struct already says that `status` changes over an
   order's life, so each binding does not need to say it again.
2. (B), (C) and (D) compile.
3. `now order.total_cents = 0` is rejected: "cannot mutate
   `order.total_cents`: the field is not `mut` and `order` is not a
   `mut` binding".
4. Why it is safe: assignment copies. (D) changes `backup`, and `order`
   still prints 1. No other name can observe the write.
5. This option matches the `now` example: `foo = {mut a: 1}`,
   then `now foo.a = 2`.
6. The M3a compiler implements this option today (lightscript/lsc#5).

## Option 2: no, the binding must be `mut` too

1. (A) is rejected: "cannot mutate `order.status`: `order` is not a
   `mut` binding". The programmer writes `mut order = Order(...)`.
2. (B), (C) and (D) compile, if `backup` is also declared `mut`.
3. So a write needs two marks: `mut` on the field, and `mut` on every
   binding that writes it.

## Tradeoffs

1. Option 1 needs less typing for a field that is meant to change, such
   as a status. Option 2 needs one more `mut` per binding.
2. The design principle (a discouraged thing takes more typing) points
   toward Option 2 for mutation in general. Option 1 still keeps two
   marks on every write: `mut` in the struct, and `now` at the write.
3. Under Option 2, a field-level `mut` means "writable through a `mut`
   binding only", which is close to what a `mut` binding already allows
   for every direct field. The two marks would overlap.

Agreed on Sep 25 2026. The
stage-one plan
records the approval of Option 1.

# 2. How does a program stay inside its memory and stack budget?

## The problem

With no traps and no panics, the only ways left for a program to die are
running out of memory and running out of stack. The design asks for memory and stack to be "a solid first class citizen": the program knows its budget,
and the compiler and runtime make sure it is never exceeded.

One part is already answered: when an allocation of unproven size runs
out of budget, the default is `SIGKILL`, and `try` forms such as
`now list.tryPush(x)` return a failure value instead (from the state-and-plan doc).
M3c represents this as `unit | null`: `null` on allocation failure.
Fallible budget growth was also asked for; the exact budget API remains
tentative (plan, "Changes of Sep 26 2026"). The read half is built: a
function that holds the `mem` capability reads its budgets with
`mem.budget()`, `mem.stackBudget()` and `mem.taken()` (docs/reference.md,
"Memory budgets"). Growth (`budget.request(64 mb)`) and
smaller budgets (`mem.split(size)`) remain tentative.

M4 implements lists and a process memory budget. M7 implements segmented
stacks in the first task release. Capacity types and split or growable
heap-budget capabilities remain proposals; the current examples do not use them.

## The program

A log reader collects error lines whose count nobody knows in advance.
The current example takes already classified lines. The earlier static
proposal also bounded the retained lines and a nested config tree's depth.

## Option 1: everything static

Every list and string type states its maximum size. The compiler proves
that the whole program fits the budget.

Historical pseudocode for an unimplemented alternative: capacity types,
`File.lines`, `drop_first`, and `Node` below are not current APIs.

```text
struct Line:
  text: String<max: 1000>

fn errors(file: File) -> List<Line, max: 10000>:
  let mut out: List<Line, max: 10000> = []
  for line in file.lines(max_length: 1000):
    if line.starts_with("ERROR"):
      if out.length() == 10000:
        now out = out.drop_first(1)
      now out.push(Line(text: line))   // proposed proof: at most 10000
  out

fn depth(node: Node, left: int in 0..64) -> int:
  if left == 0:
    return 0
  node.children.map(child => depth(child, left - 1)).max() + 1
```

1. Under this alternative, the compiler would accept `now out.push(...)`:
   the capacity type would prove room.
2. It would reject `List<Line>` with no `max`: "a list needs a maximum size".
3. The shrinking `left` parameter would bound recursion to 65 frames.
4. Cost: every collection in business code carries a maximum, even
   where none is natural.

## ☑️ Option 2 (tentative default): static where provable; explicit or last-resort elsewhere

```lsc
struct Line:
  text: str
  is_error: bool

error struct BudgetExceeded {}

fn errors(lines: List<Line>) -> List<Line>:
  mut out: List<Line> = []
  for line in lines:
    if line.is_error:
      now out.push(line)              // SIGKILL if the budget runs out
  out

fn errorsSafely(lines: List<Line>) -> List<Line> | BudgetExceeded:
  mut out: List<Line> = []
  for line in lines:
    if line.is_error:
      result = now out.tryPush(line)
      if result:
        | is null: return BudgetExceeded()
        | else: pass
  out

fn main[log]() -> null | BudgetExceeded:
  lines = [Line(text: "ERROR disk full", is_error: true)]
  print(errors(lines).length())
  saved = errorsSafely(lines)!
  print(saved.length())
  null
```

1. By default the heap grows on demand, with no cap.
   `lsc build --memory 64_mib` instead reserves a process heap budget before
   the program starts. A program reads it through the `mem` capability:
   `mem.budget()` (0 with no cap), `mem.taken()` and `mem.stackBudget()`. The
   tentative design would also pass smaller budgets as capabilities
   (`mem.split(size)`); that part is not implemented.
2. The tentative design would omit checks for proven-size allocations.
   The current allocator checks available space within the process budget.
3. `push` of unproven size compiles; if the budget runs out, the process
   stops with `SIGKILL` (the decided answer).
4. `now out.tryPush(line)` returns `unit | null`. The example converts
   failure to `BudgetExceeded`, handles the union with pipe-case `if`, and
   propagates the error with `!`. A package lint remains tentative.
5. M7 ships growable, segmented stacks for unproven depth. They grow
   within a separate stack budget; exhaustion ends in `SIGKILL`.
   `lsc build --stack 16_mib` sets that budget.
6. Earlier drafts proposed `Result`/`match` and deferred growable stacks
   to stage 2. M3c replaced that syntax; M7 removed that deferral, per the plan's no-deferred-quality answer.

## Option 3: no budgets

Historical pseudocode for the alternative without budgets; it is not the
current runtime or file API.

```text
fn errors(file: File) -> List<Line>:
  mut out: List<Line> = []
  for line in file.lines():
    if line.starts_with("ERROR"):
      now out.push(Line(text: line))
  out
```

1. No budget argument anywhere. Any allocation can end in `SIGKILL`.
2. The stack is a large reserved region; deep recursion also ends in the
   operating system's kill.
3. This does not meet the design's "you know your memory budget".

## Tradeoffs

1. Option 1 proves everything, at the cost of a maximum on every
   collection.
2. Option 2 proves what it can, makes the rest explicit (`try` methods) or a
   known last resort (`SIGKILL`), and costs a budget argument where code
   allocates. The budget works like the I/O capabilities that the memo
   already asks for, and it is what a bare-metal target needs: no global
   allocator.
3. Option 3 is the simplest to write and does not meet the ask.

Reply: "budget option 1", "budget option 2", or "budget option 3".

# 3. The memory model: how does a program own and share memory?

## The problem

Strings, lists and maps live on the heap. The language must decide who
frees them and when, and what happens when two names reach one value. No
option may allow a use after free, a double free, or a data race, because
each is a crash.

## The program

A shop keeps a list of orders, finds the cheapest one, and marks one as
paid.

## Option 1: ownership and borrowing, as in Rust

Historical pseudocode for the borrowing alternative; LightScript does not
implement references or lifetime parameters.

```text
fn cheapest<'a>(orders: &'a List<Order>) -> &'a Order:
  let mut best = &orders[0]
  for order in orders:
    if order.total_cents < best.total_cents:
      now best = order
  best

fn main():
  let mut orders = load_orders()
  let pick = cheapest(&orders)
  orders.push(new_order())      // rejected: `orders` is borrowed by `pick`
  print(pick.id)
```

1. This alternative would track each owner and each reference's lifetime (`'a`).
2. It would reject the `push`, because `pick` still points into `orders`.
3. Fast, with no hidden costs. But lifetimes and borrow errors reach
   ordinary business code.

## ☑️ Option 3 (tentative default): mutable value semantics, with an explicit `Shared`

The current example uses `Order` from section 1 above. `Shared` remains a
tentative extension, outside this example.

```lsc
fn cheapest(orders: List<Order>) -> Order | null:
  let best = orders.get(0) ?: return null
  for order in orders:
    if order.total_cents < best.total_cents:
      now best = order
  best                          // a value, not a reference

fn main[log]():
  mut orders = [Order(id: 7, total_cents: 4999, status: 0)]
  pick = cheapest(orders)       // passes the list in O(1); no copy of the items
  now orders.push(Order(id: 8, total_cents: 100, status: 0))
  print(pick?.id ?: 0)          // prints 7: `pick` is its own value
```

1. Every name holds its own value. Passing a list shares its buffer
   behind the scenes, and the first write copies it.
2. The `push` compiles: `pick` is a separate value, so nothing dangles.
3. The tentative `Shared`/`Mutex` extension would make sharing and
   reference counts explicit. These types are not implemented.
4. M3a implements value structs; M4 extends value semantics to strings
   and lists.

## Option 4: a tracing garbage collector, as in Go

Historical pseudocode for the garbage-collector alternative; this aliasing
behavior is not LightScript's implemented value semantics.

```text
fn cheapest(orders: List<Order>) -> Order:
  let best = orders[0]
  for order in orders:
    if order.total_cents < best.total_cents:
      now best = order
  best                          // a reference into the same list

fn main():
  orders = load_orders()
  pick = cheapest(orders)
  alias = orders
  alias.push(new_order())       // also changes `orders`: both names reach one list
  print(pick.id)
```

1. The simplest to write: every name is a reference, and a collector
   frees what nobody reaches.
2. Two names reach one list, so a change through one shows through the
   other. Across threads, that sharing is a data race unless the code
   locks.
3. Collector pauses and memory overhead work against "as fast as Rust"
   and predictable latency.

## Tradeoffs

1. Option 1 is the fastest and the strictest, and the hardest to read
   for somewhat technical readers.
2. Option 3 reads like Option 4 for ordinary code, frees memory at known
   points like Option 1, and makes sharing explicit, as the memo asks.
   Its cost is a hidden copy when code writes to a list that another name
   still holds.
3. Option 4 is easy to write, but aliasing and pauses conflict with the
   memo's reliability and speed goals.
4. Options 2 (reference counting everywhere) and 5 (regions) are in the
   longer design write-up; neither is recommended.

Reply: "memory ok" for Option 3, or "memory option N".
