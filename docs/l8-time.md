# L8: the `lsc/time` package

RFC 3339 timestamps for LightScript, written in LightScript in
`lib/time/`, the same on native and on node: parse and format
`2026-11-02T15:04:05.123Z` with `Z` or a fixed offset such as `-05:00`,
to and from Unix time in int milliseconds or nanoseconds. It is batch
S1-22 of the stdlib roadmap. Before it, a downstream app had a hand-written codec
limited to the years 1970 to 2099 that reported errors as `IoError`, and ran
`/usr/bin/sqlite3` to format dates.

## Scope

1. The package: `lib/time/package.lsc`, name `lsc/time`, version `0.2.0`,
   no capabilities and no dependencies: it reads no clock. Code imports
   it as `lsc/time` from the packages lsc embeds, or as `time` with
   `Dep(name: "time", path: ...)`. Pass it `clock.nowMs()` for the time
   now.
2. UTC and fixed offsets only, as L8 shipped it; "Time zones (Stdlib 9)"
   below adds tzdata's zones, read from TZif, and still no local zone.
   Dates are proleptic Gregorian, and Unix time counts no leap seconds.
3. Numbers are the interchange type, as `clock.nowMs()` gives them:
   1. `formatMs(ms: int) -> String`: UTC with milliseconds,
      `2026-11-02T15:04:05.123Z`, as JavaScript's `toISOString` writes it.
   2. `formatNs(ns: int) -> String`: UTC with nanoseconds,
      `2026-11-02T15:04:05.123456789Z`.
   3. `parseMs(text: String) -> int in -62_167_305_600_000..253_402_387_199_999 | ParseError`:
      milliseconds since 1970-01-01T00:00:00Z, at any offset; the range is
      the years 0000 to 9999, widened by a day each way for the offset.
      Digits past the millisecond are dropped, which rounds toward the
      past, as JavaScript's `Date.parse` does.
   4. `parseNs(text: String) -> int | ParseError`: nanoseconds. An int
      holds them from 1677-09-21T00:12:43.145224192Z to
      2262-04-11T23:47:16.854775807Z; a time outside is a `ParseError` at
      0.
4. `Timestamp` keeps the offset a text was written at, and formats at any
   offset with any number of digits:
   1. Fields: `ms: int`, milliseconds since 1970-01-01T00:00:00Z rounded
      toward the past; `extra_ns: int in 0..999_999`, the nanoseconds past
      `ms`; and `offset_minutes: int in -1439..1439`, east of UTC
      positive, so `+05:30` is 330 and `-08:00` is -480. The same instant
      at two offsets is two different `Timestamp` values: compare `ms`
      and `extra_ns`.
   2. `parse(text: String) -> Timestamp | ParseError`.
   3. `fromMs(ms: int) -> Timestamp` and `fromNs(ns: int) -> Timestamp`,
      at offset 0.
   4. `t.format(digits: int in 0..9) -> String`: the text at
      `t.offset_minutes` with exactly `digits` digits of fraction, rounded
      toward the past, and no `.` for 0. The offset is `Z` when it is 0,
      else `+hh:mm` or `-hh:mm`.
   5. Another offset is a copy: `time.Timestamp(...t, offset_minutes:
      60).format(0)`.
5. Formatting never fails. A year outside 0000 to 9999 at the offset has
   no RFC 3339 form: it is written as ISO 8601's expanded year, a sign and
   at least 6 digits, as `toISOString` does (`+010000-01-01T00:00:00.000Z`,
   `-000001-12-31T23:59:59.999Z`). The int's ends are
   `+292278994-08-17T07:12:55.807Z` and `-292275055-05-16T16:47:04.192Z`,
   as Java's `Instant` writes them. `parse` refuses expanded years, so a
   round trip holds from 0000-01-01T00:00:00Z to 9999-12-31T23:59:59Z at
   the offset.
6. A refusal is the built-in `ParseError(message, at)` (S1-01, C1's
   name for a parse error), with `at` a byte offset into the text. Before
   S1-01 gave `ParseError` its fields the package had its own
   `TimeError(at, message)`; the November 2026 stdlib merge switched it,
   before any release carried `TimeError`. The maintainers' ruling keeps
   it so (docs/reference.md, "Built-in errors").

## Parsing

`parse` takes RFC 3339 section 5.6's `date-time` and nothing else:
`YYYY-MM-DD`, `T`, `hh:mm:ss`, an optional `.` and one or more digits,
then `Z` or `+hh:mm` or `-hh:mm`. Anything else is a `ParseError` at the
byte offset of the fault, never a crash:

1. `T` and `Z` may be lower case, as the RFC's ABNF allows. A space for
   `T` is refused (`expected `T` between the date and the time`), and so
   is a date with no time (`RFC 3339 has no date-only form`).
2. Each field has exactly its digits, ASCII only: a 4-digit year, then 2
   digits each. A sign or an expanded year is refused at 0, and so is
   ISO 8601's basic form (`20261102T150405Z`), at 4.
3. Each field must be in its range, with the range in the message:
   `month 13 is out of range: 01 to 12`, `hour 24 is out of range: 00 to
   23`. The day must be in its month: `day 29 is out of range: February
   2025 has 28 days`. A leap year is every fourth year, but not a century
   unless it is a multiple of 400; year 0000 is one.
4. Second 60 is accepted only where a leap second can be, 23:59:60 UTC on
   the last day of a month, at any offset (`1990-12-31T15:59:60-08:00`,
   RFC 3339 section 5.8). It reads as the last nanosecond before the next
   minute, so a leap second sorts after the second before it and before
   the minute after it. JavaScript's `Date.parse` refuses it; Go's
   `time.Parse` too.
5. A fraction may have any number of digits; those past the nanosecond
   are dropped. `,` for `.` is refused: `RFC 3339 has no `,``.
6. A time needs an offset: `Z`, or `+hh:mm` or `-hh:mm` up to 23:59.
   `-00:00`, which RFC 3339 uses for an unknown local offset, reads as
   `Z`. `+0100`, `+01` and a zone name such as `[Europe/Paris]` are
   refused, as is any text after the offset.

## Tests

`tests/l8_time.rs` runs everything natively and on node, plain and under
`tests/golden_node.rs`'s poisoned prelude. Node's output must be native's,
byte for byte. S2-13's calendar, patterns and durations are in
`tests/time_calendar.rs`, the same way: `tests/time_calendar/main.lsc`'s
known answers (Wikipedia's ISO week dates, BSD `date`'s texts, Go's
durations, the check of a day past its month's end, and the ends of an
int of days), and an oracle in Rust with algorithms of its own, against
every day of 1995 to 2035 and of the turns of 1600, 1900 and 2100,
every 97th day of the years -1000 to 11000, and 4,000 pseudo-random days,
month steps and patterns at any offset. `tests/clock_mono.rs` and
`tests/programs/clock-mono.lsc` cover `clock.monoMs()`.

1. `lib/time/tests/main.lsc`: 26 instants and their `toISOString` text
   both ways; the ends of an int in milliseconds and nanoseconds, and one
   nanosecond past them; offsets across a day, a year, a leap day and the
   year range, at `+00:00`, `-00:00`, `+05:45`, `+13:45` and `±23:59`;
   fractions of 1 to 16 digits before and after 1970, and `format` at
   each of 0 to 9 digits; February 29 in 9 leap and 11 common years, and
   every month's last day in 2024 and 2025; a count of days kept by the
   test against January 1, the end of February, March 1 and December 31
   of every year 0000 to 9999 and every day of 1896 to 2104 (116,336
   days); leap seconds where they may be and where they may not; letter
   case; 55 refused texts with their offsets and messages, through
   `parse`, `parseMs` and `parseNs`; 3,000 pseudo-random round trips at
   random offsets and digits, and of any int of nanoseconds; and 3,742
   probe inputs (each ASCII byte in each place of a timestamp, and each
   prefix), each parsed or refused, never a crash.
2. A differential test against JavaScript's `Date`: `formatMs` of 1,409
   instants across `Date`'s whole range (±8.64e15 ms, expanded years
   included) is `new Date(ms).toISOString()`, and `parseMs` of 1,200
   pseudo-random valid texts (any year, day and offset, fractions of 0 to
   9 digits, lower-case `t` and `z`) is `Date.parse(text)`. Node 26's
   `Date.parse` misreads a fraction of 10 or more digits that starts with
   0 (`.0677683302` reads as 677 ms, not 67), so longer fractions are
   checked only by item 1.
3. `import lsc/time` from a script with no manifest, and a `ParseError`
   returned from `main`, natively and on node.
4. A guessed name: `time.now()` fails with a help line that lists what
   `lsc/time` has, and `time.ParseError` with one that says `ParseError`
   is built in; the failure line names `lsc doc libraries`.

## Calendar, patterns and durations (S2-13)

Batch S2-13 of the stdlib roadmap adds calendar dates, the calendar
fields of a `Timestamp`, strftime patterns, durations and
`clock.monoMs()`, still with no time zone database. A downstream app had
written each by hand: 115 lines of civil-date math and US daylight
rules, an `H:MM:SS` formatter, `sqlite3 strftime` calls, and 61
`clock.monoNs() / 1000000` conversions.

1. `clock.monoMs() -> int in 0..9223372036854` (docs/reference.md,
   "Capabilities"): `monoNs`'s clock divided by 1,000,000, natively
   (`sdiv` of `@lsc.mono_ns`, src/codegen/capabilities.rs) and on node
   (`process.hrtime.bigint() / 1000000n`, src/jsgen-runtime-caps.js), and
   in lsc (compiler/lsc/lower_io.lsc, `typer.lsc`, `js_gen.lsc`). It is
   an operation of the `clock` capability, not a new capability.
2. `Date` (lib/time/calendar.lsc): `year: int`, `month: int in 1..12`,
   `day: int in 1..31`, with no time and no offset. `time.Date(...)`,
   `parseDate(text)` (`YYYY-MM-DD` only, with `parse`'s messages, and
   "for a date and a time, write `time.parse(text)` and its `date()`"
   at a `T`), `fromEpochDay(n)` and `t.date()` make one. Its methods:
   1. `epochDay()`, days since 1970-01-01; `daysUntil(other)`;
   2. `weekday()`, ISO 8601's, Monday 1 to Sunday 7; `dayOfYear()`;
      `daysInMonth()`, of the `year` and `month` fields as they are;
   3. `isoWeek() -> (int, int in 1..53)`: the week-numbering year and
      week, from the Thursday of the date's week;
   4. `addDays(n)`; `addMonths(n)` and `addYears(n)`, which keep the day
      or take the month's last, as Java's `plusMonths` and Temporal's
      default do (January 31 and a month is February 28 or 29; February
      29 and a year is February 28);
   5. `compare(other) -> Ordering` (`impl Order`, so `sorted()` works);
      `text()` (`impl Text`, so `f'${d}'` works), `YYYY-MM-DD` with
      `format`'s expanded years outside 0000 to 9999;
   6. `at(hour, minute, second, offset_minutes) -> Timestamp`, each a
      range type, so a swapped hour and offset fails to compile;
   7. `strftime(pattern)`, as a `Timestamp` at the date's midnight UTC.
3. A day past its month's end in a literal, as February 30, counts on
   into the next month in every method but `daysInMonth()` (`epochDay`
   is Howard Hinnant's `days_from_civil`, which extends past a month's
   end), as Go's `time.Date` normalizes. `daysInMonth()` reads the `year`
   and `month` fields as they are, so `d.day <= d.daysInMonth()` is false
   for February 30, as is `d == time.fromEpochDay(d.epochDay())`; before
   the review of S2-13 it gave the normalized month's days, which made
   that check true for every date. `==` compares the fields, so it tells
   February 30 from March 2; `compare` does not. The checker already
   refuses a month or day outside 1..12 and 1..31.
4. `Timestamp` gains `date()`, `hour()`, `minute()`, `second()` at its
   own `offset_minutes`, `compare(other)` by the instant alone
   (`impl Order`), and `strftime(pattern)`.
5. `strftime` (lib/time/pattern.lsc) takes a fixed set of C's
   directives in English: `%Y %m %d %e %j %H %I %p %M %S %s %N %1N..%9N
   %z %:z %a %A %b %B %u %w %V %G %F %T %R %%`. There is no locale, no
   `%Z` (no zone has a name here) and no two-digit `%y`. Any other text,
   an unknown directive and a `%` at the end included, is written as it
   is, so formatting never fails and a mistake shows; a `%` before a
   character of several bytes never cuts it.
6. Durations (lib/time/duration.lsc) stay plain int milliseconds, by
   design: `formatDurationMs(ms)` writes Go's `Duration.String` form
   (`1h30m0s`, `1.5s`, `250ms`, `0s`, a `-` first), and
   `parseDurationMs(text)` reads Go's `ParseDuration` form with the units
   `ms`, `s`, `m`, `h` and `d` (24 hours), fractions included. Each
   fraction is read to the nanosecond, as Go reads it, and fraction
   digits past the ninth are dropped; the parts of a millisecond are
   summed and the sum's is dropped toward 0, as Go's
   `Duration.Milliseconds()` drops it, so `0.5ms0.5ms` is 1 and
   `1.0005s1.0005s` is 2001. `int`'s least value reads (the sum is kept
   below 0). A unit runs, as in Go, to the next digit or `.`, and also
   stops at a space, a sign or a `_`: `1µs` and `1us` are refused as an
   unknown unit, naming the units, since a duration is whole
   milliseconds; `1H` as a unit that is lowercase; `1_000ms` as a number
   with a `_`.
7. Nothing fails or crashes: past the years an int of days holds the
   arithmetic saturates, and `at` saturates at the ends of an int of
   milliseconds (about 292 million years). Within an int of days the
   calendar is exact to its ends: `fromEpochDay(n).epochDay()` is `n`
   for every int `n` (`civil` and `epochDays` split their sums so that
   no step leaves an int), and `weekday()`, `dayOfYear()`, `isoWeek()`
   and `%G-W%V` are right on the first and last days (the day of the
   year counts from the month, not from January 1, whose count can leave
   an int). The S2-13 review found `fromEpochDay(int max).epochDay()` off
   by 719,468 and `isoWeek()` disagreeing with `%V` there; fixing them
   showed `weekday()` wrong in the last 3 days too. `ends` in
   tests/time_calendar/main.lsc checks the ends against Python's
   integers of any size.

Design choices, each easy to reverse before a release carries them:

1. `strftime` names the method after C's function, since `format(digits)`
   already takes the digits of RFC 3339's fraction. `t.format("%Y")` is
   a type error ("expected `int`, found `String`") with the help line
   "a pattern such as `%Y-%m-%d` goes to `strftime`: write
   `v.strftime("%Y-%m-%d")`" (src/check/menus.rs, `STRFTIME_HELP`), as
   is `d.format(...)` on a `Date`, which has no `format`: the Rust lsc gives it
   for a struct with a `strftime` method. lsc prints the same line
   (compiler/lsc/typer.lsc, `strftimeHelped`; doc_topics.lsc,
   `docStrftimeHelp`).
2. The new methods on `Timestamp`, and `Date`'s, win over a program's
   own function of the same name, as every built-in method does:
   beside a function of yours named `hour` that takes a `time.Timestamp`,
   `t.hour()` is an error, and lsc-89a37e35's `lsc migrate` wrote
   `hour(t)` in code written for an earlier lsc, where the call reached
   yours (docs/upgrading/2026-11.md, N4 and N12; src/check/own_methods.rs,
   `ADDED_SINCE_RC3`). No released compiler carried `lsc/time` (0672d078
   has no lib/time), and no consumer imports it, so nothing breaks.
3. `Date` holds any `int` year rather than a range, so `t.date()` never
   fails for any instant; arithmetic saturates where the checker needs a
   bound.

## Time zones (Stdlib 9)

S2-13 shipped fixed offsets only, so a
program that shows a New York time computed the daylight saving rules
itself, as a downstream app did. lsc/time now
reads tzdata's compiled zones, TZif (RFC 8536), and gives an instant's
civil time in a zone (docs/reference.md, "Time zones").

1. `time.Zone` (lib/time/zone.lsc): a zone's transitions in Unix
   seconds, each one's local time type (offset in seconds, daylight
   saving flag, abbreviation), and its footer's POSIX TZ rule, parsed
   into 13 ints. `name` is the name it was made with.
2. Four ways to make one:
   1. `time.zone(name) -> Zone | ParseError`: one of the 10 zones lsc/time
      embeds (lib/time/zonedata.lsc): `UTC` (also `Etc/UTC`,
      `Etc/Universal` and `Etc/Zulu`), `America/New_York`,
      `America/Chicago`, `America/Denver`, `America/Los_Angeles`,
      `Europe/London`, `Europe/Berlin`, `Asia/Tokyo`, `Asia/Kolkata` and
      `Australia/Sydney`, compiled with `zic -b slim` from tzdata 2026f
      (`time.zoneDataVersion()`). It needs no capability and is the same on
      every target, so a program that must show New York's time works
      where the system has no tzdata (a container, a CI image) and on
      node. tools/generate-time-zones.lsc writes the file: it reads each
      zone's TZif file with `time.parseZone` and writes the `Zone` as a
      literal, one function a zone, so a call builds the `Zone` and
      decodes and parses nothing. (Until Nov 8, 2026 the file held each
      zone's TZif bytes as hex, which every call decoded and parsed: 0.3
      ms a call for New York on node, 31% of a downstream app's
      timeline screen's time in a profile.)
   2. `zoneinfo.load(name)` in the new package lsc/zoneinfo
      (lib/zoneinfo/zoneinfo.lsc), with `fs.read`: the TZif file
      /usr/share/zoneinfo/`name`, read with `fs.open(path, noFollow:
      false)` and `readAt` (1 MiB at most), or the embedded zone where
      that file is missing. A name must be tzdata's form, so
      `../etc/passwd` and `/etc/passwd` are refused before any read. A
      symbolic link is followed: Debian and Ubuntu install tzdata's links
      (tzdata.zi's `L` lines: `UTC`, `GMT`, `Etc/Zulu`, `Asia/Istanbul`
      and about 50 more) as symbolic links, where macOS installs copies,
      and `fs.open`'s default, `noFollow: true`, refused each as `isLink`.
      Under a narrowing of `fs.read`, a link that leads outside it is
      refused, as `fs.open` refuses any. lsc builds a program that
      imports lsc/zoneinfo as the Rust lsc does: it lowers `fs.open` and a
      `FileHandle`'s methods (compiler/lsc/lower_io.lsc,
      `lowerFileHandleOperation`).
   3. `time.parseZone(name, data) -> Zone | ParseError`: TZif bytes the
      program holds. A version 1 file is read from its 32-bit data; a
      version 2 to 4 file from its 64-bit data and footer. Each fault is a
      `ParseError` at its byte offset: a short file, counts that do not
      agree, times not ascending, a type index or abbreviation index out
      of range, a footer without its newlines, a TZ rule that does not
      parse. A file with leap seconds (tzdata's `right/` zones) is
      refused.
   4. `tzdata.zone(name) -> time.Zone | ParseError` in the package
      lsc/tzdata (lib/tzdata, from Nov 24, 2026): any of tzdata's zones and
      links, 598 names in tzdata 2026f (`tzdata.version()`,
      `tzdata.names()`), as Ubuntu 24.04 installs it (rearguard form, with
      backzone's zones), compiled with `zic -b slim`. A link's zone has the
      link's name (`Asia/Calcutta`), and any other name, another case
      included, is a `ParseError`, never UTC. It needs no capability and
      is the same on every target, a page included.
      tools/generate-time-zones.lsc writes lib/tzdata/data.lsc and, with
      `--time`, lsc/time's 10, and its `--check` reads every name back
      against its TZif file.
      1. Its own package, as Go's time/tzdata: `lsc build` lowers every
         function of every module a program loads, and a lookup by name
         reaches the whole table anyway, so in lsc/time it would be in
         every program that imports lsc/time, about 137 KB natively
         (805,480 to 942,824 bytes for one that formats a timestamp,
         measured on this branch's earlier layout, which kept the table
         in lsc/time). A program that never imports lsc/tzdata carries
         none of it: lsc/zoneinfo's fallback stays on lsc/time's 10, so
         that a program reading the system's zones does not carry the
         table either.
      2. The table: each zone is one string of numbers in base 45 (its
         types, its abbreviations, each transition as its distance from
         the one before in hours, minutes or seconds, and its footer's
         rule; lib/tzdata/tzdata.lsc, `decodedZone`), in one of 256
         buckets by a hash of the name, a link's entry naming its zone.
         About 106 KB of records and 9 KB of names. One function a zone
         and a match arm a name took 836 KB natively and 1.6 MB of
         JavaScript (the match lowers to a chain), and a binary search of
         the names 570 KB natively.
      3. A call decodes the one zone asked for: about 7 µs for New York
         natively and 48 µs on node (Nov 24, 2026), where lsc/time's
         literals take 1 and 8 µs. A caller keeps the `Zone` rather than
         asking again for each instant. A cache of decoded zones waits on
         computed constants.
3. `time.civil(ms, zone) -> Civil`: `ms`, `zone` (the name),
   `offset_seconds`, `abbreviation` and `dst`, by a binary search of the
   transitions. Before the first transition, the first type applies (RFC
   8536 section 3.2); past the last, the footer's rule, computed as glibc
   and Go compute it: the instant's year in UTC, `Jn` (1 to 365, never
   February 29), `n` (0 to 365, counting February 29) and `Mm.w.d` dates,
   times of -167 to 167 hours, `<...>` names, a rule with no dates taking
   the United States' (`M3.2.0,M11.1.0`), and a southern rule, whose
   daylight saving time spans the new year. Its methods: `date()`,
   `hour()`, `minute()`, `second()`, `strftime(pattern)` (`%Z` the
   abbreviation), `timestamp()` and `format(digits)`. Its fields are
   public, as `Timestamp`'s are; the methods read an `offset_seconds` of
   a day or more, which no zone has but a `Civil` built by hand can, as
   23:59:59 that way, the most `%z` writes, so the clock and the offset
   they write agree (it never traps).
4. Decisions, with the alternatives (for review):
   1. A new `Civil` struct, not a zone on `Timestamp`. `Timestamp` is RFC
      3339's value, an instant and an offset, and its fields are public;
      a zone on it would make every `Timestamp` literal name one, and
      `==` compare zones. Go's `time.Time` carries a `*Location`; Java has
      `OffsetDateTime` and `ZonedDateTime` apart, which `Timestamp` and
      `Civil` follow.
   2. `%Z` is `Civil.strftime`'s only. `Timestamp.strftime` writes it as
      it is, as before: a fixed offset has no abbreviation (`date -u`
      writes `UTC`, but `-05:00` is EST or CDT).
   3. lsc/time stays pure (the roadmap's C5) and the system's files come
      from lsc/zoneinfo, with `fs.read`. With `zoneinfo.load` in lsc/time,
      its `package.lsc` would declare `fs.read`, and every manifest that
      depends on lsc/time would have to grant it, although most programs
      read no zone file. A builtin under `env` (a host fact) was the third
      choice; it would need a capability operation on both targets for
      what lsc can read with `fs.open`.
   4. /usr/share/zoneinfo only, as glibc, musl, macOS and Go's default;
      `TZDIR` is not read, since an environment variable would need `env`.
      An Alpine image without the `tzdata` package has no files, which is
      what the embedded fallback is for.
   5. An offset with seconds (local mean time) is cut toward 0 for `%z`
      and `format`, as glibc's `%z` and Go's `Format` cut it; RFC 3339
      text names the instant, so `format` writes the clock of that
      whole-minute offset (New York's 1874 `13:43:58` at -4:56:02 is
      `13:44:00-04:56`), while `strftime` shows the zone's clock. `%z`
      takes its sign from the seconds, and is `-0000` for tzdata's `-00`
      (an unknown offset, as at Antarctic stations before they opened), as
      glibc writes both; tests/time_zones.rs found each against GNU `date`.
   6. The 10 embedded zones are four that programs had needed (New York, Los
      Angeles, London, UTC), the other US mainland zones, and one zone
      each for central Europe, India, Japan and eastern Australia. Each is
      about a kilobyte of TZif (the 10 are 27 KB of source as `Zone`
      literals); tzdata's 447 zones are 236 KB of TZif, and more as
      literals, in every binary that imports lsc/time.
5. Not offered: the local zone (`/etc/localtime`, `TZ`), which needs a
   ruling on `env` (C5); converting a civil time to an instant, where a
   time can name none or two; zone names listed from the system; and
   `Etc/GMT+5`-style names in `time.zone` (lsc/zoneinfo reads them).
6. Tests: tests/time_zones.rs runs tests/time_zones/main.lsc natively
   and on node, plain and poisoned (known answers for the embedded zones,
   from macOS and GNU `date`; TZif built in the test for each rule form,
   with GNU `date`'s answers; refusals at their offsets; lsc/zoneinfo's
   names), and holds every zone in the system's tzdata.zi, by
   `zoneinfo.load`, and the embedded ones by `time.zone`, to `zdump -v -c
   1850,2060` at each change of offset and to GNU `date -f` between them,
   natively and on node (skipped, and saying so, without `zdump` or GNU
   `date`; the embedded zones only when the system's tzdata is theirs).
   Each of tzdata.zi's links (`L` lines) must load, natively and on node,
   to the same rules as the zone it names.

## Diagnostics

A name a module lacks, as in `time.now()`, fails with
`` module `lsc/time` has no item `now` `` and a help line that lists the
module's items, its `pub` ones for another package's module: `` module
`lsc/time` has `Date`, `Timestamp`, `formatDurationMs`, ... and
`parseNs` `` (value items for `m.x`, type items for a type, both for
`import m.{x}`; at most 20). For lsc/time the failure line names `lsc doc
time` (S2-13), and for another package lsc carries `lsc doc libraries`,
in the Rust lsc (src/doc.rs) and lsc (compiler/lsc/doc_topics.lsc) alike. An
unknown method of `Date` or `Timestamp` names `lsc doc time` too, which
lists their methods.

## Not offered

1. The local zone and offset: "Time zones (Stdlib 9)" adds tzdata's
   zones, but the local zone (`clock` or `env`) still needs a ruling (roadmap question on time zone data).
2. HTTP dates, `backoff` and a typed `Duration` (S3, and the units
   milestone).
3. A ticker and the native timer heap: a ticker belongs with
   cancellation (S1-13), and the timer heap changes no API.
4. A `ns()` method on `Timestamp`: `parseNs` and `formatNs` cover it. The
   builtin `OutOfRange` is the error such a method would return, and its
   constructor is not yet on the node target.
