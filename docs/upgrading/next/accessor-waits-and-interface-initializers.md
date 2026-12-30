---
kind: break
fix: none
pr: 41529
---

# Accessor waits and interface initializer effects are checked

1. What changed. With `LSC_WAITS_DECLARED_ONLY=on` or `verify`, local
   `waits` enforcement now sees calls inside rewritten dot-accessors such
   as `items.map(.load())`, even when `load` declares `waits` but currently
   has a pure implementation. Legacy `off` mode still accepts that case.
   In all modes, service field initializers cannot call interface methods
   whose concrete implementations wait; legacy `off` mode now propagates
   those effects through nominal and observed structural interface dispatch
   (`as` boxing/reboxing and instantiated generic bounds), plus helper calls.
2. What they see. An accessor's non-`waits` caller now also gets the existing
   missing-`waits` diagnostic naming its caller and method. An earlier
   call-site proof diagnostic can remain primary.
   Waiting interface calls in service fields get the existing
   `cannot wait in a service initializer` diagnostic. Declared modes may
   instead reject an invalid implementation's declaration or conformance.
3. What to write. Declare `waits` on an accessor's caller, or run
   `lsc fix --waits` for that signature annotation. This does not insert
   a call-site wait; any separate call-site diagnostic still needs repair.
   Keep service initialization pure: do waiting work
   in a `waits` function and pass its result to a service method instead.
   There is no automatic repair for the service's initialization protocol.
4. Who it hits. Programs using the missed accessor form in declared
   modes, or hiding waiting service initialization behind an interface
   in legacy mode. Pure implementations and unrelated same-name methods
   remain accepted.

Loud: `tests/errors/service-interface-waiting-initializer.lsc`.
The opt-in accessor mode matrix and its signature repair are covered in
`compiler/lsc/waits_declared.test.lsc` and `compiler/lsc/fix_waits.test.lsc`.
