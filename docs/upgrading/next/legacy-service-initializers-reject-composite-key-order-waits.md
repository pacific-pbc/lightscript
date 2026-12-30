---
kind: break
fix: none
pr: 41532
---

# Legacy service initializers reject waiting composite Key/Order operations

1. What changed. With `LSC_WAITS_DECLARED_ONLY=off`, service field
   initializers now follow waiting `hash`, `equals`, and `compare`
   methods through nested tuples and derived Key/Order structs. This
   includes calls through generic bounds, explicit derived methods,
   `==`/`!=`, Map/Set operations, `Hasher.add` delegation, and
   `List.sorted`. Code that previously
   passed despite reaching a wait now reports that the field cannot wait
   in a service initializer. Pure implementations remain accepted.
2. What to do. Keep field initialization non-waiting. Make the relevant
   Key/Order methods pure, or move the waiting computation out of the
   initializer and perform it after construction in a function or method
   allowed to wait. There is no automatic rewrite: choosing when the
   work runs can change program behavior. The declared-only modes are
   unchanged; switching modes is not a substitute for removing a wait
   from service field initialization.
