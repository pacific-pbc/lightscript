---
kind: behaviour
fix: none
pr: 4308
---

# A `--stack` arena the OS refuses to map ends the program at start with a line and status 1, not a silent SIGKILL

1. What changed. A program built with `--stack` reserves its stack arena
   before `main` runs. Where the arena is over RLIMIT_AS or physical
   memory, it was refused with a line and status 1, and still is. Where
   it fits under RLIMIT_AS on its own, but the OS refuses to map it, as
   under a limit that the program's own mappings already fill, the
   program was SIGKILLed with nothing on stderr. Now it is refused the
   same way, with a line, and status 1. Both compilers' programs do it.
2. What they see.

   ```
   $ lsc build --stack 1_gib main.lsc -o main
   $ (ulimit -v 1048576; ./main); echo $?
   lsc: cannot reserve the stack budget's address space
   1
   ```

3. Who it hits. A program built with `--stack` and run under `ulimit -v`
   or a container limit counted as address space. A program built with no
   `--stack` has growable stacks and reserves no arena.
4. What to do. Nothing in code. Raise the limit or build with a smaller
   `--stack`. A parent that took status 137 (SIGKILL) for this case now
   sees 1.

## Behaviour change

A program built with `--stack` whose stack arena the OS refuses to map,
as under a `ulimit -v` that the program's own mappings already fill most
of, writes `lsc: cannot reserve the stack budget's address space` and
exits with status 1 before `main` runs, as an arena over RLIMIT_AS or
physical memory already did. Before, it was SIGKILLed with nothing on
stderr. Run under the same limit to see it; tests/m18_tasks.rs,
`a_stack_arena_the_address_space_cannot_hold_is_refused_with_a_line`,
holds it.

Not loud: ☑️ whether the OS maps the arena depends on the limit and the
machine the program runs on, which no program's source names; the change
only gives a reason, and the start-time status the other refusals give,
where a SIGKILL gave none (ship-driver/rday2, Nov 9).
