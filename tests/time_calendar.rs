//! lsc/time's calendar, strftime patterns and durations (stdlib S2-13;
//! docs/l8-time.md, "Calendar, patterns and durations"), natively and on
//! node, plain and under tests/golden_node.rs's poisoned prelude:
//!
//! 1. tests/time_calendar/main.lsc: known answers (Wikipedia's ISO week
//!    dates, BSD `date`'s texts, Go's durations, the clamping of Java's
//!    `plusMonths`), refusals with their offsets and messages, and
//!    patterns and durations that never crash;
//! 2. the calendar against an oracle written here, with algorithms of its
//!    own (years walked within 400-year cycles, ISO weeks by Wikipedia's
//!    ordinal formula): every day of 1995 to 2035 and of the turns of
//!    1600, 1900 and 2100, every 97th day of the years -1000 to 11000,
//!    and pseudo-random days, month steps and timestamps at any offset;
//! 3. the errors of the likely misuses, which name `lsc doc time`.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("time-calendar")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// tests/golden_node.rs's poisoned prelude, put after the runtime-ready
/// marker, as tests/l8_time.rs does.
fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let prelude = &source[from..from + source[from..].find("\"#;").expect("POISON_PRELUDE ends")];
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{after}")).unwrap();
    out
}

/// Runs `main.lsc` in `directory`, which imports `lsc/time` as lsc
/// carries it, natively, then on node plain and poisoned. Every run must
/// succeed, and node's standard output must be native's byte for byte.
/// Returns native's.
fn same_on_native_and_node(directory: &Path) -> String {
    let native = succeeded(invoke(directory, &["run", "--dev", "main.lsc"]));
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return native;
    }
    let script = directory.join("program.mjs");
    succeeded(invoke(
        directory,
        &["build", "--dev", "--target", "node", "--main", "main.lsc", "-o", script.to_str().unwrap()],
    ));
    for script in [script.clone(), poisoned(&script)] {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

#[test]
fn calendar_cases_on_native_and_node() {
    let directory = scratch("cases");
    std::fs::copy(root().join("tests/time_calendar/main.lsc"), directory.join("main.lsc")).unwrap();
    assert_eq!(
        same_on_native_and_node(&directory),
        "patterns: 1536 written\ndurations: 3000 round trips\ncalendar cases passed\n"
    );
}

// ---- the oracle

fn leap(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

fn year_length(year: i64) -> i64 {
    if leap(year) { 366 } else { 365 }
}

fn month_length(year: i64, month: i64) -> i64 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A day of the calendar, as the oracle walks to it.
#[derive(Clone, Copy)]
struct Civil {
    year: i64,
    month: i64,
    day: i64,
    /// 1 for January 1.
    ordinal: i64,
}

/// The date `days` days after 1970-01-01: whole 400-year cycles of
/// 146,097 days from 2000-01-01, then a walk by years and by months.
fn civil(days: i64) -> Civil {
    let from_2000 = days - 10957;
    let mut year = 2000 + 400 * from_2000.div_euclid(146_097);
    let mut rest = from_2000.rem_euclid(146_097);
    while rest >= year_length(year) {
        rest -= year_length(year);
        year += 1;
    }
    let ordinal = rest + 1;
    let mut month = 1;
    while rest >= month_length(year, month) {
        rest -= month_length(year, month);
        month += 1;
    }
    Civil { year, month, day: rest + 1, ordinal }
}

/// The inverse of `civil`, by the same walk backwards.
fn days_of(year: i64, month: i64, day: i64) -> i64 {
    let cycles = (year - 2000).div_euclid(400);
    let mut y = 2000 + 400 * cycles;
    let mut days = 10957 + 146_097 * cycles;
    while y < year {
        days += year_length(y);
        y += 1;
    }
    for m in 1..month {
        days += month_length(year, m);
    }
    days + day - 1
}

/// ISO 8601's weekday, Monday 1 to Sunday 7: 1970-01-01 was a Thursday.
fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 1
}

/// The weeks of an ISO week-numbering year: 53 when it starts on a
/// Thursday, or is a leap year that starts on a Wednesday.
fn weeks_in(year: i64) -> i64 {
    let p = |y: i64| (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)).rem_euclid(7);
    if p(year) == 4 || p(year - 1) == 3 { 53 } else { 52 }
}

/// ISO 8601's week date by Wikipedia's formula: the week is
/// `(ordinal - weekday + 10) / 7`, which belongs to the year before when
/// it is 0, and to the year after past the year's weeks.
fn iso_week(days: i64) -> (i64, i64) {
    let c = civil(days);
    let week = (c.ordinal - weekday(days) + 10).div_euclid(7);
    if week < 1 {
        (c.year - 1, weeks_in(c.year - 1))
    } else if week > weeks_in(c.year) {
        (c.year + 1, 1)
    } else {
        (c.year, week)
    }
}

/// A year as RFC 3339 writes it, or with a sign and at least 6 digits
/// outside 0000 to 9999.
fn year_text(year: i64) -> String {
    if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    }
}

fn date_text(c: Civil) -> String {
    format!("{}-{:02}-{:02}", year_text(c.year), c.month, c.day)
}

/// The line the program writes for the day `days`.
fn day_line(days: i64) -> String {
    let c = civil(days);
    let (iso_year, week) = iso_week(days);
    format!(
        "{} {} {} {iso_year}-W{week:02} {}",
        date_text(c),
        weekday(days),
        c.ordinal,
        month_length(c.year, c.month)
    )
}

/// `addMonths`: the same day, or the month's last.
fn add_months(days: i64, months: i64) -> String {
    let c = civil(days);
    let index = c.year * 12 + c.month - 1 + months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    let day = c.day.min(month_length(year, month));
    format!("{} + {months} = {}", date_text(c), date_text(civil(days_of(year, month, day))))
}

const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const PATTERN: &str = "%Y-%m-%d %H:%M:%S.%N %z %:z %a %A %b %B %j %u %w %V %G %e %I %p %s %3N|%F|%T|%R|%%|%q";

/// `PATTERN` written for the instant `ms` and `extra_ns` at `offset`.
fn pattern_line(ms: i64, extra_ns: i64, offset: i64) -> String {
    let local = ms.div_euclid(1000) + offset * 60;
    let days = local.div_euclid(86_400);
    let second_of_day = local.rem_euclid(86_400);
    let (hour, minute, second) = (second_of_day / 3600, second_of_day / 60 % 60, second_of_day % 60);
    let nanos = ms.rem_euclid(1000) * 1_000_000 + extra_ns;
    let c = civil(days);
    let w = weekday(days);
    let (iso_year, week) = iso_week(days);
    let sign = if offset < 0 { '-' } else { '+' };
    let (oh, om) = (offset.abs() / 60, offset.abs() % 60);
    let name = NAMES[(w - 1) as usize];
    let month = MONTHS[(c.month - 1) as usize];
    let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
    let date = date_text(c);
    format!(
        "{date} {hour:02}:{minute:02}:{second:02}.{nanos:09} {sign}{oh:02}{om:02} {sign}{oh:02}:{om:02} {} {name} {} {month} {:03} {w} {} {week:02} {} {:>2} {twelve:02} {} {} {:03}|{date}|{hour:02}:{minute:02}:{second:02}|{hour:02}:{minute:02}|%|%q",
        &name[..3],
        &month[..3],
        c.ordinal,
        w % 7,
        year_text(iso_year),
        c.day,
        if hour < 12 { "AM" } else { "PM" },
        ms.div_euclid(1000),
        nanos / 1_000_000,
    )
}

/// Ranges of days, `(first, last, step)`: every day of 1995 to 2035, of
/// the years -1 to 1, and of the turns of 1600, 1900 and 2100, and every
/// 97th day of the years -1000 to 11000.
const RANGES: [(i64, i64, i64); 6] = [
    (9131, 24105, 1),
    (-719893, -718798, 1),
    (-135505, -134410, 1),
    (-25932, -24838, 1),
    (47117, 48211, 1),
    (-1084770, 3298504, 97),
];

const SEED: i64 = 0x5eed_2026_1104_0013;
const DRAWS: i64 = 4000;

/// The next state and draw of the program's generator, Knuth's MMIX
/// constants, with the draw's top bit clear.
fn draw(x: i64) -> (i64, i64) {
    let x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (x, x & i64::MAX)
}

/// The lines the program writes, as the oracle computes them.
fn oracle() -> String {
    let mut out = String::new();
    for (first, last, step) in RANGES {
        let mut n = first;
        while n <= last {
            out += &day_line(n);
            out.push('\n');
            n += step;
        }
    }
    let mut x = SEED;
    for _ in 0..DRAWS {
        let (next, r) = draw(x);
        x = next;
        out += &day_line(r % 200_000_000_001 - 100_000_000_000);
        out.push('\n');
        out += &add_months(r % 20_000_001 - 10_000_000, r / 65_536 % 200_001 - 100_000);
        out.push('\n');
        let ms = r % 17_280_000_000_000_001 - 8_640_000_000_000_000;
        out += &pattern_line(ms, r / 256 % 1_000_000, r / 4_294_967_296 % 2879 - 1439);
        out.push('\n');
    }
    out
}

/// The program that writes, for each day the oracle covers, its date,
/// weekday, day of the year, ISO week and month length, and checks that
/// `epochDay` and `parseDate` give the day back; then for each draw a
/// day, a month step and a pattern.
fn program() -> String {
    let ranges = RANGES.iter().map(|(a, b, s)| format!("({a}, {b}, {s})")).collect::<Vec<_>>().join(", ");
    format!(
        r#"import lsc/time

fn dayLine(n: int) -> str:
  d = time.fromEpochDay(n)
  (year, week) = d.isoWeek()
  let line = d.text() + " " + d.weekday().text() + " " + d.dayOfYear().text()
  now line = line + " " + year.text() + "-W" + week.text(width: 2, fill: "0") + " " + d.daysInMonth().text()
  if d.epochDay() != n: now line = line + " epochDay " + d.epochDay().text()
  if d.year >= 0 and d.year <= 9999:
    back = time.parseDate(d.text())
    if back is ParseError or back != d: now line = line + " parseDate differs"
  line

fn main[log]():
  for span in [{ranges}]:
    (first, last, step) = span
    let n = first
    while n <= last:
      _ <= log.out(dayLine(n))
      now n = n.add(step, saturate)
  let x = {SEED}
  let i = 0
  while i < {DRAWS}:
    now x = x.mul(6364136223846793005, wrap).add(1442695040888963407, wrap)
    r = x.bitAnd(0x7fffffffffffffff).max(0)
    _ <= log.out(dayLine(r % 200_000_000_001 - 100_000_000_000))
    d = time.fromEpochDay(r % 20_000_001 - 10_000_000)
    months = r / 65_536 % 200_001 - 100_000
    _ <= log.out(d.text() + " + " + months.text() + " = " + d.addMonths(months).text())
    ms = r % 17_280_000_000_000_001 - 8_640_000_000_000_000
    t = time.Timestamp(ms: ms, extra_ns: r / 256 % 1_000_000, offset_minutes: r / 4_294_967_296 % 2879 - 1439)
    _ <= log.out(t.strftime("{PATTERN}"))
    now i = i + 1
"#
    )
}

#[test]
fn the_calendar_matches_an_oracle_on_native_and_node() {
    let directory = scratch("oracle");
    std::fs::write(directory.join("main.lsc"), program()).unwrap();
    let got = same_on_native_and_node(&directory);
    let want = oracle();
    assert_eq!(got.lines().count(), want.lines().count(), "the program and the oracle write as many lines");
    for (index, (got, want)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {}: lsc/time and the oracle differ", index + 1);
    }
}

// ---- misuse

/// The likely misuses fail with a line that says what to write, or a
/// failure line that names `lsc doc time`, which does.
#[test]
fn misuses_name_what_to_write() {
    let directory = scratch("misuse");
    let topic = "the language reference on this error: `lsc doc time`; all topics: `lsc doc`";
    let cases = [
        // A strftime pattern given to `format`, which takes the digits.
        (
            "import lsc/time\n\nfn main[log]():\n  _ <= log.out(time.fromMs(0).format(\"%Y-%m-%d\"))\n",
            "main.lsc:4:38: error: expected `int`, found `str`",
            None,
        ),
        // A method `Date` lacks: the topic lists its methods.
        (
            "import lsc/time\n\nfn main[log]():\n  d = time.Date(year: 2026, month: 11, day: 4)\n  _ <= log.out(d.format(\"%Y\"))\n",
            "main.lsc:5:17: error: unknown method `format` for `lsc/time.Date`",
            Some(topic),
        ),
        (
            "import lsc/time\n\nfn main[log]():\n  _ <= log.out(time.fromMs(0).weekday())\n",
            "main.lsc:4:30: error: unknown method `weekday` for `lsc/time.Timestamp`",
            Some(topic),
        ),
        // An item the package lacks: its items, and the topic.
        (
            "import lsc/time\n\nfn main[log]():\n  _ <= log.out(time.today().text())\n",
            "main.lsc:4:20: error: module `lsc/time` has no item `today`: check the name, or import another module",
            Some(topic),
        ),
        // A month out of range, at compile time.
        (
            "import lsc/time\n\nfn main[log]():\n  _ <= log.out(time.Date(year: 2026, month: 13, day: 1).text())\n",
            "main.lsc:4:45: error: cannot prove that the value fits in `int in 1..12`: it is in 13..13; no value it can take fits: change the value or the type (lsc doc integers)",
            None,
        ),
        // An hour and an offset swapped.
        (
            "import lsc/time\n\nfn main[log]():\n  d = time.Date(year: 2026, month: 11, day: 4)\n  _ <= log.out(d.at(-300, 9, 0, 0).format(0))\n",
            "main.lsc:5:21: error: cannot prove that the value fits in `int in 0..23`: it is in -300..-300; no value it can take fits: change the value or the type (lsc doc integers)",
            None,
        ),
        // `clock.monoMS`: the operations `clock` has.
        (
            "fn main[clock, log]():\n  _ <= log.out(clock.monoMS())\n",
            "main.lsc:2:21: error: unknown capability operation `clock.monoMS`",
            None,
        ),
    ];
    for (source, error, last) in cases {
        std::fs::write(directory.join("main.lsc"), source).unwrap();
        let output = invoke(&directory, &["check", "main.lsc"]);
        assert!(!output.status.success(), "{source}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stderr.lines().next(), Some(error), "{source}\n{stderr}");
        if let Some(last) = last {
            assert_eq!(stderr.lines().last(), Some(last), "{source}\n{stderr}");
        }
        if error.contains("clock.monoMS") {
            assert!(
                stderr.contains(
                    "help: `clock` has `clock.nowMs`, `clock.monoNs`, `clock.monoMs`, `clock.sleepMs`"
                ),
                "{stderr}"
            );
        }
        if error.contains("`today`") {
            assert!(stderr.contains("`parseDate`, `parseDurationMs`"), "{stderr}");
        }
        // A pattern given to `format`: the help line names `strftime`.
        if source.contains(".format(\"%Y") {
            assert!(
                stderr.contains(
                    "help: a pattern such as `%Y-%m-%d` goes to `strftime`: write `v.strftime(\"%Y-%m-%d\")`"
                ),
                "{stderr}"
            );
        }
    }
}
