---
kind: break
fix: none
pr: 1279
---

# `catch` takes one unit on both sides, as `?:` does

1. What changed. `v catch 0`, where `v` holds an integer with a unit such
   as an `int<mb> | Missing`, is now an error, as `v ?: 0` is (M27): a
   plain number never takes a unit from its context, so the result would
   mix `int<mb>` and `int`. lsc accepted it from the commit that added `catch` (a few
   hours before this change), while lsc2 already refused it, with `?:`'s
   message. Both now name `catch`.
2. What they see.
   ```
   error: `catch` needs one unit on both sides, and these are `int<mb>` and `int`
     help: write `0_mb`
     help: for a value that can be either, write its type, as in `x: int | int<mb> = ...`
   ```
3. Who it hits. No one found: a search of our own projects, and of this repo's lib/, tools/, compiler/ and
   tests/, finds no `catch` on a value with a unit. `catch` is new, so
   only a program written since it landed can hit it.
4. What to do. Give the fallback the value's unit, as the help says
   (`v catch 0_mb`), or write the type of a result that may be either, as
   in `x: int | int<mb> = v catch 0` (tests/programs/catch-either-unit.lsc).
   There is no `lsc fix` rule, as there is none for `?:`'s.
