//! .config/nextest.toml ends a hung test: its default profile, which the `mid` and `wide` profiles inherit,
//! sets a `slow-timeout` with a `terminate-after`; each test binary whose passing tests took over 15
//! minutes in our CI's runs, apart from check_jobs since its 32 shards (475 s at most, Nov 23 to 25 2026),
//! has an override with room above its longest; and nothing else in the file sets a `slow-timeout`, since
//! nextest takes the first override that sets it and a profile's own setting beats the default's. Harm it
//! prevents: with no `terminate-after`, nextest let one hung test run until our CI's job limit (180
//! minutes): on Nov 22 2026 `lsc::print_atomic print_and_stream_writes_to_a_pipe_all_arrive` ran over 70
//! minutes on a CI runner ("SLOW [>4200 s]"), holding its slice, its run and its runner. The longest
//! passing times below are from our CI's nextest logs of our CI's runs from 8 AM ET Nov 21 to 8 AM ET Nov
//! 22 2026 (about 4.9 million test runs).

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The test binaries whose passing tests took over 15 minutes in that day
/// of our CI's runs, each with its longest passing time in seconds.
/// check_jobs, over 15 minutes then at 16 shards, left on Nov 25 2026: at
/// 32 shards its longest was 475 s (.config/nextest.toml).
const LONG_BINARIES: &[(&str, u64)] = &[
    ("compiler_lsc2_gaps", 3321),
    ("claude_team", 2274),
    ("tools_programs", 1967),
    ("compiler_lsc2_parse_parts", 954),
    ("help_lines", 905),
];

/// The overrides that may set a `slow-timeout`, by their exact `filter`
/// value: one for each of LONG_BINARIES (parse_parts and help_lines share
/// one). Any other table that sets one fails `nothing_else_sets_a_slow_timeout`.
const REVIEWED_FILTERS: &[&str] = &[
    "'binary(compiler_lsc2_gaps)'",
    "'binary(claude_team)'",
    "'binary(tools_programs)'",
    "'binary(compiler_lsc2_parse_parts) | binary(help_lines)'",
];

/// An override's limit must leave this much room above its binary's
/// longest passing time (40% more), as a loaded host stretches a test.
const ROOM_PERCENT: u64 = 140;

/// The longest any other test took in that day (switches_file's check,
/// 779.5 s), above check_jobs' 475 s at 32 shards (Nov 23 to 25 2026):
/// the default must leave room above it too.
const LONGEST_OTHER_S: u64 = 780;

/// The headers and `key = value` lines of a TOML file, each table or
/// array-of-tables entry with its lines; a `'''` string runs to its
/// closing `'''` and is one value. Keys before the first header, such as
/// a dotted `profile.wide.slow-timeout = ...`, go under an empty header
/// (`shown` names it), so the checks here read them too.
fn tables(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let t = line.trim();
        if t.starts_with('#') || t.is_empty() {
            continue;
        }
        if t.starts_with('[') {
            out.push((t.to_string(), Vec::new()));
            continue;
        }
        let Some((key, value)) = t.split_once('=') else {
            continue;
        };
        let mut value = value.trim().to_string();
        if value.starts_with("'''") && !value[3..].contains("'''") {
            for more in lines.by_ref() {
                value.push('\n');
                value.push_str(more);
                if more.contains("'''") {
                    break;
                }
            }
        }
        if out.is_empty() {
            out.push((String::new(), Vec::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push((key.trim().to_string(), value));
        }
    }
    out
}

/// A header as the messages here name it: the empty one `tables` gives
/// the keys before the file's first header is the file's top level.
fn shown(header: &str) -> &str {
    if header.is_empty() { "the file's top level (before its first header)" } else { header }
}

/// Whether a header opens `slow-timeout` as a table of its own, such as
/// `[profile.wide.slow-timeout]`: its keys then read `period` and
/// `terminate-after`, so the checks here, which look for a `slow-timeout`
/// key, would not see it. `nothing_else_sets_a_slow_timeout` refuses one.
fn is_slow_timeout_table(header: &str) -> bool {
    let h = header.split('#').next().unwrap_or("").trim();
    let inner: String = h
        .trim_start_matches('[')
        .trim_end_matches(']')
        .chars()
        .filter(|c| !matches!(c, '"' | '\'' | ' ' | '\t'))
        .collect();
    inner == "slow-timeout" || inner.ends_with(".slow-timeout")
}

/// Whether a key sets `slow-timeout` in a spelling other than the bare
/// `slow-timeout` the checks here read: dotted, as
/// `slow-timeout.period` or `wide.slow-timeout`, or quoted. Those set the
/// same value, so `nothing_else_sets_a_slow_timeout` refuses them too.
fn is_other_slow_timeout_key(key: &str) -> bool {
    let k: String = key.chars().filter(|c| !matches!(c, '"' | '\'' | ' ' | '\t')).collect();
    key.trim() != "slow-timeout" && k.split('.').any(|part| part == "slow-timeout")
}

/// Whether a `key = value` line other than the bare `slow-timeout` key sets a slow-timeout inside its
/// value: an inline table, as `wide = { slow-timeout = ... }` under `[profile]`, or an inline array of
/// tables, as `overrides = [{ filter = ..., slow-timeout = ... }]`. A line of a multi-line array is split
/// at its first `=` too, so its key may be `{ slow-timeout` or its value hold the word. Any such text
/// counts, a filter or a trailing comment included: a false refusal is loud and a rewording fixes it, while
/// a missed one lets a hung test run to our CI's job limit.
fn nests_a_slow_timeout(key: &str, value: &str) -> bool {
    key.trim() != "slow-timeout"
        && (value.contains("slow-timeout")
            || (key.contains("slow-timeout") && (key.contains('{') || key.contains('['))))
}

/// The first place in TOML text `text` that sets a slow-timeout in a form
/// the checks here can't read, as the refusal's words, or None: a table
/// of its own, a dotted or quoted key, or one nested in another key's
/// value, before the first header or under any. A bare `slow-timeout`
/// key is for `nothing_else_sets_a_slow_timeout`'s other checks.
fn unread_slow_timeout(text: &str) -> Option<String> {
    let fix = "write it as a `slow-timeout = { ... }` key in [profile.default] or a reviewed override, \
               so these checks read it";
    for (header, kv) in tables(text) {
        let at = shown(&header);
        if is_slow_timeout_table(&header) {
            return Some(format!("{at} sets a slow-timeout as a table of its own: {fix}"));
        }
        if let Some((key, _)) = kv.iter().find(|(k, _)| is_other_slow_timeout_key(k)) {
            return Some(format!("{at} sets a slow-timeout as `{key}`: {fix}"));
        }
        if let Some((key, value)) = kv.iter().find(|(k, v)| nests_a_slow_timeout(k, v)) {
            return Some(format!("{at} sets a slow-timeout inside `{key} = {value}`: {fix}"));
        }
    }
    None
}

/// The seconds a `slow-timeout = { period = "60s", terminate-after = N }`
/// value lets a test run: the period (in s, m or h) times N, or None when
/// it has no `terminate-after` (nextest then never ends the test) or a
/// period this can't read; every caller fails the test on None.
fn limit_s(value: &str) -> Option<u64> {
    let period = value.split("period").nth(1)?.split('"').nth(1)?;
    let (digits, unit) = period.split_at(period.find(|c: char| !c.is_ascii_digit())?);
    let scale = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => return None,
    };
    let period_s: u64 = digits.parse::<u64>().ok()? * scale;
    let after = value.split("terminate-after").nth(1)?;
    let n: u64 =
        after.trim_start_matches([' ', '=']).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    Some(period_s * n)
}

/// Whether `binary`'s tests are in this copy of the repository. The public
/// copy, which the export marks with .public-copy, leaves some binaries'
/// sources out and their overrides with them (the export's private blocks),
/// so there a binary with neither tests/<binary>.rs nor tests/<binary>/main.rs
/// is not checked. Here
/// every binary listed is checked, and a missing override still fails.
fn in_this_copy(root: &std::path::Path, binary: &str) -> bool {
    !root.join(".public-copy").exists()
        || root.join(format!("tests/{binary}.rs")).is_file()
        || root.join(format!("tests/{binary}/main.rs")).is_file()
}

/// The binaries a reviewed filter names (`binary(<name>)`).
fn binaries_of(filter: &str) -> Vec<&str> {
    filter.split("binary(").skip(1).filter_map(|rest| rest.split(')').next()).collect()
}

/// The reviewed filters whose binaries are all in this copy (`in_this_copy`).
fn reviewed_here() -> Vec<&'static str> {
    REVIEWED_FILTERS
        .iter()
        .copied()
        .filter(|f| binaries_of(f).iter().all(|b| in_this_copy(&root(), b)))
        .collect()
}

fn config() -> String {
    std::fs::read_to_string(root().join(".config/nextest.toml")).unwrap()
}

#[test]
fn the_default_profile_ends_a_hung_test() {
    let tables = tables(&config());
    let default = tables
        .iter()
        .find(|(h, _)| h == "[profile.default]")
        .expect(".config/nextest.toml has no [profile.default] table");
    let slow =
        default.1.iter().find(|(k, _)| k == "slow-timeout").expect("[profile.default] sets no slow-timeout");
    let limit = limit_s(&slow.1).expect("[profile.default]'s slow-timeout has no terminate-after");
    assert!(
        limit * 100 >= LONGEST_OTHER_S * ROOM_PERCENT,
        "the default ends a test at {limit} s, under {ROOM_PERCENT}% of the longest other test's {LONGEST_OTHER_S} s"
    );
    assert!(limit <= 30 * 60, "the default lets a hung test run {limit} s, over 30 minutes");
}

#[test]
fn each_long_binary_has_room_above_its_longest_test() {
    let tables = tables(&config());
    for (binary, longest_s) in LONG_BINARIES.iter().filter(|(b, _)| in_this_copy(&root(), b)) {
        let named = format!("binary({binary})");
        let limit = tables
            .iter()
            .filter(|(h, _)| h == "[[profile.default.overrides]]")
            .filter(|(_, kv)| kv.iter().any(|(k, v)| k == "filter" && v.contains(&named)))
            .find_map(|(_, kv)| {
                kv.iter().find(|(k, _)| k == "slow-timeout").map(|(_, v)| {
                    limit_s(v).unwrap_or_else(|| panic!("{named}'s slow-timeout `{v}` has no readable limit"))
                })
            })
            .unwrap_or_else(|| panic!("no default override with a slow-timeout names {named}"));
        assert!(
            limit * 100 >= longest_s * ROOM_PERCENT,
            "{binary}'s override ends a test at {limit} s, under {ROOM_PERCENT}% of its longest passing {longest_s} s"
        );
    }
}

#[test]
fn nothing_else_sets_a_slow_timeout() {
    let text = config();
    if let Some(why) = unread_slow_timeout(&text) {
        panic!("{why}");
    }
    let tables = tables(&text);
    let mut seen: Vec<&str> = Vec::new();
    for (header, kv) in &tables {
        if !kv.iter().any(|(k, _)| k == "slow-timeout") {
            continue;
        }
        if header == "[profile.default]" {
            continue;
        }
        let filter = kv.iter().find(|(k, _)| k == "filter").map(|(_, v)| v.as_str()).unwrap_or("");
        let reviewed = header == "[[profile.default.overrides]]" && reviewed_here().contains(&filter);
        let at = shown(header);
        assert!(
            reviewed,
            "{at} with filter {filter} sets a slow-timeout: only [profile.default] and the reviewed \
             overrides (REVIEWED_FILTERS) may, since nextest takes the first override that sets it and a \
             profile's own beats the default's"
        );
        seen.push(filter);
    }
    for filter in reviewed_here() {
        assert!(seen.contains(&filter), "no default override with filter {filter} sets a slow-timeout");
    }
}

#[test]
fn a_binary_is_skipped_only_in_the_public_copy_without_its_source() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("nextest-limits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tests/folder")).unwrap();
    assert!(in_this_copy(&dir, "gone"), "no marker: every binary is checked");
    std::fs::write(dir.join(".public-copy"), "the public copy\n").unwrap();
    assert!(!in_this_copy(&dir, "gone"), "the marker and no source: skipped");
    std::fs::write(dir.join("tests/file.rs"), "").unwrap();
    assert!(in_this_copy(&dir, "file"), "the marker and tests/<binary>.rs: checked");
    std::fs::write(dir.join("tests/folder/main.rs"), "").unwrap();
    assert!(in_this_copy(&dir, "folder"), "the marker and tests/<binary>/main.rs: checked");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reviewed_filter_names_its_binaries() {
    assert_eq!(binaries_of("'binary(help_lines)'"), ["help_lines"]);
    assert_eq!(
        binaries_of("'binary(compiler_lsc2_parse_parts) | binary(help_lines)'"),
        ["compiler_lsc2_parse_parts", "help_lines"]
    );
    for filter in REVIEWED_FILTERS {
        assert!(!binaries_of(filter).is_empty(), "{filter} names no binary");
    }
}

#[test]
fn a_limit_reads_in_seconds_minutes_or_hours() {
    assert_eq!(limit_s(r#"{ period = "60s", terminate-after = 20 }"#), Some(1200));
    assert_eq!(limit_s(r#"{ period = "2m", terminate-after = 10 }"#), Some(1200));
    assert_eq!(limit_s(r#"{ period = "1h", terminate-after = 2 }"#), Some(7200));
    assert_eq!(limit_s(r#"{ period = "60s" }"#), None);
    assert_eq!(limit_s(r#"{ period = "1d", terminate-after = 2 }"#), None);
}

#[test]
fn a_slow_timeout_table_of_its_own_is_seen() {
    for header in [
        "[profile.wide.slow-timeout]",
        "[ profile.wide.slow-timeout ] # a comment",
        "[profile.wide.\"slow-timeout\"]",
        "[profile.default.slow-timeout]",
        "[[profile.default.overrides.slow-timeout]]",
    ] {
        assert!(is_slow_timeout_table(header), "{header} is not seen as a slow-timeout table");
    }
    for header in [
        "[profile.default]",
        "[[profile.default.overrides]]",
        "[profile.wide.slow-timeouts]",
        "[profile.wide] # slow-timeout",
    ] {
        assert!(!is_slow_timeout_table(header), "{header} is wrongly seen as a slow-timeout table");
    }
}

#[test]
fn a_dotted_or_quoted_slow_timeout_key_is_seen() {
    for key in
        ["slow-timeout.period", "slow-timeout.terminate-after", "wide.slow-timeout", "\"slow-timeout\""]
    {
        assert!(is_other_slow_timeout_key(key), "{key} is not seen as a slow-timeout key");
    }
    for key in ["slow-timeout", "slow-timeouts", "retries", "wide.slow-timeouts"] {
        assert!(!is_other_slow_timeout_key(key), "{key} is wrongly seen as another slow-timeout key");
    }
}

#[test]
fn keys_before_the_first_header_are_read() {
    let t = tables("profile.wide.slow-timeout = { period = \"60s\" }\n\n[profile.default]\nretries = 1\n");
    assert_eq!(t.len(), 2, "{t:?}");
    assert_eq!(t[0].0, "");
    assert_eq!(t[0].1, vec![("profile.wide.slow-timeout".to_string(), "{ period = \"60s\" }".to_string())]);
    assert_eq!(t[1].0, "[profile.default]");
    assert_eq!(t[1].1, vec![("retries".to_string(), "1".to_string())]);
}

#[test]
fn a_slow_timeout_nested_in_a_value_is_seen() {
    for (key, value) in [
        ("wide", "{ slow-timeout = { period = \"60s\", terminate-after = 5 } }"),
        ("overrides", "[{ filter = 'all()', slow-timeout = { period = \"60s\", terminate-after = 5 } }]"),
        ("{ filter", "'all()', slow-timeout = { period = \"60s\" } },"),
        ("{ slow-timeout", "{ period = \"60s\" }, filter = 'all()' },"),
        ("[{ slow-timeout", "{ period = \"60s\" } }]"),
    ] {
        assert!(nests_a_slow_timeout(key, value), "`{key} = {value}` is not seen as nesting a slow-timeout");
    }
    for (key, value) in [
        ("slow-timeout", "{ period = \"60s\", terminate-after = 20 }"),
        (" slow-timeout ", "{ period = \"60s\", terminate-after = 20 }"),
        ("filter", "'binary(help_lines)'"),
        ("lsc2", "{ max-threads = 6 }"),
        ("slow-timeouts", "1"),
    ] {
        assert!(
            !nests_a_slow_timeout(key, value),
            "`{key} = {value}` is wrongly seen as nesting a slow-timeout"
        );
    }
}

/// Every spelling of the limit, and the table and dotted forms before it, refused end to end from
/// TOML text; the bare key in [profile.default] and an override is left to the other checks.
#[test]
fn a_slow_timeout_the_checks_cant_read_is_refused() {
    let top = "the file's top level";
    for (text, at) in [
        (
            "[profile]\n\
             wide = { slow-timeout = { period = \"60s\", terminate-after = 5 } }\n",
            "[profile]",
        ),
        (
            "[profile.extra]\n\
             overrides = [{ filter = 'all()', slow-timeout = { period = \"60s\", terminate-after = 5 } }]\n",
            "[profile.extra]",
        ),
        (
            "[profile.extra]\n\
             overrides = [\n  { filter = 'all()', slow-timeout = { period = \"60s\" } },\n]\n",
            "[profile.extra]",
        ),
        (
            "[profile.extra]\n\
             overrides = [\n  { slow-timeout = { period = \"60s\" }, filter = 'all()' },\n]\n",
            "[profile.extra]",
        ),
        (
            "profile.wide.slow-timeout = { period = \"60s\", terminate-after = 5 }\n\
             [profile.default]\nretries = 1\n",
            top,
        ),
        ("profile = { wide = { slow-timeout = { period = \"60s\" } } }\n", top),
        ("[profile.wide.slow-timeout]\nperiod = \"60s\"\n", "[profile.wide.slow-timeout]"),
        ("[profile.wide]\nslow-timeout.terminate-after = 5\n", "[profile.wide]"),
    ] {
        let why = unread_slow_timeout(text).unwrap_or_else(|| panic!("not refused:\n{text}"));
        assert!(why.starts_with(at), "the refusal names the wrong place, not {at}: {why}");
    }
    for text in [
        "[profile.default]\nslow-timeout = { period = \"60s\", terminate-after = 20 }\n\n\
         [[profile.default.overrides]]\nfilter = 'binary(x)'\n\
         slow-timeout = { period = \"60s\", terminate-after = 30 }\n",
        "retries = 1\n\n[test-groups]\nlsc2 = { max-threads = 6 }\n\n[profile.wide]\nretries = 2\n",
    ] {
        assert_eq!(unread_slow_timeout(text), None, "wrongly refused:\n{text}");
    }
}
