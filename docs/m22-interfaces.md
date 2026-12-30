# M22: interfaces

The design is the team-tentative version of the generics and interfaces
design. Its questions are not yet answered; the team was asked to build on tentative decisions ("nothing is a one-way
door", Sep 28 2026), so a later answer may change the surface.

## Scope

1. `interface Name:` declarations with fields and methods; `struct X impl
   A, B:` with the fields restated; conformance checked at the struct.
2. Bounds: `fn f<T: Animal>(x: T)` (nominal) and `fn f<T fits Animal>(x: T)`
   (structural), checked at each call; generic bodies checked once against
   the interface.
3. `x is Animal` and `x fits Alien`, as in the doc's example.
4. `x as Animal`: an interface value with dynamic dispatch, allowed only
   when the type implements or fits the interface and the interface is
   usable as a value (no `Self` beyond `self`).
5. Capability and error coverage (the doc's rule): an implementation may
   require only capabilities that the interface method covers, and return
   only errors it lists; checked for `impl`, `fits`, `is` and `as`.
6. Built-in `Key` and `Order` with compiler-written methods and a seeded
   `Hasher`, `impl Key, Order` on structs, and `Map<K fits Key, V>` for
   struct keys.
7. Examples in "names zig" style.

## Tests

1. Every example in the doc, as programs in tests/programs and error
   fixtures in tests/errors.
2. Each rule of the Scope section has at least one error fixture.

## Implemented behavior and choices

1. Interfaces have read-only field requirements and body-free method
   signatures. Only methods in the struct declaration satisfy a requirement.
   Required field types, parameter types, mutability, and non-error return
   types match exactly, including integer ranges. Error members may narrow;
   capabilities follow the M5 coverage rule.
2. A function type parameter has one nominal (`T: Animal`) or structural
   (`T fits Animal`) interface bound. An interface's methods do not
   declare type parameters of their own; the interface may (item 11).
   Struct type parameters retain their existing syntax; bounds on them are
   outside this milestone.
   A union cannot satisfy either bound, even when every member conforms.
   Narrow it to a member or explicitly convert it to a value-safe interface.
3. `is` and `fits` report false for nonconformance. `impl`, bounds, and `as`
   report the unmet requirement. A union test checks its active tag. An
   interface value keeps its declared interface identity; `is` does not
   reveal the concrete type that was boxed. `fits` checks the declared
   interface's contract. `as` accepts a union only if every member fits.
   That explicit conversion handles error members too: `fetch() as Named`
   converts a `Dog | Oops` result to a plain `Named` value when both fit.
   The result no longer carries an error tag. To propagate an error, use `!`
   before the conversion. Inside a generic body, `is` and `fits` use each
   concrete substituted type. For example, `T: Named` with `T = Dog` can
   satisfy `x is Animal`; operations still require the declared bound.
4. `as` binds like a postfix operation: `(dog as Animal).describe()`.
   Interface values own copied data and a vtable. Copies may share immutable
   storage; a `mut self` call copies the payload before mutation. Field reads
   cannot mutate the payload. Conversion between compatible interface values
   uses an adapter. Generic bound calls still use monomorphization.
5. `Self` outside the receiver makes an interface usable only as a bound.
   This includes return types and nested types, and also forbids storing
   such an interface in a container.
6. `Key` and `Order` are builtin interfaces. Strings, bytes, booleans, and
   all integer types implement both. `Ordering` is `int in -1..1`: negative
   means less, zero means equal, and positive means greater. Strings and
   bytes compare lexicographically by byte; false sorts before true.
   `Key`, `Order`, `Hasher`, and `Ordering` are reserved builtin type names.
   User type declarations and type parameters cannot redefine them.
7. `impl Key` derives `hash` and `equals` when neither method is present.
   `impl Order` derives `compare` when it is absent. Otherwise the struct
   must supply the full contract. Derived methods visit fields in declaration
   order; each field must fit the corresponding interface. Struct padding
   does not contribute to hashes or equality.
   Union fields cannot derive `Key` or `Order`: per-member conformance
   does not define equality or comparison between different union tags.
   Tuples (tentative) derive both, with no declaration:
   1. A tuple has `Order` when every part has `Order`, and is a `Key` when
      every part is a `Key`.
   2. `compare` is lexicographic: the parts are compared left to right,
      each by its own `compare`, and the first non-zero result decides.
      `("a", 9).compare(("b", 0))` is `-1`.
   3. `hash` adds each part left to right. `equals` is true when every part
      is equal by its own `equals`.
   4. The parts follow the struct field rules. A float part gives `Order`
      but not `Key`. A union, list, map or other non-conforming part gives
      neither. A nested tuple part, or a struct part with a derived or
      hand-written implementation, conforms by its own rule.
   5. A conforming tuple satisfies both `T: Order` and `T fits Order`, and
      the same for `Key`, as `int` does. It can be a `Map` key, a `sortedBy`
      key, a `Hasher.add` argument, or a part or field of another key.
   6. A part that does not conform reports
      `` a tuple fits `Order` only when every part does; part 2: ... ``,
      with parts counted from 1.
8. Maps accept structural `Key` implementations and tuple keys whose parts
   fit `Key` (item 7), retain insertion order,
   and keep their existing copy-on-write behavior. Custom implementations
   must give equal keys the same hash input. The runtime creates each
   `Hasher` with a process seed. Native targets use SipHash-1-3, as Rust's
   std `HashMap` does, and node SipHash-2-4; no program can read a hash
   value, so targets need not agree (`Hasher` has only `add`, and maps
   iterate in insertion order). On flooding margin (the choice of SipHash-1-3 for every
   program's maps is left to a decision with a
   security review), on the hosted targets (Linux
   x86_64 and arm64, macOS arm64): the 128-bit key is secret and drawn per
   process from the system's generator; no API returns a hash (a `Hasher`
   has only `add` and cannot escape), so there is no digest to read. Two
   attacks are apart. Online collision search: flooding needs only keys
   that share a bucket, and a probe takes the hash's low bits and walks
   the occupied slots after them, so an attacker who sends keys and times
   the probes can find such keys without learning the key, paying in
   queries and measurements. What it needs is the timing channel and the
   queries, not any weakness of SipHash, so it is the same at 1-3 as at
   2-4, and the same on main; a defence against it belongs to the table,
   not the round count. Cryptanalysis: recovering the key, or predicting
   collisions offline, from chosen inputs; it needs a weakness in the
   keyed function, and fewer rounds narrow the margin against it. No
   published attack does this to SipHash-1-3, which Rust's std ships with
   a secret per-process key for this purpose; that is the trade this
   change makes. On bare metal (none-arm64) the seed comes from xorshift32 of
   the heap's layout (runtime/freestanding.lsc), so the key is not secret
   and its maps have no flooding defence at either round count. Each
   primitive add
   includes its length so adjacent field boundaries remain distinct.
   A `Hasher` can only be passed as a `mut` parameter; it cannot escape
   through a return, field, local copy, or closure.
   Map keys and `Hasher.add` arguments cannot be unions.
9. `list.sortedBy(x => x.key)` (`sortBy` until the release after
   2026-11) returns a sorted copy. It requires an `Order`
   key, evaluates the projection once per element, and uses a stable
   O(n log n) merge sort. Projections cannot wait.
   A projection cannot return a union key, even when every member fits `Order`.
10. `pub interface`, imported bounds, imported implementations, and interface
    values work across modules and dependencies. `lsc fmt --write`
    formats each file on its own and takes no `--dep`. `lsc fix` renames interface requirements
    together with their implementations and calls in single-module programs.
11. An interface takes type parameters as a struct does (F4a):
    `interface Store<T>:` with `fn get(self) -> T` and
    `fn put(self, x: T) -> Store<T>`. It is written with all its
    arguments, `Store<int>`; a bare `Store` is an error that names them.
    The arguments are exact, ranges included: a `Store<int in 0..5>` is
    not a `Store<int>`, either way, since a method both takes and gives
    them. A struct implements it with its own parameters, `struct Cell<T>
    impl Store<T>:`, and implements one interface once: `impl Store<int>,
    Store<str>` is an error that names both. An `error interface`
    takes none. A struct parameter that reaches a generic interface's
    arguments through a field is invariant, as one that reaches a
    channel's is, and a downcast's marker names that argument with its
    ranges: a `Wrap<int in 0..5>` with `sink: Sink<T>` is no
    `Wrap<int>` to `s is Wrap<int>` (item 12).
12. In a generic body, `x as Box<T>`, whose target holds the body's type
    parameters, narrows an interface value (F4b);
    `is` with a parameter keeps its meaning, and its refusals: it
    compares markers, so a range a call gives the parameter that the
    marker leaves out is not told apart, as before. The interface must be
    one the struct conforms to with its parameters open. At run time each
    instance compares the held value's marker with its own target's.
    The marker names each type argument the struct holds exactly with
    its ranges, and the others without: an
    argument is held exactly where its parameter reaches a channel, a
    closure, a GPU buffer or a generic interface instance through the
    struct's fields, as `fits` reads it, so a `Pipe<int in 0..5>` with
    `ch: Channel<T>` is `Pipe[int@0:5;]` and no `Pipe<int>` to a test
    or an `as` (`false` or `null`), and a `Box<int in 0..200>` with
    `value: T` is still `Box[int]`, a `Box<int>`. The parts of a
    channel, closure, GPU buffer or generic interface written as a type
    argument are exact too: `Box<Channel<int in 0..5>>` is no
    `Box<Channel<int>>`. So a test or `as` that names a range the
    marker leaves out, as `Box<int in 0..5>`, is a compile error at the
    `as`, naming the instance, while `s is Pipe<int in 0..5>` is true
    for a `Pipe<int in 0..5>`. An `as`, but not `is`, may still accept
    a target whose left-out range is on a parameter an exact
    nonreceiver method parameter fixes: where each capable interface
    member supplies an exact nonreceiver method parameter of its own
    interface type, and the target's same parameter writes the relevant
    constructor parameter directly as an interface argument, that
    constructor parameter is fixed exactly, ranges included. The method has no type parameters of its own. Native
    builds make one instance of a generic that makes a marker for each
    range of its arguments, as JavaScript builds do. The error names the instance
    and what gives it its arguments: a call (`a call of ui.component from
    main`), or a call that no call expression shows, which the checker
    records too: each method a `x as I` puts in a method table, a method
    call on a bounded type parameter, a `for` loop's `next`, an f-string's
    `text`, a map's or a set's `hash` and `equals`, `==`'s `equals` and a
    sort's, `min`'s or `max`'s `compare`. The map-key check follows the
    same calls, so a `float` key reached on one of them is an error at
    check, where before F4b the check passed it and the build then
    crashed (native) or refused it (node). Each code generator checks each instance it builds again, so
    a route the checker misses is an error at build time (`the build of
    Peek.area gives it those arguments, on a route the checker does not
    follow`), never a narrowing that lets a value outside its range in.
