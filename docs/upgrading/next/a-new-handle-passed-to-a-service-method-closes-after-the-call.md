---
kind: behaviour
fix: none
pr: 5588
---

# A new handle passed straight to a service method, and not kept, closes after the call

1. What changed. A new value passed straight to a service method, as in
   `await desk.serve(listener.accept().await!)`, is released once the call
   returns, as a plain function's argument is. Started as a task,
   as in `task desk.serve(new())`, it is released when the task's own
   reference to it drops, once the task's call is done. lsc2's native
   builds never released it before, so it leaked. For a handle that the
   method does not keep, that release is its last reference, so its drop
   runs after the call. A `Stream` or a `Listener` closes its
   descriptor, a `Process` releases its own references to its streams
   (so a stream of it held elsewhere stays open), and any other handle
   that closes at its last reference closes then. The same holds for a
   handle inside a new struct, list or other value passed that way, when
   nothing else holds it. A method
   that keeps the handle, in a field, a map, a list or another service,
   takes a reference of its own, and the handle stays open while it does.
2. What they see. A peer reads the end of a connection after the call
   instead of never, and a port or a Unix socket's path is free again.
   The Rust lsc, which `lsc` was until lsc-642a423a shipped lsc2 as
   `lsc` (Nov 10), closed such a handle too, at the end of the
   block that made the call: its `service_call` held each argument with
   `hold_temporary`. Only lsc2's builds since then kept the handle open,
   by leaking it.
3. Who it hits. No program found: a search of service method signatures
   in lightscript's lib and tools and our downstream projects (their local
   checkouts, Nov 11) found none that takes a `Stream`, `Listener`,
   `Process`, `FileHandle`, `FileLock` or `Watch` parameter. That search
   read one-line signatures, so it would miss a handle inside a struct
   or list parameter, and a signature split across lines.
4. What to do. To keep a handle open past the call, bind it and keep
   the binding: `s = listener.accept().await!` and then `await desk.serve(s)`
   keeps `s` open to the end of its block. Or have the method keep it,
   in the service's state.

## Behaviour change

A new handle passed straight to a service method that does not keep it
now closes after the call, as it does after a plain function's
call. When the Rust lsc built the program, the handle closed too, at
the end of the block that made the call. lsc2's builds
since lsc-642a423a (Nov 10) never released such an argument, so the
handle stayed open, leaked. To keep it open, bind it in the caller and
keep the binding, or have the method keep it in the service's state.

Not loud: ☑️ whether a method keeps its argument depends on which path
its body takes at run time, not on the call, so no compile error at the
call can tell which calls' handles now close. The source already
meant this, and lsc's builds did it until lsc2 shipped as `lsc`. Only
lsc2's native builds leaked the argument, and the fix makes them do
what the program says (Nov 11, from a review by
Claude Fable 5.2).
