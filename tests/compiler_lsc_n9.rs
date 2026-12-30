//! Stage 2's whole language (N9): lsc's typed path, which
//! lowers what N7's checker types (`compiler/lsc/instances.lsc`,
//! `lower_typed.lsc`, `lower_strings.lsc`, `lower_lists.lsc`,
//! `lower_list_methods.lsc`, `lower_list_reshape.lsc`,
//! `lower_maps.lsc`, `lower_equality.lsc`, `lower_floats.lsc`,
//! `lower_closures.lsc`, `lower_order.lsc`, `lower_generators.lsc`,
//! `lower_interfaces.lsc`, `lower_families.lsc`, `lower_bytes.lsc`,
//! `lower_show.lsc`, `lower_gpu.lsc`, `lower_int128.lsc`,
//! `lower_services.lsc`, `lower_tasks.lsc`, `lower_ed25519.lsc`,
//! `lower_crypto.lsc`, and
//! runtime/'s units through `lower_runtime.lsc`, `lower_io.lsc` and
//! `units.lsc`), on the programs of tests/programs that it compiles so
//! far, and on its own.
//! `PROGRAMS` grows towards all of them.
//!
//! 1. Everywhere: lsc compiles each program of `PROGRAMS` and `OWN` to an
//!    executable file.
//! 2. On x86_64 Linux: lsc's programs print their expected lines, and a
//!    program whose heap runs out stops, with a line on stderr, while one
//!    whose places release what they hold runs in a small heap. The tasks
//!    unit's scheduler runs every Linux program's `main` as its first task
//!    on growable stack segments, so a recursion runs under
//!    `ulimit -s 1024`, and one past `--stack` stops with the stack
//!    budget's line; so does the jsonpath package's jq recursion. Built
//!    with `--scheduled`, recursion grows beyond the former 64 MiB default
//!    stack budget. A program writes each line in one write, for x86_64
//!    and, where its code runs, arm64 Linux, and names the OS's error of a
//!    connection.
//! 3. Everywhere: what the typed path cannot lower right, it refuses, for
//!    now, each as an error at the literal's place: a closure that
//!    captures through the closure around it. N5's path refuses a method
//!    that N7's checker resolved to anything but the free function of its
//!    name.
//! 4. Everywhere: with `--target arm64-macos`, lsc compiles each program
//!    of `PROGRAMS` and `OWN` to an arm64 Mach-O whose system calls are
//!    Darwin's, the heap's and runtime/darwin.lsc's included,
//!    those that start tasks among them, whose thread-locals
//!    are at TPIDRRO_EL0. On arm64 macOS, a program of the
//!    base64 builtins runs and prints its expected lines.
//! 5. lsc builds a directory, and a file that imports, as a program of
//!    modules, as `lsc build` does. Everywhere, an error in a
//!    module is at that module's line, and a program of modules that the
//!    typed path cannot lower is refused, with no file written. On x86_64
//!    Linux, `--dep name=dir` adds a dependency as lsc's does.
//! 6. Every function whose address runtime/ or lsc takes is listed with
//!    where it runs, and every drop callback, with the other units'
//!    functions that run in place on a task's segment, gets a checked entry
//!    (the stack-bounds-through-addresses design).
//!    In a program's code as a build encodes it, for each target, each
//!    such function whose address it takes starts with its entry's stack
//!    check. Where lsc builds programs this machine runs, callbacks near a
//!    segment's end run.
//!
//! Its comparisons of each program's run with the Rust `lsc`'s build, for
//! x86_64 and arm64 Linux, with `--scheduled` and on arm64 macOS, and of
//! the programs off `PROGRAMS`' list, went with the Rust lsc's sources.
//! So did its other checks whose only expectation was
//! the Rust lsc's build: a folder's deps.lsc, tasks that carry narrowed
//! capabilities, `proc.start`'s options, the `math` functions' bits and a
//! Writer in a program that starts a task.

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc.rs"]
mod shared_lsc;

// lsc.rs loads its own copy through lsc_build.rs; each copy is its own
// module, so clippy's `duplicate_mod` is allowed here.
#[path = "support/scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
mod scratch_dirs;

// A closed TCP port that no other test process takes, for
// `lsc_connections_name_the_os_error`.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod port_lock;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

// `checked_output`: a child killed by a fault signal fails the test with
// a line our CI reads, whatever its rerun says.
use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

/// The programs in tests/programs that lsc's typed path compiles.
const PROGRAMS: &[&str] = &[
    "and-or-right-operand-bubbles",
    "args-executable",
    "arithmetic",
    "bindings",
    "bits",
    "bits-narrow-widths",
    "bounded-field-increment",
    "bytes-equality",
    "capabilities",
    "channel-send-result",
    "channels",
    "char-literals",
    "checked-arith",
    "clock-mono",
    "closure-absent-mem",
    "closures",
    "comments",
    "conditionals",
    "crypto-engines",
    "crypto-hash",
    "crypto-hmac-hkdf",
    "crypto-uuid",
    "deep-recursion",
    "ed25519",
    "enums",
    "eq-deep-recursion",
    "eq-fast-edges",
    "error-families",
    "error-families-join",
    "error-families-main",
    "error-families-optional",
    "error-families-tuples",
    "errors-bubble",
    "file-lock",
    "files",
    "framing-u64",
    "fs-exists",
    "functions",
    "g1-cpu-flush",
    "g1-cpu-kernel",
    "g1-race-forms",
    "g1-service-kernel",
    "generic-literal-widening",
    "generic-narrowing",
    "generic-not-null",
    "generic-recursion-finite",
    "generic-structs",
    "hello",
    "int-abs-modes",
    "int-conversions",
    "int-explicit-overflow",
    "int-parse",
    "int-types",
    "interface-downcast",
    "interface-downcast-builtin",
    "interface-downcast-generic",
    "interface-downcast-generic-forms",
    "interface-downcast-kept",
    "interface-downcast-text-type",
    "interface-downcast-union",
    "interface-downcast-unranged",
    "interface-test-inside-read",
    "interface-test-outside",
    "interface-test-read-after",
    "interface-test-read-dead",
    "interface-test-read-returned",
    "is-narrower-type-arguments",
    "is-union-target",
    "json-tree",
    "keyword-member-names",
    "le-statement-comparison",
    "list-escape-copies",
    "list-fold-sum",
    "list-fold-waiting",
    "list-join-telemetry",
    "list-methods",
    "list-methods-waiting",
    "list-reserve",
    "list-reshape",
    "list-rest-pattern",
    "list-sorted",
    "list-sorted-floats",
    "list-spread",
    "list-truncate",
    "list-unique",
    "list-unique-optional",
    "lists",
    "listen-zero-port",
    "literal-prefix-names",
    "loop-locals",
    "m17-await-bubble",
    "m17-await-bubbled-task",
    "m17-await-returned-task",
    "m17-await-task-expressions",
    "m17-closures",
    "m17-then-bang-infallible",
    "m17-then-does-not-wait",
    "m17-then-map",
    "m17-then-map-chain",
    "m17-then-methods",
    "m17-then-named-map",
    "m17-then-owned-errors",
    "m17-then-task-scope",
    "m17-then-unit",
    "m17-then-widened-callback",
    "m17-wait-bind-bubble",
    "m17-wait-bind-heads",
    "m17-wait-bind-patterns",
    "m18-await-scopes",
    "m18-task-lists",
    "m18-task-uses",
    "m19-collection-tasks",
    "m19-collections",
    "m19-leading-dot",
    "m19-newlines",
    "m19-null-skipping",
    "m19-old-formatter-parentheses",
    "m20-map-pairs",
    "m20-pair-loops",
    "m20-tuple-copies",
    "m20-tuple-return",
    "m20-tuple-types",
    "m20-tuples",
    "m22-as-error-value",
    "m22-capabilities",
    "m22-generic-type-tests",
    "m22-interfaces",
    "m22-key-custom",
    "m22-key-order",
    "m22-key-storage",
    "m22-self-bound",
    "m22-union-key-tests",
    "m22-union-method-casts",
    "m22-unions",
    "m22-value-copy",
    "m23-case-ascii",
    "m23-interpolation",
    "m23-string-methods",
    "m23-string-ranges",
    "m23-unicode",
    "m24-float-conversions",
    "m24-float-methods-math",
    "m24-float-order",
    "m24-floats",
    "m24-integers",
    "m24-math-constants",
    "m24-math-exp2",
    "m25-control-flow",
    "m25-errors-as-items",
    "m25-iterators",
    "m25-lazy-break",
    "m25-lines-and-collect",
    "m25-methods-and-moves",
    "m25-tasks-and-authority",
    "m25-unix-socket",
    "m26-dir",
    "m26-equality",
    "m26-generic",
    "m26-json",
    "m26-mutual",
    "m26-node",
    "many-pushes",
    "map-get-or",
    "map-lookup",
    "map-reserve",
    "maps",
    "mem-budget",
    "mem-request",
    "mem-request-growable",
    "mem-split",
    "mem-split-closure",
    "method-syntax",
    "multiline-signature",
    "mut-bytes-generator",
    "mut-bytes-params",
    "mut-params",
    "mut-self",
    "mut-self-argument-alias",
    "n3-codec-bounds",
    "n3-codecs",
    "n3-copy-on-write",
    "n3-edits",
    "n3-equal-secret",
    "n3-hex",
    "n3-set-bytes",
    "n3-varint",
    "narrowing-joins",
    "net-only-path",
    "node-bytes-forms",
    "node-bytes-loops",
    "node-bytes-sharing",
    "node-bytes-text",
    "node-capability-forms",
    "node-channel-edges",
    "node-closure-shadows-function",
    "node-equality-forms",
    "node-evaluation-order",
    "node-float-conversions",
    "node-float-literals",
    "node-float-methods",
    "node-float-text-ties",
    "node-for-loop-hoist",
    "node-generator-edges",
    "node-generator-forms",
    "node-generator-nested-slow",
    "node-generator-waits",
    "node-generic-forms",
    "node-hash-keys",
    "node-identifier-escaping",
    "node-iface-forms",
    "node-int-mode-edges",
    "node-int-repr-coalesce",
    "node-int-repr-conversion-call",
    "node-int-repr-if-value",
    "node-int-repr-method-length",
    "node-interface-dispatch",
    "node-interface-generator-arguments",
    "node-interpolation-call-safety",
    "node-key-forms",
    "node-large-int-precision",
    "node-lent-argument-writes",
    "node-lent-arguments",
    "node-lent-beside-mut",
    "node-list-copies-and-string-caches",
    "node-main-error",
    "node-main-status",
    "node-mut-box-order",
    "node-name-mangling",
    "node-optional-calls",
    "node-spawn-arity",
    "node-string-escapes",
    "node-string-offsets",
    "node-string-slice-sequential",
    "node-struct-field-writes",
    "node-struct-interpolation-rejected",
    "node-task-forms",
    "node-task-joins",
    "node-then-edges",
    "node-then-ids",
    "node-waiting-chain",
    "node-waiting-closures",
    "node-waiting-interface",
    "number-bases",
    "number-text",
    "option-result",
    "optional-method-calls",
    "pass",
    "pipe-case",
    "pipe-case-string-order",
    "pipe-case-structural-compare",
    "print-values",
    "process-environment",
    "process-force-kill",
    "process-large-read",
    "processes",
    "q1-borrow-escapes",
    "q1-borrow-fallbacks",
    "q1-borrow-fields",
    "q1-borrow-mut-self",
    "q1-borrow-receiver",
    "q1-borrowed-reads",
    "random-secret",
    "range-holes",
    "range-narrowing",
    "raw-names",
    "raw-strings",
    "rest-params",
    "s1-bytes-for",
    "s1-bytes-search",
    "s1-strict-text",
    "s2-base64-reference",
    "s2-bytes-build",
    "saturate-with-io",
    "sequences-edges",
    "set-keys",
    "sets",
    "span-own-struct",
    "stdlib-gaps",
    "string-literal-compare",
    "string-order-codepoint",
    "string-order-operators",
    "strings",
    "struct-alias-literal",
    "struct-if",
    "struct-nesting",
    "struct-spread",
    "struct-spread-alias",
    "struct-spread-order",
    "structs",
    "tab-before-comment",
    "task_wait_reclaims",
    "tasks-fanout",
    "tuple-key-methods",
    "tuple-order-floats",
    "tuple-order-key",
    "union-branch-ranges",
    "unions-null",
    "unix-sockets",
    "value-copy-eq",
    "wait-after-inline-branch",
    "walrus-and",
    "walrus-generics",
];

/// The programs of `PROGRAMS` that the tasks unit's scheduler runs: each
/// starts tasks, processes, sockets or file locks, or reads the stack
/// budget that only the scheduler's start reserves. lsc builds them for
/// arm64 macOS too, with raw Mach threads and its thread-locals at
/// TPIDRRO_EL0 (the macOS-without-C design).
const RUN_BY_SCHEDULER: &[&str] = &[
    "channel-send-result",
    "channels",
    "closures",
    "file-lock",
    "le-statement-comparison",
    "list-fold-waiting",
    "list-methods-waiting",
    "listen-zero-port",
    "m17-await-bubbled-task",
    "m17-await-returned-task",
    "m17-await-task-expressions",
    "m17-then-bang-infallible",
    "m17-then-does-not-wait",
    "m17-then-map",
    "m17-then-map-chain",
    "m17-then-methods",
    "m17-then-named-map",
    "m17-then-owned-errors",
    "m17-then-task-scope",
    "m17-then-unit",
    "m17-then-widened-callback",
    "m17-wait-bind-bubble",
    "m17-wait-bind-heads",
    "m18-await-scopes",
    "m18-task-lists",
    "m18-task-uses",
    "m19-collection-tasks",
    "m25-tasks-and-authority",
    "m25-unix-socket",
    // `mem.stackBudget()` reads the stack budget that the scheduler's
    // start reserves.
    "mem-budget",
    "mem-split",
    "net-only-path",
    "node-capability-forms",
    "node-channel-edges",
    "node-generator-forms",
    "node-generator-nested-slow",
    "node-generator-waits",
    "node-spawn-arity",
    "node-task-forms",
    "node-task-joins",
    "node-then-edges",
    "node-then-ids",
    "node-waiting-chain",
    "node-waiting-closures",
    "node-waiting-interface",
    "process-environment",
    "process-force-kill",
    "process-large-read",
    "processes",
    "q1-borrow-escapes",
    "q1-borrow-fallbacks",
    "rest-params",
    "saturate-with-io",
    "task_wait_reclaims",
    "tasks-fanout",
    "unix-sockets",
    "wait-after-inline-branch",
];

/// This test's own programs, in tests/compiler_lsc_n9: `appends.lsc`
/// (`now s = s + t` in place, beside the strings that share the buffer,
/// and 100,000 appends), `base64-builtins.lsc` (S2-10's base64 builtins:
/// each encoder, each decoder and each refusal), `bytes.lsc` (a
/// literal's, a String's and a list element's bytes edited apart from them,
/// a field's and a temporary's bytes read, an edit that does not fit, and
/// text that is not UTF-8), `bytes-local.lsc` (a local named `Bytes`, whose
/// `Bytes.fromHex()` and `Bytes?.fromHex()` call the program's `fromHex`,
/// not the `Bytes` constructor, beside a constructor where no local hides
/// the name), `closures.lsc` (captures of each kind of value,
/// a closure that captures a closure, aggregate arguments and results, a
/// call of a closure value, and `map`), `closures-open.lsc` (closures
/// returned, captured or called at once before their first call),
/// `collections.lsc` (list literals' `for`, `...`, `if` and `?` items, each
/// value a copy of its own), `ed25519-keys.lsc` (seeds of the wrong length,
/// `publicKey`, `sign` and `verify`, and a key copied into a struct, a list
/// and a union), `equality.lsc` (structural `==`, two maps
/// equal in different buffers among them), `frees.lsc` (places that
/// release what they hold, in loops whose leaks would pass the heap),
/// `frees-tuples.lsc` (the same for the bindings of `(a, b) = value`),
/// `frees-tuple-if.lsc` (the same when `(a, b) = ...` or `(a, b) <= ...`
/// lowers an inner block, such as `if`/`elif`/`else`, pipe-case `if`,
/// `?:` with an `if` fallback, or a call with an `if` argument),
/// `frees-heads.lsc` (the same for the bindings of a `:=` in an `if` or
/// a `while` head), `frees-temps.lsc` (the same for new values that no
/// place takes, which their readers release), `frees-service-args.lsc`
/// (the same for a service method's new arguments, with what the service
/// keeps, returns or passes on, and a task's call), `frees-services.lsc`
/// (a service instance, its runner and what its fields hold, freed once no
/// place holds its handle), `frees-stream-writes.lsc` (the same for
/// a `Stream` write's new bytes), `frees-blocks.lsc` (the
/// same for a block's value as its bindings go, and a closure's
/// arguments), `frees-results.lsc` (the same for a closure's call and
/// for the value of an `if` that gives none), `frees-bytes-sources.lsc`
/// (the same for the source that `Bytes`'s `append` and `setBytes` copy),
/// `frees-bytes-builders.lsc` (the same for S2-10's `Bytes(...)`,
/// `Bytes.fromBase64(s)`, `b.slice(from)` and `b.base64()`'s String,
/// and the list that `Bytes(xs)`
/// copies),
/// `floats.lsc` (each float
/// operation's bits at the edges: zeros, NaN, infinity, ties, subnormals
/// and each conversion's limits), `generators.lsc` (a sequence's arguments
/// copied as it is made, and each way to read it, end it or pass it on),
/// `frees-generators.lsc` (the same for a sequence's items, which `for`,
/// `next()` and `collect()` read), `frees-generator-states.lsc` (and for
/// its state and frame, read to the end, dropped half read, and left by
/// `break` and return), `frees-generator-copies.lsc` (a generator's `for`
/// whose body changes a field of its variable, left by `continue` and
/// `break`, releases that variable's copy each pass),
/// `frees-generator-bindings.lsc` (a generator's bindings, released as its
/// sequence ends or is dropped at a `yield`), `frees-optionals.lsc`
/// (the new receivers and results of `?.` calls and `?.f`, and a
/// new interface value a `?.` call is passed through a table),
/// `frees-select.lsc` (S2-18: a `select` releases its arms' operands and
/// values but for what the arm that ran keeps), `frees-semaphores.lsc`
/// (S2-18: a Semaphore and a Ticker are released as handles, and a call's
/// or a loop pass's permits go back as it ends), `frees-stopped-acquire.lsc`
/// (a task stopped while a new Semaphore's timed acquire works out its
/// deadline releases that Semaphore), `frees-parallel-limit.lsc`
/// (S2-18: `parallelMap(f, limit: n)` frees its new list's blocks, its
/// counter and its workers' packets), `select-traces.lsc`
/// (S2-18: a named `select` arm adds its place to the error it takes),
/// `stopped-wait-family.lsc` (S1-13: a task that `within` or
/// `h.cancel()` stops while it waits for a task whose result has an error
/// family at tag 0 stops before the wait adds its place),
/// `generics.lsc` (an instance of a generic function for each list of type
/// arguments, and a method through a type parameter's bound on builtin,
/// derived and own methods), `gpu-kernels.lsc` (`gpu` functions' CPU
/// build: an entry point's range tests, a helper that reads a buffer and
/// takes the fault word, writes past the end, and the `float32` flush to
/// zero beside the operations that keep a subnormal),
/// `heap-budget-stop.lsc` and `heap-budget-task-stop.lsc` (a heap that
/// passes its `--memory` budget, from blocks of 4 KiB and from blocks of
/// 1 MiB in a task, stops the program with lsc's line on stderr, which
/// names the function that ran out, and SIGKILL),
/// `heap-budget-line.lsc` (a list's growth that passes the budget
/// names the push's own line, as lsc's does),
/// `heap-budget-line-cached.lsc` (so does one after and beside other
/// tasks' allocations from their caches, under a budget where threads
/// keep caches),
/// `heap-budget-reclaim.lsc` (under a budget, a block that no free
/// list or room holds is cut from the freed blocks, merged, also where
/// tasks freed them), `index.lsc` (`xs[i]`
/// read and written, a copy of the list taken before
/// keeping the old elements), `interface-generators.lsc` (an interface
/// method that is a generator, through the table, keeps its own copies of
/// its arguments), `interface-payload-counts.lsc` (interface
/// values that share a payload, or read what one holds, after its other
/// holders let it go), `interfaces.lsc` (interface values: `as` of
/// a struct, of a union and of another interface value, methods and
/// fields through the table, a `mut self` method that changes only its
/// own copy of a shared payload, `text` of the builtin types, and a
/// generic struct's method through the table),
/// `iterator-cast-of-binding.lsc` (`as Iterator<T>` of a binding takes a
/// reference of its own), `iterators.lsc` (`for`
/// over a struct iterator reads a copy; `as Iterator<T>` of a struct, a
/// sequence and a field; union, String, struct and pair items),
/// `lent-args.lsc` (a plain argument beside a `mut` one, passed with no
/// copy where it names a lent parameter or a `decl`'s binding, still sees
/// none of the callee's writes: a map, a set, a tuple-bound or waited
/// binding and a parameter `ownCopies` copies among them, and a list moved
/// in by `now x = f(x, mut y)`), `list-methods.lsc`
/// (`insert` and `remove` on a shared buffer, `contains` on floats, structs
/// and tuples, `slice` and `concat` of nested lists, and their empty and
/// out-of-range cases), `lists.lsc` and `maps.lsc` (each copy of a
/// list or a map sees only its own changes; a map's calls go to runtime/'s
/// maps unit), `main-error.lsc`,
/// `main-null.lsc` and `main-union.lsc` (`main`'s status from an error
/// struct, after a line for each of its String, integer and bool fields,
/// with its keys left out, from null and from an int in a union), `map-counts.lsc` (a
/// map's values read out, then replaced or removed, copies that two
/// bindings change, `values()` that outlives its map, a `for` that changes
/// the map it reads, nested maps, and a map operand that a later `mut`
/// operand replaces in its map: each place reads its own values after the
/// others release theirs), `mut-args.lsc` (a `mut`
/// argument's writes reach the caller, and a plain argument beside it does
/// not see them), `mut-maps.lsc` (a map taken `mut` that grows or is shared,
/// written back at an early return, at a bubbled error, through a second
/// `mut` call and through an interface method, also by `?.`),
/// `mut-param-args.lsc` (a `mut` parameter passed plain beside a `mut`
/// argument naming another binding, with no copy since an earlier change, still sees
/// none of the callee's writes), `field-path-args.lsc` (a path of
/// struct fields under such a binding, passed beside a `mut` argument
/// with no copy since a later change, also sees none of them, and one read
/// through `?.` or under the `mut` binding keeps its copy),
/// `narrowed-facts.lsc` (in a program that narrows capabilities,
/// `mem.stackBudget()` and `proc.sandboxWarnings`'s
/// `proc.sandboxSupport()`, which no narrowing limits, and a request over
/// a `mem.split`, a start `proc.only` leaves out and a read outside an
/// `fs.read.under` folder, each refused),
/// `null-tests.lsc` (`== null` and `!= null` on three
/// unions, null on either side, and `== End` on types with no such
/// member), `optional-calls.lsc` (`x?.m()` in a generic function's
/// instance, and of `Bytes` and of a String method that only the `?.` call
/// needs from the strings unit; a method with no result, a receiver that
/// runs once, and `contains` of a nullable list of structs), `order.lsc`
/// (`compare` on each integer width, bools,
/// Strings, tuples and structs, and stable `sorted`, `sortedWith` and
/// `sortedBy`, beside a free `compare` that does not hide the method),
/// `print-forms.lsc` (`print` of structs, generic structs, tuples, `Bytes`,
/// unions, maps and lists, and a String's escapes),
/// `rest-arguments.lsc` (calls of a rest parameter, spreads among them),
/// `rest-locals.lsc` and `rest-locals-ed25519.lsc` (such calls through a
/// local, a parameter, a loop name, a closure's parameter, a service's
/// field, a tuple bind, a `:=` or a `?.` receiver named `math`, `float32`,
/// `float64`, `int` or `ed25519`, which is a value there, beside each
/// namespace's own calls where no local takes its name),
/// `services.lsc` (two services' state across requests: scalar, List, map
/// and struct fields, a field that a later field's value reads, a store back
/// at an early return, and results of `<=` and `.await`),
/// `set-methods.lsc` (each method of stdlib S1-07's `Set<T>`, a list's
/// `unique` and a map's `lookup` release what they read and make: each
/// compiler's run in a 64 KiB heap, which lsc's holds to since an earlier change, and
/// `mem.taken()` shows each bumps less), `set-order.lsc` (sets of Strings,
/// structs and ints keep their insertion order through 20,000 adds and
/// removals),
/// `status-alias.lsc` (`main`'s status through an alias),
/// `strings.lsc` (each String method that calls runtime/'s strings unit),
/// `string-stop.lsc` (a result too large for a String: the unit's
/// `rt.must` of null kills the program, status and all), `unsigned.lsc`
/// (uint64's order, `/` and `%` above 2^63), `wide-integers.lsc`
/// (`int128` and `uint128`: `/` and `%` of negative values, products whose
/// 32-bit pieces carry, checked results that are not null, shifts by 0,
/// 63, 64, 65 and 127, conversions from each narrower width, a tuple, a
/// union and a List that hold them, text near 2^64, `abs`, `min`, `max`
/// and `bitNot`, a map's order of 128-bit keys, alone and in a
/// struct, and narrower receivers shifted by a 128-bit count),
/// `frees-closures.lsc` (closures whose environments release what they
/// capture, in loops whose leaks would pass the heap),
/// `frees-appends.lsc` (`Bytes`' `+`, a list's `pop` and `?:`, in loops
/// whose leaks would pass the heap),
/// `frees-try-push.lsc` (`tryPush` of new values, a binding's value, on a
/// field's list and on a shared buffer, in loops whose leaks would pass
/// the heap),
/// `frees-try-push-refused.lsc` (where `tryPush` gives `null`, the new
/// `Bytes` or task it did not take is released, in loops whose leaks would
/// pass the heap or the address space),
/// `frees-strings.lsc` (strings that `+`, interpolation, `text` and the
/// strings unit make, as bindings, temporaries, fields, elements and map
/// keys, in loops whose leaks would pass the heap),
/// `frees-call-results.lsc` (methods' results through interface values,
/// `?.` calls' results and the text of interpolated structs, in a loop
/// whose leaks would pass the heap),
/// `frees-capability-args.lsc` (new Strings that `env.get` and `fs.info`
/// read, in loops whose leaks would pass the heap),
/// `frees-capability-results.lsc` (the results of `fs.list`, `fs.readTextStrict`,
/// `fs.readBytes`, `random.hex`, `random.token`, `env.tempDir`, `env.cwd`
/// and `fs.readTextLossy`, in loops whose leaks would pass the heap),
/// `frees-reshape.lsc` (stdlib S2-08's list methods and a map's `getOr`
/// and `lookup`, in loops whose leaks would pass the heap),
/// `frees-flat-by.lsc` (the `flatMap`, `flatten`,
/// `minBy` and `maxBy`, keyed by nested tuples of new Strings, in loops
/// whose leaks would pass the heap),
/// `frees-traces.lsc` (L3.3: an error's trace, made by a generator's `!`,
/// the list of an `e?.trace()` and an error that `catch` replaces, released
/// with their values),
/// `frees-families.lsc` (error families' payloads, which a call
/// releases where its argument boxed a member, freed with what their
/// members hold), `frees-family-boxes.lsc` (the same for a new member
/// boxed by a return, a declared local and a `| null` result, and for a
/// family value narrowed to its member, bound or passed on, in loops
/// whose leaks would pass its 8 MiB budget), `frees-family-places.lsc`
/// (the same for a boxed member that a field, an element, a push, a map's
/// value, a tuple, a `now`, a `?:`, a `yield` or a declared local of a
/// binding keeps, and for a narrowed binding returned or read),
/// `frees-family-bangs.lsc` (the same for a member that a generator's `!`
/// boxes as its item's family), `frees-family-calls.lsc` (the same for a
/// member boxed as the argument of an interface's method, a closure or a
/// service's method, and as a map's `getOr` fallback),
/// `frees-family-closures.lsc` (the same for each element that a list
/// method boxes for its closure, `sortedWith`'s comparator too, and for
/// the member that `fold`'s closure gives its total of the family),
/// `frees-family-compares.lsc` (the same for a member boxed for `==`,
/// `contains` or a pipe case's `| ==`), `frees-interfaces.lsc` (interface values' payloads, counted at
/// each place that holds them and freed with what their structs hold),
/// `frees-pipe-cases.lsc` (a pipe case's compares, `| == v`,
/// `| < v` and the rest, release a new right side after the compare and
/// keep the subject and a bound right side, in loops whose leaks would
/// pass its 8 MiB budget),
/// `optional-calls-like-methods.lsc` (a `?.` call is its method call: a
/// map's `getOr` releases a new fallback channel, in a loop whose leak
/// would pass its 8 MiB budget, and a channel's `tryReceive`, `trySend`
/// and timed `receive` and a number's labeled `text` build, with no plain
/// call to link their exports; a list's `parallelMap` maps, but the
/// program's own tasks link the spawn it needs),
/// `optional-parallel-map.lsc` and `optional-parallel-map-limit.lsc` (a
/// list's `?.` `parallelMap`, without and with `limit:`, as each program's
/// only task, so it builds only where the `?.` call links the tasks
/// unit's spawn, in loops whose leaks would pass its 8 MiB budget),
/// `frees-new-table-args.lsc` (a new struct, String, list or error member
/// passed through an interface's table, `?.` too, is released after the
/// call, and one that the method keeps, or a generator's sequence, keeps
/// its own copy), `frees-new-searches.lsc` (a list's `contains` and
/// `indexOf` release a new needle), `frees-new-compares.lsc` (built-in and
/// derived `compare` and `equals`, and a `Hasher`'s `add`, release new
/// operands), `frees-new-tests.lsc` (`is` and `fits` release a new value,
/// `minBy`'s and `find`'s traced copy of an error member too),
/// `frees-new-given-back.lsc` (a String's `text()` and `to(...)` release
/// a new String and give a value of their own),
/// `frees-env-with.lsc` (new `env.with` lists, `env.list()` under one,
/// and new `fs.read.under` paths, in loops whose leaks would pass the
/// heap),
/// `frees-new-string-inputs.lsc` (`join`'s separator, `pushUtf8`,
/// `Bytes.fromHex`, `Bytes.fromBase64`, `Bytes.fromBase64Url`, an
/// integer type's `parse` and a float type's `fromText` release a new
/// String they only read), `frees-new-results.lsc` (`h?.cancel()` of a
/// `Task<String> | null` and a service's `s?.m(x)` of an `S | null` give a
/// new result, which the place it fills releases),
/// `frees-optional-capabilities.lsc` (an operation on an optional
/// capability, `random?.bytes(n)`, `fs?.writeText(p, a + b)`,
/// `fs?.readTextStrict(p)` or `fs?.open(p)`, frees what it makes and
/// reads as its plain operation does), each in loops whose
/// leaks would pass its 8 MiB budget,
/// `optional-capability-debug-map.lsc` (a program whose only form of a
/// map is `log?.debug(m)` links the maps unit's exports for it),
/// `environment.lsc` (`args` and `env`, through runtime/'s environment, io
/// and system units), `file-calls.lsc` (the `fs` calls of runtime/io.lsc,
/// with `proc.selfPid`, `proc.umask` and `proc.disableCoreDumps`, at the
/// root and narrowed), `waited-calls.lsc` (a wait on the
/// program's own function that does I/O, and a call that names its
/// capabilities), `text-calls.lsc` (`fs.readTextStrict`, `fs.writeText` and
/// `fs.writeBytes`, through runtime/'s capabilities unit) and
/// `log-calls.lsc` (`log.out`, `log.err`, `log.outBytes` and
/// `log.errBytes`). lsc compiles the units itself.
const OWN: &[&str] = &[
    "appends",
    "base64-builtins",
    "bytes",
    "bytes-local",
    "closures",
    "closures-open",
    "collections",
    "ed25519-keys",
    "environment",
    "equality",
    "family-io-fresh",
    "family-io-traces",
    "family-main",
    "family-traces",
    "family-unbox",
    "field-path-args",
    "file-calls",
    "floats",
    "frees",
    "frees-borrows",
    "frees-tuples",
    "frees-tuple-if",
    "frees-heads",
    "frees-temps",
    "frees-service-args",
    "frees-services",
    "frees-stream-writes",
    "frees-closures",
    "frees-blocks",
    "frees-bytes-sources",
    "frees-bytes-builders",
    "frees-results",
    "frees-generators",
    "frees-generator-states",
    "frees-generator-copies",
    "frees-generator-bindings",
    "frees-optionals",
    "frees-get-or",
    "frees-appends",
    "frees-try-push",
    "frees-try-push-refused",
    "frees-strings",
    "frees-select",
    "frees-semaphores",
    "frees-stopped-acquire",
    "frees-parallel-limit",
    "select-traces",
    "frees-call-results",
    "frees-capability-args",
    "frees-capability-results",
    "frees-reshape",
    "frees-flat-by",
    "frees-traces",
    "frees-families",
    "frees-family-boxes",
    "frees-family-places",
    "frees-family-bangs",
    "frees-family-calls",
    "frees-family-closures",
    "frees-family-compares",
    "frees-interfaces",
    "frees-pipe-cases",
    "optional-calls-like-methods",
    "optional-parallel-map",
    "optional-parallel-map-limit",
    "frees-new-table-args",
    "frees-new-searches",
    "frees-new-compares",
    "frees-new-tests",
    "frees-new-given-back",
    "frees-new-string-inputs",
    "frees-env-with",
    "frees-new-results",
    "frees-code-point-text",
    "frees-optional-capabilities",
    "optional-capability-debug-map",
    "generators",
    "generic-equals",
    "generics",
    "gpu-kernels",
    "heap-budget-stop",
    "heap-budget-line",
    "heap-budget-line-cached",
    "heap-budget-task-stop",
    "heap-budget-reclaim",
    "index",
    "interface-generators",
    "interface-payload-counts",
    "interfaces",
    "iterator-cast-of-binding",
    "iterators",
    "json-typed",
    "lent-args",
    "list-methods",
    "lists",
    "log-calls",
    "main-error",
    "main-null",
    "main-union",
    "map-counts",
    "maps",
    "mut-args",
    "mut-maps",
    "mut-param-args",
    "narrowed-facts",
    "null-tests",
    "optional-calls",
    "order",
    "print-forms",
    "print-lines",
    "rest-arguments",
    "rest-locals",
    "rest-locals-ed25519",
    "services",
    "set-methods",
    "set-order",
    "status-alias",
    "stopped-wait-family",
    "stream-reader",
    "stream-status",
    "stream-writers",
    "string-stop",
    "strings",
    "text-calls",
    "traces-within",
    "unsigned",
    "waited-calls",
    "wide-integers",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files, one per call, that no
/// other call or process has (tests/support/scratch_dirs.rs's
/// `exclusive`). In a PID namespace, such as bwrap's, a pid repeats from
/// run to run, and a concurrent run in another namespace can hold the same
/// pid, so a folder of that name is passed over, never removed; the count
/// keeps the tests that share a name in one process apart (a review finding).
/// Only `prints_its_lines_from` removes its folder; the first call sweeps
/// out the folders that earlier runs, finished or killed, left a day or
/// more ago (`sweep_once`).
fn scratch(name: &str) -> PathBuf {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("compiler-lsc-n9");
    std::fs::create_dir_all(&root).unwrap();
    scratch_dirs::sweep_once(&root);
    scratch_dirs::exclusive(&root, &format!("{name}-{call}"))
}

/// Each program of `PROGRAMS` and `OWN`: its name and its file.
fn programs() -> Vec<(&'static str, PathBuf)> {
    let shared =
        PROGRAMS.iter().map(|name| (*name, root().join("tests/programs").join(format!("{name}.lsc"))));
    let own =
        OWN.iter().map(|name| (*name, root().join("tests/compiler_lsc_n9").join(format!("{name}.lsc"))));
    shared.chain(own).collect()
}

/// Every `shards`th item of `items` from the `shard`th: the part of a long
/// test that one of its shards takes. nextest runs the shards at once, on
/// one runner or on several, so none of them is a run's long pole. In
/// our CI's run of main 1379bffb on Nov 7 2026, the off-the-list
/// comparison took 905 s as one test and the ELF builds 818 s, the two
/// longest tests of the run.
fn shard_of<T>(items: Vec<T>, shard: usize, shards: usize) -> Vec<T> {
    items.into_iter().skip(shard).step_by(shards).collect()
}

/// `shard_of`, unless the environment variable `switch` is `whole`: then
/// shard 0 takes every item and the others none, as one test did before
/// the shards. The kill switch of a shard count raised to cut a long pole
/// (Nov 28 2026): set it in the test environment to go back to
/// one test's worth of work without a revert. On (sharded) when unset.
/// For our CI, a line `<switch> = "whole"` in .cargo/config.toml's
/// `[env]`, which nextest reads where our CI runs it: a commit, landed as
/// any other; locally, set it in the shell.
fn shard_or_whole<T>(switch: &str, items: Vec<T>, shard: usize, shards: usize) -> Vec<T> {
    shard_unless_whole(std::env::var(switch).as_deref() == Ok("whole"), items, shard, shards)
}

/// `shard_or_whole` with the switch read: with `whole`, shard 0 takes
/// every item and the others none.
fn shard_unless_whole<T>(whole: bool, items: Vec<T>, shard: usize, shards: usize) -> Vec<T> {
    if whole {
        return if shard == 0 { items } else { Vec::new() };
    }
    shard_of(items, shard, shards)
}

/// The kill switch's two settings: sharded, each item once over the
/// shards; whole, every item in shard 0.
#[test]
fn a_whole_switch_puts_every_item_in_shard_0() {
    let items: Vec<usize> = (0..10).collect();
    assert_eq!(shard_unless_whole(false, items.clone(), 1, 3), vec![1, 4, 7]);
    assert_eq!(shard_unless_whole(true, items.clone(), 0, 3), items);
    assert!(shard_unless_whole(true, items, 2, 3).is_empty());
}

/// The tests that `listed` names take each of `items` once: there is one
/// for each shard of `0..shards`, and those shards hold each item once,
/// none twice and none left out.
fn shards_take_each_once<T: Ord + Clone + std::fmt::Debug>(listed: &[usize], shards: usize, items: Vec<T>) {
    assert_eq!(listed, (0..shards).collect::<Vec<_>>());
    let mut taken: Vec<T> = listed.iter().flat_map(|&shard| shard_of(items.clone(), shard, shards)).collect();
    taken.sort();
    let mut all = items;
    all.sort();
    assert_eq!(taken, all);
}

/// A test for each shard of a long one: `$test` runs `$check($shard)`, and
/// the constant `$listed` lists the shards, for `shards_take_each_once`.
macro_rules! shard_tests {
    ($listed:ident, $check:ident; $($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that these tests take.
        const $listed: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                $check($shard);
            }
        )*
    };
}

fn succeeded(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what}: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The flags of a program file's `// build:` lines, such as `--memory 8_mib
/// --stack 4_mib`, which lsc takes before the path, after
/// `--dev`: the programs print, which lsc's own form, a prod build without
/// it, refuses. A directory, a module tree, has no build lines.
fn build_flags(source: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(source).unwrap_or_default();
    std::iter::once("--dev".to_string())
        .chain(
            text.lines()
                .filter_map(|line| comments::directive(line, " build:"))
                .flat_map(|flags| flags.split_whitespace().map(str::to_string)),
        )
        .collect()
}

/// lsc compiles `source` to `out`.
fn lsc_build(source: &Path, out: &Path) {
    let output = Command::new(lsc_bound())
        .current_dir(root())
        .args(build_flags(source))
        .arg(source)
        .arg("-o")
        .arg(out)
        .checked_output();
    succeeded(&format!("lsc {}", source.display()), &output);
}

/// lsc2 refuses `name`'s `text`, which lsc's check passes, at `place`
/// (`line:col`) with `refusal`: `--lower` says so, and `-o` fails with the
/// same line and writes no file.
fn refused_at(directory: &Path, name: &str, text: &str, place: &str, refusal: &str) {
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(&source, text).unwrap();
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    succeeded(&format!("lsc --lower {name}"), &lowered);
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(&format!("{name}.lsc:{place}: {refusal}")), "{name}: {said}");
    built_refused(directory, name, place, refusal);
}

/// lsc `-o` fails on `name`.lsc with `refusal` at `place`, and writes no
/// file.
fn built_refused(directory: &Path, name: &str, place: &str, refusal: &str) {
    let source = directory.join(format!("{name}.lsc"));
    let out = directory.join(name);
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "lsc built {name}");
    assert!(stderr.contains(&format!("{name}.lsc:{place}: error: {refusal}")), "{name}: {stderr}");
    assert!(!out.exists(), "lsc wrote {}", out.display());
}

/// lsc compiles `source` to `out` for `target`, with its `// build:`
/// flags, which lsc takes before `--target`.
fn lsc_build_for(target: &str, source: &Path, out: &Path) {
    let output = Command::new(lsc_bound())
        .current_dir(root())
        .args(build_flags(source))
        .args(["--target", target])
        .arg(source)
        .arg("-o")
        .arg(out)
        .checked_output();
    succeeded(&format!("lsc --target {target} {}", source.display()), &output);
}

/// With `--target arm64-macos`, lsc writes, for each
/// program of `PROGRAMS` and `OWN`, an arm64 macOS executable: a 64-bit
/// Mach-O, arm64, `MH_EXECUTE`. Its heap and the runtime units make
/// Darwin's system calls: each is `svc #0x80`, and none is Linux's
/// `svc #0`. The heap's comes just after the `movz` that puts its number in
/// x16. runtime/darwin.lsc's comes after the `ldr` of x16 from its frame,
/// or, with the register allocator, the `mov` into x16 from the register
/// its number is in, and before the `cset xN, hs` that keeps the carry
/// flag, Darwin's mark of a failed call. A program with a
/// map calls mmap (197), getpid (20) and kill (37) itself, and getentropy
/// (500) through runtime/darwin.lsc, for runtime/capabilities.lsc's
/// `lsc.random_word`, which draws the hash seed; `file-calls` calls
/// through runtime/darwin.lsc too. A program with thread-locals, each of
/// `RUN_BY_SCHEDULER` among them, points TPIDRRO_EL0 at its main thread's
/// block in `_start`, through the arm64 platform call, whose number,
/// 0x80000000, is a `movz x16, #0x8000, lsl #16`, and reads its
/// thread-locals with `mrs xN, tpidrro_el0`, never TPIDR_EL0, which the
/// kernel overwrites (the macOS-without-C design).
/// runtime/darwin.lsc's `lsc.thread_block_set` makes the same call for
/// each thread it starts, so such a program has two, each with x3 2 (a
/// `movz x3, #2`), and `_start`'s is its first `svc`. Its threads start
/// through runtime/darwin.lsc's Mach traps, whose number comes the same
/// way but which set no carry, so no `cset` follows them.
/// Nothing here runs the programs.
/// Each `compiles_for_arm64_macos_shard_*` test checks one shard of
/// `programs()` (`shard_or_whole`), so all of them check each program once.
fn compiled_for_arm64_macos(shard: usize) {
    const SVC_0: u32 = 0xd400_0001;
    const SVC_0X80: u32 = 0xd400_1001;
    const MOVZ_X16_PLATFORM: u32 = 0xd2b0_0010;
    const MOVZ_X3_2: u32 = 0xd280_0043;
    // `mrs xN, tpidr_el0` and `mrs xN, tpidrro_el0`, less the register.
    const MRS_TPIDR: u32 = 0xd53b_d040;
    const MRS_TPIDRRO: u32 = 0xd53b_d060;
    // `msr tpidr_el0, xN`, less the register.
    const MSR_TPIDR: u32 = 0xd51b_d040;
    // S2-06: OWN's programs whose Stream reader, Writer or `stdio.prompt`
    // waits on runtime/streams.lsc's readiness loop, which only the
    // scheduler runs.
    const OWN_RUN_BY_SCHEDULER: &[&str] = &["stream-reader", "stream-status", "stream-writers"];
    let directory = scratch(&format!("compiled-macos-{shard}"));
    for (name, source) in shard_or_whole("LSC_N9_MACOS_SHARDS", programs(), shard, MACOS_SHARDS) {
        let out = directory.join(name);
        lsc_build_for("arm64-macos", &source, &out);
        let bytes = std::fs::read(&out).unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let quad = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        assert_eq!(word(0), 0xfeed_facf, "{name}: not a 64-bit Mach-O file");
        assert_eq!(word(4), 0x0100_000c, "{name}: not arm64");
        assert_eq!(word(12), 2, "{name}: not MH_EXECUTE");
        // __TEXT's first section, __text: a segment_command_64 is 72 bytes,
        // and its section_64 has the size at 40 and the offset at 48.
        let mut text = None;
        let mut entry = None;
        let mut at = 32;
        for _ in 0..word(16) {
            if word(at) == 0x19 && &bytes[at + 8..at + 15] == b"__TEXT\0" {
                let section = at + 72;
                assert_eq!(&bytes[section..section + 7], b"__text\0", "{name}: __TEXT's first section");
                text = Some((word(section + 48) as usize, quad(section + 40) as usize));
            }
            // LC_MAIN: the entry as a file offset.
            if word(at) == 0x8000_0028 {
                entry = Some(quad(at + 8) as usize);
            }
            at += word(at + 4) as usize;
        }
        let (offset, size) = text.unwrap_or_else(|| panic!("{name}: no __TEXT segment"));
        // dyld calls `_start` as C's `main`, with argv in x1, and argv less
        // 8 is the stack the process started with. `_start` keeps it in x10
        // across sigaction, and gives it to `main` in x0.
        // A program with thread-locals sets its thread pointer first, so the
        // `sub` may come later, but before the sigaction `svc`.
        let entry = entry.unwrap_or_else(|| panic!("{name}: no LC_MAIN"));
        let first_svc = (entry..offset + size)
            .step_by(4)
            .find(|&at| word(at) == SVC_0X80)
            .unwrap_or_else(|| panic!("{name}: no `svc` in `_start`"));
        assert!(
            (entry..first_svc).step_by(4).any(|at| word(at) == 0xd100_202a),
            "{name}: no `sub x10, x1, #8` before `_start`'s first `svc`"
        );
        let call = (entry..offset + size)
            .step_by(4)
            .find(|&at| word(at) & 0xfc00_0000 == 0x9400_0000)
            .unwrap_or_else(|| panic!("{name}: no `bl` in `_start`"));
        assert_eq!(word(call - 4), 0xaa0a_03e0, "{name}: no `mov x0, x10` before `_start`'s `bl`");
        let words: Vec<u32> = (offset..offset + size).step_by(4).map(word).collect();
        assert!(!words.contains(&SVC_0), "{name}: a Linux system call, `svc #0`");
        let mut numbers = Vec::new();
        let mut traps = Vec::new();
        let mut unit_calls = 0;
        let mut unit_traps = 0;
        let mut platform_calls = 0;
        for (i, _) in words.iter().enumerate().filter(|(_, w)| **w == SVC_0X80) {
            let before = words[i - 1];
            // `ldr x16, [xN, #offset]`, a 64-bit load at an unsigned offset,
            // or, with the register allocator, `mov x16, xN`: a BSD call
            // through runtime/darwin.lsc, with `cset xN, hs` after it, or one
            // of its Mach traps (`machTrapN`), without.
            if before & 0xffc0_001f == 0xf940_0010 || before & 0xffe0_ffff == 0xaa00_03f0 {
                if words[i + 1] & 0xffff_ffe0 == 0x9a9f_37e0 {
                    unit_calls += 1;
                } else {
                    unit_traps += 1;
                }
                continue;
            }
            // `movz x16, #0x8000, lsl #16` after `movz x3, #2`: the arm64
            // platform call's `thread_set_tsd_base`, which points
            // TPIDRRO_EL0 at a thread's block.
            if before == MOVZ_X16_PLATFORM {
                assert_eq!(words[i - 2], MOVZ_X3_2, "{name}: a platform call at word {i} without x3 2");
                platform_calls += 1;
                continue;
            }
            // `movn x16, #n`: a Mach trap, whose number is negative,
            // -(n + 1), and which sets no carry, such as runtime/darwin.lsc's
            // `mach_timebase_info_trap` (-89) and `mach_continuous_time`
            // (-4), which `clock.nowMs()` links.
            if before & 0xffe0_001f == 0x9280_0010 {
                traps.push(-i64::from((before >> 5) & 0xffff) - 1);
                continue;
            }
            assert_eq!(
                before & 0xffe0_001f,
                0xd280_0010,
                "{name}: no `movz x16`, `movn x16`, `ldr x16` or `mov x16` before the `svc` at word {i}"
            );
            numbers.push((before >> 5) & 0xffff);
        }
        if name == "maps" {
            for number in [197, 20, 37] {
                assert!(numbers.contains(&number), "{name}: no system call {number} in {numbers:?}");
            }
            assert!(unit_calls > 0, "{name}: no getentropy through runtime/darwin.lsc");
        }
        if name == "file-calls" {
            assert!(unit_calls > 0, "{name}: no system call through runtime/darwin.lsc");
        }
        if name == "files" {
            for trap in [-89, -4] {
                assert!(traps.contains(&trap), "{name}: no Mach trap {trap} in {traps:?}");
            }
        }
        let reads = |base: u32| words.iter().filter(|w| *w & 0xffff_ffe0 == base).count();
        assert_eq!(reads(MRS_TPIDR) + reads(MSR_TPIDR), 0, "{name}: TPIDR_EL0, which the kernel overwrites");
        // OWN has a `closures` too, which no scheduler runs.
        if (RUN_BY_SCHEDULER.contains(&name) && source.starts_with(root().join("tests/programs")))
            || (OWN_RUN_BY_SCHEDULER.contains(&name)
                && source.starts_with(root().join("tests/compiler_lsc_n9")))
        {
            assert_eq!(
                platform_calls, 2,
                "{name}: {platform_calls} platform calls in place of `_start`'s and `lsc.thread_block_set`'s"
            );
            assert_eq!(word(first_svc - 4), MOVZ_X16_PLATFORM, "{name}: `_start` sets no thread block first");
            assert!(unit_traps > 0, "{name}: no Mach trap, so no raw thread starts");
            assert!(reads(MRS_TPIDRRO) > 0, "{name}: no read of TPIDRRO_EL0");
        }
    }
}

/// How many tests share `compiled_for_arm64_macos`: as one test it took
/// 276 s in our CI's run of main 1379bffb on Nov 7 2026, and 411 s in
/// our CI's saved times for main. At 3 shards, about 143 builds each,
/// they took 316 to 515 s in our CI's four whole-suite pull runs of
/// 4f6b123f and 9791154e on Nov 28 2026, among the runs' longest tests;
/// at 12, about 36 builds each. `LSC_N9_MACOS_SHARDS=whole` is the kill
/// switch (`shard_or_whole`).
const MACOS_SHARDS: usize = 12;

shard_tests!(COMPILED_FOR_ARM64_MACOS_SHARDS, compiled_for_arm64_macos;
    compiles_for_arm64_macos_shard_0: 0,
    compiles_for_arm64_macos_shard_1: 1,
    compiles_for_arm64_macos_shard_2: 2,
    compiles_for_arm64_macos_shard_3: 3,
    compiles_for_arm64_macos_shard_4: 4,
    compiles_for_arm64_macos_shard_5: 5,
    compiles_for_arm64_macos_shard_6: 6,
    compiles_for_arm64_macos_shard_7: 7,
    compiles_for_arm64_macos_shard_8: 8,
    compiles_for_arm64_macos_shard_9: 9,
    compiles_for_arm64_macos_shard_10: 10,
    compiles_for_arm64_macos_shard_11: 11,
);

/// The `compiles_for_arm64_macos_shard_*` tests take each program once.
#[test]
fn the_arm64_macos_shards_take_each_program_once() {
    shards_take_each_once(COMPILED_FOR_ARM64_MACOS_SHARDS, MACOS_SHARDS, programs());
}

/// lsc writes, for each program of one shard of `programs()`, a file
/// with the ELF magic; the `compiles_shard_*` tests take each program
/// once.
fn compiled(shard: usize) {
    let directory = scratch(&format!("compiled-{shard}"));
    for (name, source) in shard_or_whole("LSC_N9_COMPILES_SHARDS", programs(), shard, COMPILES_SHARDS) {
        let out = directory.join(name);
        lsc_build(&source, &out);
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(bytes[..4], [0x7f, b'E', b'L', b'F'], "{name}: lsc did not write an ELF file");
    }
}

/// How many tests share `compiled`: as one test it took 818 s in our CI's
/// run of main 1379bffb on Nov 7 2026, a serial loop over 388 programs.
/// At 6 shards they took 161 to 304 s in the same four pull runs of Nov
/// 28 2026; at 9, about 48 builds each. `LSC_N9_COMPILES_SHARDS=whole`
/// is the kill switch (`shard_or_whole`).
const COMPILES_SHARDS: usize = 9;

shard_tests!(COMPILED_SHARDS, compiled;
    compiles_shard_0: 0,
    compiles_shard_1: 1,
    compiles_shard_2: 2,
    compiles_shard_3: 3,
    compiles_shard_4: 4,
    compiles_shard_5: 5,
    compiles_shard_6: 6,
    compiles_shard_7: 7,
    compiles_shard_8: 8,
);

/// The `compiles_shard_*` tests take each program once.
#[test]
fn the_compiles_shards_take_each_program_once() {
    shards_take_each_once(COMPILED_SHARDS, COMPILES_SHARDS, programs());
}

/// tests/compiler_lsc_n9/base64-builtins.lsc calls S2-10's base64
/// builtins, as lsc/base64 did until lsc removed it. lsc2 builds it for
/// this machine and the program prints its expected lines: with `--target
/// arm64-macos` on arm64 macOS, which the other tests here only compile
/// for, and with lsc's default target on x86_64 Linux. Until
/// compiler/lsc/lower_bytes.lsc lowered the builtins (`base64Text`,
/// `fromBase64`), lsc refused such a program, and no test ran one. On
/// another machine the test says it skips.
#[test]
fn lsc_builds_and_runs_a_base64_builtins_program() {
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("arm64-macos")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        None
    } else {
        eprintln!("skipping: lsc builds no program that this machine runs");
        return;
    };
    let source = root().join("tests/compiler_lsc_n9/base64-builtins.lsc");
    let program = scratch("base64-builtins").join("base64-builtins");
    match target {
        Some(target) => lsc_build_for(target, &source, &program),
        None => lsc_build(&source, &program),
    }
    let expected: String = std::fs::read_to_string(&source)
        .unwrap()
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect();
    let run = Command::new(&program).checked_output();
    succeeded("base64-builtins", &run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}

/// A program that starts no task runs `main` on the scheduler's
/// stack segments on arm64 macOS as on Linux (compiler/lsc/units.lsc,
/// `schedulesEveryProgram`). Before, its `main` ran on the operating
/// system's stack on a Mac, and a recursion past `ulimit -s` died by
/// SIGSEGV with no line: lib/jsonpath's 600-deep jq `down` under the
/// default 8,176 KiB. lsc builds each program for this machine and runs
/// it under `ulimit -s 1024`, whose 1 MiB `deep`'s 100,000 frames would
/// overrun on that stack: `deep` prints its depth, with the default stacks
/// and with `--stack 256_mib`, and `too-deep`, 1,000,000 frames under
/// `--stack 1_mib`, stops as a task whose stack budget ran out does: one
/// line that names the budget, then SIGKILL. It runs on arm64 macOS,
/// arm64 Linux and x86_64 Linux, and says it skips elsewhere.
#[test]
fn lsc_runs_main_on_stack_segments_on_this_machine() {
    use std::os::unix::process::ExitStatusExt;
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("arm64-macos")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("arm64-linux")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        None
    } else {
        eprintln!("skipping: this test covers arm64 macOS and Linux, and x86_64 Linux, only");
        return;
    };
    let directory = scratch("main-stack-native");
    for (name, frames, flags) in [
        ("deep", "100_000", ""),
        ("deep-budget", "100_000", " --stack 256_mib"),
        ("too-deep", "1_000_000", " --stack 1_mib"),
    ] {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(
            &source,
            format!(
                "// build:{flags}\nfn depth(n: int in 0..{frames}) -> int:\n  if n == 0: return 0\n  depth(n - 1).add(1, saturate)\n\nfn main[log]():\n  print(depth({frames}))\n"
            ),
        )
        .unwrap();
        let program = directory.join(name);
        match target {
            Some(target) => lsc_build_for(target, &source, &program),
            None => lsc_build(&source, &program),
        }
        let output = Command::new("sh")
            .arg("-c")
            .arg("ulimit -s 1024 && exec \"$0\"")
            .arg(&program)
            .stdin(std::process::Stdio::null())
            .checked_output();
        if name == "too-deep" {
            assert_eq!(output.status.signal(), Some(9), "{name}: {:?}", output.status);
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                "lsc: out of memory: the stack budget (1 MiB) ran out; build with a larger --stack\n"
            );
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{name}: {:?} {stderr}", output.status);
            assert_eq!(output.stdout, b"100000\n", "{name}");
        }
    }
}

/// `value ?: fallback` whose value is never null while the whole is a union
/// (`x ?: null` of a plain String is `String | null`). Until
/// `lowerCoalesce` (compiler/lsc/lower_typed.lsc) fitted such a value to
/// the whole's type, the program died with SIGSEGV or read null
/// (a downstream project's report, Nov 13 2026: a model
/// router test under lsc 84ed5e0b; also d47c1fca, 38c57d9a and
/// a8b5a450). lsc builds each fixture for this machine and it prints its
/// expected lines:
/// 1. tests/compiler_lsc_n9/coalesce-never-null.lsc: a String, a call, a
///    heap String from a call, an int, a struct, a list, a narrowed local,
///    a String kept across a change of its local, a fallback that must not
///    run, a widened tuple, a borrowed list into `List<int> | String`, and
///    a nullable value present and absent; then one guard line for each
///    other place lowering puts a plain value into a union, each arm of
///    each branch observed. tests/compiler_lsc_checked_heap.rs runs it
///    under the checked heap too, where it leaves no block live.
/// 2. tests/compiler_lsc_n9/coalesce-never-null-family.lsc: a family
///    member, a `NotFoundError` it makes, `?:` an `IoError | null`
///    fallback, so `fitTo` boxes the member as its family. It was apart
///    because a new member boxed as its family left blocks live until
///    a later fix closed that leak (frees-family-boxes.lsc). Since Nov 13 2026
///    tests/compiler_lsc_checked_heap.rs runs it under the checked heap
///    with the leak fixtures (`FREES`), where it keeps only its member's
///    descriptor and table (`KEPT_BLOCKS`).
#[test]
fn lsc_fits_a_never_null_coalesce_value_to_the_whole() {
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("arm64-macos")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        None
    } else {
        eprintln!("skipping: lsc builds no program that this machine runs");
        return;
    };
    for name in ["coalesce-never-null", "coalesce-never-null-family"] {
        let source = root().join(format!("tests/compiler_lsc_n9/{name}.lsc"));
        let program = scratch(name).join(name);
        match target {
            Some(target) => lsc_build_for(target, &source, &program),
            None => lsc_build(&source, &program),
        }
        let expected: String = std::fs::read_to_string(&source)
            .unwrap()
            .lines()
            .filter_map(|line| comments::directive(line, " expect: "))
            .map(|line| format!("{line}\n"))
            .collect();
        let run = Command::new(&program).checked_output();
        succeeded(name, &run);
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{name}");
    }
}

/// Writes each `(path, text)` of `files` under `directory`.
fn write_files(directory: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

/// An error in a module of a program of modules: lsc's build fails with
/// an error at that module's own file and line, as `lsc build` did, and
/// writes no file. Its comparison with the Rust lsc's whole
/// line went with the Rust lsc.
#[test]
fn lsc_reports_an_error_in_a_module_as_lsc_does() {
    let directory = scratch("module-error");
    write_files(
        &directory,
        &[
            ("app/main.lsc", "import shapes\n\nfn main[log]():\n  print(shapes.area(3, 4))\n"),
            ("app/shapes/shapes.lsc", "pub fn area(w: int, h: int) -> int:\n  w * h\n"),
        ],
    );
    let program = directory.join("app");
    let out = directory.join("app.built");
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .arg(&program)
        .arg("-o")
        .arg(&out)
        .checked_output();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "lsc built app");
    assert!(stderr.contains("shapes/shapes.lsc:2:5: error: "), "lsc says {stderr}");
    assert!(!out.exists(), "lsc wrote {}", out.display());
}

/// A program of modules with a form that the typed path has no code for
/// yet (here an `int128` made a float, as tests/compiler_lsc_n5.rs's
/// `what_lsc_cannot_lower_is_refused` has it): lsc2 refuses it at the
/// module's file, line and column, in lsc's `<file>:<line>:<col>: error:`
/// shape, both bare and as `lsc build --dev` (compiler/lsc/main.lsc,
/// `builtOrRefused`), and writes no file. N5's path builds no
/// program of modules.
#[test]
fn lsc_refuses_a_program_of_modules_it_cannot_lower() {
    let directory = scratch("module-refused");
    write_files(
        &directory,
        &[
            ("app/main.lsc", "import store\n\nfn main[log]():\n  print(store.wide(2))\n"),
            (
                "app/store/store.lsc",
                "pub fn wide(a: int) -> float64:\n  a.to(int128, wrap).to(float64, nearest)\n",
            ),
        ],
    );
    let program = directory.join("app");
    let refusal = "store/store.lsc:2:21: error: lsc has no `int128` to a float yet [lsc gap]\n";
    let out = directory.join("app.built");
    for command in [&["--dev"][..], &["build", "--dev"][..]] {
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .args(command)
            .arg(&program)
            .arg("-o")
            .arg(&out)
            .checked_output();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(!built.status.success(), "lsc {command:?} built app");
        assert!(stderr.contains(refusal), "lsc {command:?}: {stderr}");
        assert!(!out.exists(), "lsc {command:?} wrote {}", out.display());
    }
}

/// A program that imports lsc/zoneinfo, whose `load` opens the zone's file
/// with `fs.open`, builds with lsc2 and prints what lsc's build printed,
/// `loaded` (docs/l8-time.md, item 2.2): lsc2 lowers `fs.open` and a `FileHandle`'s
/// methods (lower_io.lsc, `lowerFileHandleOperation`). Before that, lsc2
/// refused it at the call, where its code generator had said "lsc found
/// no label for a call of `open`".
#[test]
fn lsc_builds_fs_open_in_a_program_of_modules() {
    let directory = scratch("module-open");
    write_files(
        &directory,
        &[(
            "app/main.lsc",
            "import lsc/zoneinfo\n\nfn main[fs.read, log]():\n  zone <= zoneinfo.load(\"UTC\")\n  if zone is IoError: log(\"error\")\n  else: log(\"loaded\")\n",
        )],
    );
    let program = directory.join("app");
    let out = directory.join("app.built");
    // lsc's bare form builds for x86_64 Linux; on arm64 macOS it builds
    // for the Mac, so the program runs here.
    let target: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["--target", "arm64-macos"]
    } else {
        &[]
    };
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .args(target)
        .arg(&program)
        .arg("-o")
        .arg(&out)
        .checked_output();
    succeeded(&format!("lsc {}", program.display()), &built);
    let ran = Command::new(&out).checked_output();
    succeeded(&format!("{}", out.display()), &ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "loaded\n", "{}", out.display());
}

/// A `Text` value that reaches a type parameter only through another
/// module's signature, `named.named(s) -> Text`, built natively: the test
/// `x is named.Name` in `isName<T>` looks inside it and prints `true`.
/// The program's own file writes no `as` and names no
/// built-in interface; every interface table unconditionally emits its two
/// marker entries (lower_interfaces.lsc, `entryCount`), so the check needs no
/// whole-program `casts` / `looks_inside` flag. A package given with `--dep`
/// is linked the same way.
#[test]
fn lsc_looks_inside_a_text_from_a_modules_signature() {
    let directory = scratch("module-text");
    write_files(
        &directory,
        &[
            (
                "app/main.lsc",
                "import named\n\nfn isName<T>(x: T) -> bool:\n  x is named.Name\n\nfn main[log]():\n  log(isName(named.named(\"a\")))\n  log(isName(3))\n",
            ),
            (
                "app/named/named.lsc",
                "pub struct Name:\n  s: str\n\n  fn text(self) -> str:\n    self.s\n\npub fn named(s: str) -> Text:\n  Name(s: s) as Text\n",
            ),
        ],
    );
    let program = directory.join("app");
    let out = directory.join("app.built");
    let target: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["--target", "arm64-macos"]
    } else {
        &[]
    };
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .args(target)
        .arg(&program)
        .arg("-o")
        .arg(&out)
        .checked_output();
    succeeded(&format!("lsc {}", program.display()), &built);
    let ran = Command::new(&out).checked_output();
    succeeded(&format!("{}", out.display()), &ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\nfalse\n", "{}", out.display());
}

/// A program that narrows a capability, as `fs.under(dir)` narrows `fs`,
/// passes each function the values of its runtime
/// capabilities, as the Rust lsc passes them to each file operation
/// (lower_io.lsc, `passedCapabilities`), and through an interface's table;
/// capabilities.lsc, processes.lsc, node-capability-forms.lsc,
/// narrowed-calls.lsc and narrowed-interfaces.lsc match. A closure or a
/// task that `main` makes holds each capability whole, as `main` does. A
/// closure that a function with a narrowed capability makes holds a copy
/// of its values in its environment (lower_closures.lsc,
/// `closedCapabilities`), so `masks`'s closure passes `proc.only` to
/// `mask`, as the Rust lsc's does. A task's packet carries them, and a
/// task's call's own capability list, as
/// tests/programs/task-capability-list.lsc shows, and a service method
/// takes them, as tests/programs/service-method-capability.lsc shows. A
/// type's own `equals`, `compare`, `hash` or `text`, which an operator, a
/// map key or a text piece calls with none, holds no such values yet, nor
/// does a closure in a program that splits `mem` or in a generator's body:
/// `--lower` says so, and a build refuses each and writes no file.
#[test]
fn lsc_refuses_narrowed_capabilities_it_cannot_pass_yet() {
    let directory = scratch("narrowed");
    let source = directory.join("closure.lsc");
    std::fs::write(
        &source,
        "fn mask[proc](n: int) -> int:\n  if proc.umask(18) >= 0: n else: 0\n\nfn masks[proc](xs: List<int>) -> List<int>:\n  xs.map(x => mask(x))\n\nfn main[proc, log]():\n  print(masks[proc.only(\"/bin/true\")]([1, 2]).length())\n  print(masks([3]).length())\n",
    )
    .unwrap();
    let out = directory.join("closure.built");
    // lsc's bare form builds for x86_64 Linux; on arm64 macOS it builds
    // for the Mac, so the program runs here.
    let target: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["--target", "arm64-macos"]
    } else {
        &[]
    };
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .args(target)
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    succeeded("lsc closure.lsc", &built);
    let ran = Command::new(&out).checked_output();
    succeeded(&format!("{}", out.display()), &ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n1\n", "{}", out.display());
    // In a program that splits `mem`, a closure's environment carries the
    // capability values too (`closedCapabilities`): a narrowing as a copy,
    // a split's link as it is. So a closure that reads under `fs.read.under`
    // runs as the jail says.
    let source = directory.join("split.lsc");
    std::fs::write(
        &source,
        "fn later[fs.read](path: str) -> str:\n  r <= fs.readTextStrict(path)\n  if r is IoError: return \"refused\"\n  \"read \" + r\n\nfn budget[mem](n: int) -> int:\n  mem.budget()\n\nfn uses[fs.read, log](paths: List<str>):\n  log(paths.map(p => later(p).await).join(\" \"))\n\nfn main[fs, mem, log]():\n  log(budget[mem.split(1000)](1).text())\n  await uses[fs.read.under(\"/tmp\"), log]([\"/tmp/none\"])\n",
    )
    .unwrap();
    let out = directory.join("split.built");
    lsc_build(&source, &out);
    let ran = Command::new(&out).checked_output();
    succeeded(&format!("{}", out.display()), &ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1000\nrefused\n", "{}", out.display());
    // A closure that holds a split's link and may outlive its frame, here
    // one bound to a local, is refused by name, not given a link that a
    // returned frame would leave dangling.
    let source = directory.join("split-escape.lsc");
    std::fs::write(
        &source,
        "fn grab[mem](n: int) -> bool:\n  if n < 0: return false\n  r = mem.request(n)\n  r is Budget\n\nfn work[mem](n: int) -> bool:\n  f = m => grab(m)\n  f(n)\n\nfn main[log, mem]():\n  log(work[mem.split(1000)](1).text())\n",
    )
    .unwrap();
    let refusal =
        "lsc has no closure that carries `mem` in a program that splits `mem` and may outlive its frame yet";
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(refusal), "split escape: {said}");
    // The refusal is for any closure that carries capability values in a
    // function that holds `mem`, whether or not its body uses `mem`: one
    // that passes only `log` on (a value only where the program has a
    // `log.into`, as here), and one that only checks an optional `fs`,
    // each bound to a local.
    for (name, text) in [
        (
            "split-log-only",
            "fn shout[log](x: str):\n  log(x)\n\nfn work[log, mem](xs: List<str>):\n  say = x => shout(x)\n  for x in xs:\n    say(x)\n\nfn main[log, mem]():\n  out = Channel<str>(capacity: 8)\n  work[log.into(out, out), mem.split(1000)]([\"a\"])\n",
        ),
        (
            "split-optional-check",
            "fn work[fs?, mem](n: int) -> bool:\n  f = k => fs != null\n  f(n)\n\nfn main[log, mem, fs]():\n  r <= work[fs, mem.split(1000)](1)\n  log(r.text())\n",
        ),
    ] {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let lowered =
            Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
        let said = String::from_utf8_lossy(&lowered.stdout);
        assert!(said.contains(refusal), "{name}: {said}");
    }
    // A generator that holds `mem` in a program that splits it is refused
    // before any closure in it is lowered (lower.lsc, `carried_mem`), so
    // its closures, which carry no values (bind.lsc, `bind`), cannot hold a
    // link that outlives it.
    let source = directory.join("split-generator.lsc");
    std::fs::write(
        &source,
        "fn nums[mem]() -> Seq<int>:\n  yield 1\n\nfn main[log, mem]():\n  for n in nums[mem.split(1000)]():\n    log(n.text())\n",
    )
    .unwrap();
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains("lsc has no `mem.split` that a generator holds yet: `nums`"), "generator: {said}");
    // The shapes that reach `closureMayEscape`, with a `mem` closure in a
    // function that holds the split. The checker refuses the rest before
    // lowering: a function takes and gives no closure type (parser.lsc,
    // "a function takes code only as a block"), a struct field takes no
    // closure type (parser.lsc, the block-parameter help), a list, a
    // channel or a `Seq` holds none (a closure put where a value is wanted
    // is `expected <type>, found closure`, and a `Seq` has no method that
    // takes one), and a
    // service method takes no block (blocks.lsc). What does reach it is a
    // closure bound to a local (above), one returned from a closure
    // (next), and one operand of a method whose result or other operand
    // may hold a closure (`mayHoldClosure`, after these two).
    let source = directory.join("split-returned.lsc");
    std::fs::write(
        &source,
        "fn grab[mem](n: int) -> bool:\n  if n < 0: return false\n  r = mem.request(n)\n  r is Budget\n\nfn work[mem](n: int) -> bool:\n  g = (=> m => grab(m))()\n  g(n)\n\nfn main[log, mem]():\n  log(work[mem.split(1000)](1).text())\n",
    )
    .unwrap();
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(refusal), "split returned: {said}");
    // A `fold` whose accumulator is a struct with an interface field, which
    // `holdsClosureIn` counts as possibly holding a closure, so the call's
    // result and its other operand are refused: a closure that holds the
    // link beside them is refused (`mayHoldClosure`).
    let source = directory.join("split-fold.lsc");
    std::fs::write(
        &source,
        "fn grab[mem](n: int) -> bool:\n  if n < 0: return false\n  r = mem.request(n)\n  r is Budget\n\ninterface Step:\n  fn apply(self, x: int) -> int\n\nstruct Plus:\n  by: int\n\n  fn apply(self, x: int) -> int:\n    x\n\nstruct Acc:\n  step: Step\n  hits: int in 0..1000\n\nfn work[mem](n: int) -> bool:\n  start = Acc(step: Plus(by: 1) as Step, hits: 0)\n  end = [1, 2].fold(start, (a, c) => Acc(step: a.step, hits: if grab(c): 1 else: 0))\n  end.hits > 0\n\nfn main[log, mem]():\n  log(work[mem.split(1000)](1).text())\n",
    )
    .unwrap();
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(refusal), "split fold: {said}");
    // Nor does a closure made in a generator's body, whose bindings keep
    // their references (lower_frees.lsc, `frees`), so an environment made
    // there would stay (compiler/lsc/bind.lsc, `bind`).
    let source = directory.join("generator.lsc");
    std::fs::write(
        &source,
        "fn later[fs.read](path: str) -> str:\n  r <= fs.readTextStrict(path)\n  if r is IoError: return \"refused\"\n  \"read \" + r\n\nfn lines[fs.read, task](paths: List<str>) -> Seq<str>:\n  f = p => (task later(p)).await\n  for p in paths:\n    yield f(p)\n\nfn main[fs, task, log]():\n  got = lines[fs.read.under(\"/tmp\"), task]([\"/tmp/none\"])\n  for line in got:\n    log(line)\n",
    )
    .unwrap();
    let refusal = "lsc has no narrowed capability in a closure or a task yet";
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(refusal), "generator: {said}");
    let out = directory.join("generator.built");
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    assert!(!built.status.success(), "lsc built generator.lsc");
    assert!(!out.exists(), "lsc wrote {}", out.display());
    // A type's own `equals` that holds `proc`, which `==` calls with no
    // capability value, so its hidden one was unset (a review
    // audit). `lsc check` passed it; the Rust lsc's build panicked
    // (src/codegen/interfaces.rs, "checked capability coverage").
    let source = directory.join("equals.lsc");
    std::fs::write(
        &source,
        "struct Box:\n  n: int\n\n  fn equals[proc](self, other: Box) -> bool:\n    proc.umask(18) >= 0\n\nfn same[proc, log](a: Box, b: Box):\n  print(a == b)\n\nfn main[proc, log]():\n  await same[proc.only(\"/bin/true\"), log](Box(n: 1), Box(n: 1))\n  await same(Box(n: 1), Box(n: 1))\n",
    )
    .unwrap();
    let refusal = "lsc has no narrowed capability in a method that an operator, a map key or a text piece calls yet: `Box.equals`";
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    let said = String::from_utf8_lossy(&lowered.stdout);
    assert!(said.contains(refusal), "equals: {said}");
    let out = directory.join("equals.built");
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    assert!(!built.status.success(), "lsc built equals.lsc");
    assert!(!out.exists(), "lsc wrote {}", out.display());
}

/// tests/compiler_lsc_n9/narrowed-facts.lsc narrows `fs.read`, `mem` and
/// `proc`, so each function it calls takes its runtime capabilities'
/// values (lower_io.lsc, `passedCapabilities`), and it reaches the two
/// operations whose capability no narrowing limits: `mem.stackBudget()`,
/// and `proc.sandboxSupport()` through the hidden grants module's
/// `proc.sandboxWarnings` (carried/proc_grants.lsc). Until lsc took the
/// `proc` value that `sandboxSupport` is given (a report,
/// Nov 13 2026), it refused every program that narrows a
/// capability and links that module, lsc itself among them, with "lsc2
/// has no narrowed capability through `sandboxSupport` yet" (lsc2's
/// lower_io.lsc). lsc builds
/// it for this machine and it prints its expected lines: each operation
/// reads the same under a narrowing as with the whole capability, the
/// narrowed `sandboxSupport` gives this machine's real answer, and each
/// narrowing still holds: `mem.split` refuses a request over its budget,
/// `proc.only` a start of another program and `fs.read.under` a read
/// outside its folder. On another machine the test says it skips.
#[test]
fn lsc_passes_narrowed_capabilities_to_operations_no_narrowing_limits() {
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("arm64-macos")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        None
    } else {
        eprintln!("skipping: lsc builds no program that this machine runs");
        return;
    };
    let source = root().join("tests/compiler_lsc_n9/narrowed-facts.lsc");
    let program = scratch("narrowed-facts").join("narrowed-facts");
    match target {
        Some(target) => lsc_build_for(target, &source, &program),
        None => lsc_build(&source, &program),
    }
    let expected: String = std::fs::read_to_string(&source)
        .unwrap()
        .lines()
        .filter_map(|line| comments::directive(line, " expect: "))
        .map(|line| format!("{line}\n"))
        .collect();
    let run = Command::new(&program).checked_output();
    succeeded("narrowed-facts", &run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}

/// lsc finds runtime/ above the current directory for a relative source
/// path: `lsc strings.lsc` and `lsc ./strings.lsc`, run in
/// tests/compiler_lsc_n9, link the strings unit.
#[test]
fn lsc_finds_the_runtime_above_the_current_directory() {
    let directory = scratch("relative");
    for source in ["strings.lsc", "./strings.lsc"] {
        let output = Command::new(lsc_bound())
            .current_dir(root().join("tests/compiler_lsc_n9"))
            .arg("--dev")
            .arg(source)
            .arg("-o")
            .arg(directory.join("strings"))
            .checked_output();
        succeeded(&format!("lsc {source} in tests/compiler_lsc_n9"), &output);
    }
}

/// `--timings` prints one line per phase on stderr, as `lsc build
/// --timings` does (`lsc timing: <phase> <ms> ms`, compiler/lsc/timings.lsc),
/// in the order the phases run, and changes no byte of the executable.
/// Without it, a build prints nothing. Given twice, it is refused.
#[test]
fn lsc_timings_print_each_phase_and_change_nothing() {
    let directory = scratch("timings");
    let source = root().join("tests/compiler_lsc_n9/strings.lsc");
    let build = |flags: &[&str], out: &str| {
        Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .args(flags)
            .arg(&source)
            .arg("-o")
            .arg(directory.join(out))
            .checked_output()
    };
    let plain = build(&[], "plain");
    succeeded("lsc strings.lsc", &plain);
    assert_eq!(String::from_utf8_lossy(&plain.stderr), "", "a build without --timings prints nothing");
    let timed = build(&["--timings"], "timed");
    succeeded("lsc --timings strings.lsc", &timed);
    let stderr = String::from_utf8_lossy(&timed.stderr);
    let phases: Vec<&str> = stderr
        .lines()
        // The sections of a phase come before its line (`lsc lower times:`,
        // `lsc link times:`, compiler/lsc/timings.lsc): read the rows by
        // prefix, so a new section row does not break this.
        .filter(|line| ["lsc lower times: ", "lsc link times: "].iter().all(|p| !line.starts_with(p)))
        .map(|line| {
            let rest =
                line.strip_prefix("lsc timing: ").unwrap_or_else(|| panic!("not a timing line: {line}"));
            let (phase, ms) = rest.split_once(' ').unwrap();
            let ms = ms.strip_suffix(" ms").unwrap_or_else(|| panic!("no `ms` in {line}"));
            assert!(ms.parse::<u64>().is_ok(), "not a count of milliseconds: {line}");
            phase
        })
        .collect();
    assert_eq!(
        phases,
        ["parse", "typecheck", "prepare", "instantiate", "bind", "units", "lower", "encode", "link", "write"],
        "{stderr}"
    );
    assert_eq!(
        std::fs::read(directory.join("plain")).unwrap(),
        std::fs::read(directory.join("timed")).unwrap(),
        "--timings changed the executable"
    );
    let twice = build(&["--timings", "--timings"], "twice");
    assert!(!twice.status.success(), "--timings twice was taken");
    assert!(String::from_utf8_lossy(&twice.stderr).contains("`--timings` is given twice"), "{twice:?}");
}

/// Lowering in jobs gives the serial walk's executable however the jobs
/// split the functions: one job (`--lower-jobs 1`, the serial walk), a job
/// per function (0), two, 128, and the default (compiler/lsc/lower_jobs.lsc;
/// the parallel lower-and-encode design). The
/// programs make the functions whose merge has the most to renumber:
/// generators with their drops, closures, task runs, `==`, interface
/// tables and error traces. N12 checks lsc itself, at the default.
#[test]
fn lsc_lower_jobs_change_nothing() {
    let directory = scratch("lower-jobs");
    for program in [
        "tests/programs/m25-iterators.lsc",
        "tests/programs/channels.lsc",
        "tests/programs/m26-equality.lsc",
        "tests/programs/m22-interfaces.lsc",
        "tests/compiler_lsc_n9/closures-open.lsc",
        // Tasks of narrowed bodies, whose packets' sizes cross from the
        // starting function to the made one that runs the task (`tasked`).
        "tests/programs/task-capability-list.lsc",
        // Closures of narrowed bodies, whose environments carry copies of
        // the capability values, which their bodies and drops, made
        // functions, read.
        "tests/programs/closure-narrowed-capability.lsc",
        // S1-13's per-function state (lower_cancel.lsc): `task f(x)!` sites
        // numbered by their block (`bubble_sites`), grouped waits that stop
        // (`stopping`), and generators that check for a stop as they wait.
        "tests/cancellation/grouped.lsc",
        "tests/cancellation/generators.lsc",
        // A stream's exit flush and `main`'s field writers, made before the
        // made waves, and the Writers' named item, made in a job and taken
        // again by the flush in a wave (lower_streams.lsc).
        "tests/compiler_lsc_n9/stream-writers.lsc",
        // L3.3: trace locations that jobs add, one that two jobs add, and
        // the location table that a job reserves (lower_jobs.lsc, `mergeJob`).
        "tests/compiler_lsc_n9/traces-jobs.lsc",
    ] {
        let name = Path::new(program).file_stem().unwrap().to_str().unwrap().to_string();
        let mut built: Vec<(String, Vec<u8>)> = Vec::new();
        for jobs in ["1", "0", "2", "128", ""] {
            let out = directory.join(format!("{name}-{jobs}"));
            let mut command = Command::new(lsc_bound());
            command.current_dir(root()).arg("--dev");
            if !jobs.is_empty() {
                command.args(["--lower-jobs", jobs]);
            }
            let output = command.arg(program).arg("-o").arg(&out).checked_output();
            succeeded(&format!("lsc --lower-jobs {jobs} {program}"), &output);
            built.push((jobs.to_string(), std::fs::read(&out).unwrap()));
        }
        let (_, serial) = &built[0];
        for (jobs, bytes) in &built[1..] {
            assert!(bytes == serial, "{program}: --lower-jobs {jobs:?} changed the executable");
        }
    }
    let refused = Command::new(lsc_bound())
        .current_dir(root())
        .args(["--lower-jobs", "-1", "tests/programs/channels.lsc", "-o"])
        .arg(directory.join("refused"))
        .checked_output();
    assert!(!refused.status.success(), "--lower-jobs -1 was taken");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("invalid job count `-1`"), "{refused:?}");
}

/// arm64's encoding in parts (compiler/lsc/main.lsc, `arm64InParts`) gives
/// the serial walk's executable, for Linux and macOS, however the jobs
/// split the functions, as `lsc_lower_jobs_change_nothing` checks for
/// x86_64. N12's arm64 arms check lsc itself, at the default. Two of the
/// programs are built with `--regalloc off` too, at each count, where a
/// part's first `Enter` takes `keptOnArm64`'s branch
/// (compiler/codegen/target_arm64.lsc; a review follow-up).
#[test]
fn lsc_arm64_parts_change_nothing() {
    let directory = scratch("arm64-parts");
    let unallocated = ["tests/programs/m25-iterators.lsc", "tests/compiler_lsc_n9/traces-jobs.lsc"];
    // Each serial build with the allocator, by target and program.
    let mut allocated: Vec<(&str, &str, Vec<u8>)> = Vec::new();
    for target in ["arm64-linux", "arm64-macos"] {
        for (program, regalloc) in [
            "tests/programs/m25-iterators.lsc",
            "tests/programs/m26-equality.lsc",
            "tests/programs/m22-interfaces.lsc",
            "tests/compiler_lsc_n9/closures-open.lsc",
            "tests/compiler_lsc_n9/traces-jobs.lsc",
        ]
        .into_iter()
        .map(|program| (program, "on"))
        .chain(unallocated.into_iter().map(|program| (program, "off")))
        {
            let name = Path::new(program).file_stem().unwrap().to_str().unwrap().to_string();
            let mut built: Vec<(String, Vec<u8>)> = Vec::new();
            for jobs in ["1", "0", "2", "128", ""] {
                // One file name in a folder for each count: a macOS
                // program is signed under its file's name, as Apple's
                // linker signs it, so the name is part of its bytes.
                let folder = directory.join(format!("{target}-regalloc-{regalloc}-jobs-{jobs}"));
                std::fs::create_dir_all(&folder).unwrap();
                let out = folder.join(&name);
                let mut command = Command::new(lsc_bound());
                command.current_dir(root()).arg("--dev");
                if regalloc == "off" {
                    command.args(["--regalloc", "off"]);
                }
                // lsc takes `--lower-jobs` before `--target`.
                if !jobs.is_empty() {
                    command.args(["--lower-jobs", jobs]);
                }
                let output =
                    command.args(["--target", target]).arg(program).arg("-o").arg(&out).checked_output();
                succeeded(
                    &format!("lsc --regalloc {regalloc} --target {target} --lower-jobs {jobs} {program}"),
                    &output,
                );
                built.push((jobs.to_string(), std::fs::read(&out).unwrap()));
            }
            let (_, serial) = &built[0];
            for (jobs, bytes) in &built[1..] {
                assert!(
                    bytes == serial,
                    "{target} {program}, --regalloc {regalloc}: --lower-jobs {jobs:?} changed the executable"
                );
            }
            if regalloc == "on" {
                allocated.push((target, program, serial.clone()));
            } else {
                let on = allocated.iter().find(|(t, p, _)| *t == target && *p == program).map(|(_, _, b)| b);
                assert!(on != Some(serial), "{target} {program}: --regalloc off built the allocator's bytes");
            }
        }
    }
}

/// A program whose `now x.inner.grow()` changes a field of `x`, which a
/// test narrowed from `H2 | Failure`, a union holding an error family.
const FAMILY_NARROWED_GROW: &str = "error interface Failure:\n  message: str\n\nerror struct Missing impl Failure:\n  message: str\n\nstruct In:\n  mut name: str\n\n  fn grow(mut self):\n    now self.name = self.name + \"+\"\n\nstruct H2:\n  mut inner: In\n  label: str\n\nfn makeH2(ok: bool) -> H2 | Failure:\n  if ok: return H2(inner: In(name: \"w1\" + \"w2\"), label: \"h\")\n  Missing(message: \"no\")\n\nfn main[log]():\n  x = makeH2(true)\n  if x is Failure: return\n  now x.inner.grow()\n  log(x.inner.name)\n";

/// A changing method on a field of a binding that a test narrowed from a
/// union holding an error family, as `now x.c.bump()` after `if x is
/// Failure: return`, where `x` is an `H | Failure`. lsc reads such a
/// binding as a copy of its struct with no references of its own
/// (`familyConvert`), so the call would change the copy and release what
/// `x` still holds. Once interface payloads are counted, an
/// interface's `mut self` method then freed `x.c`'s payload and the program
/// crashed (SIGSEGV), and a struct's `mut self` method read freed text. Its
/// checker stands aside at both (typer.lsc, `placeReceiver`), so the front
/// door handed them to the Rust lsc, which printed 8 and w1w2+; a build with
/// lsc alone fails with the stand-aside and writes no file.
#[test]
fn lsc_stands_aside_at_changes_through_a_family_narrowed_binding() {
    let directory = scratch("family-narrowed");
    for (name, text, what) in [
        (
            "iface",
            "interface Counter:\n  fn bump(mut self)\n  fn count(self) -> int\n\nstruct C impl Counter:\n  mut n: int\n\n  fn bump(mut self):\n    now self.n = self.n.add(1, saturate)\n\n  fn count(self) -> int:\n    self.n\n\nerror interface Failure:\n  message: str\n\nerror struct Missing impl Failure:\n  message: str\n\nstruct H:\n  mut c: Counter\n  label: str\n\nfn makeH(ok: bool) -> H | Failure:\n  if ok: return H(c: C(n: 7) as Counter, label: \"h\")\n  Missing(message: \"no\")\n\nfn main[log]():\n  x = makeH(true)\n  if x is Failure: return\n  now x.c.bump()\n  log(x.c.count().text())\n",
            "`now x.c.bump(...)` on a field of `x`, which a test narrowed from `Failure | H`",
        ),
        (
            "strukt",
            FAMILY_NARROWED_GROW,
            "`now x.inner.grow(...)` on a field of `x`, which a test narrowed from `Failure | H2`",
        ),
    ] {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let out = directory.join(name);
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .arg(&source)
            .arg("-o")
            .arg(&out)
            .checked_output();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(!built.status.success(), "lsc built {name}");
        assert!(stderr.contains(&format!("error: lsc stands aside: {what}")), "{name}: {stderr}");
        assert!(!out.exists(), "lsc wrote {}", out.display());
    }
}

/// A closure lsc cannot lower right yet, which it refuses at the literal's
/// place, as an error, with no fall back to N5's path (which would refuse
/// the program elsewhere, at its first form outside N5's subset). `through`
/// captures `k` through the closure around it, whose frame does not hold
/// `k`; the Rust lsc prints 7 since an earlier change gave `outer` the capture.
/// (A closure returned, captured or called at once before its first call
/// was refused here until a closure type with open parameters had a
/// layout; tests/compiler_lsc_n9/closures-open.lsc runs them.)
#[test]
fn lsc_refuses_closures_it_cannot_lower_yet() {
    let directory = scratch("refused");
    refused_at(
        &directory,
        "through",
        "fn main[log]():\n  k = 4\n  outer = (a) => (b) => b.add(k, saturate)\n  inner = outer(2)\n  print(inner(3))\n",
        "3:18",
        "lsc has no closure that captures `k` through the closure around it yet",
    );
}

/// A program whose typed lowering fails with a code-generation error, its
/// gap at the `int128` to a float, so that N5's path goes on for
/// `wasm32`, where N5 refuses the call of `compare`
/// (`lsc_refuses_a_builtin_method_on_n5s_path`).
const FREE_METHOD: &str = "fn compare(a: int, b: int) -> int:\n  42\n\nfn equals(x: int, y: int) -> bool:\n  x > y\n\nfn main[log]():\n  print(1.compare(2))\n  print(equals(1, 0))\n  print(0.to(int128, wrap).to(float64) == 0.to(float64))\n";

/// N5's path calls a method by its name's free function (`x.f(y)` is
/// `f(x, y)`). Where N7's checker resolved the method to something else,
/// a builtin here, lsc2 refuses it there: lsc prints `-1`, `true` and
/// `true`, and N5 would call the program's `compare`. The typed path has
/// no `int128` to a float yet and refuses the program at that conversion,
/// so N5's path goes on. The test builds it with `lsc build --target
/// wasm32`, the one target that still takes N5's path, since its `main`
/// is never scheduled (compiler/lsc/driver.lsc, `wasmTarget`): for Linux
/// and arm64 macOS, where every build is scheduled, lsc refuses it with
/// the typed path's error instead
/// (`lsc_takes_no_n5_path_for_any_native_target`). (No build reaches
/// `n5NoSymbols` now: those are scheduled, and `--target wasm32` refuses
/// `--symbols` before it builds.)
#[test]
fn lsc_refuses_a_builtin_method_on_n5s_path() {
    let name = "free-method";
    let directory = scratch("refused-wasm32");
    let bin = directory.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let lsc = bin.join("lsc");
    std::fs::copy(lsc_bound(), &lsc).unwrap();
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(&source, FREE_METHOD).unwrap();
    let out = directory.join(name);
    let built = Command::new(&lsc)
        .current_dir(root())
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_RUST")
        .args(["build", "--dev", "--target", "wasm32"])
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "lsc build --target wasm32 built {name}");
    assert!(stderr.contains("N5 does not support the method `compare`"), "{name}: {stderr}");
    assert!(!out.exists(), "lsc wrote {}", out.display());
}

/// A `==` on a type of which no value can open a frame on the work stack
/// is `eq.T`'s call alone, with no work record and no `lsc_eq_finish`
/// (compiler/lsc/lower_equality.lsc, fast path 3): on a struct of
/// scalars, a `List<int>` and a struct with a `List<int>` field, the
/// runtime calls that `lsc --lower` lists hold neither `lsc_eq_push` nor
/// `lsc_eq_finish`, and it zeroes no work record. A `==` on a
/// `List<List<int>>` opens frames, calls both and zeroes one, so neither
/// line is empty by mistake.
#[test]
fn lsc_compares_with_no_work_record_where_no_frame_can_open() {
    let directory = scratch("workless");
    let cases = [
        (
            "scalars",
            "struct P:\n  x: int\n  y: bool\n\nfn main[log]():\n  print(P(x: 1, y: true) == P(x: 1, y: false))\n",
            false,
        ),
        ("ints", "fn main[log]():\n  a = [1, 2]\n  print(a == [1, 3])\n", false),
        (
            "field",
            "struct S:\n  depth: int\n  path: List<int>\n\nfn main[log]():\n  print(S(depth: 1, path: [1]) == S(depth: 1, path: [2]))\n",
            false,
        ),
        ("nested", "fn main[log]():\n  a = [[1], [2]]\n  print(a == [[1], [3]])\n", true),
    ];
    for (name, text, frames) in cases {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let lowered =
            Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
        succeeded(&format!("lsc --lower {name}"), &lowered);
        let said = String::from_utf8_lossy(&lowered.stdout);
        assert!(said.contains(&format!("{name}.lsc: lowers")), "{name}: {said}");
        let prefix = format!("{name}.lsc: calls");
        let calls =
            said.lines().find(|line| line.contains(&prefix)).unwrap_or_else(|| panic!("{name}: {said}"));
        let symbols: Vec<&str> = calls.split_whitespace().collect();
        for symbol in ["lsc_eq_push", "lsc_eq_finish"] {
            assert_eq!(symbols.contains(&symbol), frames, "{name}: {symbol}: {said}");
        }
        // The 48-word `FrameAddr` that zeroes the work record.
        let records = format!("{name}.lsc: work records ");
        let zeroed = said
            .lines()
            .find_map(|line| line.split_once(&records).map(|(_, count)| count.trim().to_string()))
            .unwrap_or_else(|| panic!("{name}: {said}"));
        assert_eq!(zeroed != "0", frames, "{name}: work records {zeroed}: {said}");
    }
}

/// A program that does not split `mem` keeps a closure's own copy
/// of each capability value, an absent `mem?`'s too: with `mem?` the
/// program makes two more made calls (`made calls` in `lsc --lower`) than
/// the same program without it, one of them the closure's copy of the
/// absent `mem?`'s deny link (`lowerCapabilityCopy`). Where `bind.lsc`
/// shared the value as it is, as a split's link is, the difference would
/// be one less.
#[test]
fn lsc_copies_an_absent_optional_mem_in_a_closure_of_a_program_that_does_not_split() {
    let directory = scratch("absent-mem-copies");
    let program = |held: &str, listed: &str| {
        format!(
            "fn later[fs.read{held}](path: str) -> str:\n  r <= fs.readTextStrict(path)\n  if r is IoError: return \"refused\"\n  \"read \" + r\n\nfn uses[fs.read, log{held}](paths: List<str>):\n  log(paths.map(p => later[fs.read{listed}](p).await).join(\" \"))\n\nfn main[fs, log]():\n  await uses[fs.read.under(\"/tmp\"), log]([\"/tmp/none-29130\"])\n"
        )
    };
    let made = |name: &str, text: &str| -> usize {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let lowered =
            Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
        succeeded(&format!("lsc --lower {name}"), &lowered);
        let said = String::from_utf8_lossy(&lowered.stdout);
        assert!(said.contains(&format!("{name}.lsc: lowers")), "{name}: {said}");
        let prefix = format!("{name}.lsc: made calls ");
        said.lines()
            .find_map(|line| line.split_once(&prefix).map(|(_, count)| count.trim().parse().unwrap()))
            .unwrap_or_else(|| panic!("{name}: {said}"))
    };
    let with = made("with-mem", &program(", mem?", ", mem?"));
    let without = made("without-mem", &program("", ""));
    assert_eq!(with - without, 2, "made calls with {with}, without {without}");
}

/// S1-27: `main`'s error prints each field but its message on a line of
/// its own. lsc2 writes a String, an integer and a bool field, and leaves
/// out one that `print` cannot show, as lsc does
/// (tests/compiler_lsc_n9/main-error.lsc holds them);
/// any other field that `print` shows the typed path refuses, as `--lower`
/// says, so `-o` writes no program that would leave its line out. The
/// function that writes the fields is lsc's own, with no node, so the
/// refusal names the file alone, `<file>: error:` (compiler/lsc/main.lsc,
/// `builtOrRefused`).
#[test]
fn lsc_refuses_a_main_error_field_it_cannot_write_yet() {
    let name = "ratio-field";
    let directory = scratch("refused");
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(
        &source,
        "error struct Stop:\n  ratio: float64\n\nfn main() -> null | Stop:\n  Stop(ratio: 0.5)\n",
    )
    .unwrap();
    let lowered = Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
    succeeded(&format!("lsc --lower {name}"), &lowered);
    let said = String::from_utf8_lossy(&lowered.stdout);
    let refusal = "lsc cannot write the `float64` field `ratio` of the error `main` returns yet";
    assert!(said.contains(&format!("{name}.lsc: {refusal}")), "{name}: {said}");
    let out = directory.join(name);
    let built = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--dev")
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .checked_output();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "lsc built {name}");
    assert!(
        before_trace(&stderr)
            .ends_with(&format!("CompileError: {}: error: {refusal} [lsc gap]\n", source.display())),
        "{name}: {stderr}"
    );
    assert!(!out.exists(), "lsc wrote {}", out.display());
}

/// `main`'s returned-error renderer accepts error-family fields
/// (`IoError`, `IoError | null`) and containers holding them via
/// `lower_show.lsc`'s `familyShow`, rendering both non-null and `null` values
/// on stderr without refusing lowering.
#[test]
fn lsc_renders_main_error_ioerror_fields() {
    let directory = scratch("main-error-ioerror");
    let cases = [
        (
            "non-null",
            "error struct ColdReaderError:\n  message: str\n  cause: IoError\n  io_error: IoError | null\n  close_error: IoError | null\n  extras: List<IoError | null>\n\nfn main() -> null | ColdReaderError:\n  ColdReaderError(\n    message: \"cold read failed\"\n    cause: NotFoundError(message: \"missing\", path: \"/no/file\")\n    io_error: PermissionError(message: \"denied\", path: \"/locked\")\n    close_error: ClosedError(message: \"closed\", path: null)\n    extras: [null, TimedOutError(message: \"slow\", path: null)]\n  )\n",
            "ColdReaderError: cold read failed\n  cause: NotFoundError(message: \"missing\", path: \"/no/file\")\n  io_error: PermissionError(message: \"denied\", path: \"/locked\")\n  close_error: ClosedError(message: \"closed\", path: null)\n  extras: [null, TimedOutError(message: \"slow\", path: null)]\n",
        ),
        (
            "null",
            "error struct ColdReaderError:\n  message: str\n  cause: IoError\n  io_error: IoError | null\n  close_error: IoError | null\n  extras: List<IoError | null>\n\nfn main() -> null | ColdReaderError:\n  ColdReaderError(\n    message: \"cold read failed\"\n    cause: NotFoundError(message: \"missing\", path: null)\n    io_error: null\n    close_error: null\n    extras: []\n  )\n",
            "ColdReaderError: cold read failed\n  cause: NotFoundError(message: \"missing\", path: null)\n  io_error: null\n  close_error: null\n  extras: []\n",
        ),
    ];
    for (name, program, expected_stderr) in cases {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, program).unwrap();
        let lowered =
            Command::new(lsc_bound()).current_dir(root()).arg("--lower").arg(&source).checked_output();
        succeeded(&format!("lsc --lower {name}"), &lowered);
        let said = String::from_utf8_lossy(&lowered.stdout);
        assert!(said.contains(&format!("{name}.lsc: lowers")), "{name}: {said}");
        let out = directory.join(name);
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .arg(&source)
            .arg("-o")
            .arg(&out)
            .checked_output();
        succeeded(&format!("lsc --dev {name}"), &built);
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            let ran = Command::new(&out).checked_output();
            assert_eq!(ran.status.code(), Some(1), "{name}: {:?}", ran.status);
            let stderr = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(before_trace(&stderr), expected_stderr, "{name}: {stderr}");
        }
    }
}

/// Every Linux and arm64 macOS program runs `main` on the scheduler's
/// stack segments (compiler/lsc/units.lsc, `schedulesEveryProgram`;
/// macOS too), which this checks with no QEMU and no Mac:
/// `--lower --target` of a program that starts no task lists the
/// scheduler's start among the runtime calls its code makes for
/// `x86_64-linux`, `arm64-linux` and `arm64-macos`.
#[test]
fn lsc_schedules_every_program_for_each_target() {
    let name = "hello-scheduled";
    let directory = scratch("scheduled-targets");
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(&source, "fn main[log]():\n  print(\"hello\")\n").unwrap();
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let lowered = Command::new(lsc_bound())
            .current_dir(root())
            .args(["--lower", "--target", target])
            .arg(&source)
            .checked_output();
        succeeded(&format!("lsc --lower --target {target} {name}"), &lowered);
        let said = String::from_utf8_lossy(&lowered.stdout);
        assert!(said.contains(&format!("{name}.lsc: lowers")), "{target}: {said}");
        let prefix = format!("{name}.lsc: calls");
        let calls =
            said.lines().find(|line| line.contains(&prefix)).unwrap_or_else(|| panic!("{target}: {said}"));
        let symbols: Vec<&str> = calls.split_whitespace().collect();
        assert!(symbols.contains(&"lsc_scheduler_run"), "{target}: {said}");
    }
}

/// N5's path has no scheduler, so lsc never takes it for Linux or arm64
/// macOS, where every program is scheduled (compiler/lsc/main.lsc,
/// `compile`; macOS too): a program whose typed path has
/// no code yet, here an `int128` to a float, is refused for each with the
/// typed path's error at its place, and writes no file, rather than
/// building with `main` on the operating system's stack.
#[test]
fn lsc_takes_no_n5_path_for_any_native_target() {
    let name = "no-n5";
    let directory = scratch("refused");
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(&source, "fn main[log]():\n  print(0.to(int128, wrap).to(float64) == 0.to(float64))\n")
        .unwrap();
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let out = directory.join(format!("{name}-{target}"));
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .args(["--target", target])
            .arg(&source)
            .arg("-o")
            .arg(&out)
            .checked_output();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(!built.status.success(), "lsc built {name} for {target}");
        assert!(
            before_trace(&stderr).ends_with(&format!(
                "{name}.lsc:2:27: error: lsc has no `int128` to a float yet [lsc gap]\n"
            )),
            "{target}: {stderr}"
        );
        assert!(!stderr.contains("N5"), "{target}: N5's path ran: {stderr}");
        assert!(!out.exists(), "lsc wrote {}", out.display());
    }
}

/// `stderr` up to the trace of the error that lsc's `main` passes up, its
/// first `  at` line (L3.3), whose places are in lsc's own source. The
/// rest must be trace lines only.
fn before_trace(stderr: &str) -> &str {
    let Some(at) = stderr.find("\n  at ") else { return stderr };
    let place = |line: &str| line.starts_with("  at ") && line.ends_with(')');
    let more = |line: &str| line.starts_with("  ... ") && line.ends_with(" more");
    let trace = &stderr[at + 1..];
    assert!(trace.lines().all(|line| place(line) || more(line)), "standard error after the trace: {stderr}");
    &stderr[..=at]
}

/// The other way to N5's path, where N7's checker stands aside: a Linux
/// build of a program with a changing method on a field of a binding that a
/// test narrowed from a union holding an error family, which the checker
/// stands aside at (compiler/lsc/typer.lsc, `placeReceiver`;
/// `lsc_stands_aside_at_changes_through_a_family_narrowed_binding`), stops
/// at that aside, with lsc's `stands aside` line and no N5
/// message, and writes no file; a build that went on to N5's path would end
/// in N5's refusal instead (compiler/lsc/main.lsc, `compile`). No
/// program of tests/programs makes the checker stand aside since it checks
/// a struct test of a type parameter, and `build.get`, this test's
/// source until lsc checked it, no longer does. Where lsc builds
/// this call, write another source that it stands aside at.
#[test]
fn lsc_stands_aside_with_no_n5_path_for_linux() {
    let name = "narrowed";
    let directory = scratch("refused");
    let source = directory.join(format!("{name}.lsc"));
    std::fs::write(&source, FAMILY_NARROWED_GROW).unwrap();
    for target in ["x86_64-linux", "arm64-linux"] {
        let out = directory.join(format!("{name}-{target}"));
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .args(["--target", target])
            .arg(&source)
            .arg("-o")
            .arg(&out)
            .checked_output();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(!built.status.success(), "lsc built {name} for {target}");
        assert!(stderr.contains(": error: lsc stands aside: "), "{target}: {stderr}");
        assert!(!stderr.contains("N5"), "{target}: N5's path ran: {stderr}");
        assert!(!out.exists(), "lsc wrote {}", out.display());
    }
}

/// lsc compiles `source` to `out` for `target` with `--scheduled`: the
/// tasks unit's scheduler runs `main` as its first task, after the
/// runtime's start, and the program's functions check their stack
/// (compiler/lsc/units.lsc, `linkWithUnits`). It takes the program's
/// `// build:` flags after `--scheduled`, as lsc takes them.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn lsc_build_scheduled(target: &str, source: &Path, out: &Path) {
    let output = Command::new(lsc_bound())
        .current_dir(root())
        .arg("--scheduled")
        .args(build_flags(source))
        .args(["--target", target])
        .arg(source)
        .arg("-o")
        .arg(out)
        .checked_output();
    succeeded(&format!("lsc --scheduled --target {target} {}", source.display()), &output);
}

/// L3.5: lsc2 checks and builds the registered cleanups as lsc does
/// (`fs.removeOnExit`, `p.stopOnExit()`, `now c.cancel()` and the type
/// `Cleanup`): natively on Linux and arm64 macOS, where the core unit keeps
/// the list (runtime/cleanups.lsc), and on node, whose runtime keeps it,
/// for a union that holds a `Cleanup` too. tests/cleanups.rs and
/// tests/cleanups_node.rs run them under `LSC_TEST_COMPILER`;
/// tests/errors/cleanup-*.lsc hold the checker's errors. A build for macOS
/// was once refused: each case now builds for `arm64-macos`
/// too, a Mach-O. Its comparison of each node module with lsc's, byte for
/// byte, went with the Rust lsc.
#[test]
fn lsc_checks_and_builds_registered_cleanups() {
    let directory = scratch("cleanups");
    let lsc_dir = directory.join("lsc");
    std::fs::create_dir_all(&lsc_dir).unwrap();
    let cases = [
        (
            "cleanups",
            "fn main[fs.write, proc]() -> null | IoError:\n  c = fs.removeOnExit(\"/tmp/lsc-cleanup\")!\n  p <= proc.start(\"/bin/sleep\", args: [\"10\"])\n  stop = p!.stopOnExit()\n  now c.cancel()\n  now stop.cancel()\n  null\n",
        ),
        (
            "stop",
            "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/sleep\", args: [\"10\"])\n  stop: Cleanup = p!.stopOnExit()\n  null\n",
        ),
        ("cancel", "fn drop(c: Cleanup):\n  now c.cancel()\n\nfn main(): pass\n"),
        (
            "narrowed",
            "fn register[fs.write](path: str) -> Cleanup | IoError:\n  fs.removeOnExit(path)\n\nfn main[fs]() -> null | IoError:\n  c <= register[fs.under(\"/tmp\")](\"/tmp/lsc-cleanup\")!\n  null\n",
        ),
        // A union that holds a `Cleanup`: node tests it with `$isCleanup`.
        (
            "union",
            "fn held(c: Cleanup | IoError) -> bool:\n  c is Cleanup\n\nfn main[fs.write]():\n  r = fs.removeOnExit(\"/tmp/lsc-cleanup\")\n  _ = held(r)\n",
        ),
        // A registration in a service method and in a function.
        (
            "service",
            "service Keeper:\n  let n = 0\n\n  fn keep[fs.write](path: str) -> Cleanup | IoError:\n    fs.removeOnExit(path)\n\nfn register[fs.write](path: str) -> Cleanup | IoError:\n  fs.removeOnExit(path)\n\nfn main[fs, task]() -> null | IoError:\n  c <= register[fs.under(\"/tmp\")](\"/tmp/lsc-cleanup\")!\n  null\n",
        ),
        // A registration in a service field's initializer, and one in a
        // call's receiver and arguments.
        (
            "initializer",
            "service Keeper:\n  let ps: List<Process> = []\n  let cs = ps.map(p => p.stopOnExit())\n\nfn main(): pass\n",
        ),
        (
            "nested",
            "fn choose(p: Process, c: Cleanup) -> Process: p\n\nfn main[proc]() -> null | IoError:\n  started <= proc.start(\"/bin/sleep\", args: [\"10\"])\n  p = started!\n  stop = choose(p, p.stopOnExit()).stopOnExit()\n  null\n",
        ),
    ];
    for (name, text) in cases {
        let source = directory.join(format!("{name}.lsc"));
        std::fs::write(&source, text).unwrap();
        let checked = Command::new(lsc_bound())
            .current_dir(root())
            .args(["check", "--dev"])
            .arg(&source)
            .checked_output();
        succeeded(&format!("lsc check {name}"), &checked);
        assert!(checked.stdout.is_empty(), "{name}: {}", String::from_utf8_lossy(&checked.stdout));
        // A native build for this host.
        let out = directory.join(name);
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .arg(&source)
            .arg("-o")
            .arg(&out)
            .checked_output();
        succeeded(&format!("lsc {name}"), &built);
        assert!(out.exists(), "lsc wrote no {}", out.display());
        // And for macOS, from any host: a 64-bit Mach-O (MH_MAGIC_64).
        let mac = directory.join(format!("{name}-macos"));
        let built = Command::new(lsc_bound())
            .current_dir(root())
            .arg("--dev")
            .args(["--target", "arm64-macos"])
            .arg(&source)
            .arg("-o")
            .arg(&mac)
            .checked_output();
        succeeded(&format!("lsc --target arm64-macos {name}"), &built);
        let bytes = std::fs::read(&mac).unwrap();
        assert_eq!(bytes.get(..4), Some(&[0xcf, 0xfa, 0xed, 0xfe][..]), "{name}: not a Mach-O");
        // The node target takes no service method that holds a capability
        // yet, as lsc's does not.
        if name == "service" {
            continue;
        }
        let ours = Command::new(lsc_bound())
            .current_dir(root())
            .args(["--target", "node", "--main"])
            .arg(&source)
            .arg("-o")
            .arg(lsc_dir.join(format!("{name}.mjs")))
            .checked_output();
        succeeded(&format!("lsc --target node {name}"), &ours);
        let got = std::fs::read(lsc_dir.join(format!("{name}.mjs"))).unwrap();
        if name == "union" {
            let module = String::from_utf8_lossy(&got);
            assert!(module.contains("$isCleanup("), "union: the module tests no `$isCleanup`");
        }
    }
}

/// lsc's checked entries test the stack in place
/// (compiler/lsc/stacks.lsc, `codegen.StackCheck`), where the Rust lsc's
/// call the tasks unit's `lsc.tasks.stack_fits`, so they read a worker's
/// stack limit at an offset of their own, stacks.lsc's `workerLimit`. It is
/// the offset that runtime/tasks.lsc's list of layouts gives a worker's
/// stack limit, which `setStackLimit` writes and `stackFits` reads.
#[test]
fn lsc_checked_entries_read_the_stack_limit_where_the_tasks_unit_keeps_it() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
    let stacks = read("compiler/lsc/stacks.lsc");
    let ours: u64 = stacks
        .split_once("fn workerLimit() -> int:\n")
        .and_then(|(_, rest)| rest.lines().next())
        .and_then(|line| line.trim().parse().ok())
        .expect("compiler/lsc/stacks.lsc's `workerLimit` returns a number on its next line");
    let tasks = read("runtime/tasks.lsc");
    let layouts = tasks
        .lines()
        .skip_while(|line| comments::directive(line, " Layouts,").is_none())
        .map_while(|line| comments::comment_body(line).filter(|body| !body.is_empty()))
        .map(|body| body.trim_start_matches('/').trim())
        .collect::<Vec<_>>()
        .join(" ");
    let before = layouts.split_once(" its stack limit").map(|(before, _)| before);
    let layout =
        before.and_then(|before| before.rsplit(' ').next()).and_then(|word| word.parse::<u64>().ok());
    assert_eq!(layout, Some(ours), "runtime/tasks.lsc's layouts: {layouts}");
    // The reserve below the limit, which stacks.lsc counts a slow path
    // against: the same number in both.
    let reserve = |text: &str, head: &str| -> Option<u64> {
        text.split_once(head).and_then(|(_, rest)| rest.lines().next()).and_then(|l| l.trim().parse().ok())
    };
    assert_eq!(
        reserve(&stacks, "fn stackReserve() -> int:\n"),
        reserve(&tasks, "fn stackReserve() -> uint64:\n"),
        "compiler/lsc/stacks.lsc's and runtime/tasks.lsc's `stackReserve`"
    );
    assert!(reserve(&stacks, "fn stackReserve() -> int:\n").is_some(), "stacks.lsc's `stackReserve`");
    for (what, text) in [
        ("setStackLimit", format!("worker.offset({ours}).storeAligned(uint64, limit)")),
        ("stackFits", format!("limit = rt.address(worker_word).offset({ours}).loadAligned(uint64)")),
    ] {
        assert!(tasks.contains(&text), "runtime/tasks.lsc's `{what}` has no `{text}`");
    }
}

/// Where a function whose address is taken runs, as the review of
/// the stack-bounds-through-addresses design
/// found it. A call through an address adds nothing to a checked
/// entry's bound (compiler/lsc/stacks.lsc), so a function that runs in
/// place on a task's segment needs an entry of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Runs {
    /// In place on a task's segment, through its own checked entry:
    /// stacks.lsc's `checkedCallbacks`.
    Entry,
    /// A function lsc made, or a program's own, which has an entry.
    Made,
    /// A worker's or an I/O thread's own stack, or in place on a thread
    /// that runs no task, where the limit is 0 or there is no worker:
    /// `systemCall`, `workerCall`, `park`, a request's attempt, a poll.
    OffSegment,
    /// The first frame on a new segment: a task's start, or an entry's
    /// adapter, which `lsc_stack_call` runs.
    SegmentTop,
    /// A thread's, a child process's or the program's start.
    Thread,
    /// A signal handler or its restorer.
    Signal,
    /// The scheduler's or the heap's stop, on the scheduler's or a
    /// worker's own stack.
    Stop,
    /// Only tested for null, then called directly, so the caller's bound
    /// counts it.
    Weak,
    /// An op copied with its callee moved, not a new address.
    Moved,
    /// A unit's `rt.function(X)` or `rt.drop(X)`, which `ADDRESS_TAKEN`
    /// lists by X.
    Unit,
}

use Runs::*;

/// Each function that runtime/ and lsc's own unit (lower_io.lsc) take the
/// address of with `rt.function(X)`, or name as a drop callback with
/// `rt.drop(X)`, by file and X, and where it runs.
const ADDRESS_TAKEN: &[(&str, &str, Runs)] = &[
    // lsc's own unit's routed print and log writes: a
    // line's wait and a log's bytes on an I/O thread (`lsc_system_call`).
    ("compiler/lsc/lower_io.lsc", "bytesWaitWork", OffSegment),
    ("compiler/lsc/lower_io.lsc", "capDrop", Entry),
    ("compiler/lsc/lower_io.lsc", "lineWaitWork", OffSegment),
    // Scrub-on-write's writers, which the scrub's choke point, release and
    // fatal path call (runtime/scrub.lsc; the scrub design):
    // lsc's own unit's in a program with no tasks; the print unit's on an
    // I/O thread, a system stack or a thread of the runtime's own (a
    // line's wait, `main`'s report through `lsc_main_error`, a stop, the
    // scheduler's lines).
    ("compiler/lsc/lower_io.lsc", "writeCode", OffSegment),
    // The SHA-256 kill switch's read on arm64 macOS (`switchValue`):
    // `getenv` is only tested for null (a scheduled program's is the weak
    // null function), then called directly, as linux.lsc's is.
    ("runtime/bytes.lsc", "libraryEnvironmentValue", Weak),
    // `proc.exec`'s retry of a failed read's restore, which the process
    // start (`execNow`) calls on the request's own stack.
    ("runtime/capabilities.lsc", "secretExecRestore", OffSegment),
    ("runtime/capabilities.lsc", "secretSignal", Signal),
    ("runtime/capabilities.lsc", "secretStop", Stop),
    ("runtime/capabilities.lsc", "signalReturn", Signal),
    ("runtime/capabilities.lsc", "takeOverSignal", OffSegment),
    ("runtime/channels.lsc", "channelDrop", Entry),
    ("runtime/cleanups.lsc", "abortHook", Stop),
    ("runtime/cleanups.lsc", "abortRun", OffSegment),
    // An abort's run (`workerCall`) or the signal thread's.
    ("runtime/cleanups.lsc", "boundedPiece", OffSegment),
    ("runtime/cleanups.lsc", "catchHandler", Signal),
    ("runtime/cleanups.lsc", "catchMain", Thread),
    // Scrub-on-write's lazy start of the cleanup thread, which the scrub's
    // `catchStart` calls through its hook from the choke point's `take`
    // and `ensureOwed` (on a system stack or an I/O thread, as the
    // writers) and from a secret read's request.
    ("runtime/cleanups.lsc", "catchStartLazy", OffSegment),
    ("runtime/cleanups.lsc", "removeRegister", OffSegment),
    ("runtime/darwin.lsc", "signalTrampoline", Signal),
    ("runtime/darwin.lsc", "threadStart", Thread),
    ("runtime/environment.lsc", "dropStrings", Entry),
    ("runtime/file-locks.lsc", "closeWork", OffSegment),
    ("runtime/file-locks.lsc", "heldWork", OffSegment),
    ("runtime/file-locks.lsc", "lockDrop", Entry),
    ("runtime/file-locks.lsc", "openWork", OffSegment),
    ("runtime/file-locks.lsc", "readWork", OffSegment),
    ("runtime/file-locks.lsc", "releaseNow", OffSegment),
    ("runtime/file-locks.lsc", "writeWork", OffSegment),
    ("runtime/files.lsc", "atWork", OffSegment),
    ("runtime/files.lsc", "beneathWork", OffSegment),
    ("runtime/files.lsc", "closeResultWork", OffSegment),
    ("runtime/files.lsc", "closeWork", OffSegment),
    ("runtime/files.lsc", "directReadWork", OffSegment),
    ("runtime/files.lsc", "lockDirectWork", OffSegment),
    ("runtime/files.lsc", "logDirectWrites", Stop),
    ("runtime/files.lsc", "plainWriteWork", OffSegment),
    ("runtime/files.lsc", "chmodWork", OffSegment),
    ("runtime/files.lsc", "dirSyncWork", OffSegment),
    ("runtime/files.lsc", "flockWork", OffSegment),
    ("runtime/files.lsc", "handleDrop", Entry),
    ("runtime/files.lsc", "listWork", OffSegment),
    ("runtime/files.lsc", "lockWork", OffSegment),
    ("runtime/files.lsc", "madeWork", OffSegment),
    ("runtime/files.lsc", "makeDirWork", OffSegment),
    ("runtime/files.lsc", "modifiedWork", OffSegment),
    ("runtime/files.lsc", "openWork", OffSegment),
    ("runtime/files.lsc", "readLinkWork", OffSegment),
    ("runtime/files.lsc", "readWork", OffSegment),
    ("runtime/files.lsc", "removeDirWork", OffSegment),
    ("runtime/files.lsc", "removeWork", OffSegment),
    ("runtime/files.lsc", "renameWork", OffSegment),
    ("runtime/files.lsc", "statAtWork", OffSegment),
    ("runtime/files.lsc", "statusWork", OffSegment),
    ("runtime/files.lsc", "syncDirWork", OffSegment),
    ("runtime/files.lsc", "syncWork", OffSegment),
    ("runtime/files.lsc", "truncateWork", OffSegment),
    ("runtime/files.lsc", "tryCloseResultWork", OffSegment),
    ("runtime/files.lsc", "tryCloseWork", OffSegment),
    ("runtime/files.lsc", "unknownCloseWork", OffSegment),
    ("runtime/files.lsc", "writeWork", OffSegment),
    ("runtime/heap.lsc", "flushAll", Weak),
    ("runtime/io.lsc", "aclStatsCall", OffSegment),
    ("runtime/io.lsc", "attachCall", OffSegment),
    ("runtime/io.lsc", "attachChildCall", OffSegment),
    ("runtime/io.lsc", "attachPeerCall", OffSegment),
    ("runtime/io.lsc", "chmodCall", OffSegment),
    ("runtime/io.lsc", "chownCall", OffSegment),
    ("runtime/io.lsc", "copyFileCall", OffSegment),
    ("runtime/io.lsc", "cpuQuotaCall", OffSegment),
    ("runtime/io.lsc", "diskStatsCall", OffSegment),
    ("runtime/io.lsc", "dropNames", Entry),
    ("runtime/io.lsc", "executableCall", OffSegment),
    // args.executableIdentity(), on `systemCall`'s stack; on macOS it also
    // takes its own address, only as a number, to ask proc_info for the
    // region of the program's code (never called through it).
    ("runtime/io.lsc", "executableIdentityCall", OffSegment),
    ("runtime/io.lsc", "factCall", OffSegment),
    ("runtime/io.lsc", "fifoCall", OffSegment),
    ("runtime/io.lsc", "heldAliveCall", OffSegment),
    ("runtime/io.lsc", "hostReadCall", OffSegment),
    ("runtime/io.lsc", "infoCall", OffSegment),
    ("runtime/io.lsc", "listRestCall", OffSegment),
    ("runtime/io.lsc", "listSmallCall", OffSegment),
    ("runtime/io.lsc", "mainErrorCall", OffSegment),
    ("runtime/io.lsc", "makeDirectoryCall", OffSegment),
    ("runtime/io.lsc", "makeDirsCall", OffSegment),
    ("runtime/io.lsc", "modifiedCall", OffSegment),
    ("runtime/io.lsc", "narrowingPinCall", OffSegment),
    ("runtime/io.lsc", "osReadCall", OffSegment),
    ("runtime/io.lsc", "readBytesCall", OffSegment),
    ("runtime/io.lsc", "readLinkCall", OffSegment),
    ("runtime/io.lsc", "realPathCall", OffSegment),
    ("runtime/io.lsc", "removeCall", OffSegment),
    ("runtime/io.lsc", "removeDirectoryCall", OffSegment),
    ("runtime/io.lsc", "removeTreeCall", OffSegment),
    ("runtime/io.lsc", "renameCall", OffSegment),
    ("runtime/io.lsc", "residentCall", OffSegment),
    ("runtime/io.lsc", "sessionNameCall", OffSegment),
    ("runtime/io.lsc", "signalHeldCall", OffSegment),
    ("runtime/io.lsc", "signalHeldGroupCall", OffSegment),
    ("runtime/io.lsc", "symlinkCall", OffSegment),
    ("runtime/io.lsc", "linkCall", OffSegment),
    ("runtime/io.lsc", "temporaryCall", OffSegment),
    ("runtime/io.lsc", "userNameCall", OffSegment),
    ("runtime/io.lsc", "writeAtomicCall", OffSegment),
    ("runtime/io.lsc", "writeFileCall", OffSegment),
    ("runtime/keychain.lsc", "keychainMain", Thread),
    ("runtime/keychain.lsc", "leave", OffSegment),
    ("runtime/keychain.lsc", "submit", OffSegment),
    ("runtime/linux.lsc", "libraryAuxiliaryValue", Weak),
    ("runtime/linux.lsc", "libraryClock", Weak),
    ("runtime/linux.lsc", "libraryEnvironmentValue", Weak),
    ("runtime/linux.lsc", "libraryThreadCreate", Weak),
    ("runtime/linux.lsc", "libraryThreadJoin", Weak),
    ("runtime/linux.lsc", "libraryThreadStart", Thread),
    ("runtime/linux.lsc", "threadStart", Thread),
    ("runtime/maps.lsc", "dropMap", Entry),
    // A short line's scrubbed try, which `lineTry` runs on the CPU
    // worker's own stack (`lsc_system_call_worker`), so the scrub runs off
    // the task's segment.
    ("runtime/print.lsc", "scrubTryWork", OffSegment),
    // The scrub's writer, which the choke point calls through its address
    // (scrub-on-write, the scrub design), and the scrub runs off a
    // task's segment.
    ("runtime/print.lsc", "writeCode", OffSegment),
    // A containment's release (through `workerCall`
    // in `processDrop`), its kill (`workerCall`) and its wait's attempt
    // (the readiness thread, or `submit` on a system stack).
    ("runtime/processes.lsc", "containRelease", OffSegment),
    // The extra pipe table's release runs in place on its owning task's
    // segment, so it needs the checked callback entry too.
    ("runtime/processes.lsc", "extraPipesDrop", Entry),
    ("runtime/processes.lsc", "flushStreams", Weak),
    // `proc.fork()`'s hold, release and fork, which the supervisor calls
    // through the core's packet (runtime/tasks.lsc, `forkServe`) on the
    // main thread's own stack, which runs no task.
    ("runtime/processes.lsc", "forkCall", OffSegment),
    ("runtime/processes.lsc", "forkHold", OffSegment),
    ("runtime/processes.lsc", "forkRelease", OffSegment),
    // `p.groupSize()`'s count (`workerCall`).
    ("runtime/processes.lsc", "groupSizeCall", OffSegment),
    ("runtime/processes.lsc", "killCall", OffSegment),
    ("runtime/processes.lsc", "killGroupCall", OffSegment),
    // Darwin tracked containment's dedicated native thread.
    ("runtime/processes.lsc", "macContainReaperMain", Thread),
    // A tree wait opens, checks and closes its private wake pipe through
    // workerCall, which runs on the worker's system stack, not a task's
    // segment. Its readiness attempt runs in submit (park's system-stack
    // callback) or on the readiness thread, like treeAttempt below.
    ("runtime/processes.lsc", "macTreeWaitCheck", OffSegment),
    ("runtime/processes.lsc", "macTreeWaitClose", OffSegment),
    ("runtime/processes.lsc", "macTreeWaitOpen", OffSegment),
    ("runtime/processes.lsc", "macTreeWaitReady", OffSegment),
    ("runtime/processes.lsc", "processDrop", Entry),
    ("runtime/processes.lsc", "sendSignalCall", OffSegment),
    ("runtime/processes.lsc", "spawnChild", Thread),
    ("runtime/processes.lsc", "startCall", OffSegment),
    // The tie thread of a `tied:` start.
    ("runtime/processes.lsc", "tieMain", Thread),
    ("runtime/processes.lsc", "treeAttempt", OffSegment),
    ("runtime/processes.lsc", "treeKillCall", OffSegment),
    ("runtime/processes.lsc", "tryWaitCall", OffSegment),
    ("runtime/processes.lsc", "waitAttempt", OffSegment),
    // The registered set's scan, which the scrub calls where its writers
    // run (above).
    ("runtime/secrets.lsc", "scanForDescriptor", OffSegment),
    // A Stream write's or flush's owed output, filled where its attempt
    // runs (the readiness thread, or `submit` on a system stack).
    ("runtime/scrub.lsc", "owe", OffSegment),
    ("runtime/services.lsc", "channelClose", Entry),
    ("runtime/services.lsc", "handleDrop", Entry),
    ("runtime/services.lsc", "packetDrop", Entry),
    ("runtime/services.lsc", "run", SegmentTop),
    ("runtime/services.lsc", "runnerDrop", Entry),
    ("runtime/signals.lsc", "captureHandler", Signal),
    ("runtime/signals.lsc", "intCapture", OffSegment),
    ("runtime/signals.lsc", "quitCapture", OffSegment),
    ("runtime/signals.lsc", "signalAttempt", OffSegment),
    // A select's signal give-back, on the worker's stack
    // (`workerCall`).
    ("runtime/signals.lsc", "signalGiveBack", OffSegment),
    ("runtime/signals.lsc", "signalMain", Thread),
    ("runtime/signals.lsc", "signalReturn", Signal),
    ("runtime/signals.lsc", "signalStop", OffSegment),
    ("runtime/signals.lsc", "terminalFilter", Signal),
    ("runtime/start.lsc", "run", Thread),
    // The exit status's work with the scrub on (`lsc_system_call`, on an
    // I/O thread; off, `statusOf` runs in place), and the writers of the
    // exit's releases and the stdio note, on that thread's stack.
    ("runtime/stdio-status.lsc", "exitCall", OffSegment),
    ("runtime/stdio-status.lsc", "exitCode", OffSegment),
    ("runtime/stdio-status.lsc", "quietCode", OffSegment),
    // A release during the run (`lsc_system_call`; the signal thread
    // calls `releaseWithin` itself), and its deadline's writer there.
    ("runtime/stdio-status.lsc", "deadlineCode", OffSegment),
    ("runtime/stdio-status.lsc", "releaseCall", OffSegment),
    ("runtime/stdio-status.lsc", "releaseExecCall", OffSegment),
    ("runtime/stdio-status.lsc", "releaseOneCall", OffSegment),
    ("runtime/stdio-status.lsc", "releaseStartCall", OffSegment),
    ("runtime/streams.lsc", "acceptAttempt", OffSegment),
    ("runtime/streams.lsc", "closeCall", OffSegment),
    ("runtime/streams.lsc", "connectAttempt", OffSegment),
    ("runtime/streams.lsc", "dropCloseCall", OffSegment),
    // A named FIFO's read or write on macOS, tried on each readiness pass.
    ("runtime/streams.lsc", "fifoEndAttempt", OffSegment),
    ("runtime/streams.lsc", "fifoFirstAttempt", OffSegment),
    ("runtime/streams.lsc", "fifoWriteEndAttempt", OffSegment),
    ("runtime/streams.lsc", "handleDrop", Entry),
    // The I/O lock's hold test thread (`holdTestStart`), only in a
    // build with the test-only `--test-clock-hook` and LSC_TEST_HOLD_IO set.
    ("runtime/streams.lsc", "holdTestMain", Thread),
    // An idle CPU worker's wait on the readiness set
    // and its finish, through runtime/tasks.lsc's hooks (`idlePoll`), on
    // the worker's own stack in `workerMain`, never a task's segment.
    ("runtime/streams.lsc", "idleFinish", OffSegment),
    ("runtime/streams.lsc", "idleWait", OffSegment),
    ("runtime/streams.lsc", "inheritedCall", OffSegment),
    // `l.port()`'s getsockname under the I/O lock (`listenerPort`).
    ("runtime/streams.lsc", "listenerPortCall", OffSegment),
    ("runtime/streams.lsc", "peerCall", OffSegment),
    ("runtime/streams.lsc", "peerAddressCall", OffSegment),
    ("runtime/streams.lsc", "pollAttempt", OffSegment),
    ("runtime/streams.lsc", "pollStopAttempt", OffSegment),
    ("runtime/streams.lsc", "readAttempt", OffSegment),
    ("runtime/streams.lsc", "readinessMain", Thread),
    ("runtime/streams.lsc", "readyAttempt", OffSegment),
    ("runtime/streams.lsc", "shutdown", Stop),
    ("runtime/streams.lsc", "sleepAttempt", OffSegment),
    ("runtime/streams.lsc", "sleepWarn", OffSegment),
    ("runtime/streams.lsc", "sleepWarnMain", Thread),
    ("runtime/streams.lsc", "socketCleanup", OffSegment),
    ("runtime/streams.lsc", "stdioCall", OffSegment),
    ("runtime/streams.lsc", "stdioInheritedCall", OffSegment),
    ("runtime/streams.lsc", "stdioRestore", Stop),
    // The stop test's thread (`stopTestStart`), only in a build with
    // the test-only `--test-clock-hook` and with LSC_TEST_STOP_SUBMIT set.
    ("runtime/streams.lsc", "stopTestMain", Thread),
    // A stop request's nudge (runtime/tasks.lsc, `stopNudge`), in place on
    // the cancelling task's segment.
    ("runtime/streams.lsc", "stopWake", Entry),
    ("runtime/streams.lsc", "submit", OffSegment),
    ("runtime/streams.lsc", "tcpListener", OffSegment),
    ("runtime/streams.lsc", "tcpNext", OffSegment),
    ("runtime/streams.lsc", "tcpNextWithin", OffSegment),
    ("runtime/streams.lsc", "tcpResolve", OffSegment),
    ("runtime/streams.lsc", "tcpResolveWithin", OffSegment),
    ("runtime/streams.lsc", "udpCall", OffSegment),
    ("runtime/streams.lsc", "unixCall", OffSegment),
    ("runtime/streams.lsc", "unixCallWithin", OffSegment),
    ("runtime/streams.lsc", "unixRetry", OffSegment),
    ("runtime/streams.lsc", "unixTick", OffSegment),
    ("runtime/streams.lsc", "unlinkClosed", OffSegment),
    // `sleepWarnMain`'s writer through the scrub, on its own thread.
    ("runtime/streams.lsc", "warnCode", OffSegment),
    ("runtime/streams.lsc", "writeAttempt", OffSegment),
    ("runtime/streams.lsc", "writeWithoutWait", OffSegment),
    ("runtime/strings.lsc", "dropStrings", Entry),
    ("runtime/tasks.lsc", "event", Entry),
    // `proc.fork()`'s park callback (`taskPark`), on the worker's own
    // stack after the task left its segment (`suspend`'s action 5).
    ("runtime/tasks.lsc", "forkAsk", OffSegment),
    ("runtime/tasks.lsc", "ioMain", Thread),
    ("runtime/tasks.lsc", "secondaryEntry", Thread),
    ("runtime/tasks.lsc", "serviceFinished", Stop),
    ("runtime/tasks.lsc", "servicesShutdown", Stop),
    // A segment call's take and give-back of a segment, on the
    // worker's own stack through `workerCallRun`, with no task and limit 0.
    ("runtime/tasks.lsc", "stackSegmentGiveCall", OffSegment),
    ("runtime/tasks.lsc", "stackSegmentTakeCall", OffSegment),
    // The reserve check's fill and scan (LSC_STACK_RESERVE_CHECK),
    // on the worker's own stack through `workerCallRun`, as the take is.
    ("runtime/tasks.lsc", "stackReserveCheckCall", OffSegment),
    ("runtime/tasks.lsc", "stackReserveFillCall", OffSegment),
    ("runtime/tasks.lsc", "stackStopRequest", OffSegment),
    ("runtime/tasks.lsc", "stopRequest", OffSegment),
    ("runtime/tasks.lsc", "taskDrop", Entry),
    ("runtime/tasks.lsc", "taskJoin", Entry),
    ("runtime/tasks.lsc", "taskStart", SegmentTop),
    ("runtime/tasks.lsc", "workerMain", Thread),
    ("runtime/watch.lsc", "closePoll", OffSegment),
    // A select's Watch give-back's test-hook line, on a system
    // stack (`systemCall`).
    ("runtime/watch.lsc", "giveBackNote", OffSegment),
    ("runtime/watch.lsc", "nextPoll", OffSegment),
    ("runtime/watch.lsc", "releasePoll", OffSegment),
    ("runtime/watch.lsc", "requeuePoll", OffSegment),
    ("runtime/watch.lsc", "settleCall", OffSegment),
    ("runtime/watch.lsc", "startCall", OffSegment),
    // A select's Watch look that a stop ended: its test-hook line.
    ("runtime/watch.lsc", "stopNote", OffSegment),
    ("runtime/watch.lsc", "watchDrop", Entry),
];

/// Each `codegen.FuncAddr` and `codegen.DropIndex` of compiler/lsc, by file
/// and the text of its callee, and where the function runs.
const LSC_ADDRESSES: &[(&str, &str, Runs)] = &[
    // The heap's stop (`stopSiteOps`) takes the addresses of the
    // program's first function and of `alloc` only to bound its search for
    // a marker; it never calls them.
    ("heap.lsc", "alloc", Made),
    ("heap.lsc", "place.first", Made),
    // The program's table of drop functions (`fillOps`) takes the address
    // of each function a `codegen.DropIndex` names, which is listed by its
    // own site with where it runs.
    ("drop_table.lsc", "table.functions.get(k) ?: 0", Moved),
    // A planted bug's list of Strings (`plantedList`, `--plant-heap-bug`)
    // takes the made `drops.String`, as lower_lists.lsc's `setDrops` does.
    ("checked_heap.lsc", "madeFunction(mut l, \"drops\", tyString())", Made),
    ("heap.lsc", "root", SegmentTop),
    // Bare metal's `lsc.entry` hands the scheduler `osMain`'s root task,
    // as heap.lsc's start hands it `main`'s (bare.lsc, `bareEntryOps`).
    ("bare.lsc", "root", SegmentTop),
    // A unit's address of a boot-stub routine, moved to the stub's place
    // (bare.lsc, `bareStubLinked`).
    ("bare.lsc", "base.add(stubPlace(op.callee), saturate)", Moved),
    // lsc's own unit's `ed25519KeyDrop`, a drop callback.
    ("lower_ed25519.lsc", "drop", Entry),
    // A system call's entry, which `lsc_system_call` runs on an I/O thread.
    ("lower_ed25519.lsc", "entry", OffSegment),
    // S2-05: a keychain call's entry, which the keychain unit's own thread
    // runs in place, a thread of libSystem's that runs no task; and a found
    // secret's release, which `lsc_system_call_worker` runs on the task's
    // worker (runtime/keychain.lsc).
    ("lower_keychain.lsc", "entry", OffSegment),
    ("lower_keychain.lsc", "release", OffSegment),
    ("lower_closures.lsc", "index", Made),
    ("lower_closures.lsc", "madeFunction(mut l, \"closure.drops\", id)", Made),
    // A secret buffer's drop, which zeroes it before it is freed.
    ("lower_crypto.lsc", "madeFunction(mut l, \"crypto.secret\", tyBytes())", Made),
    ("lower_equality.lsc", "step", Made),
    ("lower_families.lsc", "made_entry", Made),
    ("lower_families.lsc", "madeFunction(mut l, \"family.report\", member)", Made),
    ("lower_families.lsc", "madeFunction(mut l, \"show\", member)", Made),
    ("lower_generators.lsc", "made", Made),
    ("lower_generators.lsc", "madeEntry(mut l, \"iterator\", ty, item, -1)", Made),
    ("lower_generators.lsc", "madeFunction(mut l, \"generator\", index)", Made),
    ("lower_generators.lsc", "madeFunction(mut l, \"generator.drops\", index)", Made),
    ("lower_interfaces.lsc", "made_entry", Made),
    // Verify's copy of a kept run's address, placed where this build has
    // its callee before it is compared (`relocatedJob`): never emitted.
    ("lower_cache.lsc", "callee", Moved),
    // `stdio.readSecret`'s entry, lsc2's own unit's `lsc.own.read_secret`,
    // which `lsc_system_call` runs on an I/O thread.
    ("lower_io.lsc", "callee", OffSegment),
    ("lower_jobs.lsc", "placedFunction(relocatedFunction(op.callee, p), p)", Moved),
    ("lower_forms.lsc", "formFunc(names, mut slots, op.callee)", Moved),
    ("lower_forms.lsc", "funcs.get(op.callee) ?: return null", Moved),
    ("lower_lists.lsc", "madeFunction(mut l, \"drops\", element)", Made),
    ("lower_maps.lsc", "madeFunction(mut l, \"hash\", key)", Made),
    ("lower_maps.lsc", "madeFunction(mut l, \"keq\", key)", Made),
    ("lower_maps.lsc", "madeFunction(mut l, \"mapdrops\", ty)", Made),
    ("lower_runtime.lsc", "callee", Unit),
    // A select's Watch or signals arm's look, `lsc_watch_next_timeout` or
    // `lsc_signals_next_timeout`, which the channels unit's `selectTry`
    // calls in place: `watchNextTimeout` and `signalsNextTimeout` on
    // `checkedCallbacks`.
    ("lower_select.lsc", "callee", Entry),
    ("lower_services.lsc", "madeFunction(mut l, \"service\", callee)", Made),
    ("lower_services.lsc", "madeFunction(mut l, \"service.drops\", l.func)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"channel.drops\", element)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"parallel.pull\", id)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"parallel.run\", id)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"task.drop\", -1)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"task.drop\", dropped)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"task.run\", call)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"then.drop\", id)", Made),
    ("lower_tasks.lsc", "madeFunction(mut l, \"then.run\", id)", Made),
    ("stacks.lsc", "adapter", SegmentTop),
    ("units.lsc", "callee", Moved),
    ("units_cache.lsc", "takeInt(mut r)", Moved),
];

/// The drop arguments of an allocation that are neither `rt.null()` nor
/// `rt.drop(X)`, by file, call and argument, each with why it needs no
/// entry of its own.
const DROPS_PASSED: &[(&str, &str, &str, &str)] = &[
    (
        "runtime/maps.lsc",
        "rt.alloc",
        "if values != 0: valueDrop(map) else: keyDrop(map)",
        "a map's key or value drop: null, or a function lsc made, which has an entry",
    ),
    (
        "runtime/sequences.lsc",
        "rt.alloc",
        "drop",
        "a list's element drop: null, or a function lsc made, which has an entry",
    ),
    (
        "runtime/sequences.lsc",
        "rt.tryAlloc",
        "drop",
        "a list's element drop: null, or a function lsc made, which has an entry",
    ),
    ("runtime/tasks.lsc", "rt.alloc", "drop", "`stackAllocateRange`'s, which its callers pass"),
    ("runtime/tasks.lsc", "stackAllocateRange", "drop", "`stackAllocate`'s, which its callers pass"),
    ("runtime/tasks.lsc", "stackAllocate", "drop", "`taskAllocate`'s, which its callers pass"),
];

/// The calls that take a drop callback as their last argument.
const DROP_TAKERS: &[&str] =
    &["rt.alloc", "rt.tryAlloc", "taskAllocate", "stackAllocate", "stackAllocateRange"];

/// The runtime unit of runtime/ file `file`, as compiler/lsc/units.lsc's
/// `unitPaths` makes them, or lsc's own (`lsc.own`) for lower_io.lsc; a file of no
/// unit lsc links is a unit of its own.
fn unit_of(file: &str) -> String {
    if file == "compiler/lsc/lower_io.lsc" {
        return "lsc.own".to_string();
    }
    let stem = file.trim_start_matches("runtime/").trim_end_matches(".lsc");
    match stem {
        "strings" | "numbers" | "unicode-tables" => "strings",
        "linux" | "darwin" => "system",
        "streams" | "signals" | "processes" | "cleanups" => "core",
        other => other,
    }
    .to_string()
}

/// The files of `unit`, as `unit_of` names them.
fn unit_files(unit: &str) -> Vec<String> {
    match unit {
        "lsc.own" => vec!["compiler/lsc/lower_io.lsc".to_string()],
        "strings" => ["strings", "numbers", "unicode-tables"].map(|f| format!("runtime/{f}.lsc")).to_vec(),
        "system" => ["linux", "darwin"].map(|f| format!("runtime/{f}.lsc")).to_vec(),
        "core" => {
            ["streams", "signals", "processes", "cleanups"].map(|f| format!("runtime/{f}.lsc")).to_vec()
        }
        other => vec![format!("runtime/{other}.lsc")],
    }
}

/// The `.lsc` files of `directory` under the repository, by path from it,
/// sorted, leaving out its unit tests (`*.test.lsc` and `test_*.lsc`), which
/// no build of lsc or of a program holds: stacks.test.lsc's `FuncAddr`
/// is an op its tests make up, not an address lsc takes.
fn lsc_files(directory: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root().join(directory))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".lsc") && !name.ends_with(".test.lsc") && !name.starts_with("test_"))
        .map(|name| format!("{directory}/{name}"))
        .collect();
    out.sort();
    out
}

/// stacks.lsc's `checkedCallbacks`: each unit and function name.
fn checked_callbacks() -> Vec<(String, String)> {
    let stacks = std::fs::read_to_string(root().join("compiler/lsc/stacks.lsc")).unwrap();
    let (_, body) = stacks
        .split_once("fn checkedCallbacks() -> List<UnitFunction>:\n")
        .expect("compiler/lsc/stacks.lsc has `checkedCallbacks`");
    let listed: Vec<(String, String)> = body
        .lines()
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("UnitFunction(unit: \"")?;
            let (unit, rest) = rest.split_once("\", name: \"")?;
            let (name, _) = rest.split_once('"')?;
            Some((unit.to_string(), name.to_string()))
        })
        .collect();
    assert!(!listed.is_empty(), "compiler/lsc/stacks.lsc's `checkedCallbacks` lists nothing");
    listed
}

/// Each call `name(...)` in `text` that is not on a comment and not a
/// `fn name(` declaration: the line it starts on and its arguments' text.
/// `name` must not follow a name's character or a dot.
fn calls_in<'a>(text: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    let open = format!("{name}(");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find(&open) {
        let start = from + found;
        from = start + open.len();
        let before = &text[..start];
        if before.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
            continue;
        }
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let leading = &before[line_start..];
        if comments::before_comment(leading).len() < leading.len() || leading.trim_end().ends_with("fn") {
            continue;
        }
        let mut depth = 1;
        let mut end = None;
        for (at, c) in text[from..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(from + at);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.unwrap_or_else(|| panic!("`{open}` at byte {start} is never closed"));
        out.push((before.matches('\n').count() + 1, &text[from..end]));
    }
    out
}

/// `args` split at its commas and line ends outside brackets, each
/// trimmed, the empty ones dropped.
fn top_level_args(args: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (at, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' | '\n' if depth == 0 => {
                out.push(args[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    out.push(args[start..].trim());
    out.retain(|arg| !arg.is_empty());
    out
}

/// How many parameters the function `name` that `unit`'s files define
/// takes: the first `fn name(...)` with a body, read off its line. lsc's
/// own unit is text in lower_io.lsc, so a line may sit in quotes.
fn defined_params(unit: &str, name: &str) -> Option<usize> {
    let start = format!("fn {name}(");
    for file in unit_files(unit) {
        let text = std::fs::read_to_string(root().join(&file)).unwrap_or_default();
        for line in text.lines() {
            let line = line.trim().trim_matches('"').trim_end();
            if let Some(rest) = line.strip_prefix(&start) {
                if !line.ends_with(':') {
                    continue;
                }
                let params = rest.rsplit_once(')').map_or("", |(params, _)| params);
                return Some(top_level_args(params).len());
            }
        }
    }
    None
}

/// The stack-bounds-through-addresses design: every function that runtime/ and lsc's own unit take the address
/// of with `rt.function(X)`, and every `codegen.FuncAddr` of compiler/lsc,
/// is listed with where it runs, so a new one fails here until someone says
/// where it runs; and each that runs in place on a task's segment is on
/// stacks.lsc's `checkedCallbacks`, so it checks its own bound.
#[test]
fn lsc_lists_every_address_taken_function_with_where_it_runs() {
    let callbacks = checked_callbacks();
    let mut found: Vec<(String, String)> = Vec::new();
    let mut files = lsc_files("runtime");
    files.extend(lsc_files("compiler/lsc"));
    for file in &files {
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        for taker in ["rt.function", "rt.drop"] {
            for (_, args) in calls_in(&text, taker) {
                if args.chars().all(|c| c.is_alphanumeric() || c == '_') && !args.is_empty() {
                    found.push((file.clone(), args.to_string()));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    let mut listed: Vec<(String, String)> =
        ADDRESS_TAKEN.iter().map(|(file, name, _)| (file.to_string(), name.to_string())).collect();
    listed.sort();
    let new: Vec<_> = found.iter().filter(|one| !listed.contains(one)).collect();
    let gone: Vec<_> = listed.iter().filter(|one| !found.contains(one)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "add each new `rt.function(X)` or `rt.drop(X)` to ADDRESS_TAKEN with where X runs, and a function that runs in place on a task's segment to compiler/lsc/stacks.lsc's `checkedCallbacks`; drop each gone one\nnew: {new:?}\ngone: {gone:?}"
    );
    for (file, name, runs) in ADDRESS_TAKEN {
        if *runs == Entry {
            assert!(
                callbacks.iter().any(|(_, listed)| listed == name),
                "{file}'s `{name}` runs in place with an entry, but compiler/lsc/stacks.lsc's `checkedCallbacks` does not list it"
            );
        }
        assert!(
            *runs != Made && *runs != Moved && *runs != Unit,
            "{file}'s `{name}`: {runs:?} is for lsc's sites"
        );
    }

    let mut sites: Vec<(String, String)> = Vec::new();
    for file in lsc_files("compiler/lsc") {
        let text = std::fs::read_to_string(root().join(&file)).unwrap();
        for op in ["codegen.FuncAddr", "codegen.DropIndex"] {
            for (line, args) in calls_in(&text, op) {
                let callee = top_level_args(args)
                    .into_iter()
                    .find_map(|arg| arg.strip_prefix("callee:"))
                    .unwrap_or_else(|| panic!("{file}:{line}: a `{op}` with no `callee:`"));
                sites.push((file.trim_start_matches("compiler/lsc/").to_string(), callee.trim().to_string()));
            }
        }
    }
    sites.sort();
    sites.dedup();
    let mut known: Vec<(String, String)> =
        LSC_ADDRESSES.iter().map(|(file, callee, _)| (file.to_string(), callee.to_string())).collect();
    known.sort();
    let new: Vec<_> = sites.iter().filter(|one| !known.contains(one)).collect();
    let gone: Vec<_> = known.iter().filter(|one| !sites.contains(one)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "add each new `codegen.FuncAddr` or `codegen.DropIndex` of compiler/lsc to LSC_ADDRESSES with where its callee runs; drop each gone one\nnew: {new:?}\ngone: {gone:?}"
    );
}

/// Each check in lsc's lowering that compares a node's kind with
/// `"method"` alone, by file, function and line, and why it needs no `?.`
/// call (`lsc_lowering_checks_of_method_calls_take_optional_calls`). A
/// line that a function has twice has two entries: the guard counts them.
const METHOD_ONLY: &[(&str, &str, &str, &str)] = &[
    (
        "lower.lsc",
        "lowerNodeCode",
        "if k == \"method\":",
        "`k` is the node it lowers: a `?.` call's is `lowerOptionalCall`'s method node",
    ),
    (
        "lower_cancel.lsc",
        "isTaskCancel",
        "if node.kind != \"method\" or node.text != \"cancel\" or checked.callees.has(id): return false",
        "so that `lowerTyped` lowers `h?.cancel()` through `lowerOptionalCall`'s null test; `isFresh` asks `isOptionalTaskCancel` of it. `waitsItself` (lower_cancel.lsc) misses no wait by it: the checker takes a cancel only as the call of `<=`, `await`, `task`, `within` or a wait-bind (typer_tasks.lsc, `taskCancel`), each a wait of its own to `waitsItself`, and `waitFacts` and `mayStop` (lower_moves.lsc) reach that node before the cancel under it",
    ),
    (
        "lower_cancel.lsc",
        "mayUnwind",
        "if k == \"method\" and givesItems(l, facts, id) and mayUnwindResume(l, facts, node): return true",
        "`unwindAfter` asks of `lowerOptionalCall`'s method node; `mayStop` (lower_moves.lsc) and `blockMayStop` (lower_regions.lsc) read the `?.` node's receiver without null (`methodReceiverType`) for a `s?.next()` resume and an `i?.m()` of an interface (the lines above), so they see the stop the method form makes (the lsc team's optkind report)",
    ),
    (
        "lower_crypto.lsc",
        "cryptoOpAt",
        "if node.kind != \"method\": return \"\"",
        "the `crypto` namespace is no value: the checker refuses `?.` on it",
    ),
    (
        "lower_ed25519.lsc",
        "ed25519OpAt",
        "if node.kind == \"method\" and receiver.kind == \"name\" and receiver.text == \"ed25519\":",
        "the `ed25519` module's name is no value; the line above takes a key's `?.` call",
    ),
    (
        "lower_floats.lsc",
        "mathSymbol",
        "if node.kind != \"method\": return \"\"",
        "the `math` namespace is no value: the checker refuses `math?.sin(x)`",
    ),
    (
        "lower_frees.lsc",
        "readsKid",
        "if k == \"method\" and kid != first and readsCryptoOperands(l, facts, node):",
        "the `crypto` namespace (`cryptoOpAt`)",
    ),
    (
        "lower_invariants.lsc",
        "invariantNode",
        "if k == \"method\":",
        "a loop head's cache: a test it doesn't take runs on each pass",
    ),
    (
        "lower_io.lsc",
        "handleExportsIn",
        "if node.kind == \"method\" and not checked.callees.has(id):",
        "the next branch takes the `?.` call",
    ),
    (
        "lower_lists.lsc",
        "builtinPart",
        "if node.kind != \"method\" or (node.text != \"length\" and node.text != \"get\"): return false",
        "`comparedInPlace`'s shortcut: else the element is copied",
    ),
    (
        "lower_lists.lsc",
        "codePointsText",
        "if receiver.kind != \"method\" or receiver.text != \"codePoints\" or receiver.kids.length() != 1:",
        "`s.codePoints().get(i)`'s shortcut: an `s?.codePoints()` is a `List<uint32> | null`, whose `get` the checker takes only as `?.get`, which `lowerOptionalCall` lowers with the receiver given, and `codePointsText` stands aside for a given receiver (`l.given`); else the list is made, as before",
    ),
    (
        "lower_lists.lsc",
        "charsText",
        "if receiver.kind != \"method\" or receiver.text != \"chars\" or receiver.kids.length() != 1:",
        "`s.chars().get(i)`'s shortcut, as `codePointsText`'s: an `s?.chars()` is a `List<str> | null`, whose `get` the checker takes only as `?.get`, which `lowerOptionalCall` lowers with the receiver given, and `charsText` stands aside for a given receiver (`l.given`, tests/programs/chars-get-given.lsc); else the list is made, as before",
    ),
    (
        "lower_lists.lsc",
        "isFresh",
        "if k == \"method\" and node.text == \"cancel\":",
        "`h?.cancel()` is the next check's (`isOptionalTaskCancel`)",
    ),
    (
        "lower_lists.lsc",
        "getOrFits",
        "if value.kind != \"method\": return false",
        "`listGetOr`'s and `bytesReadOr`'s shortcut: a `?.get` or `?.u32Le` gives a union, whose `?:` takes its general path, as before",
    ),
    (
        "lower_lists.lsc",
        "onlyReads",
        "if parts and k == \"method\": now reads = builtinPart(l, facts, id, node)",
        "`comparedInPlace`'s shortcut (`builtinPart`)",
    ),
    (
        "lower_moves.lsc",
        "callsOnFieldOf",
        "if method.kind != \"method\": return false",
        "the checker refuses `now x?.m()` (typer_waits.lsc, `nowExpr`)",
    ),
    (
        "lower_regions.lsc",
        "regionNode",
        "each_loop = kind == \"for\" and n.kind == \"method\"",
        "`xs?.each(): x => ...` does not parse as a block call",
    ),
    (
        "lower_regions.lsc",
        "regionMade",
        "each_loop = inlined_kind == \"for\" and kind == \"method\"",
        "`regionNode`'s test, for the build's way in place: `xs?.each(): x => ...` does not parse as a block call",
    ),
    (
        "lower_runtime.lsc",
        "reachOf",
        "if n.kind != \"method\" or n.text != \"offset\" or n.kids.length() != 2:",
        "a runtime unit's `Addr`: a shortcut that folds `a.offset(k)` into the access",
    ),
    ("lower_select.lsc", "armOp", "if node.kind != \"method\": return -1", "select.lsc refuses a `?.` arm"),
    (
        "lower_strings.lsc",
        "chainPiece",
        "if node.kind == \"method\": return chainBuiltinText(l, facts, id)",
        "a `?.` piece is `String | null`, never the `String` the line before requires, so it refuses there and its chain lowers as before",
    ),
    (
        "lower_strings.lsc",
        "chainBuiltinText",
        "if node.kind != \"method\" or node.text != \"text\" or node.kids.length() != 1: return false",
        "only `chainPiece` calls it, on a node it found `String`-typed: a `?.` call never is",
    ),
    (
        "lower_strings.lsc",
        "chainBuiltinValue",
        "if node.kind != \"method\" or node.text != \"length\" or node.kids.length() != 1: return false",
        "`y?.length()` is `int | null` and any `?.` call is `T | null`, so the receiver-kind check before each call of this refuses it: `chainBuiltinText`'s (int, bool or float) and its own `.length()` receiver's (String, Bytes or list)",
    ),
    (
        "lower_strings.lsc",
        "lowerSeqMethod",
        "(l.nodes.get(receiver_id) ?: noNode()).kind == \"method\"",
        "the `s.bytes().length()` shortcut: `s?.bytes()` keeps the `Bytes` path, as its receiver may be null",
    ),
    (
        "lower_strings.lsc",
        "methodReceiverType",
        "if node.kind == \"method\": return ty",
        "the next line takes the `?.` call",
    ),
    (
        "lower_traces.lsc",
        "addsLocationBy",
        "if k != \"method\": return false",
        "`node` is the node lowered: a `?.` call's method node adds its location, so the `?.` node adds none again",
    ),
    (
        "lower_typed.lsc",
        "literalShiftOf",
        "if node.kind != \"method\" or node.text != method: return null",
        "a rotation's shortcut: a `?.` call's `T | null` is no integer",
    ),
    (
        "lower_typed.lsc",
        "lowerTyped",
        "if k == \"method\":",
        "the first, before a Ticker's and a Semaphore's methods: `k` is the node it lowers, and a `?.` node goes on to its own line below, whose `lowerOptionalCall` lowers the `?.` call's method node back through here under the `?.` node's id",
    ),
    (
        "lower_typed.lsc",
        "lowerTyped",
        "if k == \"method\":",
        "the second, before `e.trace()`, a build stamp and the other method lowerings: the line just above sends a `?.` node to `lowerOptionalCall`, which lowers its method node back through here under the `?.` node's id",
    ),
    (
        "lower_typed.lsc",
        "lowerTyped",
        "if k == \"method\" and isServiceCall(facts, l.nodes, id):",
        "so that a `?.` call keeps `lowerOptionalCall`'s null test, whose method node is the request (`isServiceCall` takes the `?.` node)",
    ),
    (
        "units.lsc",
        "calleesOf",
        "if node.kind == \"call\" or node.kind == \"method\": now out.push(node.text)",
        "a runtime unit's calls, none of them through `?.`",
    ),
    (
        "units.lsc",
        "calleesOf",
        "if node.kind == \"method\" and (node.text == \"function\" or node.text == \"drop\"):",
        "`rt.function(f)` and `rt.drop(f)`: the `rt` namespace is no value",
    ),
    (
        "units.lsc",
        "numberUsesIn",
        "if node.kind == \"method\" and (node.text == \"parse\" or node.text == \"fromText\"):",
        "`int.parse(s)`: a type's name is no value",
    ),
];

/// Each line of `text` that compares a node's kind with `"method"` alone:
/// it names `"method"` but not `"optional-method-call"`, and is no comment
/// and no node made with `kind: "method"`; with the function it is in.
fn method_only_lines(text: &str) -> Vec<(String, String)> {
    let mut function = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let code = line.trim();
        if let Some(rest) = code.strip_prefix("fn ") {
            function = rest.split(['(', '[', '<', ':']).next().unwrap_or("").trim().to_string();
        }
        if code.starts_with("//") || !code.contains("\"method\"") {
            continue;
        }
        if code.contains("\"optional-method-call\"") || code.contains("kind: \"method\"") {
            continue;
        }
        out.push((function.clone(), code.to_string()));
    }
    out
}

/// `x?.m(args)` lowers, where `x` is not null, as the method call
/// `x.m(args)` under the `?.` call's own node id (compiler/lsc/
/// lower_typed.lsc, `lowerOptionalCall`), so a check in the lowering that
/// reads that node by id, or a scan of the tree for a unit's exports, finds
/// an `optional-method-call` there. Six checks that took only a method
/// node made the `?.` form behave unlike its method call (the lsc team,
/// Nov 13 2026; optional-calls-like-methods.lsc): a service's
/// `s?.m(x)` crashed (lower_services.lsc, `isServiceCall`); `h?.cancel()`
/// and `m?.getOr(k, Channel<int>(...))` leaked (lower_lists.lsc, `isFresh`;
/// lower_frees.lsc, `isMapFallback`); a stopped task's `w?.next()` dropped
/// the event it took (lower_cancel.lsc, `deliveredEvent`); and a program
/// whose only `tryReceive`, `parallelMap` or labeled `text` was a `?.`
/// call did not build (lower_tasks.lsc, `taskFormsIn`; units.lsc,
/// `numberUsesIn`). So each such check in lower*.lsc and units.lsc is
/// listed in METHOD_ONLY with why it needs no `?.` call, and a new one,
/// a second identical line in a function included, fails here until it
/// takes the `?.` call too or is listed.
#[test]
fn lsc_lowering_checks_of_method_calls_take_optional_calls() {
    let mut found: Vec<MethodOnlyLine> = Vec::new();
    for file in lsc_files("compiler/lsc") {
        let name = file.trim_start_matches("compiler/lsc/").to_string();
        if !name.starts_with("lower") && name != "units.lsc" {
            continue;
        }
        let text = std::fs::read_to_string(root().join(&file)).unwrap();
        for (function, line) in method_only_lines(&text) {
            found.push((name.clone(), function, line));
        }
    }
    assert!(found.len() > 20, "the scan found only {found:?}: does it still match lsc's checks?");
    let listed: Vec<MethodOnlyLine> = METHOD_ONLY
        .iter()
        .map(|(file, function, line, _)| (file.to_string(), function.to_string(), line.to_string()))
        .collect();
    let mismatches = method_only_mismatches(&found, &listed);
    assert!(
        mismatches.is_empty(),
        "a check in lsc's lowering compares a node's kind with \"method\" alone, but a `?.` call's method call has the `?.` node's id (lower_typed.lsc, `lowerOptionalCall`), so the check finds an \"optional-method-call\" there: take it too, with its receiver's type from `methodReceiverType` (lower_strings.lsc), or add the line to METHOD_ONLY with why no `?.` call needs it, an entry for each time a function has it; drop each entry whose line is gone\n{}",
        mismatches.join("\n")
    );
}

/// A line `method_only_lines` finds, with its file: file, function, line.
type MethodOnlyLine = (String, String, String);

/// How the lines the scan found differ from METHOD_ONLY's entries, as
/// multisets: each line takes an entry of its own, so a second identical
/// check in a function takes a second entry. One message per line whose
/// counts differ, with its file, function and text.
fn method_only_mismatches(found: &[MethodOnlyLine], listed: &[MethodOnlyLine]) -> Vec<String> {
    let mut counts: std::collections::BTreeMap<&MethodOnlyLine, (usize, usize)> = Default::default();
    for one in found {
        counts.entry(one).or_default().0 += 1;
    }
    for one in listed {
        counts.entry(one).or_default().1 += 1;
    }
    let mut out = Vec::new();
    for ((file, function, line), (times, entries)) in counts {
        let what = if entries == 0 {
            "not listed"
        } else if times == 0 {
            "gone"
        } else if times > entries {
            "found more than listed"
        } else if times < entries {
            "listed more than found"
        } else {
            continue;
        };
        out.push(format!("{what}: {file}, {function}: {line} (found {times}, listed {entries})"));
    }
    out
}

/// `method_only_mismatches` counts each line: a second identical check in
/// a listed function fails until it has an entry of its own, as an entry
/// too many does (a review finding), and each
/// message names the line's file, function and text.
#[test]
fn lsc_method_only_comparison_counts_each_line() {
    let test: MethodOnlyLine = ("lower_typed.lsc".into(), "lowerTyped".into(), "if k == \"method\":".into());
    let other: MethodOnlyLine = ("lower.lsc".into(), "lowerNodeCode".into(), "if k == \"method\":".into());
    let twice = [test.clone(), test.clone()];
    assert_eq!(method_only_mismatches(&twice, &twice), Vec::<String>::new(), "each line listed");
    assert_eq!(
        method_only_mismatches(&twice, std::slice::from_ref(&test)),
        ["found more than listed: lower_typed.lsc, lowerTyped: if k == \"method\": (found 2, listed 1)"],
        "a second identical line in a listed function"
    );
    assert_eq!(
        method_only_mismatches(std::slice::from_ref(&test), &twice),
        ["listed more than found: lower_typed.lsc, lowerTyped: if k == \"method\": (found 1, listed 2)"],
        "an entry too many"
    );
    assert_eq!(
        method_only_mismatches(&[test.clone(), other.clone()], std::slice::from_ref(&test)),
        ["not listed: lower.lsc, lowerNodeCode: if k == \"method\": (found 1, listed 0)"],
        "a line not listed: the same text in another function is another line"
    );
    assert_eq!(
        method_only_mismatches(std::slice::from_ref(&test), &[test.clone(), other]),
        ["gone: lower.lsc, lowerNodeCode: if k == \"method\": (found 0, listed 1)"],
        "an entry whose line is gone"
    );
}

/// `method_only_lines` finds each of the six checks above as it read
/// before its fix, and no comment.
#[test]
fn lsc_method_only_scan_finds_the_checks_that_missed_optional_calls() {
    let before: &[(&str, &str)] = &[
        ("isServiceCall", "if node.kind != \"method\": return false"),
        ("freshIn", "if k == \"method\" and node.text == \"cancel\":"),
        (
            "isMapFallback",
            "if node.kind != \"method\" or node.text != \"getOr\" or node.kids.length() != 3: return false",
        ),
        (
            "deliveredEvent",
            "if node.kind != \"method\" or node.text != \"next\" or l.checked.callees.has(call): return -1",
        ),
        ("taskSymbols", "if k == \"method\":"),
        ("stringsNumbers", "if node.kind == \"method\" and node.text.startsWith(\"$text:\"):"),
    ];
    for (function, line) in before {
        let text =
            format!("fn {function}(l: Lowering) -> bool:\n  // a comment that names \"method\"\n  {line}\n");
        assert_eq!(method_only_lines(&text), vec![(function.to_string(), line.to_string())], "{function}");
    }
}

/// The same design: every drop callback that runtime/ and lsc's
/// own unit pass to an allocation is `rt.drop(X)` with X on stacks.lsc's
/// `checkedCallbacks` for its unit, taking a release's 3 parameters (data,
/// length, pending), or `rt.null()`, or is listed in DROPS_PASSED with a
/// reason; and each function of `checkedCallbacks` is one its unit defines.
#[test]
fn lsc_gives_every_drop_callback_an_entry() {
    let callbacks = checked_callbacks();
    let mut files = lsc_files("runtime");
    files.push("compiler/lsc/lower_io.lsc".to_string());
    let mut passed: Vec<(String, String, String)> = Vec::new();
    let mut seen = 0;
    for file in &files {
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        let unit = unit_of(file);
        for taker in DROP_TAKERS {
            for (line, args) in calls_in(&text, taker) {
                let all = top_level_args(args);
                let drop = *all.last().unwrap_or(&"");
                seen += 1;
                if drop == "rt.null()" {
                    continue;
                }
                if let Some(name) = drop.strip_prefix("rt.drop(").and_then(|rest| rest.strip_suffix(')')) {
                    assert!(
                        callbacks.contains(&(unit.clone(), name.to_string())),
                        "{file}:{line}: the drop callback `{name}` is not on compiler/lsc/stacks.lsc's `checkedCallbacks` for unit `{unit}`"
                    );
                    assert_eq!(
                        defined_params(&unit, name),
                        Some(3),
                        "{file}:{line}: the drop callback `{name}` takes a release's 3 parameters"
                    );
                    continue;
                }
                passed.push((file.clone(), taker.to_string(), drop.to_string()));
            }
        }
    }
    assert!(seen > 40, "only {seen} allocations found: the search is broken");
    passed.sort();
    passed.dedup();
    let mut known: Vec<(String, String, String)> = DROPS_PASSED
        .iter()
        .map(|(file, taker, drop, _)| (file.to_string(), taker.to_string(), drop.to_string()))
        .collect();
    known.sort();
    assert_eq!(
        passed, known,
        "each drop argument that is not `rt.null()` or `rt.drop(X)` is listed in DROPS_PASSED, with why it needs no entry of its own"
    );
    for (unit, name) in &callbacks {
        assert!(
            defined_params(unit, name).is_some(),
            "compiler/lsc/stacks.lsc's `checkedCallbacks` lists `{name}`, which unit `{unit}` ({:?}) does not define",
            unit_files(unit)
        );
    }
}

/// The callbacks of `checkedCallbacks` that `ENTRIES_PROGRAM` takes the
/// address of, by unit and name: of the tasks, channels, services, core
/// and watch units. The test fails if the program stops taking one, so it
/// keeps testing these.
const ENTRIES_TAKEN: &[(&str, &str)] = &[
    ("tasks", "event"),
    ("tasks", "taskJoin"),
    ("tasks", "taskDrop"),
    ("channels", "channelDrop"),
    ("channels", "channelClose"),
    ("services", "handleDrop"),
    ("services", "runnerDrop"),
    ("services", "packetDrop"),
    ("core", "handleDrop"),
    ("core", "processDrop"),
    ("core", "signalsNextTimeout"),
    ("core", "stopWake"),
    ("watch", "watchNextTimeout"),
];

/// A scheduled program that links the tasks, channels, services, core and
/// watch units: a service, a channel, a task, a child process, and a
/// select with a Watch's arm and the signals' arm.
const ENTRIES_PROGRAM: &str = "\
service Counter:
  fn get() -> int:
    1

fn sum[task](n: int in 0..100) -> int:
  ch = Channel<int in 0..100>(capacity: 1)
  _ <= ch.send(n)
  now ch.close()
  let got = 0
  while v <:= ch.receive():
    now got = v
  got

fn looks[fs, signals, log](dir: str) -> null:
  w <= fs.watch(dir)
  if w is IoError: return null
  select:
    e <= w.next():
      log(\"a change\")
    sig <= signals.next():
      log(\"a signal\")
  null

fn main[fs, signals, log, proc, task]() -> null | IoError:
  await looks(\".\")
  c = Counter()
  one <= c.get()
  t = task sum(41)
  got <= t
  log(got.add(one, saturate).text())
  started <= proc.start(\"/bin/true\", args: [])
  p = started!
  waited <= p.wait()
  status = waited!
  log(status.text())
  null
";

/// The same design's first test: in `ENTRIES_PROGRAM`'s code as a build makes
/// it, with its leaves inlined and its checked entries, for each target,
/// each function of `checkedCallbacks` whose address the code takes has
/// an entry, which starts with its `StackCheck`, and every `FuncAddr` of
/// it takes the entry's index, none its body's (`lsc --entries`, units.lsc's
/// `callbackEntries`). `ENTRIES_TAKEN` are among them. Without this, a
/// unit that `callbacksOf` stopped matching would lose its entries while
/// every other test passed.
#[test]
fn lsc_encodes_each_taken_callback_with_its_entry() {
    let directory = scratch("callback-entries");
    let source = directory.join("entries.lsc");
    std::fs::write(&source, ENTRIES_PROGRAM).unwrap();
    let listed = checked_callbacks();
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let output = Command::new(lsc_bound())
            .current_dir(root())
            .args(["--entries", "--target", target])
            .arg(&source)
            .checked_output();
        succeeded(&format!("lsc --entries --target {target}"), &output);
        let stdout = String::from_utf8(output.stdout).unwrap();
        let prefix = format!("{}: ", source.display());
        let mut taken = Vec::new();
        for line in stdout.lines() {
            let line = line.strip_prefix(&prefix).unwrap_or_else(|| panic!("{target}: {line}"));
            let (function, said) = line.split_once(": ").unwrap_or_else(|| panic!("{target}: {line}"));
            let (unit, name) = function.split_once(' ').unwrap_or_else(|| panic!("{target}: {line}"));
            if listed.iter().any(|(u, n)| u == unit && n == name) {
                assert!(
                    said.starts_with("entry, ") && said.ends_with(", 0 of its body"),
                    "{target}: `{unit}`'s `{name}` is on `checkedCallbacks` and its address is taken, so it needs an entry that every address takes: {said}"
                );
            }
            taken.push((unit.to_string(), name.to_string()));
        }
        for (unit, name) in ENTRIES_TAKEN {
            assert!(
                taken.iter().any(|(u, n)| u == unit && n == name),
                "{target}: the program no longer takes `{unit}`'s `{name}`; it printed\n{stdout}"
            );
        }
    }
}

/// A release and a channel operation at every depth of a task's first
/// segment, 4 KiB and 8 KiB: each level makes a channel, sends and
/// receives on it, then recurses and drops it, so the tasks unit's `event`
/// and the channels unit's `channelDrop` run near the segment's end too,
/// where their checked entries (stacks.lsc, `checkedCallbacks`) run them
/// on a new segment. On another machine the test says it skips.
#[test]
fn lsc_runs_callbacks_with_entries_near_a_segment_end() {
    let target = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("arm64-macos")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        None
    } else {
        eprintln!("skipping: lsc builds no program that this machine runs");
        return;
    };
    let directory = scratch("callbacks-near-segment-end");
    let source = directory.join("levels.lsc");
    std::fs::write(
        &source,
        "fn levels[task](n: int in 0..200) -> int:\n  if n == 0: return 0\n  ch = Channel<int in 0..200>(capacity: 1)\n  _ <= ch.send(n)\n  now ch.close()\n  let got = 0\n  while v <:= ch.receive():\n    now got = v\n  rest <= levels(n - 1)\n  rest.add(got, saturate)\n\nfn main[log, task]():\n  small = task(stack: 4096) levels(200)\n  a <= small\n  log(a.text())\n  larger = task(stack: 8192) levels(200)\n  b <= larger\n  log(b.text())\n",
    )
    .unwrap();
    let program = directory.join("levels");
    match target {
        Some(target) => lsc_build_for(target, &source, &program),
        None => lsc_build(&source, &program),
    }
    let run = Command::new(&program).checked_output();
    succeeded("levels", &run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "20100\n20100\n");
}

/// S2-18: the programs of tests/select whose forms lsc's native
/// target does not build yet, which lsc refuses: none since lsc's
/// native target builds block calls. The list may only
/// shrink: a listed program that builds fails
/// `lsc_builds_each_select_program`.
const SELECT_ASIDE: &[&str] = &[];

/// The names of the programs in tests/select, sorted.
fn select_programs() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join("tests/select"))
        .unwrap()
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".lsc").map(str::to_string))
        .collect();
    names.sort();
    assert!(names.len() >= 9, "only {} programs in tests/select", names.len());
    names
}

/// S2-18: lsc builds each program of tests/select that
/// `SELECT_ASIDE` does not list, for x86_64 and arm64 Linux and for arm64
/// macOS, and refuses each that it lists, writing no file.
#[test]
fn lsc_builds_each_select_program() {
    let directory = scratch("select-builds");
    for name in select_programs() {
        let source = root().join("tests/select").join(format!("{name}.lsc"));
        for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
            let out = directory.join(format!("{name}-{target}"));
            let built = Command::new(lsc_bound())
                .current_dir(root())
                .arg("--dev")
                .args(["--target", target])
                .arg(&source)
                .arg("-o")
                .arg(&out)
                .checked_output();
            if SELECT_ASIDE.contains(&name.as_str()) {
                assert!(
                    !built.status.success(),
                    "{name}: lsc builds it for {target} now; delete it from `SELECT_ASIDE`"
                );
                assert!(!out.exists(), "lsc wrote {}", out.display());
            } else {
                succeeded(&format!("lsc --target {target} {name}"), &built);
            }
        }
    }
}

/// What needs an x86_64 Linux machine: running what lsc writes.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod on_x86_64_linux {
    use super::*;
    use crate::port_lock::free_port;
    use shared_lsc::cpu_limit;
    use std::process::Stdio;
    use std::time::Duration;

    /// How much CPU time one program's run may take, as in tests/golden.rs:
    /// a miscompiled loop is a failed run rather than a hung test. On a build host on Oct 12, the slowest
    /// run of lsc's 180 builds of tests/programs took 0.3 s of CPU time.
    /// `OWN`'s heaviest is frees-capability-results.lsc, whose loops pass a
    /// 64 MiB heap if they leak. On a build host at load 300 (Nov 5), lsc's build
    /// of it took 18.5 s of CPU time, 10.8 s of that in its 14,000
    /// `random.hex` and `random.token` draws. With a 20 s limit, a run
    /// that took 20.25 s on a loaded CI host failed DIY CI on main de2094f1.
    /// So the limit is 40 s. That still stops a spinning run.
    const RUN_LIMIT: Duration = Duration::from_secs(40);

    /// `RUN_LIMIT` for an arm64 program, which QEMU runs some seven times
    /// slower than its x86_64 build runs. On a build host on Oct 13 at load 49,
    /// frees.lsc's arm64 build took 22.3 s of CPU time under
    /// qemu-aarch64-static, and its x86_64 build 3.3 s.
    const ARM64_RUN_LIMIT: Duration = Duration::from_secs(60);

    /// A run of `program` within `RUN_LIMIT`: its output, or why it was
    /// stopped (tests/cpu_limit/).
    fn run(program: &Path) -> Result<Output, String> {
        run_within(program, RUN_LIMIT)
    }

    /// A run of `program` within `limit`, in a process group of its own
    /// that ends with it: arm64 builds run through QEMU, whose forks that
    /// deadlocked outlived a killed run by hours.
    fn run_within(program: &Path, limit: Duration) -> Result<Output, String> {
        cpu_limit::run_group(Command::new(program).stdin(Stdio::null()), limit)
    }

    /// `--dep name=dir` and `--dep=name=dir`, as lsc takes
    /// them: each dependency is visible to every package, so `greet`, a
    /// dependency of the root module, imports `words`, another. The program,
    /// built from its directory and from its main.lsc, prints what lsc's
    /// build printed. Its refusals, held to the Rust lsc's lines, went with
    /// the Rust lsc.
    #[test]
    fn lsc_takes_dependencies_as_lsc_does() {
        let directory = scratch("dependencies");
        let main = "import greet\n\nfn main[log]():\n  print(greet.hello(\"dep\"))\n";
        write_files(
            &directory,
            &[
                ("app/main.lsc", main),
                (
                    "deps/greet/greet.lsc",
                    "import words\n\npub fn hello(name: str) -> str:\n  \"hello \" + name + \" from \" + words.name()\n",
                ),
                ("deps/words/words.lsc", "pub fn name() -> str:\n  \"words\"\n"),
            ],
        );
        let dep = |name: &str, dir: &str| format!("{name}={}", directory.join(dir).display());
        let greet = dep("greet", "deps/greet");
        let words = dep("words", "deps/words");
        for (name, source) in [("app", directory.join("app")), ("app-file", directory.join("app/main.lsc"))] {
            let out = directory.join(format!("{name}.built"));
            let built = Command::new(lsc_bound())
                .current_dir(root())
                .arg("--dev")
                .args(["--dep", &greet, &format!("--dep={words}")])
                .arg(&source)
                .arg("-o")
                .arg(&out)
                .checked_output();
            succeeded(&format!("lsc {name}"), &built);
            let got = String::from_utf8_lossy(&Command::new(&out).checked_output().stdout).into_owned();
            assert_eq!(got, "hello dep from words\n", "{name}");
        }
    }

    /// The kernel's refusal to run `program` (ENOEXEC, os error 8), if it
    /// refuses. `run` cannot tell: `cpu_limit::run` spawns through
    /// `pre_exec`, so through glibc's `execvp`, which hands a file that the
    /// kernel refuses to /bin/sh, and sh exits 2 on an ELF file. A plain
    /// spawn goes through `posix_spawnp`, which returns the error. A program
    /// that starts is stopped at once.
    ///
    /// A spawn that finds the file busy (ETXTBSY, os error 26) tries again,
    /// up to `BUSY_TRIES` times: another test thread may fork while this
    /// test process holds the file open to write it, and the child keeps
    /// that file open until it execs (an upstream Rust issue;
    /// a review finding).
    fn refused_by_the_kernel(program: &Path) -> Option<std::io::Error> {
        const BUSY_TRIES: u32 = 100;
        let mut tries = 0;
        loop {
            let spawned = Command::new(program)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match spawned {
                Ok(mut child) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                Err(error) if error.raw_os_error() == Some(26) && tries < BUSY_TRIES => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return (error.raw_os_error() == Some(8)).then_some(error),
            }
        }
    }

    /// An ELF file for a machine that no kernel here runs (IA-64) is found
    /// refused before its run, where a run under `cpu_limit::run` would
    /// hand it to /bin/sh (a probe on a build host, Oct 13).
    #[test]
    fn a_program_the_kernel_refuses_is_found_before_its_run() {
        use std::os::unix::fs::PermissionsExt;
        let program = scratch("refused").join("ia64");
        let mut header = vec![0u8; 64];
        header[..8].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
        // ET_EXEC, EM_IA_64 and EV_CURRENT, little-endian.
        header[16] = 2;
        header[18] = 50;
        header[20] = 1;
        std::fs::write(&program, &header).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let refused = refused_by_the_kernel(&program);
        assert!(refused.is_some(), "the kernel ran an IA-64 ELF file");
    }

    /// 500,000 live lsc frames (about 208 bytes each) exceed the former
    /// 64 MiB stack cap. This stays bounded instead of deliberately asking
    /// an unbounded stack to consume memory until the operating system kills it.
    #[test]
    fn lsc_scheduled_programs_grow_past_the_former_stack_budget() {
        let directory = scratch("stack-growth");
        let source = directory.join("deeper.lsc");
        std::fs::write(
            &source,
            "fn depth(n: int in 0..500_000) -> int:\n  if n == 0: return 0\n  depth(n - 1).add(1, saturate)\n\nfn main[log]():\n  print(depth(500_000))\n",
        )
        .unwrap();
        let ours = directory.join("deeper.built");
        lsc_build_scheduled("x86_64-linux", &source, &ours);
        let output = run(&ours).unwrap();
        assert!(output.status.success(), "{:?}", output.status);
        assert_eq!(output.stdout, b"500000\n");
    }

    /// L3.4: a recursion deeper than `--stack 1_mib` stops lsc's program
    /// as it stopped the Rust lsc's: one line on standard error that names
    /// the stack budget, then SIGKILL.
    #[test]
    fn lsc_scheduled_stack_stop_writes_the_rust_lsc_line() {
        use std::os::unix::process::ExitStatusExt;
        let directory = scratch("stack-stop");
        let source = directory.join("too-deep.lsc");
        std::fs::write(
            &source,
            "fn depth(n: int in 0..1_000_000) -> int:\n  if n == 0: return 0\n  depth(n - 1).add(1, saturate)\n\nfn main[log]():\n  print(depth(1_000_000))\n",
        )
        .unwrap();
        let ours = directory.join("too-deep.built");
        let output = Command::new(lsc_bound())
            .current_dir(root())
            .args(["--scheduled", "--dev", "--stack", "1_mib", "--target", "x86_64-linux"])
            .arg(&source)
            .arg("-o")
            .arg(&ours)
            .checked_output();
        succeeded("lsc --scheduled --stack 1_mib too-deep", &output);
        let output = run(&ours).unwrap();
        assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "lsc: out of memory: the stack budget (1 MiB) ran out; build with a larger --stack\n"
        );
    }

    /// A program whose `main` prints the depth of a recursion of `frames`
    /// calls, built with `flags` (`build_flags`).
    fn recursion(frames: &str, flags: &str) -> String {
        format!(
            "// build:{flags}\nfn depth(n: int in 0..{frames}) -> int:\n  if n == 0: return 0\n  depth(n - 1).add(1, saturate)\n\nfn main[log]():\n  print(depth({frames}))\n"
        )
    }

    /// A run of `program` under `ulimit -s <kib>`, within `RUN_LIMIT`.
    fn run_under_stack_limit(program: &Path, kib: u32) -> Result<Output, String> {
        cpu_limit::run(
            Command::new("sh")
                .arg("-c")
                .arg(format!("ulimit -s {kib} && exec \"$0\""))
                .arg(program)
                .stdin(Stdio::null()),
            RUN_LIMIT,
        )
    }

    /// lsc2 runs every program's `main` as the Rust lsc did, as the
    /// scheduler's first task on stack segments that grow, without
    /// `--scheduled` (compiler/lsc/units.lsc, `schedulesEveryProgram`).
    /// Under `ulimit -s 1024`, whose 1 MiB the 100,000 frames of `deep`
    /// would overrun on the operating system's stack, `deep` runs with the
    /// default stacks and with `--stack 256_mib`; and `too-deep`, 1,000,000
    /// frames with `--stack 1_mib`, stops as the Rust lsc's build stopped:
    /// one line that names the stack budget, then SIGKILL, not SIGSEGV.
    #[test]
    fn lsc_runs_main_on_stack_segments_as_lsc_does() {
        use std::os::unix::process::ExitStatusExt;
        let directory = scratch("main-stack");
        for (name, frames, flags) in [
            ("deep", "100_000", ""),
            ("deep-budget", "100_000", " --stack 256_mib"),
            ("too-deep", "1_000_000", " --stack 1_mib"),
        ] {
            let source = directory.join(format!("{name}.lsc"));
            std::fs::write(&source, recursion(frames, flags)).unwrap();
            let ours = directory.join(format!("{name}.built"));
            lsc_build(&source, &ours);
            let output = run_under_stack_limit(&ours, 1024).unwrap();
            if name == "too-deep" {
                assert_eq!(output.status.signal(), Some(9), "{name}: {:?}", output.status);
                assert_eq!(
                    String::from_utf8_lossy(&output.stderr),
                    "lsc: out of memory: the stack budget (1 MiB) ran out; build with a larger --stack\n"
                );
            } else {
                assert!(output.status.success(), "{name}: {:?}", output.status);
                assert_eq!(output.stdout, b"100000\n", "{name}");
            }
        }
    }

    /// The program: lib/jsonpath/tests, as tests/l3_jsonpath.rs builds
    /// it, whose jq case `600 | down` recurses 600 deep through the jq
    /// evaluator. lsc2's build ran `main` on the operating system's stack
    /// and died by SIGSEGV under the default `ulimit -s 8192`; it passes
    /// every case now, as lsc's build does.
    #[test]
    fn lsc_runs_the_jsonpath_cases_on_stack_segments() {
        // The copy sits in a `tests` folder, as the original does, so the
        // hand-json check exempts its JSON literals the same way
        // (compiler/lsc/hand_json.lsc, `handJsonExemptPath`) wherever the
        // target folder is and whatever LSC_HAND_JSON says.
        let directory = scratch("jsonpath").join("tests");
        std::fs::create_dir_all(&directory).unwrap();
        let tests = root().join("lib/jsonpath/tests");
        let manifest = std::fs::read_to_string(tests.join("package.lsc"))
            .unwrap()
            .replace("path: \"..\"", &format!("path: \"{}\"", root().join("lib/jsonpath").display()))
            .replace("path: \"../../json\"", &format!("path: \"{}\"", root().join("lib/json").display()));
        std::fs::write(directory.join("package.lsc"), manifest).unwrap();
        std::fs::copy(tests.join("main.lsc"), directory.join("main.lsc")).unwrap();
        let locked = Command::new(shared_lsc::lsc_stage_2())
            .current_dir(&directory)
            .args(["pkg", "lock", "."])
            .checked_output();
        succeeded("lsc pkg lock lib/jsonpath/tests", &locked);
        let program = directory.join("cases");
        lsc_build(&directory, &program);
        let output = run_under_stack_limit(&program, 8192).unwrap();
        succeeded("lsc's build of lib/jsonpath/tests", &output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.starts_with("jsonpath cases passed: "), "{stdout}");
    }

    /// The scheduler reads LSC_CPU_WORKERS and LSC_CPU_WORKERS_LOG
    /// (runtime/tasks.lsc, `workerCount`) in an lsc2-built program as in
    /// the Rust lsc's. lsc2's own `getenv` read the environment only once
    /// the first task ran, after the scheduler had started a worker for
    /// each CPU whatever the variable said (compiler/lsc/units.lsc,
    /// `planUnits`). Now lsc2's build writes the Rust lsc's build's line
    /// on stderr for a value that is not a count, and its log line for
    /// `LSC_CPU_WORKERS=1`.
    #[test]
    fn lsc_programs_read_lsc_cpu_workers_as_lsc_does() {
        let directory = scratch("cpu-workers");
        let source = directory.join("workers.lsc");
        std::fs::write(&source, "fn main[log]():\n  print(\"ran\")\n").unwrap();
        let ours = directory.join("workers.built");
        lsc_build(&source, &ours);
        let run = |program: &Path, settings: &[(&str, &str)]| {
            let mut command = Command::new(program);
            command.env_remove("LSC_CPU_WORKERS").env_remove("LSC_CPU_WORKERS_LOG").stdin(Stdio::null());
            for (name, value) in settings {
                command.env(name, value);
            }
            cpu_limit::run(&mut command, RUN_LIMIT)
        };
        for (settings, line) in [
            (
                &[("LSC_CPU_WORKERS", "many")][..],
                "lsc: LSC_CPU_WORKERS=many is not a whole number from 1 to 8192; using the default, ",
            ),
            (&[("LSC_CPU_WORKERS", "1"), ("LSC_CPU_WORKERS_LOG", "1")][..], "lsc: cpu workers=1 affinity="),
        ] {
            let name = format!("{settings:?}");
            let output = run(&ours, settings).unwrap();
            assert!(output.status.success(), "{name}: {:?}", output.status);
            assert_eq!(output.stdout, b"ran\n", "{name}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.starts_with(line), "{name}: {stderr}");
        }
    }

    /// A connection to a closed port, by address and by the name
    /// `localhost`, and a listen on a taken port fail with the OS error's
    /// text, as tests/node_net.rs's `a_refused_socket_call_names_the_os_error`
    /// expected of the Rust lsc's programs. lsc2's `net.connect` resolves
    /// the name through runtime/resolver.lsc's `lsc_getaddrinfo`, and
    /// `ioTexts` (compiler/lsc/lower_io.lsc) holds the OS errors' texts,
    /// ECONNREFUSED's among them (when it had fewer, that text was empty). The
    /// connection by name is checked only for its start: where /etc/hosts
    /// gives `localhost` ::1 too and IPv6 is off, the error is the last
    /// address's (a review finding).
    #[test]
    fn lsc_connections_name_the_os_error() {
        let directory = scratch("os-errors");
        let (closed, _closed_lock) = free_port();
        // The OS picks the taken port, so no other program can hold it.
        let holder = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let taken = holder.local_addr().unwrap().port();
        let source = directory.join("os-errors.lsc");
        std::fs::write(
            &source,
            format!(
                "fn dial[net, log](label: str, host: str, port: Port):
  s <= net.connect(host, port)
  if s:
    | is IoError: print(label + \": \" + s.message)
    | else:
      print(label + \": connected\")
      now s.close()

fn main[net, listen, log]():
  await dial(\"closed port\", \"127.0.0.1\", Port({closed}))
  await dial(\"closed port by name\", \"localhost\", Port({closed}))
  t <= listen.tcp(Port({taken}))
  if t:
    | is IoError: print(\"taken port: \" + t.message)
    | else:
      print(\"taken port: ok\")
      now t.close()
"
            ),
        )
        .unwrap();
        for target in ["x86_64-linux", "arm64-linux"] {
            let ours = directory.join(format!("os-errors.{target}"));
            lsc_build_scheduled(target, &source, &ours);
            if target != "x86_64-linux"
                && let Some(error) = refused_by_the_kernel(&ours)
                && std::env::var_os("LSC_ARM64_RUNS").is_none()
            {
                eprintln!("skipping: this machine cannot run {target} code ({error})");
                continue;
            }
            let limit = if target == "x86_64-linux" { RUN_LIMIT } else { ARM64_RUN_LIMIT };
            let output = run_within(&ours, limit).unwrap();
            let printed = String::from_utf8_lossy(&output.stdout).into_owned();
            let lines: Vec<&str> = printed.lines().collect();
            assert_eq!(lines.len(), 3, "{target}: {printed}");
            assert_eq!(lines[0], "closed port: I/O failed: connection refused (ECONNREFUSED)", "{target}");
            assert!(lines[1].starts_with("closed port by name: I/O failed"), "{target}: {printed}");
            assert_eq!(lines[2], "taken port: I/O failed: address already in use (EADDRINUSE)", "{target}");
        }
        drop(holder);
    }

    /// The name and type a DNS query asks about, and the offset after its
    /// question.
    fn dns_question(message: &[u8]) -> (String, u16, usize) {
        let mut at = 12;
        let mut labels = Vec::new();
        while message[at] != 0 {
            let length = message[at] as usize;
            labels.push(String::from_utf8_lossy(&message[at + 1..at + 1 + length]).to_lowercase());
            at += 1 + length;
        }
        (labels.join("."), u16::from_be_bytes([message[at + 1], message[at + 2]]), at + 5)
    }

    /// The names the use-vc test's server knows.
    const USE_VC_NAMES: [&str; 3] = ["udp.example.test", "tcp.example.test", "trunc.example.test"];

    /// The use-vc test's server's answer to `query`: for each of
    /// `USE_VC_NAMES`, an A query gets 127.0.0.1 and an AAAA query no
    /// record, or with `truncated`, the TC bit and no record; for
    /// `servfail.example.test`, SERVFAIL; any other name, NXDOMAIN.
    fn dns_answer(query: &[u8], truncated: bool) -> Vec<u8> {
        let (name, kind, end) = dns_question(query);
        let mut answer = query[..end].to_vec();
        // A response to a standard query, with the query's RD bit; RA.
        answer[2] = 0x80 | (query[2] & 1) | if truncated { 2 } else { 0 };
        answer[3] = 0x80;
        answer[6..12].fill(0);
        if name == "servfail.example.test" {
            answer[3] |= 2;
            return answer;
        }
        if !USE_VC_NAMES.contains(&name.as_str()) {
            answer[3] |= 3;
            return answer;
        }
        if kind == 1 && !truncated {
            answer[7] = 1;
            answer.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 127, 0, 0, 1]);
        }
        answer
    }

    /// The use-vc test's name server, on UDP and TCP at one port of
    /// 127.0.0.1: it answers as `dns_answer` does, except that over UDP it
    /// drops each query for `tcp.example.test`, so that name has a server
    /// that answers over TCP only, as a container's forwarder does, and
    /// truncates each answer for
    /// `trunc.example.test`; and that it answers no query for
    /// `silent.example.test`, dropping it over UDP and holding its TCP
    /// connection open without a reply. Its port, and its log: one line a
    /// query, "udp" or "tcp", the name and the type.
    fn use_vc_server() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let (udp, tcp) = loop {
            let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
            if let Ok(tcp) = std::net::TcpListener::bind(udp.local_addr().unwrap()) {
                break (udp, tcp);
            }
        };
        let port = udp.local_addr().unwrap().port();
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (udp_log, tcp_log) = (log.clone(), log.clone());
        udp.set_read_timeout(Some(Duration::from_secs(600))).unwrap();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 512];
            while let Ok((n, from)) = udp.recv_from(&mut buffer) {
                let (name, kind, _) = dns_question(&buffer[..n]);
                udp_log.lock().unwrap().push(format!("udp {name} {kind}"));
                if name != "tcp.example.test" && name != "silent.example.test" {
                    let _ = udp.send_to(&dns_answer(&buffer[..n], name == "trunc.example.test"), from);
                }
            }
        });
        std::thread::spawn(move || {
            // The connections that asked about `silent.example.test`, open
            // and unanswered until the test ends.
            let mut held = Vec::new();
            for stream in tcp.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut length = [0u8; 2];
                if stream.read_exact(&mut length).is_err() {
                    continue;
                }
                let mut query = vec![0u8; u16::from_be_bytes(length) as usize];
                if stream.read_exact(&mut query).is_err() {
                    continue;
                }
                let (name, kind, _) = dns_question(&query);
                tcp_log.lock().unwrap().push(format!("tcp {name} {kind}"));
                if name == "silent.example.test" {
                    held.push(stream);
                    continue;
                }
                let answer = dns_answer(&query, false);
                let _ = stream.write_all(&[(answer.len() >> 8) as u8, answer.len() as u8]);
                let _ = stream.write_all(&answer);
            }
        });
        (port, log)
    }

    /// resolv.conf's `options use-vc`, glibc's word, or `usevc`, the BSD
    /// resolver's: runtime/resolver.lsc asks each query over TCP from the
    /// first, as glibc's res_send asks with RES_USEVC, so a name server
    /// that answers over TCP only resolves a name. Without the option it
    /// asks over UDP first, as it did, so that server's name does not
    /// resolve, and it asks over TCP only after a truncated answer, again
    /// as it did. Under the option, a server that gives no answer over TCP
    /// is asked once, whatever `attempts` says, and as no answer from any
    /// server does, that ends the lookup (`silent.example.test`); one that
    /// answers SERVFAIL over TCP is asked once for each query type, and the
    /// search goes on to the next name, which the server says does not
    /// exist (`servfail.example.test`). `use-vc` after a word the resolver
    /// does not know, on the same options line, is still read. lsc's
    /// test-only `--test-resolver <port>:<path>`, which it takes only with
    /// `--dev`, points the resolver at the test's resolv.conf and
    /// name server (lower_io.lsc, `takeTestResolver`); a connection to each
    /// name reaches the test's listener at 127.0.0.1.
    #[test]
    fn lsc_resolver_honours_use_vc() {
        let directory = scratch("use-vc");
        let (dns_port, log) = use_vc_server();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let conf = directory.join("resolv.conf");
        let source = directory.join("use-vc.lsc");
        std::fs::write(
            &source,
            format!(
                "fn dial[net, log](host: str, port: Port):
  s <= net.connect(host, port)
  if s:
    | is HostNotFoundError: print(host + \": not found\")
    | is IoError: print(host + \": \" + s.message)
    | else:
      print(host + \": connected\")
      now s.close()

fn main[net, log]():
  await dial(\"udp.example.test\", Port({port}))
  await dial(\"tcp.example.test\", Port({port}))
  await dial(\"trunc.example.test\", Port({port}))
  await dial(\"silent.example.test\", Port({port}))
  await dial(\"servfail.example.test\", Port({port}))
"
            ),
        )
        .unwrap();
        let all_over_tcp_printed = "udp.example.test: connected\ntcp.example.test: connected\n\
             trunc.example.test: connected\nsilent.example.test: not found\n\
             servfail.example.test: not found\n";
        // `silent.example.test` has only its A query: no answer ends the
        // lookup. `servfail.example.test` has its A and AAAA queries, then
        // the A query of the next name, with `search`'s domain, which is
        // NXDOMAIN.
        let all_over_tcp = [
            "tcp udp.example.test 1",
            "tcp udp.example.test 28",
            "tcp tcp.example.test 1",
            "tcp tcp.example.test 28",
            "tcp trunc.example.test 1",
            "tcp trunc.example.test 28",
            "tcp silent.example.test 1",
            "tcp servfail.example.test 1",
            "tcp servfail.example.test 28",
            "tcp servfail.example.test.use-vc.test 1",
        ];
        // Each resolv.conf's options, what the program prints and the
        // queries the server sees. `timeout:1` bounds each wait for a
        // dropped query or a held connection at a second. `attempts:2`
        // would ask a silent server twice over UDP; over TCP it asks it
        // once.
        let cases: [(&str, &str, &[&str]); 5] = [
            ("options timeout:1 attempts:1 use-vc\n", all_over_tcp_printed, &all_over_tcp),
            ("options usevc\noptions timeout:1 attempts:1\n", all_over_tcp_printed, &all_over_tcp),
            (
                "options timeout:1 attempts:1\n",
                "udp.example.test: connected\ntcp.example.test: not found\n\
                 trunc.example.test: connected\nsilent.example.test: not found\n\
                 servfail.example.test: not found\n",
                &[
                    "udp udp.example.test 1",
                    "udp udp.example.test 28",
                    "udp tcp.example.test 1",
                    "udp trunc.example.test 1",
                    "tcp trunc.example.test 1",
                    "udp trunc.example.test 28",
                    "tcp trunc.example.test 28",
                    "udp silent.example.test 1",
                    "udp servfail.example.test 1",
                    "udp servfail.example.test 28",
                    "udp servfail.example.test.use-vc.test 1",
                ],
            ),
            ("options timeout:1 attempts:2 use-vc\n", all_over_tcp_printed, &all_over_tcp),
            ("options timeout:1 foo use-vc\n", all_over_tcp_printed, &all_over_tcp),
        ];
        let resolver = format!("{dns_port}:{}", conf.display());
        for target in ["x86_64-linux", "arm64-linux"] {
            let ours = directory.join(format!("use-vc.{target}"));
            let built = Command::new(lsc_bound())
                .current_dir(root())
                .args(["--scheduled", "--dev", "--test-resolver", &resolver, "--target", target])
                .arg(&source)
                .arg("-o")
                .arg(&ours)
                .checked_output();
            succeeded(&format!("lsc --test-resolver --target {target}"), &built);
            if target != "x86_64-linux"
                && let Some(error) = refused_by_the_kernel(&ours)
                && std::env::var_os("LSC_ARM64_RUNS").is_none()
            {
                eprintln!("skipping: this machine cannot run {target} code ({error})");
                continue;
            }
            let limit = if target == "x86_64-linux" { RUN_LIMIT } else { ARM64_RUN_LIMIT };
            for (options, printed, queries) in cases {
                // A `search` line, so that the name after a failing one
                // is the same on every host, whatever its host name.
                std::fs::write(&conf, format!("nameserver 127.0.0.1\nsearch use-vc.test\n{options}"))
                    .unwrap();
                log.lock().unwrap().clear();
                let output = run_within(&ours, limit).unwrap();
                let label = format!("{target}, {options:?}");
                assert_eq!(String::from_utf8_lossy(&output.stdout), printed, "{label}");
                assert_eq!(*log.lock().unwrap(), queries, "{label}");
            }
        }
        drop(listener);
    }

    /// The writes of one run, by stream, and how it ended.
    #[derive(Debug, PartialEq)]
    struct Writes {
        stdout: Vec<Vec<u8>>,
        stderr: Vec<Vec<u8>>,
        status: std::process::ExitStatus,
    }

    /// What a run of `program` within `limit` (wall time) wrote, write by
    /// write: its stdout and its stderr are each one end of a Unix datagram
    /// socket pair, so each `write(2)` arrives as one datagram. A thread for
    /// each stream takes the datagrams as they come, so that the queue of
    /// unread ones never fills; once the program has exited, each thread
    /// takes what is left, which the kernel queued at the write, and stops
    /// at the first empty wait.
    fn writes_of(program: &Path, limit: Duration) -> Writes {
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixDatagram;
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;
        use std::time::Instant;
        let exited = Arc::new(AtomicBool::new(false));
        let reader = |socket: UnixDatagram, stream: &'static str| {
            let exited = Arc::clone(&exited);
            let name = program.display().to_string();
            std::thread::spawn(move || {
                socket.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
                let mut buffer = vec![0u8; 1 << 16];
                let mut got = Vec::new();
                loop {
                    // Read before the wait: a write made before the exit is
                    // queued by the time the flag is set.
                    let done = exited.load(Ordering::SeqCst);
                    match socket.recv(&mut buffer) {
                        Ok(n) => got.push(buffer[..n].to_vec()),
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            if done {
                                return got;
                            }
                        }
                        Err(error) => panic!("{name}: reading its {stream}: {error}"),
                    }
                }
            })
        };
        let (out, child_out) = UnixDatagram::pair().unwrap();
        let (err, child_err) = UnixDatagram::pair().unwrap();
        let mut child = Command::new(program)
            .stdin(Stdio::null())
            .stdout(Stdio::from(OwnedFd::from(child_out)))
            .stderr(Stdio::from(OwnedFd::from(child_err)))
            .spawn()
            .unwrap();
        let stdout = reader(out, "stdout");
        let stderr = reader(err, "stderr");
        let deadline = Instant::now() + limit;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{} ran past {limit:?}", program.display());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        exited.store(true, Ordering::SeqCst);
        Writes { stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap(), status }
    }

    /// `writes`, one line a write: its length and its first bytes.
    fn shown(writes: &[Vec<u8>]) -> String {
        writes
            .iter()
            .map(|w| format!("{:5} {:?}\n", w.len(), String::from_utf8_lossy(&w[..w.len().min(24)])))
            .collect()
    }

    /// lsc2's programs write each line as the Rust lsc's programs wrote it:
    /// tests/compiler_lsc_n9/print-lines.lsc, built with
    /// lsc, with `lsc --scheduled`, and, where arm64 Linux code runs,
    /// with lsc for arm64 Linux, makes runtime/print.lsc's
    /// `lsc.write_line`'s writes to stdout and to stderr, each read as one
    /// datagram (`writes_of`), and exits 0: a line of up to 1,023 bytes
    /// with its line feed in one write, so that one `read` of a pipe takes
    /// `ready\n` whole, as a downstream test reads its
    /// child's line, and a longer line in two, its text and then its line
    /// feed.
    #[test]
    fn lsc_writes_each_line_as_the_rust_lsc_does() {
        let directory = scratch("print-lines");
        let source = root().join("tests/compiler_lsc_n9/print-lines.lsc");
        let line = |n: usize| (0..n).map(|i| char::from(b'0' + (i % 10) as u8)).collect::<String>();
        let written = |texts: Vec<String>| -> Vec<Vec<u8>> {
            let mut writes = Vec::new();
            for text in texts {
                if text.len() <= 1023 {
                    writes.push(format!("{text}\n").into_bytes());
                } else {
                    writes.push(text.into_bytes());
                    writes.push(b"\n".to_vec());
                }
            }
            writes
        };
        let mut out = vec![
            "ready".to_string(),
            "ready".to_string(),
            "x".repeat(1100),
            "y".repeat(1023),
            "z".repeat(1024),
        ];
        out.extend([0, 1, 7, 8, 9, 15, 16, 17, 1015, 1016, 1022, 1023, 1024, 1025, 3000].map(line));
        out.extend([line(5), line(1024)]);
        out.extend(["1.5", "-42", "true", "[1, 2, 3]"].map(String::from));
        let err = vec!["err: a literal".to_string(), line(6), line(1023), line(1024)];
        // Standard error, scrubbed since scrub-on-write, goes
        // through the scrub's line buffer, which writes each whole line,
        // its line feed with it, in one write, however long (up to 8 KiB):
        // a 1,024-byte line is one write of 1,025 bytes, no longer two.
        // Standard output, with nothing registered, is written as before.
        let (out, err) =
            (written(out), err.into_iter().map(|t| format!("{t}\n").into_bytes()).collect::<Vec<Vec<u8>>>());
        let ours = directory.join("print-lines.built");
        lsc_build(&source, &ours);
        let scheduled = directory.join("print-lines.built-scheduled");
        lsc_build_scheduled("x86_64-linux", &source, &scheduled);
        let mut builds = vec![(ours, RUN_LIMIT), (scheduled, RUN_LIMIT)];
        let arm64 = directory.join("print-lines.built-arm64");
        lsc_build_for("arm64-linux", &source, &arm64);
        match refused_by_the_kernel(&arm64) {
            Some(error) if std::env::var_os("LSC_ARM64_RUNS").is_none() => {
                eprintln!("skipping the arm64 run: this machine cannot run arm64 Linux code ({error})")
            }
            _ => builds.push((arm64, ARM64_RUN_LIMIT)),
        }
        for (program, limit) in builds {
            let got = writes_of(&program, limit);
            assert!(
                got.status.success() && got.stdout == out && got.stderr == err,
                "{}: its writes are not runtime/print.lsc's\n--- stdout\n{}--- expected\n{}--- stderr\n{}--- expected\n{}--- status: {:?}",
                program.display(),
                shown(&got.stdout),
                shown(&out),
                shown(&got.stderr),
                shown(&err),
                got.status
            );
        }
    }

    /// Programs whose lsc build is checked against their `// expect:`
    /// lines. `pipe-equality.lsc`: the
    /// pipe's `| == value` on a struct, a list, a map, a union and a tuple
    /// subject. `equals-signatures.lsc`: a struct method
    /// named `equals` that `==` does not call, which the Rust lsc's build
    /// takes and fails on in clang.
    /// `drops-string-lists-reuse.lsc`: a list of Strings dropped on one task
    /// gives its blocks back to the heap's lists past the thread's cache
    /// (compiler/lsc/heap.lsc, `dropBlocksOps`), so a task on another
    /// thread reuses them. It lives here, not in tests/programs, because
    /// tests/compiler_lsc_checked_runs.rs builds every program there with
    /// `--checked-heap` too, whose heap reuses blocks its own way and prints
    /// `reused false`; this test builds it plain only. `generic-equals.lsc`:
    /// a generic struct's own `equals`, `hash` and `compare` at each depth
    /// `==`, a key and an order reach (it was compiled only once its check
    /// against the Rust lsc went).
    #[test]
    fn lsc_programs_print_their_expected_lines() {
        for name in ["equals-signatures", "pipe-equality", "drops-string-lists-reuse", "generic-equals"] {
            let source = root().join("tests/compiler_lsc_n9").join(format!("{name}.lsc"));
            let program = scratch("expected").join(name);
            lsc_build(&source, &program);
            let expected: String = std::fs::read_to_string(&source)
                .unwrap()
                .lines()
                .filter_map(|line| comments::directive(line, " expect: "))
                .map(|line| format!("{line}\n"))
                .collect();
            let got = run(&program).unwrap();
            assert!(got.status.success(), "{name}: {:?}", got.status);
            assert_eq!(String::from_utf8_lossy(&got.stdout), expected, "{name}");
        }
    }

    /// Two `OWN` programs that put `catch` on a call, run with standard
    /// input /dev/null, print their `// expect:` lines and end with their
    /// `// exit:` status, 0 where they give none. json-typed.lsc's `json.decode<Item>(t) catch d` gives the
    /// fallback where the text does not decode and the value where it does;
    /// stream-reader.lsc's `r.readLine() catch ""` leaves End alone, as its
    /// other line reads of empty input give End (its `readText` gives "").
    /// `main` of json-typed.lsc ends with an error on purpose, so it exits
    /// 1.
    #[test]
    fn lsc_catch_programs_print_their_expected_lines() {
        for name in ["json-typed", "stream-reader"] {
            let source = root().join("tests/compiler_lsc_n9").join(format!("{name}.lsc"));
            let program = scratch("catch").join(name);
            lsc_build(&source, &program);
            let text = std::fs::read_to_string(&source).unwrap();
            let expected: String = text
                .lines()
                .filter_map(|line| comments::directive(line, " expect: "))
                .map(|line| format!("{line}\n"))
                .collect();
            let exit: i32 = text
                .lines()
                .find_map(|line| comments::directive(line, " exit: "))
                .map_or(0, |code| code.trim().parse().unwrap());
            let got = run(&program).unwrap();
            assert_eq!(
                got.status.code(),
                Some(exit),
                "{name}: {:?}\nstderr:\n{}",
                got.status,
                String::from_utf8_lossy(&got.stderr)
            );
            assert_eq!(String::from_utf8_lossy(&got.stdout), expected, "{name}");
        }
    }

    /// `--inline off` keeps every call of a small leaf function a call
    /// (compiler/codegen/inline.lsc), for bisecting a wrong answer to the
    /// inliner. Programs whose runtime paths call such leaves (maps'
    /// SipHash rounds, strings, closures, tasks, ed25519 and SHA-256),
    /// built with it and without, are different executables that write
    /// the same bytes to stdout and stderr and exit with the same status.
    /// `--inline` takes only `on` or `off`, once. tests/compiler_codegen.rs
    /// checks what the pass makes of hand-written ops.
    ///
    /// tests/compiler_lsc_compare.rs's part 4 compares every program of
    /// tests/programs that lsc builds, with and without `--inline off`, but
    /// only by what the programs print and how they end. This test is part
    /// 4's positive control on x86_64: it is the one check that `--inline
    /// off` builds a different executable, for the six programs below, so
    /// part 4 cannot pass on x86_64 by comparing two identical builds of
    /// them (a review follow-up). It builds no arm64 code:
    /// nothing checks that part 4's arm64 builds differ.
    #[test]
    fn lsc_inline_off_builds_behave_as_inlined_builds() {
        let directory = scratch("inline");
        let build = |source: &Path, out: &Path, inline: &[&str]| {
            Command::new(lsc_bound())
                .current_dir(root())
                .args(build_flags(source))
                .args(inline)
                .arg(source)
                .arg("-o")
                .arg(out)
                .checked_output()
        };
        let names = ["maps", "strings", "closures", "tasks-fanout", "ed25519", "crypto-hash"];
        let failures: Vec<String> = std::thread::scope(|scope| {
            let runs: Vec<_> = names
                .iter()
                .map(|name| {
                    let directory = &directory;
                    scope.spawn(move || {
                        let source = root().join("tests/programs").join(format!("{name}.lsc"));
                        let on = directory.join(format!("{name}.on"));
                        let off = directory.join(format!("{name}.off"));
                        succeeded(&format!("lsc {name}"), &build(&source, &on, &[]));
                        succeeded(
                            &format!("lsc --inline off {name}"),
                            &build(&source, &off, &["--inline", "off"]),
                        );
                        let mut found = Vec::new();
                        if std::fs::read(&on).unwrap() == std::fs::read(&off).unwrap() {
                            found.push(format!("{name}: `--inline off` built the same executable"));
                        }
                        // Each run's status, stdout and stderr, or why it was stopped.
                        let ended = |program: &Path| {
                            format!(
                                "{:?}",
                                run(program).map(|output| (
                                    output.status,
                                    String::from_utf8_lossy(&output.stdout).into_owned(),
                                    String::from_utf8_lossy(&output.stderr).into_owned()
                                ))
                            )
                        };
                        let (inlined, kept) = (ended(&on), ended(&off));
                        if inlined != kept {
                            found.push(format!("{name}: inlined {inlined}\nwith `--inline off` {kept}"));
                        }
                        found
                    })
                })
                .collect();
            runs.into_iter().flat_map(|run| run.join().unwrap()).collect()
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        let source = root().join("tests/programs/maps.lsc");
        let out = directory.join("refused");
        for (given, said) in [
            (&["--inline", "maybe"][..], "`--inline` takes `on` or `off`, not `maybe`, e.g. --inline off"),
            (&["--inline", "off", "--inline", "on"][..], "usage: lsc "),
        ] {
            let output = build(&source, &out, given);
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(!output.status.success(), "{given:?}: {text}");
            assert!(text.contains(said), "{given:?}: {text}");
            assert!(!out.exists(), "{given:?}");
        }
    }

    /// `out-of-memory.lsc`'s list of 100,000,000 ints outgrows a 64 MiB
    /// address space. When `mmap` gives the heap no new chunk, the program
    /// stops as lsc.must stops one, with the Rust lsc's line for a heap
    /// with no budget on stderr and SIGKILL, rather than use the error as
    /// an address. The line names the push that ran out, its own line 8, as
    /// lsc's does (before, lsc2 named `main`'s `fn` line, 5).
    #[test]
    fn lsc_programs_stop_when_mmap_fails() {
        use std::os::unix::process::ExitStatusExt;
        let program = scratch("out-of-memory").join("out-of-memory");
        let source = root().join("tests/compiler_lsc_n9/out-of-memory.lsc");
        lsc_build(&source, &program);
        let output = Command::new("sh")
            .arg("-c")
            .arg("ulimit -v 65536 && exec \"$0\"")
            .arg(&program)
            .stdin(Stdio::null())
            .checked_output();
        assert_eq!(output.status.signal(), Some(9), "{:?}", output.status);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "lsc: out of memory: the operating system refused a heap allocation in main ({}:8)\n",
                // From the program's folder.
                "out-of-memory.lsc"
            )
        );
    }

    /// lsc2 takes `--memory` in the source's units, as lsc does
    /// (src/sizes.rs, docs/upgrading/2026-11.md, N41): `64_mb` is
    /// 64,000,000 bytes and `64_mib` 67,108,864, as `mem.budget()` shows,
    /// and the old `64mb` is an error that says what to write.
    #[test]
    fn lsc_takes_sizes_in_the_sources_units() {
        let source = root().join("tests/compiler_lsc_n9/memory-budget.lsc");
        let program = scratch("decimal-memory").join("memory-budget");
        let build = |size: &str| {
            Command::new(lsc_bound())
                .current_dir(root())
                .arg("--dev")
                .args(["--memory", size])
                .arg(&source)
                .arg("-o")
                .arg(&program)
                .checked_output()
        };
        let old = build("64mb");
        let said =
            format!("{}{}", String::from_utf8_lossy(&old.stdout), String::from_utf8_lossy(&old.stderr));
        assert!(!old.status.success(), "{said}");
        assert!(said.contains("invalid memory size `64mb`: write `64_mib`, the size it meant"), "{said}");
        assert!(!program.exists());
        for (size, budget) in [("64_mb", "64000000"), ("64_mib", "67108864")] {
            succeeded(&format!("lsc --memory {size}"), &build(size));
            let output = Command::new(&program).stdin(Stdio::null()).checked_output();
            assert!(output.status.success(), "{size}: {:?}", output.status);
            assert_eq!(String::from_utf8_lossy(&output.stdout), format!("budget {budget}\n"), "{size}");
        }
    }

    /// `then-drops.lsc` waits for 40,000 `.then` tasks, each over a task
    /// that gives a 1,000-int list and with a callback that gives another,
    /// about 660 MB in all, so its expected line in a 256 MiB address space
    /// says that a `.then` task's handle reaches its last reference and its
    /// packet drops (lower_lists.lsc, `isFresh`; lower_tasks.lsc,
    /// `lowerThenDrop`). Without the drop it stops, out of memory.
    #[test]
    fn lsc_then_tasks_release_their_packets() {
        prints_its_lines_within("then-drops", 262_144);
    }

    /// `handle-drops.lsc` opens 100 Unix listeners, one after another on
    /// one path, keeps 10 more in a list of structs, serves a connection
    /// that its task drops, starts 100 processes, whose `stdout` it reads,
    /// each in a function that returns without `close`, and serves a
    /// connection that a task's packet, a list and a closure hold too. Its
    /// expected lines, which the Rust lsc's build prints too, under a limit
    /// of 64 descriptors say that each handle closes at its last reference
    /// (lower_tasks.lsc, `isHandle`, `countHandle`; lower_runtime.lsc,
    /// `releaseDropping`): the path is free again, the peer reads the
    /// stream's end once its last holder ends, and the pipes do not run
    /// out. Without the drops it prints `listen 1 true true` and waits
    /// forever for the stream's end.
    #[test]
    fn lsc_handles_close_at_their_last_reference() {
        prints_its_lines_under("handle-drops", "-n 64");
    }

    /// `handle-optional-drops.lsc` accepts 100 connections through
    /// `maybe?.accept()`, then registers a child's stop through
    /// `maybe?.stopOnExit()` three ways. Its expected lines, which the Rust
    /// lsc's build prints too, under a limit of 64 descriptors say that each
    /// accepted stream holds a reference of its own that its place
    /// releases, so it closes as the pass ends, and that a `Cleanup` from
    /// `?.` is released once, beside the exit list's (lower_io.lsc,
    /// `givesHandle`; lower_lists.lsc, `isFresh`). Without it,
    /// accept fails once the descriptors run out.
    #[test]
    fn lsc_optional_accepts_close_at_their_last_reference() {
        prints_its_lines_under("handle-optional-drops", "-n 64");
    }

    /// `frees.lsc`'s, `frees-heads.lsc`'s, `frees-temps.lsc`'s,
    /// `frees-service-args.lsc`'s, `frees-blocks.lsc`'s, `frees-results.lsc`'s,
    /// `frees-bytes-sources.lsc`'s and `frees-bytes-builders.lsc`'s loops
    /// would leak more than 64 MiB if their places kept what they hold, so
    /// their expected lines in a 64 MiB address space say that the stopgap
    /// heap reuses what places release (heap.lsc, `releaseOps`). Without the
    /// releases each stops before its first line.
    #[test]
    fn lsc_programs_reuse_what_their_places_release() {
        for name in [
            "frees",
            "frees-heads",
            "frees-temps",
            "frees-service-args",
            "frees-blocks",
            "frees-results",
            "frees-bytes-sources",
            "frees-bytes-builders",
        ] {
            reuses_what_its_places_release(name);
        }
    }

    /// `frees-services.lsc` makes 20,000 service instances in each of its
    /// four loops, about 17 KiB each before services were freed, so its expected lines in
    /// a 64 MiB address space say that a service's handle is counted, that
    /// its last release ends the runner and frees the state and what its
    /// fields hold (lower_services.lsc), and that a burst of runners that
    /// end with no request leaves the runtime's list in one step each
    /// (runtime/tasks.lsc, `serviceFinished`). Its first line also says
    /// that RSS grew under 256 bytes for each instance made and called
    /// once. Before the fix it stopped in its first loop.
    #[test]
    fn lsc_service_instances_are_freed() {
        reuses_what_its_places_release("frees-services");
    }

    /// `frees-stream-writes.lsc` writes 10,000 new 8 KB `Bytes` to a unix
    /// connection in each of its loops, timed, untimed and bound, about
    /// 80 MB a loop, so its expected lines in a 64 MiB address space say
    /// that a `Stream`'s `write` releases a new argument after the call
    /// (lower_frees.lsc, `readsKid`). Before, each one leaked: a downstream proxy's
    /// 190 bytes a request. Main's build of it runs
    /// out in its first loop, and its reader task then waits until the
    /// run's wall limit fails it.
    #[test]
    fn lsc_stream_writes_release_their_new_bytes() {
        reuses_what_its_places_release("frees-stream-writes");
    }

    /// Six of `frees-generators.lsc`'s seven loops read new 1,000-string
    /// lists from sequences, 80 MB or more a loop, so its expected lines in a
    /// 64 MiB address space say that a `for` over a sequence releases each
    /// item as its pass ends, and that `next()` and `collect()` give new
    /// values (lower_generators.lsc, `seqFor`, `givesItems`). Without the
    /// releases it stops before its first line.
    #[test]
    fn lsc_sequence_items_are_released() {
        reuses_what_its_places_release("frees-generators");
    }

    /// `frees-generator-states.lsc`'s six loops read sequences whose
    /// states hold new 1,000-string lists, 80 MB or more a loop, so its
    /// expected lines in a 64 MiB address space say that a sequence's last
    /// release releases its arguments, its frame and the copies of the
    /// loops that its last `yield` left running, and that a loop in a
    /// generator releases its copy as it ends (lower_generators.lsc,
    /// `lowerGeneratorDrops`; lower_frees.lsc, `holdLoop`). Without the
    /// releases it stops before its first line.
    #[test]
    fn lsc_sequence_states_are_released() {
        reuses_what_its_places_release("frees-generator-states");
    }

    /// `frees-generator-bindings.lsc`'s four loops run generators whose
    /// bindings hold new 1,000-string lists, 80 MB or more a loop, so its
    /// expected lines in a 64 MiB address space say that a generator's
    /// bindings are released as its sequence ends, by its end, a `return`
    /// or a `!`, and, with the copy that a pipe-case `if` reads, as a
    /// sequence dropped at a `yield` goes (lower_frees.lsc,
    /// `releaseSequence`; lower_generators.lsc, `lowerGeneratorDrops`).
    /// Without the releases it stops before its first line.
    #[test]
    fn lsc_generator_bindings_are_released() {
        reuses_what_its_places_release("frees-generator-bindings");
    }

    /// `frees-optionals.lsc`'s five loops read `?.` calls and `?.f` of new
    /// 16 KB lists, `Bytes` and structs, 80 MB or more a loop, so its
    /// expected lines in a 64 MiB address space say that a new receiver is
    /// released after the call or the field, and that a new result holds
    /// no reference too many, also as a call's argument, and that a new
    /// interface value passed to one through a table is released after it
    /// (lower_typed.lsc, `lowerOptionalCall`; lower_frees.lsc, `readsKid`).
    #[test]
    fn lsc_optional_receivers_are_released() {
        reuses_what_its_places_release("frees-optionals");
    }

    /// `frees-get-or.lsc`'s six loops read `xs.get(i) ?: fallback` of new
    /// 16 KB strings, structs, 1,000-string lists and tuples that hold them,
    /// and numbers and bytes of new lists and Bytes that only the read holds,
    /// 80 MB or more a loop, so its expected lines in a
    /// 64 MiB address space say that the one bounds check with no union
    /// between (lower_lists.lsc, `listGetOr`) takes and gives back the
    /// references the union's path
    /// did: an element compared or read where it lies, a kept copy, a new
    /// fallback, a new whole, a new list's element, one whose list a later
    /// `mut` argument writes, a returned one and a fallback that breaks.
    #[test]
    fn lsc_get_or_elements_are_released() {
        reuses_what_its_places_release("frees-get-or");
    }

    /// `frees-traces.lsc` checks that the heap's bytes in use come back
    /// after 20,000 errors that a generator's `!` makes, 20,000 lists that
    /// `e?.trace()` gives and 40,000 errors that `catch` replaces (L3.3;
    /// lower_generators.lsc, `errorItem`; lower_lists.lsc, `isFresh`;
    /// lower_typed.lsc, `lowerCoalesce`).
    #[test]
    fn lsc_error_traces_are_released() {
        reuses_what_its_places_release("frees-traces");
    }

    /// `iterator-cast-of-binding.lsc`: `held as Iterator<String>` of a
    /// binding takes a reference of its own, so the state outlives the cast's
    /// block. Counted as new, the state was released twice, and the program
    /// crashed in 64 MiB (a reviewer's program).
    #[test]
    fn lsc_iterator_cast_of_a_binding_keeps_its_count() {
        reuses_what_its_places_release("iterator-cast-of-binding");
    }

    /// `frees-families.lsc`'s loop makes six calls that each box a member
    /// as its family, 1.5 million times, 96 MB a call if no payload were
    /// freed, so its expected lines in a 64 MiB address space say that a
    /// call releases the boxes its arguments made, that a return's box has
    /// one reference, and that a payload's last release frees it
    /// (lower_families.lsc). Without them it stops before its first
    /// line; a count too low prints the wrong message.
    #[test]
    fn lsc_family_payloads_are_freed() {
        reuses_what_its_places_release("frees-families");
    }

    /// `frees-family-boxes.lsc`'s loops box 200,000 new members as their
    /// family, by a return, a declared local and a `| null` result, and
    /// narrow 200,000 family values to their member, bound or passed on,
    /// each member with two new Strings, under an 8 MiB budget, so its
    /// expected lines say that each box and each narrowed member releases
    /// what it holds. Until Nov 13 2026 the program stopped in its first
    /// loop with the budget's line (the lsc team's `--checked-heap` probe:
    /// 3 blocks live per pass).
    #[test]
    fn lsc_new_family_boxes_are_freed() {
        reuses_what_its_places_release("frees-family-boxes");
    }

    /// `frees-family-places.lsc`'s loops box 100,000 members as their
    /// family in each other place that keeps one (a field, a list's
    /// element, a push and an insert, a map's value, a tuple, a `now`, a
    /// `?:` fallback, a generator's item, a declared local of a binding),
    /// return a narrowed family binding as its member and read a field off
    /// one, each member with two new Strings, under an 8 MiB budget, so its
    /// expected lines say that each place keeps a boxed member's references
    /// once (lower_families.lsc, `keepConverted`) and that a narrowed
    /// binding never moves out (`familyUnboxes`). Until Nov 13 2026 each
    /// loop leaked 3 or 4 blocks per member (the lsc team's probes).
    #[test]
    fn lsc_family_places_are_freed() {
        reuses_what_its_places_release("frees-family-places");
    }

    /// `frees-family-bangs.lsc`'s loops pass 200,000 error members up with
    /// a generator's `!`, from a binding of a union, from a binding of the
    /// member and from a new value, each member boxed as the item's family
    /// with two new Strings, under an 8 MiB budget, so its expected lines
    /// say that the item takes the box's one reference
    /// (lower_generators.lsc, `errorItem`), as a function's `!` does. Until
    /// Nov 13 2026 the program stopped in its first loop with the budget's
    /// line (the lsc team's `--checked-heap` probe: 4 blocks live per
    /// pass).
    #[test]
    fn lsc_generator_bangs_free_family_boxes() {
        reuses_what_its_places_release("frees-family-bangs");
    }

    /// `frees-family-calls.lsc`'s loops box 200,000 members as the family
    /// that an interface's method, a closure or a service's method takes,
    /// and as a map's `getOr` fallback, each with two new Strings, under an
    /// 8 MiB budget, so its expected lines say that each call releases the
    /// boxes its arguments made once it returns (lower_families.lsc,
    /// `releaseArgumentBoxes`), and that `getOr`'s result holds the box's
    /// reference alone (lower_maps.lsc, `mapGetOr`). Until Nov 13 2026 the
    /// program stopped in its first loop with the budget's line
    /// (the lsc team's `--checked-heap` probes: 4 blocks live per call).
    #[test]
    fn lsc_indirect_calls_free_family_boxes() {
        reuses_what_its_places_release("frees-family-calls");
    }

    /// `frees-family-closures.lsc`'s loops pass 200,000 members to list
    /// methods' closures that take their family (`any`, `map`, `fold`,
    /// `sortedBy`, `minBy`, `flatMap` and `sortedWith`'s comparator), each
    /// with two new Strings, under an 8 MiB budget, so its expected lines
    /// say that each method releases the box it made for each call of its
    /// closure once the call returns, and that `fold`'s total of the family
    /// keeps the member its closure gives once (lower_families.lsc,
    /// `keepConverted`). Until Nov 13 2026 the program stopped in its first
    /// loop with the budget's line (the lsc team's `--checked-heap`
    /// probes: 4 blocks live per call, 3 for `fold`'s total).
    #[test]
    fn lsc_list_method_closures_free_family_boxes() {
        reuses_what_its_places_release("frees-family-closures");
    }

    /// `frees-family-compares.lsc`'s loops compare 200,000 family values
    /// with members, by `==`, a list's `contains` and a pipe case's
    /// `| ==`, each member with two new Strings, under an 8 MiB budget, so
    /// its expected lines say that each compare releases the box it made
    /// of a member (lower_equality.lsc, `structuralBinary`). Until Nov 13
    /// 2026 the program stopped in its first loop with the budget's line
    /// (the lsc team's `--checked-heap` probes: 4 blocks live per
    /// compare).
    #[test]
    fn lsc_family_compares_free_their_boxes() {
        reuses_what_its_places_release("frees-family-compares");
    }

    /// `heap-budget-reclaim.lsc` frees about 800 KB of small blocks under a
    /// 1,500,000-byte budget and then asks for 700,000 bytes, makes small
    /// blocks at the budget's edge, and has eight tasks free theirs before
    /// one more such block, so its expected lines say that `alloc` merges
    /// the freed blocks that lie side by side and cuts a block from them
    /// where neither a free list nor the budget's room gives one, and that
    /// no thread keeps freed blocks to itself under a budget below 16 MiB
    /// (compiler/lsc/heap.lsc, `reclaimOps`, `threadCachesFrom`). Its sums
    /// say that no block overlaps another. Without the merge it stops at
    /// its first such block with the budget's line.
    #[test]
    fn lsc_heap_reclaims_freed_blocks_under_a_budget() {
        prints_its_lines_from("heap-budget-reclaim", "exec \"$0\"");
    }

    /// `stopped-wait-family.lsc`'s tasks are stopped, by `within` and by
    /// `h.cancel()`, while they wait on another task's `int | Failure` and
    /// `int | IoError`, so its expected lines say that the stop check comes
    /// before the wait's trace place (compiler/lsc/lower.lsc,
    /// `lowerNodeAs`) and the stopped call's zero value is never read. With
    /// the place first, its build crashed with SIGSEGV. Since the
    /// Rust lsc's fix, it is in `OWN` too.
    #[test]
    fn lsc_stopped_waits_add_no_place_to_their_families() {
        prints_its_lines_from("stopped-wait-family", "exec \"$0\"");
    }

    /// `frees-new-table-args.lsc`'s loops pass 200,000 new structs,
    /// Strings, lists and error members through an interface's table,
    /// `?.` too, each with two new Strings or more, under an 8 MiB budget,
    /// so its expected lines say that each call releases the new values it
    /// was passed once it returns (lower_frees.lsc, `readsKid`), and that
    /// a `mut self` method that keeps them, or a generator's sequence,
    /// keeps a copy of its own. Until Nov 13 2026 the program stopped in
    /// its first loop with the budget's line (the lsc team's
    /// `--checked-heap` probes: 1 block live per call for a struct with one
    /// new String, 3 for an error member).
    #[test]
    fn lsc_table_calls_free_new_arguments() {
        reuses_what_its_places_release("frees-new-table-args");
    }

    /// `frees-new-searches.lsc`'s loops search a list 200,000 times with
    /// `contains` and `indexOf` for a new String or a new struct of two
    /// new Strings, under an 8 MiB budget, so its expected lines say that
    /// each search releases a new needle once it ends (lower_frees.lsc,
    /// `readsKid`). Until Nov 13 2026 the program stopped in its first loop
    /// with the budget's line (the lsc team's `--checked-heap` probes: 1
    /// block live per search of a new String).
    #[test]
    fn lsc_list_searches_free_new_needles() {
        reuses_what_its_places_release("frees-new-searches");
    }

    /// `frees-new-compares.lsc`'s loops `compare` and `equals` 200,000
    /// pairs of new Strings, `Bytes`, tuples and structs that derive `Key`
    /// and `Order`, and feed a `Hasher` a new String 200,000 times, under
    /// an 8 MiB budget, so its expected lines say that each built-in or
    /// derived method releases its new operands once it ends
    /// (lower_frees.lsc, `readsKid`). Until Nov 13 2026 the program stopped
    /// in its first loop with the budget's line (the lsc team's
    /// `--checked-heap` probes: 2 blocks live per `compare` of two new
    /// Strings).
    #[test]
    fn lsc_compares_free_new_operands() {
        reuses_what_its_places_release("frees-new-compares");
    }

    /// `frees-new-tests.lsc`'s loops test 200,000 new values with `is` and
    /// `fits`: a call's union and `Note | null`, and the error member that
    /// `minBy` and `find` pick and trace, under an 8 MiB budget, so its
    /// expected lines say that each test releases a new value once it ends
    /// (lower_frees.lsc, `readsKid`). Until Nov 13 2026 the program stopped
    /// in its first loop with the budget's line (the lsc team's
    /// `--checked-heap` probes: 3 blocks live per `xs.minBy(f) is
    /// NotFoundError`).
    #[test]
    fn lsc_tests_free_new_values() {
        reuses_what_its_places_release("frees-new-tests");
    }

    /// `frees-new-given-back.lsc`'s loops call a String's `text()` and
    /// `to(String in lo..hi)` 200,000 times on a new String, under an 8 MiB
    /// budget, so its expected lines say that each releases the new String
    /// once it ends and gives a value with references of its own
    /// (lower_frees.lsc, `readsKid`, `ownResult`). Until Nov 13 2026 the
    /// program stopped in its first loop with the budget's line
    /// (the lsc team's `--checked-heap` probes: 1 block live per call).
    #[test]
    fn lsc_given_back_strings_are_freed() {
        reuses_what_its_places_release("frees-new-given-back");
    }

    /// `frees-new-string-inputs.lsc`'s loops pass 200,000 new Strings to
    /// builtin methods that only read them: a list's `join` as its
    /// separator, a `Bytes`' `pushUtf8`, `Bytes.fromHex`,
    /// `Bytes.fromBase64` and `Bytes.fromBase64Url`, `int.parse`,
    /// `uint32.parse` with `radix:`, and `float64.fromText` and
    /// `float32.fromText`, under an 8 MiB budget, so its expected lines
    /// say that each method releases a new String once it ends
    /// (lower_frees.lsc, `readsKid`). Until Nov 13 2026 the program stopped
    /// in its first loop with the budget's line (the lsc team's
    /// `--checked-heap` probes: 1 block live per call).
    #[test]
    fn lsc_string_inputs_are_freed() {
        reuses_what_its_places_release("frees-new-string-inputs");
    }

    /// `frees-env-with.lsc`'s loops make 50,000 new `env.with` lists, 50,000
    /// `env.list()` results under one (a new list the environment unit
    /// makes) and 50,000 new `fs.read.under` paths, each again as a task's
    /// call (whose packet carries them), under an 8 MiB budget,
    /// so its expected lines say that a narrowing's new operand is released
    /// once its call ends (lower_frees.lsc, `readsKid`) and that the merged
    /// list is lsc's own (lower_io.lsc, `adoptTextList`). Before, the
    /// program stopped in its first loop with the budget's line.
    #[test]
    fn lsc_narrowing_operands_are_freed() {
        reuses_what_its_places_release("frees-env-with");
    }

    /// `frees-new-results.lsc`'s three loops each make 200,000 `?.` calls
    /// under an 8 MiB budget:
    /// - the cancel-after-a-wait loop: `h?.cancel()` of a finished
    ///   `Task<String> | null`, whose result is a new String;
    /// - the waiting-task loop: `h?.cancel()` of a task that can never
    ///   finish, which always gives `CancelledError`;
    /// - the service loop: a service's `od?.shout(i)` of a `Shouter | null`,
    ///   whose result is a new String.
    ///
    /// So its expected lines say that the place each result fills releases
    /// it (compiler/lsc/lower_lists.lsc, `isFresh`) and that a service's
    /// `?.` call is a request (lower_services.lsc, `isServiceCall`). Until
    /// Nov 13 2026 the program stopped in the cancel-after-a-wait loop with
    /// the budget's line (the lsc team's `--checked-heap` probes: 1 block
    /// live per `h?.cancel()`), and the service loop alone crashed (SIGSEGV)
    /// at its first call.
    #[test]
    fn lsc_optional_call_results_are_freed() {
        reuses_what_its_places_release("frees-new-results");
    }

    /// `frees-code-point-text.lsc`'s five loops each make 200,000 calls of
    /// `c.codePointText()` past ASCII, each a new String, under an 8 MiB
    /// budget: kept in a name as the union, released when the next
    /// replaces it; through `!`; through `catch`; narrowed by `is`; and
    /// dropped. So its expected lines say that each place the
    /// result fills releases it.
    #[test]
    fn lsc_code_point_texts_are_freed() {
        reuses_what_its_places_release("frees-code-point-text");
    }

    /// `frees-optional-capabilities.lsc`'s loops run operations on optional
    /// capabilities, whose value, where the capability is present, is the
    /// plain operation's (compiler/lsc/lower_optional.lsc,
    /// `lowerOptionalCapabilityCall`), under an 8 MiB budget: 200,000
    /// `random?.bytes(64)` draws, 20,000 `fs?.writeText` writes and 50,000
    /// `fs?.info` and `env?.get` lookups of a new argument, 10,000
    /// `fs?.readTextStrict` reads of a 4 KB page, 200,000 `random?.hex`
    /// draws and 200,000 `fs?.open` opens. So its expected lines say that
    /// each frees what it makes or reads as its plain operation does
    /// (lower_bytes.lsc, `drawsBytes`; lower_frees.lsc, `readsKid`;
    /// lower_lists.lsc, `isFresh`; lower_io.lsc, `givesHandle`). Until Nov
    /// 14 2026 each check took only a method node, and the program stopped
    /// in its first loop with the budget's line (the lsc team's
    /// `--checked-heap` probes: 1 block live a draw or a read in 1,000 of
    /// each, 3,000 for 1,000 `env?.get` and 1,000 `fs?.info` lookups
    /// together, and 3,003 for 3,000 opens, whose handles stayed open, so
    /// that under `ulimit -n 1024` the 1,022nd failed: "too many open
    /// files"). It is not in
    /// tests/compiler_lsc_checked_heap.rs's `FREES`: its `env` and `fs`
    /// calls keep blocks for the whole run in their plain forms too (28 for
    /// the environment on a host with 24 variables, and 1 or more for its
    /// `fs` calls, which 1,000 calls at one site do not grow), so its count
    /// is not 0 and not the same on every host.
    #[test]
    fn lsc_optional_capability_operations_are_freed() {
        reuses_what_its_places_release("frees-optional-capabilities");
    }

    /// `optional-capability-debug-map.lsc`'s only form of a map is
    /// `log?.debug(m)`, so its expected lines say that the call links the
    /// maps unit's exports that a map's form reads (compiler/lsc/
    /// lower_show.lsc, `printsMap`). Until Nov 14 2026 lsc refused it:
    /// "found no label for the runtime export `lsc_map_used`".
    #[test]
    fn lsc_an_optional_debug_of_a_map_builds() {
        reuses_what_its_places_release("optional-capability-debug-map");
    }

    /// `frees-interfaces.lsc`'s loop boxes structs into interface values
    /// 1.5 million times at each of a dozen places, 96 MB a place if no
    /// payload were freed, so its expected lines in a 64 MiB address space
    /// say that each place that holds an interface value counts its
    /// payload, that a payload's last release frees it, and that a table
    /// is made once for each type (lower_interfaces.lsc): bindings,
    /// temporaries read as receivers and arguments, results, list elements,
    /// map entries and fields, new and replaced, a look inside, a `mut
    /// self` method's copy, a closure's capture and an interface value
    /// made of another. Without them it stops before its first line; a
    /// count too low prints the wrong names.
    #[test]
    fn lsc_interface_payloads_are_freed() {
        reuses_what_its_places_release("frees-interfaces");
    }

    /// `frees-pipe-cases.lsc`'s first seven loops each make 200,000 right
    /// sides or more of pipe-case compares, of a struct, a list, a union, a
    /// tuple, `Bytes`, a String and Strings that `| <` and `| >=` order,
    /// under an 8 MiB budget, and the last compares with a binding, so its
    /// expected lines say that a compare case releases a new right side
    /// after its compare, as the binary operator releases its operands,
    /// and keeps the subject and a bound right side (lower_frees.lsc,
    /// `readsKid`; lower_typed.lsc, `lowerPipeIf`). Without the release it
    /// stops in its first loop with the budget's line.
    #[test]
    fn lsc_pipe_case_compares_release_their_right_sides() {
        reuses_what_its_places_release("frees-pipe-cases");
    }

    /// `frees-tuples.lsc`'s loops would leak more than 64 MiB if the
    /// bindings of `(a, b) = value` kept what they hold, so
    /// its expected lines in a 64 MiB address space say that their block
    /// releases them.
    #[test]
    fn lsc_programs_release_the_parts_of_a_tuple() {
        reuses_what_its_places_release("frees-tuples");
    }

    /// `frees-tuple-if.lsc` destructures tuples from `if`/`elif`/`else`,
    /// pipe-case `if`, `?:` with an `if` fallback and calls with `if`
    /// arguments under `--memory 8_mib`, and, as a guard, a waited `if`
    /// expression: each `=` loop would pass the 8 MiB budget if `tuple-bind`
    /// skipped holding the destructured bindings.
    #[test]
    fn lsc_programs_release_tuples_destructured_from_ifs() {
        reuses_what_its_places_release("frees-tuple-if");
    }

    /// `frees-moves.lsc` edits a 40 MB `Bytes` through 100 calls that move
    /// it into a parameter that the callee owns (lower_moves.lsc),
    /// so its expected lines in a 64 MiB address space say
    /// that no call copies it: without the moves it runs out of memory at
    /// the first call. Its two million calls that return before the move
    /// would leak more than 64 MiB if they did not release the parameter.
    /// Its last three lines say that a binding given to two owned
    /// parameters moves into neither (`movesArgument`), that a parameter
    /// read again is not owned (`movedOnce`), and that a call that does not
    /// move its argument retains it (`giveArgument`). Without each check,
    /// its line differs: an argument reads an emptied place, or a list
    /// reads freed memory.
    /// It is not in `OWN`: the Rust lsc's build copies the `Bytes` past its
    /// own 64 MiB heap until the Rust lsc moves too (the value-copy design).
    #[test]
    fn lsc_moves_give_an_owned_parameter_its_references() {
        reuses_what_its_places_release("frees-moves");
    }

    /// `frees-borrows.lsc` reads plain bindings that borrow another's place,
    /// with no copy and no counts (lower_moves.lsc): returned after
    /// the caller's binding ends, captured, passed to a task, kept in a
    /// list, a branch's value, copied with `mut` and changed, borrowed
    /// twice, and in a loop that `break` and `continue` leave. Each line
    /// differs, or the run reads freed memory, where a borrow gives
    /// references it does not hold; tests/compiler_lsc_checked_heap.rs
    /// runs it under `--checked-heap`, which stops at such a count and
    /// counts a block a borrow left live.
    #[test]
    fn lsc_borrowed_bindings_hold_no_references() {
        reuses_what_its_places_release("frees-borrows");
    }

    /// `frees-appends.lsc`'s loops would leak more than 64 MiB if a
    /// `Bytes`' `+`, a list's `pop` or a `?:` gave a value whose place
    /// counted it once more, or if `now b = b + x` made a new buffer each
    /// time and kept the old (a replay task:
    /// 11.9 GB). Without the fix it stops before its first line. Its last
    /// line says that a `pop` from a shared buffer, an append to a shared
    /// `Bytes` and a binding of `none() ?: held` leave the other holder's
    /// bytes alone.
    #[test]
    fn lsc_appends_pops_and_fallbacks_release() {
        reuses_what_its_places_release("frees-appends");
    }

    /// `frees-try-push.lsc`'s loops would leak more than 64 MiB if a
    /// `tryPush` counted a new value's references once more, kept a
    /// binding's value without a reference of its own, or kept the buffer
    /// it copied from a shared list (lower_lists.lsc, `listTryPush`). Its
    /// last line says the shared list keeps its elements, and that no push
    /// was refused.
    #[test]
    fn lsc_try_push_releases() {
        reuses_what_its_places_release("frees-try-push");
    }

    /// `frees-try-push-refused.lsc`'s refused pushes would leak more than
    /// 64 MiB if `tryPush` kept the new value it did not take: a new
    /// `Bytes` (`discardFresh`) or a new task's handle (`discardTask`).
    #[test]
    fn lsc_try_push_refusals_release() {
        reuses_what_its_places_release("frees-try-push-refused");
    }

    /// `frees-strings.lsc`'s loops would leak more than 64 MiB if a String
    /// counted no references, as lsc's did before (an
    /// ot-text task: 557 MB). Without the fix it stops before
    /// its first line. Its eighth line says that an append to a shared
    /// buffer leaves each other holder's bytes alone, and its last that
    /// `text` of a String is not new (lower_strings.lsc, `makesText`):
    /// without that, `s.text()`'s release frees `s`'s buffer, and the line
    /// is not 0 (a review finding).
    #[test]
    fn lsc_strings_release() {
        reuses_what_its_places_release("frees-strings");
    }

    /// S2-18: `frees-select.lsc`'s loops of selects would leak
    /// more than 64 MiB if a `select` kept a received value past its arm,
    /// a value an `await` arm drops, a send's value that a closed channel
    /// refuses or whose arm loses, or a task's result.
    #[test]
    fn lsc_selects_release() {
        reuses_what_its_places_release("frees-select");
    }

    /// S2-18: `frees-semaphores.lsc`'s loops would leak more than
    /// 64 MiB if a Semaphore or a Ticker that a binding or a list holds
    /// stayed, or if a permit that a loop's pass took stayed past the pass
    /// (with its node and a reference to its Semaphore); and its acquires
    /// would wait if a pass's acquire arm kept its permit.
    #[test]
    fn lsc_semaphores_and_tickers_release() {
        reuses_what_its_places_release("frees-semaphores");
    }

    /// `frees-stopped-acquire.lsc`'s 400,000 tasks, each
    /// stopped while a new Semaphore's timed acquire waits in its
    /// deadline's call, would keep more than 16 MiB if the stop left the
    /// Semaphore that a pin holds across that call.
    #[test]
    fn lsc_a_stopped_timed_acquire_releases_its_semaphore() {
        prints_its_lines_within("frees-stopped-acquire", 16_384);
    }

    /// S2-18: `frees-parallel-limit.lsc`'s loops would leak more
    /// than 16 MiB if a `parallelMap(f, limit: n)`'s new list, the Strings
    /// its workers make, its counter or a worker's packet stayed, with a
    /// closure that waits and one that does not. It gets 16 MiB, not
    /// 64, so that its first loop can take a quarter of the turns, which
    /// keeps its arm64 run under qemu inside `ARM64_RUN_LIMIT`.
    #[test]
    fn lsc_parallel_map_limit_releases() {
        prints_its_lines_within("frees-parallel-limit", 16_384);
    }

    /// `stdio-streams.lsc` reads `stdio.input`, at its end, and writes
    /// `stdio.output` and `stdio.error`, each the Stream that the core
    /// unit's `lsc_stdio_stream` gives (compiler/lsc/lower_io.lsc,
    /// `stdioField`). It is not in `OWN`: for arm64 macOS, lsc cannot
    /// compile the core unit's runtime/streams.lsc yet (`` unknown function
    /// `eventDataAt` ``), so no program that holds a Stream builds there.
    /// It runs with no address-space limit, as it checks no release: each
    /// thread the scheduler starts reserves an 8 MiB stack, its workers one
    /// a CPU, so 64 MiB holds about seven. On a 64-CPU box the workers took
    /// that room while the program ran, and the readiness thread that its
    /// first Stream write starts (runtime/streams.lsc) stopped it with
    /// `pthread_create: EAGAIN`, in most runs on one CI host and in some on
    /// another (keep-main-green, Nov 5).
    #[test]
    fn lsc_stdio_fields_are_streams() {
        prints_its_lines_from("stdio-streams", "exec \"$0\"");
    }

    /// A scheduled program's start opens /dev/null onto each of descriptors
    /// 0 to 2 that is closed at launch, before the signal pipe or an open of
    /// the program's can take its number, as the Rust lsc's `main` does
    /// first (compiler/lsc/heap.lsc, `startOps`, calls the io unit's
    /// `lsc_stdio_fill`). With 0 and 2 closed, `stdio-streams.lsc` reads
    /// the end of input at once and its write to `stdio.error` succeeds, so
    /// it prints what it prints with stdin from /dev/null. It runs with no
    /// address-space limit, as `lsc_stdio_fields_are_streams` does.
    #[test]
    fn lsc_start_fills_closed_stdio() {
        prints_its_lines_from("stdio-streams", "exec \"$0\" 0<&- 2>&-");
    }

    /// `frees-reshape.lsc`'s loops would pass a 64 MiB heap if stdlib
    /// S2-08's list methods, a map's `getOr` or `lookup` kept what they
    /// make or read (compiler/lsc/lower_list_reshape.lsc): a `fold`'s old
    /// totals, a new list's copies, a new receiver, a `zip`'s or a
    /// `concat`'s new other list, which lsc kept before, or a new `getOr`
    /// fallback. Its last lines say that the new lists' strings keep their
    /// bytes once new strings take the freed blocks.
    #[test]
    fn lsc_reshaped_lists_release() {
        reuses_what_its_places_release("frees-reshape");
    }

    /// `frees-flat-by.lsc`'s loops would pass a 64 MiB heap if the
    /// `flatMap`, `flatten`, `minBy` or `maxBy` kept what they make
    /// or read (compiler/lsc/lower_list_reshape.lsc): the closure's lists,
    /// a new receiver, a losing key or the best one. The keys are tuples of
    /// new Strings nested four deep, whose release after the scan once read
    /// a garbage address. Its last lines say that
    /// the new lists' strings and the picked elements keep their bytes once
    /// new strings take the freed blocks. tests/list_methods_more.rs's
    /// `flat_and_by_methods_release_what_they_read_and_make` is the Rust
    /// lsc's twin.
    #[test]
    fn lsc_flat_and_by_methods_release() {
        reuses_what_its_places_release("frees-flat-by");
    }

    /// `frees-call-results.lsc`'s loop would leak 734 MB if a method's
    /// result through an interface value, a `?.` call's result and a
    /// struct's text in an interpolation were not released, as lsc's were
    /// not before. Its second line says that the strings
    /// that other places hold keep their bytes once new strings take the
    /// freed blocks.
    #[test]
    fn lsc_call_results_release() {
        reuses_what_its_places_release("frees-call-results");
    }

    /// `frees-capability-args.lsc`'s loops would pass a 64 MiB heap if a
    /// capability operation kept the new Strings it reads: lsc kept them
    /// before, and ran out of memory in the first loop. Each
    /// `fs.info` error's payload frees its message and its 4 KB path with it,
    /// or the second loop would run out.
    #[test]
    fn lsc_capability_arguments_release() {
        reuses_what_its_places_release("frees-capability-args");
    }

    /// `frees-capability-results.lsc`'s loops would pass a 64 MiB heap if
    /// the results of capability operations stayed: lsc retained each once
    /// more as a place took it, and kept the lists that `fs.list` gives, whose
    /// drop callback its heap does not run.
    #[test]
    fn lsc_capability_results_release() {
        reuses_what_its_places_release("frees-capability-results");
    }

    /// `frees-listings.lsc`'s loops of `fs.list` past 64 names,
    /// `fs.listInfo` and `fs.removeTree` keep no more than its bound of heap
    /// after their warm-up: the io unit's own lists of names, made with a
    /// drop callback that lsc's heap does not run, are released by
    /// runtime/io.lsc's `releaseNames`. Before the fix each stayed, 2.4 to
    /// 9.9 times the bound, and a daemon grew about 100 MB an
    /// hour. It is a fixture of its own, apart from
    /// `frees-capability-results.lsc` and its CPU limit (a review finding),
    /// and lsc builds it for this machine only, so `OWN` does not list it,
    /// as `frees-file-reads.lsc`: its 2,400 listings and removals each take
    /// system calls on an I/O thread, too slow for the arm64 run.
    #[test]
    fn lsc_io_names_lists_release() {
        reuses_what_its_places_release("frees-listings");
    }

    /// `frees-file-reads.lsc` reads a file through a `FileHandle` under an
    /// 8 MiB budget: 1-byte and 64 KiB reads, bound and dropped, 64 KiB
    /// reads that a function passes up by `!`, reads that grow past the
    /// files unit's first 1 MiB buffer, and failed reads and writes. Its
    /// expected lines say that a handle method's result holds references of
    /// its own, which the place it fills releases, as `fs.readBytes`'s does
    /// (lower_io.lsc, `givesIoResult`; lower_lists.lsc, `isFresh`), and that
    /// a read kept to the end keeps its bytes. lsc kept every read's buffer
    /// before, and stopped in its first loop with the budget's line.
    /// lsc builds it for this machine only, so `OWN` does not list it, as
    /// `frees-map-keys.lsc`: its 500,000 1-byte reads each take a system
    /// call on an I/O thread, too slow for the arm64 run.
    #[test]
    fn lsc_file_handle_reads_release() {
        reuses_what_its_places_release("frees-file-reads");
    }

    /// `frees-watch-events.lsc`'s loops would each bump lsc's heap by more
    /// than 500 KB, which its `mem.taken()` lines test, if a Watch's events
    /// stayed: lsc retained each once more as its binding took it (a
    /// review finding). lsc builds it for this machine only, so
    /// `OWN` does not list it, as `frees-map-keys.lsc`: a watch's events come
    /// from inotify here. The heap's count bounds it, more tightly
    /// than a `--memory` budget, which lsc's heap holds to since an earlier change,
    /// would; `ulimit -v` cannot, as the watch unit makes the program
    /// scheduled, and the scheduler's and the streams unit's threads, each
    /// with an 8 MiB stack, left no room in a 64 MiB address space for the
    /// readiness thread that the first `next` starts, even with one worker
    /// (`pthread_create: EAGAIN` on two build hosts).
    #[test]
    fn lsc_watch_events_release() {
        prints_its_lines_from("frees-watch-events", "exec \"$0\"");
    }

    /// `frees-map-keys.lsc`'s loops would pass a 16 MiB heap if a map's set,
    /// `remove`, `get` or `has` kept the String keys it was given or held
    /// (a review finding). lsc builds
    /// it for this machine only, so `OWN` does not list it: its map calls
    /// on 4 KB keys take 4 s here, too slow for the arm64 run.
    #[test]
    fn lsc_map_keys_release() {
        prints_its_lines_within("frees-map-keys", 16_384);
    }

    /// `frees-map-copies.lsc`'s `remove`, `reserve` and put loops would
    /// each pass a 16 MiB heap on its own if the copy that the runtime
    /// makes of a shared map kept the maps unit's drop callback rather than
    /// the map's own drops (runtime/maps.lsc, `writable`), which lsc no
    /// longer stores after each of them. Its set `add` loop stays within
    /// the heap either way, and keeps that path's copies freed. lsc builds
    /// it for this machine only, so `OWN` does not
    /// list it, as `frees-map-keys.lsc`.
    #[test]
    fn lsc_map_copies_release() {
        prints_its_lines_within("frees-map-copies", 16_384);
    }

    /// `frees-sets.lsc`'s loops would pass a 16 MiB heap if a set's `add`,
    /// `remove`, `has`, `Set(xs)`, `union`, `intersection`, `difference`,
    /// `toList`, a list's `unique`, a set in a struct or a set that a map's
    /// value replaces kept the 4 KB Strings it was given, held or made
    /// (stdlib S1-07). lsc builds it for this machine only, so `OWN` does
    /// not list it, as `frees-map-keys.lsc`.
    #[test]
    fn lsc_set_elements_release() {
        prints_its_lines_within("frees-sets", 16_384);
    }

    /// `frees-closure-capabilities.lsc`'s loop would pass a 16 MiB heap if
    /// a closure's environment that holds only capability values, or the
    /// copies of the narrowings it holds, stayed (lower_closures.lsc,
    /// `capturesAny` and `lowerClosureDrops`). lsc builds it for this
    /// machine only, so `OWN` does not list it, as `frees-map-keys.lsc`.
    #[test]
    fn lsc_closure_capability_copies_release() {
        prints_its_lines_within("frees-closure-capabilities", 16_384);
    }

    /// `frees-plain-closure-in-generator.lsc`'s loop would pass a 16 MiB
    /// heap if a closure that passes no capability, made in a body that
    /// holds a narrowed one, had an environment: a generator's binding of
    /// it is never released (a review finding; bind.lsc, `readsCapabilities`).
    #[test]
    fn lsc_plain_closure_carries_no_capabilities() {
        prints_its_lines_within("frees-plain-closure-in-generator", 16_384);
    }

    /// `appends.lsc`'s 100,000 appends to one String would take 10 GB if
    /// each copied the string. Its expected lines in a 64 MiB
    /// address space say that an append grows the buffer and fills it in
    /// place (lower_strings.lsc, `appendedInPlace`, and `appendRestOps`
    /// for its growth).
    #[test]
    fn lsc_programs_append_to_a_string_in_place() {
        prints_its_lines_within("appends", 65_536);
    }

    /// `channel-drops.lsc` drops 20,000 channels, each with two 1,000-int
    /// lists still queued, about 320 MB in all, so its expected line in a
    /// 256 MiB address space says that a channel's drop callback runs at
    /// its last reference and releases what it queues (lower_runtime.lsc,
    /// `releaseSegment`). Without the callback it stops, out of memory.
    #[test]
    fn lsc_channels_release_what_they_queue() {
        prints_its_lines_within("channel-drops", 262_144);
    }

    /// `channel-discards.lsc` discards 40,000 channels that a call returns,
    /// each with a 1,000-int list still queued, about 330 MB in all, so its
    /// expected line in a 256 MiB address space says that a statement's new
    /// handle is released (lower_frees.lsc, `discardFresh`). Without the
    /// release it stops, out of memory.
    #[test]
    fn lsc_discarded_channels_release_what_they_queue() {
        prints_its_lines_within("channel-discards", 262_144);
    }

    /// `channel-fallbacks.lsc` gives a map's `getOr` 40,000 new channels as
    /// fallbacks, each with a 4 KB queue, about 160 MB in all, so its
    /// expected line in a 64 MiB address space says that a new fallback's
    /// handle is released whether or not the key is there (lower_frees.lsc,
    /// `isMapFallback`), and that the channel an absent key gives stays
    /// live for its `close()`. lsc kept each one before.
    #[test]
    fn lsc_getor_channel_fallbacks_release() {
        prints_its_lines_within("channel-fallbacks", 65_536);
    }

    /// `optional-calls-like-methods.lsc` calls methods only through `?.`,
    /// whose method call has the `?.` node's id (compiler/lsc/
    /// lower_typed.lsc, `lowerOptionalCall`): 200,000 passes of a map's
    /// `getOr` with a new fallback channel, under an 8 MiB budget, then a
    /// channel's `tryReceive`, `trySend` and timed `receive`, a list's
    /// `parallelMap` with and without `limit:`, and an `int`'s and a
    /// `float64`'s labeled `text`. Its expected lines say that the fallback
    /// is released as `m.getOr`'s is (lower_frees.lsc, `isMapFallback`),
    /// that the channel's calls and the `text` calls link their units'
    /// exports (lower_tasks.lsc, `taskFormsIn`; units.lsc,
    /// `numberUsesIn`), and that `parallelMap`'s workers read the list
    /// without its null (lower_tasks.lsc, `parallelShape`). The program
    /// starts tasks of its own, which link the spawn `parallelMap` needs,
    /// so whether the `?.` call links it is the next two tests'. Until Nov
    /// 13 2026 the program did not build, and its first loop alone stopped
    /// at the budget (the lsc team's `--checked-heap` probes: 4 blocks
    /// live a pass).
    #[test]
    fn lsc_optional_calls_work_as_their_method_calls() {
        reuses_what_its_places_release("optional-calls-like-methods");
    }

    /// `optional-parallel-map.lsc`'s only task is `xs?.parallelMap(f)` of a
    /// `List<int> | null`, 200,000 passes under an 8 MiB budget, so its
    /// expected line says that the `?.` call links the tasks unit's spawn
    /// by its receiver's type without null (lower_tasks.lsc, `taskFormsIn`
    /// and `mapsInTasks`), and that its workers read the list without its
    /// null and release what they make (`parallelShape`). With the
    /// receiver's own type, lsc2 refused it: "lsc2 has no scheduler to run
    /// tasks yet" (lsc2's lower_tasks.lsc, a review finding of Nov 13 2026).
    #[test]
    fn lsc_an_optional_parallel_map_alone_starts_its_tasks() {
        reuses_what_its_places_release("optional-parallel-map");
    }

    /// `lsc_an_optional_parallel_map_alone_starts_its_tasks` for
    /// `xs?.parallelMap(f, limit: 2)`, in a program of its own
    /// (`optional-parallel-map-limit.lsc`), so neither form links the
    /// spawn for the other.
    #[test]
    fn lsc_an_optional_parallel_map_with_a_limit_alone_starts_its_tasks() {
        reuses_what_its_places_release("optional-parallel-map-limit");
    }

    /// `frees-closures.lsc`'s first six loops each capture a 2,048-number
    /// list a pass, 16 KB, about 160 MB a loop, or 320 MB where a pass makes
    /// two, so its expected lines in a 64 MiB address space say that a
    /// closure's environment drops at its last reference and releases its
    /// captures (lower_closures.lsc, `lowerClosureDrops`): in a binding and a
    /// list, and as a temporary that `map`, `sortedBy` or an invoke calls
    /// (lower_frees.lsc, `readsKid`). Without the drop it stops before its
    /// first line. Its seventh line says that a call holds its closure's
    /// environment while an argument drops the closure's last other
    /// reference (`callClosure`); without that, the line is not 0. Its
    /// eighth line says that the call's pin releases the environment as an
    /// argument leaves the call by `continue`, and its last that a `?.`
    /// call's closure argument is a temporary (`readsKid`); without either,
    /// the program stops before that line.
    #[test]
    fn lsc_closures_release_their_environments() {
        reuses_what_its_places_release("frees-closures");
    }

    /// `frees-closure-tasks.lsc`'s first three loops each capture a
    /// 2,048-number list a pass in a closure that a `.then` packet or a
    /// task's packet holds, about 330 MB a loop, so its expected lines in a
    /// 256 MiB address space say that the packet's drop releases the
    /// closure (lower_tasks.lsc, `lowerThenDrop`, `lowerTaskDrop`). Without
    /// the release it stops before its first line. In its last loop, only
    /// the packet holds the closure once the function that started the
    /// task returns, so the line says that the packet counts its reference
    /// (`spawnCall`, `lowerThen`).
    #[test]
    fn lsc_task_packets_release_their_closures() {
        prints_its_lines_within("frees-closure-tasks", 262_144);
    }

    /// `task-results.lsc` starts 120,000 tasks whose handles no code reads,
    /// each a task statement that ends a task block, a branch of an
    /// `if` without `else`, or a case of an `if subject:` that gives no
    /// value, and each task gives a 1,000-int list, about 980 MB in all.
    /// Its expected line in a 256 MiB address space says that such a
    /// statement's handle is released (lower_tasks.lsc, `lowerAwaitBlock`;
    /// lower_frees.lsc, `branchValue`). Without the release it stops, out
    /// of memory.
    #[test]
    fn lsc_unread_task_results_release_their_lists() {
        prints_its_lines_within("task-results", 262_144);
    }

    /// `name`.lsc, built by lsc, prints its expected lines in a 64 MiB
    /// address space, besides the scheduler's threads'.
    fn reuses_what_its_places_release(name: &str) {
        prints_its_lines_within(name, 65_536);
    }

    /// The address space, in KiB, of the threads that the scheduler may
    /// start with `LSC_CPU_WORKERS=1` (`prints_its_lines_from`): one worker
    /// and up to four I/O threads, each started when work needs it
    /// (runtime/tasks.lsc, `startWanted`), each with an 8 MiB stack
    /// (runtime/linux.lsc, `threadStackBytes`). It runs every lsc
    /// program's `main` (compiler/lsc/units.lsc, `schedulesEveryProgram`).
    const SCHEDULER_THREADS_KIB: u32 = 5 * 8_192;

    /// `name`.lsc, built by lsc, prints its expected lines in an address
    /// space of `kib` KiB, besides the scheduler's threads'.
    fn prints_its_lines_within(name: &str, kib: u32) {
        prints_its_lines_under(name, &format!("-v {}", kib + SCHEDULER_THREADS_KIB));
    }

    /// `name`.lsc, built by lsc, prints its expected lines under `ulimit
    /// <limit>`, within `RUN_LIMIT` of CPU time, so that a run that spins
    /// fails, and within `cpu_limit::wall_limit(RUN_LIMIT)`, 400 s, by the
    /// clock, so that a run that waits forever fails.
    fn prints_its_lines_under(name: &str, limit: &str) {
        prints_its_lines_from(name, &format!("ulimit {limit} && exec \"$0\""));
    }

    /// The programs of tests/compiler_lsc_n9 whose heap test lsc does not
    /// pass yet, each with why, as tests/compiler_lsc/unmatched lists the
    /// programs of tests/programs. Its test checks that it still fails, so
    /// the change that makes lsc pass it deletes its line.
    const UNMATCHED: &[(&str, &str)] = &[];

    /// `name`.lsc, built by lsc, prints its expected lines, run by `sh -c
    /// shell` as `$0`, under the limits that `prints_its_lines_under` names.
    /// For a program of `UNMATCHED`, it does not.
    /// It runs with one CPU worker (`LSC_CPU_WORKERS=1`), so that the
    /// scheduler's threads take the same address space on every host
    /// (`SCHEDULER_THREADS_KIB`), not 8 MiB more for each CPU.
    fn prints_its_lines_from(name: &str, shell: &str) {
        let source = root().join(format!("tests/compiler_lsc_n9/{name}.lsc"));
        // The program's temporary directory is its scratch folder, removed
        // when this test ends, passed or failed: frees-watch-events.lsc
        // makes a tree of about 3,000 bytes there, which it removes itself
        // only when it runs to its end.
        let dir = scratch(name);
        let gone = super::scratch_dirs::RemovedOnDrop(dir.clone());
        let program = dir.join(name);
        lsc_build(&source, &program);
        let expected: String = std::fs::read_to_string(&source)
            .unwrap()
            .lines()
            .filter_map(|line| comments::directive(line, " expect: "))
            .map(|line| format!("{line}\n"))
            .collect();
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(shell)
            .arg(&program)
            .env("LSC_CPU_WORKERS", "1")
            .env("TMPDIR", &dir)
            .stdin(Stdio::null());
        let run = cpu_limit::run(&mut command, RUN_LIMIT);
        if let Some((_, why)) = UNMATCHED.iter().find(|(listed, _)| *listed == name) {
            let matched =
                run.as_ref().is_ok_and(|out| out.status.success() && out.stdout == expected.as_bytes());
            assert!(!matched, "{name} prints its lines now: delete its line in `UNMATCHED` ({why})");
            return;
        }
        let output = run.unwrap_or_else(|error| panic!("{name}: {error}"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}: {:?}\nstderr:\n{stderr}", output.status);
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{name}");
        drop(gone);
        assert!(!dir.exists(), "{name}: {} is left", dir.display());
    }

    /// The maps unit draws its hash seed with runtime/capabilities.lsc's
    /// `lsc.random_word`. When `getrandom` fails, the program says so on
    /// standard error and stops, as the Rust lsc's does, rather than hash
    /// with a zero seed; when a signal interrupts it, the call is made
    /// again. strace makes the calls fail: each with EIO, then the first
    /// with EINTR. Where strace cannot trace, the test says so and passes.
    #[test]
    fn lsc_programs_stop_when_getrandom_fails() {
        use std::os::unix::process::ExitStatusExt;
        let traced = |inject: &str, program: &Path| {
            Command::new("strace")
                .args(["-f", "-o", "/dev/null", "-e", "trace=getrandom", "-e", inject])
                .arg(program)
                .stdin(Stdio::null())
                .output()
        };
        let program = scratch("getrandom").join("maps");
        lsc_build(&root().join("tests/compiler_lsc_n9/maps.lsc"), &program);
        match traced("inject=getrandom:error=EIO", &program) {
            Ok(output) if output.status.signal() == Some(9) || output.status.success() => {
                assert_eq!(output.status.signal(), Some(9), "a failed getrandom: {:?}", output.status);
                assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert!(stderr.contains("lsc: the random source failed (getrandom)\n"), "{stderr}");
            }
            other => {
                eprintln!("strace cannot trace here, so getrandom's failure is not tested: {other:?}");
                return;
            }
        }
        let interrupted = traced("inject=getrandom:error=EINTR:when=1", &program).unwrap();
        let expected = run(&program).unwrap();
        assert!(interrupted.status.success(), "an interrupted getrandom: {:?}", interrupted.status);
        assert_eq!(interrupted.stdout, expected.stdout);
    }

    /// A doc comment does not send a program to N5's path, as lsc2's
    /// catalog checks docs (catalog.lsc). The typed path builds it, and
    /// `1.compare(2)` and `5.equals(5)` call the builtins, as lsc's do,
    /// not the program's free `compare`.
    #[test]
    fn lsc_calls_builtin_methods_beside_a_documented_free_function() {
        let directory = scratch("documented");
        let source = directory.join("free-method-doc.lsc");
        std::fs::write(&source, "/// The free compare.\nfn compare(a: int, b: int) -> int:\n  42\n\nfn equals(x: int, y: int) -> bool:\n  x > y\n\nfn main[log]():\n  print(1.compare(2))\n  print(equals(1, 0))\n  print(5.equals(5))\n").unwrap();
        let program = directory.join("free-method-doc");
        lsc_build(&source, &program);
        let got = run(&program).unwrap();
        assert!(got.status.success(), "{:?}", got.status);
        assert_eq!(String::from_utf8_lossy(&got.stdout), "-1\ntrue\ntrue\n");
    }
}

/// A generator's bindings, and a `?.` call or field on a value that holds a
/// buffer, a new or counted receiver's and a new result, which lsc once
/// refused in a program that links the `crypto` unit, as a secret there
/// would never have been zeroed: lsc builds each, beside
/// `crypto` and in a program that does not name it, and each prints its
/// expected line. tests/l8_crypto.rs checks that the secrets these
/// forms release are zeroed.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn lsc_builds_beside_crypto_what_once_kept_a_secret() {
    // A program's first lines, the value it holds, and that value's type.
    let kinds = [
        (
            "crypto",
            "",
            "crypto.x25519(Bytes(size: 32, fill: uint8(9)), Bytes(size: 32, fill: uint8(9)))",
            "Bytes | crypto.CryptoError",
        ),
        (
            "plain",
            "fn made() -> Bytes | null:\n  Bytes(size: 32, fill: uint8(9))\n\n",
            "made()",
            "Bytes | null",
        ),
    ];
    type Program = fn(&str, &str, &str) -> String;
    let generator: Program = |first, made, _| {
        format!(
            "{first}fn counted(n: int in 0..10) -> Seq<int>:\n  let i = 0\n  while i < n:\n    yield i\n    now i = i + 1\n\nfn main():\n  shared = {made}\n  let total = 0\n  for x in counted(3):\n    now total = total.add(x, saturate)\n  if shared is Bytes: print(shared.length().add(total, saturate))\n"
        )
    };
    let held: Program = |first, made, ty| {
        format!(
            "{first}fn lengths(b: {ty}) -> Seq<int>:\n  copy = if b is Bytes: b else: Bytes()\n  yield copy.length()\n  yield copy.length()\n\nfn main():\n  shared = {made}\n  let total = 0\n  for n in lengths(shared):\n    now total = total.add(n, saturate)\n  print(total)\n"
        )
    };
    let receiver: Program = |first, made, ty| {
        format!(
            "{first}fn maybe(b: {ty}) -> Bytes | null:\n  if b is Bytes: return b\n  null\n\nfn main():\n  shared = {made}\n  print(maybe(shared)?.length() ?: -1)\n"
        )
    };
    let hexed: Program = |first, made, ty| {
        format!(
            "{first}fn maybe(b: {ty}) -> Bytes | null:\n  if b is Bytes: return b\n  null\n\nfn main():\n  shared = {made}\n  print((maybe(shared)?.hex() ?: \"\").length())\n"
        )
    };
    let counted: Program = |first, made, _| {
        format!(
            "{first}fn main():\n  shared = {made}\n  if shared is Bytes:\n    print([shared].get(0)?.length() ?: -1)\n"
        )
    };
    let listed: Program = |first, made, _| {
        format!(
            "{first}fn probe(xs: List<Bytes> | null) -> int:\n  ys = xs?.slice(0, 1)\n  if ys is List<Bytes>: return ys.length()\n  -1\n\nfn main():\n  shared = {made}\n  if shared is Bytes: print(probe([shared]))\n"
        )
    };
    let field: Program = |first, made, ty| {
        format!(
            "{first}struct Box:\n  secret: Bytes\n  tag: int\n\nfn boxed(b: {ty}) -> Box | null:\n  if b is Bytes: return Box(secret: b, tag: 7)\n  null\n\nfn main():\n  shared = {made}\n  print(boxed(shared)?.tag ?: -1)\n"
        )
    };
    let cases = [
        ("generator", generator, "35\n"),
        ("held", held, "64\n"),
        ("receiver", receiver, "32\n"),
        ("counted", counted, "32\n"),
        ("listed", listed, "1\n"),
        ("hexed", hexed, "64\n"),
        ("field", field, "7\n"),
    ];
    let dir = scratch("beside-crypto");
    for (name, program, printed) in cases {
        for (kind, first, made, ty) in kinds {
            let source = dir.join(format!("{name}-{kind}.lsc"));
            std::fs::write(&source, program(first, made, ty)).unwrap();
            let out = dir.join(format!("{name}-{kind}.built"));
            let built = Command::new(lsc_bound())
                .current_dir(root())
                .args(["build", "--dev"])
                .arg(&source)
                .arg("-o")
                .arg(&out)
                .checked_output();
            let said = format!(
                "{}{}",
                String::from_utf8_lossy(&built.stdout),
                String::from_utf8_lossy(&built.stderr)
            );
            assert!(built.status.success(), "lsc build {name}-{kind}.lsc:\n{said}");
            let ran = Command::new(&out).checked_output();
            assert_eq!(String::from_utf8_lossy(&ran.stdout), printed, "{name}-{kind}.lsc built by lsc");
        }
    }
}
