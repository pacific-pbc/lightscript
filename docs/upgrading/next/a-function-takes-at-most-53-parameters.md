---
kind: break
fix: none
pr: 25362
---

# A function takes at most 53 parameters; one with more is a build error

From a review.

1. What changed. A function whose stack segment runs out moves its call
   to a new segment. The move holds every argument in the last part of
   the old segment, beside the move's own work, and nothing counted the
   arguments: a function of about 17 or more parameters could write past
   its segment, into the memory below it. That part, the reserve, is now
   2 KiB, and a function of 54 or more parameters is refused at build
   time:
   `` `f` takes 54 parameters, more than a function can take and still
   move to a new stack segment when its own runs out: pass some of them
   together in a struct ``.
   The count includes every parameter lsc adds: one for a result the
   function returns in memory (a String, a List, a struct or another
   aggregate), one for a faulting `gpu` function's fault word, one for a
   service method's state, and one for each
   capability it holds where the program narrows one. The message says
   how many: `takes 54 parameters (53 written, 1 that lsc adds: a
   result's address, a gpu function's fault word, its capabilities'
   values or a service's state)`. A small function that
   calls no function of its own never moves, so it is not limited. A
   function nothing in the program reaches, as a library function the
   program never calls, is a warning that names it, and the build goes
   on (the same as for a frame past `--stack`). Bare metal still
   refuses every such function.
2. Who it hits. A program with a function of 54 or more parameters,
   counting those lsc adds; a function that returns a String takes at
   most 52 written. In this repository, an internal service's
   `resumeWorkerHow` and `resumeWorkerRun` took 54 and 55 (49 and 50
   written, plus 5 lsc adds) until
   a later change passed
   their options as one struct; no function here is over the limit now.
3. What to do. Pass some of the function's parameters together in a
   struct, and give the struct's fields defaults where the callers left
   them out.
