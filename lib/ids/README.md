# lsc/ids: type-prefixed, time-sortable ids

One shape for the ids programs mint: the object's type, `_`, then the
time and random bits, so ids of one type sort by when they were made, a
reader can refuse an id of the wrong type, and a store, a sync layer and
a service can share one reader. Ids made on a device fit the same shape,
Increase-style (`ach_transfer_…`).

```
note_g1rqh2e80000g40r40m30e209
^^^^ ^^^^^^^^^ ^^^^^^^^^^^^^^^^
type   time    random (16 characters, 80 bits, unless the type says otherwise)
```

- **The prefix** names the type: 1 to 32 of `a-z`, `0-9` and `_`, a
  letter first, a letter or digit last, no `__` (`note`, `store`,
  `ach_transfer`). The id's last `_` ends it.
- **The time** comes first, in a fixed 9 characters, so ids of one prefix
  sort by when they were made, as plain strings. It counts milliseconds
  from 2025-01-01T00:00:00Z (`epoch_ms`), offset by 2^44 so a time before
  the epoch is negative and still sorts: 45 bits, from 1467 (`min_ms`)
  to 2582 (`max_ms`). These 9 characters are fixed for good, valid until
  2582: the random part can widen with no migration, the time part
  can't, and a wider one would be a new form of id.
- **The random part** is sized to the type's volume: `random_chars`
  characters of 5 bits, 16 (80 bits) by default.
- **The alphabet** is Crockford's base32 in lower case,
  `0123456789abcdefghjkmnpqrstvwxyz`: its order is the byte order, and
  every character fits NoteDB's `validDoc` (`a-z0-9-_`). Readers take
  the canonical lower case only.
- **Readers take any random width**, from 1 character up to 64 in all
  (`max_length`), never one fixed length, so a type can widen its random
  part with no migration.

```lsc
import lsc/ids

fn main[clock, random, log]() -> null | ids.IdError | IoError | ParseError:
  // At the clock's time, with fresh random bytes.
  id <= ids.mint("note")
  log(id!)
  // Pure: the time and the random bytes are the caller's, as in a test.
  log(ids.format("store", 1_796_608_800_000, Bytes(size: 8, fill: 7), random_chars: 12)!)
  // Many in one millisecond, in order: the last random part plus one.
  mut m = ids.Minter(prefix: "rcpt")
  a <= now m.mint()
  b <= now m.mint()
  log(a! < b!)
  p = ids.parse(id!, prefix: "note")!
  log(f'${p.prefix} ${p.ms} ${p.random}')
  log(ids.isValid("Note_x"))
  null
```

`Minter.next(ms, random)` is the pure form of `Minter.mint()`. When `ms`
is not past the last id's time (the same millisecond, or a clock that
stepped back), the next id keeps the last id's time and adds one to its
random part; one past the top of the random part (all `z`) is an
`IdError`, and the minter is left as it was, so the caller can mint again
once the clock passes the last id's time. Ids from `mint` alone, without
a `Minter`, are in order across milliseconds but not within one.

A `Minter` can carry on from a stored id, such as the newest one a store
holds: `ids.Minter.restore(id, prefix: "note", random_chars: 16)` gives a
minter with that id's prefix, its time as `last_ms` and its random
part's digits as `last_random`, or a `ParseError` for an id `parse`
refuses or one of another prefix. A minter built by hand, with
`last_ms` and `last_random` (digits 0 to 31), is read the same way. One
with no last random part, or a `last_ms` outside `min_ms` to `max_ms`,
starts fresh. A last random part of another width than the minter's
`random_chars` is cut, or padded with zeros, to that width before the
one is added, so the next id has the minter's width and still sorts
after the stored one; when the cut part is all `z`, that is an
`IdError`, as at the top of a part of the right width.

Within one millisecond a `Minter`'s ids are consecutive, each the last
plus one (ULID's rule), so one can be guessed from its neighbour: for
ids that must not be guessed, use plain `ids.mint`, which takes fresh
random bytes for each id.

What it does not do: report, per prefix, how much of the time and random
space is in use; that is the store's to do, and `min_ms`, `max_ms` and
`random_chars` are what such a report reads.
