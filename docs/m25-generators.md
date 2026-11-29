# M25: `Iterator`, `yield` and `Seq<T>`

The design is the team-tentative version of the iterators and generators
design, with milestones G1 and G2 of its build plan. Its questions are not yet answered; the team was asked to build on tentative
decisions (Sep 28 2026), so a later answer may change the surface. The
adapters, the chain ends and a bare `for` as a call argument (G3) are not
in M25.

## Scope

1. `End` is a built-in value of the built-in type `End`, distinct from
   `null`. It is a reserved name.
2. `Iterator<T>` is a built-in interface with one method,
   `fn next(mut self) -> T | End`.
   1. A struct implements it with `struct Countdown impl Iterator<int>:`
      and a `next` method, under M22's conformance rules.
   2. `T` may not itself include `End`: ```End` cannot be an item type``.
   3. `Iterator<T>` is the one built-in generic interface. User
      interfaces take type parameters too (docs/m22-interfaces.md, item
      11), and `Iterator<T>` keeps its own type and checks.
   4. `fn f<I: Iterator<int>>(it: I)` is a valid bound, monomorphized as
      in M22. `x as Iterator<T>` gives a dynamically dispatched value.
3. `for x in e:` accepts a `List`, a `Map`, a `Seq<T>`, or any type that
   implements `Iterator<T>`, calling `next()` until `End`.
   1. `for k, v in e:` works when the item type is a pair (M20).
   2. `break` and `continue` work as in list loops.
4. A generator is a function whose declared return type is `Seq<T>` and
   whose body contains `yield e`.
   1. Calling it runs nothing. Each `next()` runs the body to its next
      `yield`; the end of the body, or a bare `return`, gives `End`.
   2. `yield` outside a function returning `Seq<T>` is an error:
      ```yield` needs a function that returns `Seq<T>` ``.
   3. A `Seq<T>` function without `yield` is an error that names `yield`.
   4. `return e` with a value in a generator is an error.
   5. `yield` is valid inside `if`, `match`, `while`, `for` (over a list,
      a map, or another `Seq`), and nested blocks; a generator may call and
      read another generator.
   6. `yield` inside a closure is an error:
      ```yield` cannot appear in a closure``.
   7. Generator methods (`fn items(self) -> Seq<T>` in a struct) are
      included; `self` is copied into the frame, as any argument.
5. Lowering: the compiler writes it; LLVM's coroutine passes are not used.
   1. Each generator becomes a hidden struct holding its arguments, the
      locals live across a `yield`, and a state number, and a `next`
      function with a `switch` on the state.
   2. The frame is a plain value of known size, on the reader's stack;
      there is no heap allocation for the frame.
   3. Recursion through a generator's own frame type (a generator that
      stores a call to itself across a `yield`) is an error:
      ``a generator cannot hold itself across `yield`; its frame size would be unbounded``.
6. `!` in a generator: an error ends the sequence with that error as its
   last item, so the item type must include the error type; otherwise the
   checker gives M5's missing-error message.
7. Capabilities: a generator declares capabilities as any function does;
   the caller must hold them at the call. The `Seq` carries that
   authority, as a `Stream` handle does: `next()` does not check it again.
   So a code review reads "who receives this `Seq`" as it reads "who
   receives this capability".
8. Waits: `<=`, `.await` and `<:=` are valid in a generator body; each
   parks the task that called `next()`.
9. Read once:
   1. A `Seq<T>` value is consumed by `for`, by passing it as an argument,
      by returning it, or by assigning it to another name.
   2. A use after it is consumed is an error:
      ``this `Seq` was already read or moved here: collect it with `.collect()` to keep the items``.
   3. `s.next()` on a `now s` binding is allowed and does not consume it.
   4. `s.collect()` gives a `List<T>` and consumes `s`. It is the only
      adapter in M25, so that the error message's advice works.
   5. A `Seq<T>` cannot be stored in a list, a map, a tuple, or a struct
      field in M25: ``a `Seq` cannot be stored; pass or read it``.
10. Tasks (M18):
    1. A generator cannot take a `Task<T>` parameter, or any parameter
       whose type contains a task:
       ``a generator cannot take a task: its body may never run``.
    2. A task handle live across a `yield` is an error:
       ``a task cannot be held across `yield` ``. A task started and waited
       between two `yield`s is valid, as is an `await:` block without a
       `yield` inside it.
    3. `yield` inside an `await:` block is an error:
       ```yield` cannot appear inside `await:` ``.
11. `Seq<T>` in types: parameters, return types, `let`, and `now`. It
    implements `Iterator<T>`. Printing a `Seq` is an error.
12. `lsc fmt` formats `yield` and generator functions; the AST comparison
    of M17 holds.

## Tests

1. Programs in tests/programs print their `// expect:` lines:
   1. the doc's `lines` example; a `Countdown` struct; `for` over each
      source kind;
   2. `yield` in nested loops, branches and `match`;
   3. a generator that reads another generator;
   4. early `break`, after which nothing more of the body runs (observed
      with `print` inside the body);
   5. an error item ending a sequence;
   6. a generator that waits on a task between `yield`s;
   7. a generator that reads lines from a unix socket (the M11 socket
      fixtures show the setup);
   8. a generator method, and `as Iterator<int>`.
2. Programs in tests/errors fail with their `// error:` text, one or more
   per error in the Scope section, including the four the doc lists:
   1. `fn g(t: Task<int>) -> Seq<int>:` with `x <= t` before the first
      `yield`;
   2. the same with a `List<Task<int>>` parameter;
   3. a handle started before a `yield` and waited after it;
   4. a second `for` over one `Seq`.
3. A benchmark in bench/efficiency: a generator over 10 million integers,
   summed by `for`, against a hand-written `while` loop. Record both times
   in the PR; the target is within 5 percent.

## Implementation notes

1. Liveness across `yield` decides which locals become frame fields;
   locals that no `yield` separates stay in registers.
2. The frame is sized at compile time. A `Seq` passed as an argument
   passes the frame by value (or by pointer to the caller's copy, where the
   read-once rule makes that safe).
3. Keep the PR under 100 changed files.

## Implemented behavior and choices

1. `End` is a reserved value and type, with no payload. It differs from
   `null`; `is`, `==`, `!=`, and pipe-case sentinel tests distinguish them.
   `Seq` and `Iterator` reserve their type names. Their item declarations
   preserve ranges and reject `End`, including through generic substitution.
2. `Iterator<T>` has the M22 nominal and structural conformance rules.
   Its non-error result members and receiver signature must match; an
   implementation may omit declared error members. Interface conversions
   support concrete structs, sequences, compatible interfaces, and unions
   whose members conform. Other interfaces remain nongeneric.
3. Erased `Iterator<T>` values follow the same read-once and storage rules
   as `Seq<T>`. Erasure therefore cannot bypass sequence ownership.
   Concrete structs that implement `Iterator<T>` remain ordinary copyable
   values. A loop owns its iterator snapshot and advances it to `End`.
4. Manual advancement uses the existing mutable-binding syntax:
   `mut s = numbers()`, then `now s.next()`.
   `next` borrows the binding; `collect`, assignment, ordinary argument
   transfer, and return move it. A `mut` argument transfers ownership too.
   Type and sentinel tests borrow named values. An unused sequence is
   permitted and releases its captured values without running its body.
5. Move checks conservatively join branch alternatives and loop paths.
   Generic bodies receive an additional ownership check for each concrete
   sequence-bearing specialization. Generic identity helpers therefore
   work, while generic copies and storage escapes fail.
6. The M25 storage restriction also covers closure captures/results,
   `Task` and `Channel` elements, and sequence-valued iterator items.
   These forms could outlive the stack frame that owns the sequence.
   Passing a sequence into a task is supported; the ordinary lexical task
   join keeps its caller's storage alive. `task generator()` is rejected
   because its result would be `Task<Seq<T>>`; call the lazy constructor
   directly instead.
7. Generator arguments, including `self`, become owned snapshots in the
   frame. Sequence arguments move instead of copy. So a generator cannot
   take any parameter `mut`, `self` included: its writes
   would never reach the caller, and both compilers refuse it. It takes
   the value without `mut` and binds `mut x_copy = x` to change its own
   copy, which `lsc fix` writes.
   Runtime capability restrictions are retained independently of the
   caller's temporary restriction nodes. The constructor checks authority
   and captures arguments; it executes no body statement and does not wait.
8. The compiler emits a concrete frame, a constructor, a `next` function,
   and a drop function. A `switch` dispatches the saved state. Liveness over
   explicit suspension edges selects local slots and SSA values for the
   frame. Pointer provenance follows reaching stores, so a consumed nested
   frame does not survive merely because a slot once pointed to it.
   Ownership slots needed for destruction remain live. Other temporaries
   remain local to `next`, where LLVM can promote them to registers.
9. Each constructor receives storage on its caller's stack. A sequence
   handle contains next/drop function pointers and a pointer to that
   storage. Moves and arguments transfer that handle. Ordinary helpers
   that return erased iterators or generic sequence values receive caller
   storage for any nested frames, so their result survives the helper.
   Dynamic interface calls reserve a statically sized aggregate covering
   their possible concrete result frames. No generator frame uses the heap,
   a separate task, LLVM coroutine intrinsics, or a separate stack.
10. Recursive generators may completely drain a child before their own
    next `yield`. A nested frame that survives a suspension creates a
    frame dependency; direct and mutual dependency cycles fail.
    Ordinary helpers with sequence-bearing results use a conservative
    dependency check: recursive result-frame cycles fail, including
    generic specializations, without a tail-call exception.
11. Each suspended state records its live owners for destruction. Early
    `break`, an unused sequence, or scope exit releases those owners and
    runs no further body statement. Completion and a bare `return` produce
    `End` on every subsequent call. An error propagated by `!` produces
    that error once, then `End`; a final expression is not an implicit yield.
12. Waits execute in the task that calls `next`. Each invocation owns and
    joins its task scope. A task started and discharged between yields is
    valid; a pending task, including aliases and task lists, cannot cross
    a yield. A task parameter and a yield inside `await:` are rejected.
13. List and map loops retain their existing snapshot and pair semantics.
    Generator loops use the same `break` and `continue` rules. The current
    language's pipe-case `if` is its pattern-match form; this milestone
    supports yield there and does not restore the previously removed
    `match` keyword. The socket fixture supplies a line reader using
    `Stream.read`, since the stream API of M25 had no built-in `readLine`;
    `s.reader()` gives one now (S1-16, docs/reference.md, "Streams").
14. `collect()` is eager, preserves order, includes a final error item,
    and uses the existing list limit and allocation behavior. It is
    defined on `Seq`, and is the only adapter added in M25.
15. Leaf generator constructors and resumes can inline into their reader.
    Their static storage bounds, including their drop adapters, are charged
    conservatively to each caller. Resumes that call user or runtime
    functions retain the existing checked stack entry. The scalar benchmark
    therefore avoids an indirect call and stack check per integer.
16. The benchmark is `lsc run bench/efficiency/m25-run -- 21`, from the
    repository root, after `cargo build --release`. Until Oct 8 2026 it was
    `node bench/efficiency/m25-run.mjs 21`, which measured the numbers
    below in nanoseconds, one run per sample. The LightScript port does
    the same with `clock.monoNs()`. Each program sums
    10 million integers to `49999995000000`. A runtime argument count sets
    the limit; saturating addition keeps the loop observable. The runner
    checks output, performs three warmups, alternates 21 paired trials, and
    reports median wall time including process startup. It retains original
    and optimized IR for inspection. On Apple M5 Pro with 18 CPUs, macOS
    arm64, final-code medians were 0.017043 seconds for the generator and
    0.016679 seconds for `while`: 2.18 percent overhead. An earlier run
    measured 0.015523 seconds and 0.014859 seconds, respectively: 4.47
    percent overhead. Both runs met the five-percent target. Reported
    one-minute system load was 13.79 for the final run and 8.32 for the
    earlier run. Both final optimized programs retained their
    runtime-controlled loops and saturating adds; neither replaced the work
    with a constant sum.
