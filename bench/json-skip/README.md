# json.decode<T> and the members T doesn't name

`skip.lsc` times five reads of one synthetic answer, shaped like a forge's
commit-statuses list. Each status has nine members and a creator object of
twenty-one. A reader names seven of a status's fields, six of them in the
text, and the creator's login.

- `parse`: `json.parse` alone.
- `strict`: `json.parseStrict`, which also checks every object for a
  repeated key, as `json.decode<T>` once did (it now checks only
  the objects it reads: docs/l1-json.md, "Problems" item 4).
- `hand`: `json.parse`, then `Doc.get` and `getStringOr` for the named
  members, as a hand reader does.
- `plain`: `json.decode<List<T>>` with no labels.
- `derived`: `json.decode<List<T>>` with `@wire(bad: absent)` on each
  member, which reads what the hand reader reads.

`hand`, `plain` and `derived` each build the same lines from what they
read, and the bench exits 1 before timing if they differ. Each reader's
line gives its median over the rounds, in microseconds. It reads no file,
network or credential.

```sh
lsc run bench/json-skip/skip.lsc -- 300 40
```

Run it on a bench host, as landed code once it is
on main (`--landed-code`), with the host to itself: on a shared build host
the medians move by half between runs. There is no pass or fail
threshold. Compare `plain` and `derived` with `hand` for the same
compiler, and one compiler with another on the same host.

## Why it is here

A cloud controller in a large program reads the forge's statuses and feed answers by
hand. Moved to `json.decode<T>` at lsc-530ccd47, the same reads were 1.6
to 1.9 times slower, because those answers are mostly members the reader
never names. This bench separates the costs: the repeated-key check
(`strict` against `parse`), the typed walk (`plain` against `strict`), and
`bad: absent` (`derived` against `plain`).

## decodeDoc against the hand read it replaces

`doc.lsc` times `json.decodeDoc<T>` of a two-field struct, every field
`@wire(bad: absent)`, against `Doc.get` and `getString`/`getInt`, on an
object of a parsed `Doc` with eight members, two of them named: the shape
of a large program's dropped request markers, whose move off hand reads was
slower. `marker` is a marker as written; `bad` has both
named members of another JSON type, which `bad: absent` reads as absent.
Each line gives the median time per call in nanoseconds. With `deep`
as the third argument, each reader runs in a task whose first stack
segment is 1 MiB; without it, in `main`, on the 8 KiB first segment every
task starts on, where a reader whose frames cross into the next segment
pays for that crossing on every call.

```sh
lsc run bench/json-skip/doc.lsc -- 5 64500
lsc run bench/json-skip/doc.lsc -- 5 64500 deep
```

Run it as `skip.lsc` is run, and compare `doc` with `hand` for one
compiler, and one compiler with another on the same host.
