//! lsc/time's time zones and lsc/zoneinfo (friction log, Stdlib 9;
//! docs/l8-time.md, "Time zones"), natively and on node:
//!
//! 1. tests/time_zones/main.lsc: known answers for the zones lsc/time
//!    and lsc/tzdata embed, TZif data built to read each form of POSIX TZ rule (answers
//!    from GNU `date`), refusals with their offsets, and lsc/zoneinfo's
//!    refused names, plain and under tests/golden_node.rs's poisoned
//!    prelude;
//! 2. every zone the system's tzdata lists, read by `zoneinfo.load`, and
//!    each again by lsc/tzdata's `tzdata.zone`, against the system's `zdump -v`
//!    at each change of offset from 1850 to 2060, and against GNU `date`
//!    (`TZ=zone date -f`) between the changes. Where the system has no
//!    `zdump`, or no GNU `date`, that part is skipped, and says so.
#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/str_spelling.rs"]
mod str_spelling;

use str_spelling::find_head;

use std::collections::BTreeMap;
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
        .join("time-zones")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// tests/golden_node.rs's poisoned prelude, put after the runtime-ready
/// marker, as tests/time_calendar.rs does.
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

/// Runs `main.lsc` in `directory` natively, then on node, plain and, with
/// `poison`, poisoned. Every run must succeed, and node's standard output
/// must be native's byte for byte. Returns native's.
fn same_on_native_and_node(directory: &Path, poison: bool) -> String {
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
    let mut scripts = vec![script.clone()];
    if poison {
        scripts.push(poisoned(&script));
    }
    for script in scripts {
        let node = succeeded(Command::new("node").arg(&script).current_dir(directory).output().unwrap());
        assert_eq!(node, native, "{}: standard output", script.display());
    }
    native
}

#[test]
fn zone_cases_on_native_and_node() {
    let directory = scratch("cases");
    std::fs::copy(root().join("tests/time_zones/main.lsc"), directory.join("main.lsc")).unwrap();
    assert_eq!(same_on_native_and_node(&directory, true), "time zone cases passed\n");
}

// ---- the system's zdump and date

/// The release in the system tzdata.zi's `# version 2026e` line, and the
/// zones its `Z` lines name.
fn system_tzdata() -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string("/usr/share/zoneinfo/tzdata.zi").ok()?;
    let version = text.lines().next()?.strip_prefix("# version ")?.to_string();
    let zones = text
        .lines()
        .filter_map(|line| line.strip_prefix("Z "))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(String::from)
        .collect();
    Some((version, zones))
}

/// The tzdata release of lsc/tzdata's table, which the oracle reads every
/// zone through: lib/tzdata/data.lsc's `embeddedVersion`. lsc/time's 10
/// zones (lib/time/zonedata.lsc) come from the same tool and, when
/// regenerated together, the same release (tools/generate-time-zones.lsc,
/// `--time`).
fn embedded_version() -> String {
    let source = include_str!("../lib/tzdata/data.lsc");
    // Its head spells the string type `String` or `str` (`lsc fix --str`).
    let (_, from) = find_head(source, "fn embeddedVersion() -> str:\n  \"").expect("embeddedVersion");
    source[from..from + source[from..].find('"').unwrap()].to_string()
}

fn has_zdump() -> bool {
    Command::new("zdump").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn gnu_date() -> bool {
    Command::new("date")
        .arg("--version")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("GNU coreutils"))
}

/// Days from 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn month_number(name: &str) -> i64 {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    months.iter().position(|m| *m == name).unwrap_or_else(|| panic!("month {name}")) as i64 + 1
}

/// `Sun Mar 12 06:59:59 2023` as its parts: year, month, day and clock.
fn zdump_time(words: &[&str]) -> (i64, i64, i64, String) {
    let [_, month, day, clock, year] = words else { panic!("zdump time {words:?}") };
    (year.parse().unwrap(), month_number(month), day.parse().unwrap(), clock.to_string())
}

/// Whether a `zdump -v` line is a change of offset in the years asked
/// for. Each zdump also prints the ends of its range of time (macOS's as
/// `Thu Jan  1 00:00:00 -2147481748 UT = -67768040609740800 (localtime
/// failed)` and a first type at year -2147481748; GNU's as `... = NULL`),
/// which no other tool gives an answer for.
fn zdump_change(left: &[&str], right: &[&str]) -> bool {
    let in_range = |year: Option<&&str>| {
        year.and_then(|y| y.parse::<i64>().ok()).is_some_and(|y| (1800..=2100).contains(&y))
    };
    left.len() == 6 && right.len() == 8 && in_range(left.get(5)) && in_range(right.get(4))
}

/// `%z` of an offset in seconds, cut to minutes toward 0, as glibc writes
/// it: `-` west of UTC, even by under a minute, and for tzdata's `-00`, an
/// unknown offset.
fn numeric_offset(seconds: i64, abbreviation: &str) -> String {
    let minutes = seconds / 60;
    let sign = if seconds < 0 || (seconds == 0 && abbreviation.starts_with('-')) { '-' } else { '+' };
    format!("{sign}{:02}{:02}", minutes.abs() / 60, minutes.abs() % 60)
}

/// One `zdump -v` line, `America/New_York  Sun Mar 12 06:59:59 2023 UT =
/// Sun Mar 12 01:59:59 2023 EST isdst=0 gmtoff=-18000`, as the zone, the
/// Unix seconds and the line oracle.lsc prints for it.
fn zdump_line(line: &str) -> Option<(String, i64, String)> {
    let (left, right) = line.split_once(" UT = ")?;
    let words: Vec<&str> = left.split_whitespace().collect();
    let right_words: Vec<&str> = right.split_whitespace().collect();
    if !zdump_change(&words, &right_words) {
        return None;
    }
    let zone = words[0].to_string();
    let (year, month, day, clock) = zdump_time(&words[1..]);
    let hms: Vec<i64> = clock.split(':').map(|p| p.parse().unwrap()).collect();
    let seconds = days_from_civil(year, month, day) * 86400 + hms[0] * 3600 + hms[1] * 60 + hms[2];
    let words = right_words;
    let (year, month, day, clock) = zdump_time(&words[..5]);
    let abbreviation = words[5];
    let isdst = words[6];
    let gmtoff: i64 = words[7].strip_prefix("gmtoff=")?.parse().unwrap();
    let civil = format!(
        "{year:04}-{month:02}-{day:02} {clock} {abbreviation} {} {isdst} gmtoff={gmtoff}",
        numeric_offset(gmtoff, abbreviation)
    );
    Some((zone, seconds, civil))
}

#[test]
fn zones_match_zdump_and_date() {
    let Some((version, zones)) = system_tzdata() else {
        eprintln!("skipping: no /usr/share/zoneinfo/tzdata.zi");
        return;
    };
    if !has_zdump() {
        eprintln!("skipping: no `zdump`");
        return;
    }
    // Each zone's changes of offset, as zdump gives them, then the instants
    // between them, from GNU `date`.
    let dumped = Command::new("zdump").args(["-v", "-c", "1850,2060"]).args(&zones).output().unwrap();
    let mut expected: BTreeMap<(String, i64), String> = BTreeMap::new();
    let mut order: Vec<(String, i64)> = Vec::new();
    for line in String::from_utf8(dumped.stdout).unwrap().lines() {
        let Some((zone, seconds, civil)) = zdump_line(line) else { continue };
        if expected.insert((zone.clone(), seconds), civil).is_none() {
            order.push((zone, seconds));
        }
    }
    assert!(order.len() > 10_000, "zdump gave {} changes", order.len());
    let between: Vec<(String, i64)> = order
        .windows(2)
        .filter(|w| w[0].0 == w[1].0)
        .map(|w| (w[0].0.clone(), w[0].1 + (w[1].1 - w[0].1) / 2))
        .collect();
    let mut dated: BTreeMap<(String, i64), String> = BTreeMap::new();
    if gnu_date() {
        let directory = scratch("date");
        for zone in &zones {
            let instants: Vec<i64> = between.iter().filter(|(z, _)| z == zone).map(|(_, s)| *s).collect();
            if instants.is_empty() {
                continue;
            }
            let file = directory.join("instants");
            std::fs::write(&file, instants.iter().map(|s| format!("@{s}\n")).collect::<String>()).unwrap();
            let out = Command::new("date")
                .env("TZ", zone)
                .args(["-f", file.to_str().unwrap(), "+%Y-%m-%d %H:%M:%S %Z %z"])
                .output()
                .unwrap();
            for (s, text) in instants.iter().zip(String::from_utf8(out.stdout).unwrap().lines()) {
                dated.insert((zone.clone(), *s), text.to_string());
            }
        }
    } else {
        eprintln!("skipping the instants between changes: `date` is not GNU date");
    }

    let directory = scratch("oracle");
    std::fs::copy(root().join("tests/time_zones/oracle.lsc"), directory.join("main.lsc")).unwrap();
    let mut instants: Vec<(String, i64)> = order.clone();
    instants.extend(dated.keys().cloned());
    instants.sort();
    std::fs::write(
        directory.join("instants.txt"),
        instants.iter().map(|(z, s)| format!("{z} {s}\n")).collect::<String>(),
    )
    .unwrap();
    let embedded_too = version == embedded_version();
    if !embedded_too {
        eprintln!(
            "not checking the embedded zones: the system's tzdata is {version}, lsc/tzdata's {}",
            embedded_version()
        );
    }
    let printed = same_on_native_and_node(&directory, false);
    let mut checked = 0;
    let mut embedded_checked = 0;
    for line in printed.lines() {
        let mut words = line.splitn(3, ' ');
        let zone = words.next().unwrap().to_string();
        let seconds: i64 = words.next().unwrap().parse().unwrap();
        let rest = words.next().unwrap();
        let (embedded, civil) = match rest.strip_prefix("embedded ") {
            Some(civil) => (true, civil),
            None => (false, rest),
        };
        if embedded && !embedded_too {
            continue;
        }
        let key = (zone.clone(), seconds);
        if let Some(want) = expected.get(&key) {
            assert_eq!(civil, want, "{zone} at {seconds}{}: zdump", if embedded { ", embedded" } else { "" });
        } else {
            let want = &dated[&key];
            let civil = civil.split(" isdst=").next().unwrap();
            assert_eq!(
                civil,
                want,
                "{zone} at {seconds}{}: GNU date",
                if embedded { ", embedded" } else { "" }
            );
        }
        checked += 1;
        if embedded {
            embedded_checked += 1;
        }
    }
    assert!(checked >= instants.len(), "{checked} lines checked of {}", instants.len());
    assert!(!embedded_too || embedded_checked > 1000, "{embedded_checked} embedded lines checked");
}

// ---- misuses

/// The likely misuses fail at compile time and name `lsc doc time`: Go's
/// `time.LoadLocation` and Python's `zoneinfo` spellings, a guessed
/// method of `Civil`, and `zoneinfo.load` without `fs.read` or without
/// its wait.
#[test]
fn zone_misuses_name_lsc_doc_time() {
    let directory = scratch("misuse");
    let doc = "the language reference on this error: `lsc doc time`";
    let cases: [(&str, &str, Option<&str>); 6] = [
        (
            "import lsc/time\n\nfn main[log]():\n  c = time.Civil(ms: 0, zone: \"UTC\", offset_seconds: 0, abbreviation: \"UTC\", dst: false)\n  log(c.format(\"%H:%M %Z\"))\n",
            "help: a pattern such as `%Y-%m-%d` goes to `strftime`: write `v.strftime(\"%Y-%m-%d\")`",
            Some(doc),
        ),
        (
            "import lsc/time\n\nfn main[log]():\n  log(time.loadZone(\"UTC\").name)\n",
            "main.lsc:4:11: error: module `lsc/time` has no item `loadZone`: check the name, or import another module",
            Some(doc),
        ),
        (
            "import lsc/zoneinfo\n\nfn main[fs.read, log]():\n  z <= zoneinfo.ZoneInfo(\"UTC\")\n",
            "main.lsc:4:16: error: module `lsc/zoneinfo` has no item `ZoneInfo`: check the name, or import another module",
            Some(doc),
        ),
        (
            "import lsc/time\n\nfn main[log]() -> null | ParseError:\n  c = time.civil(0, time.zone(\"UTC\")!)\n  log(c.offset().text())\n  null\n",
            "main.lsc:5:8: error: unknown method `offset` for `lsc/time.Civil`",
            Some(doc),
        ),
        (
            "import lsc/zoneinfo\n\nfn main[log]():\n  z <= zoneinfo.load(\"UTC\")\n",
            "main.lsc:4:16: error: `lsc/zoneinfo.load` needs `fs.read`; `main` does not hold it",
            None,
        ),
        (
            "import lsc/zoneinfo\n\nfn main[fs.read, log]():\n  z = zoneinfo.load(\"UTC\")\n",
            "main.lsc:4:15: error: `lsc/zoneinfo.load` waits for I/O",
            None,
        ),
    ];
    for (source, error, topic) in cases {
        std::fs::write(directory.join("main.lsc"), source).unwrap();
        let output = invoke(&directory, &["check", "main.lsc"]);
        assert!(!output.status.success(), "{source}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(error), "{source}\nstderr:\n{stderr}");
        if let Some(topic) = topic {
            assert!(stderr.contains(topic), "{source}\nstderr:\n{stderr}");
        }
    }
}

// ---- links

/// tzdata.zi's links, `L target link`, as (link, target), for each link
/// whose file the system has: Debian and Ubuntu leave some to
/// tzdata-legacy.
fn system_links() -> Option<Vec<(String, String)>> {
    let text = std::fs::read_to_string("/usr/share/zoneinfo/tzdata.zi").ok()?;
    let installed = |name: &str| Path::new("/usr/share/zoneinfo").join(name).exists();
    Some(
        text.lines()
            .filter_map(|line| line.strip_prefix("L "))
            .filter_map(|rest| {
                let mut words = rest.split_whitespace();
                Some((words.next()?.to_string(), words.next()?.to_string()))
            })
            .filter(|(target, link)| installed(target) && installed(link))
            .map(|(target, link)| (link, target))
            .collect(),
    )
}

/// The reviewer's blocker: `zoneinfo.load` opened with `fs.open`'s
/// default `noFollow: true`, so on Debian and Ubuntu, which install `UTC`,
/// `GMT`, `Etc/Zulu` and about 50 more links as symbolic links, each was
/// an `IsLinkError`, and the embedded fallback (for
/// `notFound` only) never ran. Each link the system has must load, with
/// its own name, to its target's rules, natively and on node. `UTC` and
/// `GMT` are checked by name, and on Linux at least one link must be a
/// symbolic link, so the test covers what it was written for.
#[test]
fn links_load_as_the_zones_they_name() {
    let Some(links) = system_links() else {
        eprintln!("skipping: no /usr/share/zoneinfo/tzdata.zi");
        return;
    };
    let symbolic = links
        .iter()
        .filter(|(link, _)| {
            std::fs::symlink_metadata(Path::new("/usr/share/zoneinfo").join(link))
                .is_ok_and(|m| m.file_type().is_symlink())
        })
        .count();
    if cfg!(target_os = "linux") {
        assert!(symbolic > 0, "no tzdata link is a symbolic link here");
    }
    let names: Vec<&str> = links.iter().map(|(link, _)| link.as_str()).collect();
    assert!(names.contains(&"UTC") && names.contains(&"GMT"), "tzdata.zi lists no UTC or GMT link");
    let directory = scratch("links");
    std::fs::copy(root().join("tests/time_zones/links.lsc"), directory.join("main.lsc")).unwrap();
    std::fs::write(
        directory.join("links.txt"),
        links.iter().map(|(link, target)| format!("{link} {target}\n")).collect::<String>(),
    )
    .unwrap();
    let printed = same_on_native_and_node(&directory, false);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), links.len(), "{printed}");
    for ((link, target), line) in links.iter().zip(&lines) {
        assert_eq!(*line, format!("{link} {target} same"), "{symbolic} of the links are symbolic");
    }
}
