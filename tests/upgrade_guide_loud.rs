//! The release after 2026-11 (Nov 4 2026): break freely, but every
//! break is loud. A program that still compiles must not do something
//! else: the old spelling is a compile error that says what to write, and
//! `lsc fix` migrates it where it can.
//!
//! This test holds the upgrade guide to that. In the newest
//! docs/upgrading/*.md, the section for the release not yet cut, `## Next
//! release`, must have a `### Behaviour changes that compile unchanged`
//! list, and each numbered entry there must name its loud mechanism: a
//! line `Loud: ...` that names, in backticks, a tests/errors or tests/help
//! program whose `// error:` line is the error the old code now gets, or
//! a `tests/<name>.rs` file and, after it, the test in it that holds the
//! error. tests/errors and tests/help check that each of those programs
//! fails with that error, and tests/compiler_lsc2_compare.rs that lsc2
//! agrees. It reads the guide's sections and lists as tools/upgrade-guide.lsc,
//! the release, reads them, so the items it checks are the ones the
//! release keeps: those under that heading in each `## Next release...`
//! section.
//!
//! A change that no compile error can catch (AGENTS.md, tension 4) says
//! so instead, on a line `Not loud: ...` that gives the reason and the ☑️
//! or ✅ call that accepted it, so that a reviewer sees each one.
//!
//! The entries not yet in that list are held to the same: the release
//! adds each docs/upgrading/next/ file's `## Behaviour change` section
//! to the list (docs/upgrading/README.md, "Adding an entry"), so that
//! section needs its line too, before the release that numbers it.

#[path = "support/comments.rs"]
mod comments;

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The newest upgrade guide: docs/upgrading/<year>-<month>.md, by name.
/// Another file there, as a README.md, is no guide.
fn newest_guide() -> PathBuf {
    let dir = root().join("docs/upgrading");
    let is_guide = |name: &str| {
        let b = name.as_bytes();
        name.len() == "2026-11.md".len()
            && name.ends_with(".md")
            && b[4] == b'-'
            && b[..4].iter().chain(&b[5..7]).all(u8::is_ascii_digit)
    };
    let mut guides: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_guide))
        .collect();
    guides.sort();
    guides.pop().unwrap_or_else(|| panic!("no upgrade guide in {}", dir.display()))
}

/// The number of `#`s that start a heading line, or 0: one to six and a
/// space, as tools/upgrade-guide.lsc's `headingLevel` reads it, so a line
/// of text that starts with an issue number (`#2351).`) is no heading.
fn heading_level(line: &str) -> usize {
    let k = line.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&k) && line[k..].starts_with(' ') { k } else { 0 }
}

/// The lines under the heading `title` (as written after its `#`s), up to
/// the next heading of the same level or above, or `None`. A `#` line in a
/// fenced code block is no heading.
fn section<'a>(lines: &[&'a str], title: &str) -> Option<Vec<&'a str>> {
    let mut fenced = false;
    let levels: Vec<usize> = lines
        .iter()
        .map(|line| {
            if is_fence(line) {
                fenced = !fenced;
                return 0;
            }
            if fenced { 0 } else { heading_level(line) }
        })
        .collect();
    let start = (0..lines.len()).find(|&i| levels[i] > 0 && lines[i][levels[i]..].trim() == title)?;
    let depth = levels[start];
    let end = (start + 1..lines.len()).find(|&i| (1..=depth).contains(&levels[i])).unwrap_or(lines.len());
    Some(lines[start + 1..end].to_vec())
}

// ---- The guide's `## Next release` sections and their lists, read as
// tools/upgrade-guide.lsc reads them: `sectionRange`,
// `nextReleaseRanges`, `skippedRanges` and `itemsOf` there. Each function
// here names the one it follows; a change to one is a change to both.

const NEXT_RELEASE: &str = "## Next release";
const BEHAVIOUR_LIST: &str = "### Behaviour changes that compile unchanged";

/// `isFence`: a line that opens or closes a fenced code block.
fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

/// `sectionRange`: the guide's `## Next release` section, from its heading
/// to the next level-2 heading outside a fenced block (a level-1 heading
/// does not end it). Its heading is the first level-2 one outside a fenced
/// block that is exactly `## Next release`, trailing white space aside.
fn next_release(lines: &[&str]) -> Option<std::ops::Range<usize>> {
    let mut fenced = false;
    let mut from = None;
    for (i, line) in lines.iter().enumerate() {
        if is_fence(line) {
            fenced = !fenced;
        }
        if !fenced && heading_level(line) == 2 {
            if let Some(from) = from {
                return Some(from..i);
            }
            if line.trim_end() == NEXT_RELEASE {
                from = Some(i);
            }
        }
    }
    from.map(|from| from..lines.len())
}

/// `nextReleaseRanges`: every section whose level-2 heading, outside a
/// fenced block, starts `## Next release`, as "## Next release: friction-log
/// fixes, ..." does, each up to the next level-2 heading.
fn next_release_ranges(lines: &[&str]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut from = None;
    for (i, line) in lines.iter().enumerate() {
        if is_fence(line) {
            fenced = !fenced;
        }
        if !fenced && heading_level(line) == 2 {
            if let Some(from) = from.take() {
                out.push(from..i);
            }
            if line.starts_with(NEXT_RELEASE) {
                from = Some(i);
            }
        }
    }
    if let Some(from) = from {
        out.push(from..lines.len());
    }
    out
}

/// `entryHeading`: whether `line` is a `### N<k>. ` heading.
fn is_entry_heading(line: &str) -> bool {
    line.strip_prefix("### N")
        .and_then(|rest| rest.find(". ").map(|dot| &rest[..dot]))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// `skippedRanges`: the lines of `from..to` that are no list's: each `###
/// N<k>.` entry, up to the next heading of level 1 to 3 outside a fenced
/// block (`sectionsIn`), and the block that `release` writes the entries
/// into, from its begin line to its end line (`blockRange`, which finds
/// the first begin line in the whole guide).
fn skipped_ranges(lines: &[&str], from: usize, to: usize) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut inside = None;
    for (i, line) in lines.iter().enumerate().take(to).skip(from) {
        if is_fence(line) {
            fenced = !fenced;
        }
        let level = if fenced { 0 } else { heading_level(line) };
        if (1..=3).contains(&level) {
            if let Some(first) = inside.take() {
                out.push(first..i);
            }
            if is_entry_heading(line) {
                inside = Some(i);
            }
        }
    }
    if let Some(first) = inside {
        out.push(first..to.min(lines.len()));
    }
    out.extend(block_range(lines));
    out
}

/// `blockRange`: the block that `release` writes the entries into, from the
/// first begin line in the guide to the end line after it, inclusive.
fn block_range(lines: &[&str]) -> Option<std::ops::Range<usize>> {
    let begin = lines.iter().position(|l| l.starts_with("<!-- upgrade-guide: begin"))?;
    let end = (begin..lines.len()).find(|&i| lines[i].trim_end() == "<!-- upgrade-guide: end -->")?;
    Some(begin..end + 1)
}

/// `itemNumber`: the number of a line `<n>. ...`, with one to four digits
/// before the first `. `.
fn item_number(line: &str) -> Option<u32> {
    let dot = line.find(". ")?;
    let digits = &line[..dot];
    if !(1..=4).contains(&dot) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A top-level item of a numbered list in a `## Next release...` section:
/// its section's heading, trailing white space trimmed, the `### ` heading
/// above it ("" for none), and its lines.
struct Item<'a> {
    section: &'a str,
    sub: String,
    lines: Vec<&'a str>,
}

/// `itemsOf`: the top-level items of every `## Next release...` section,
/// outside the entries and the block. An item starts at a numbered line
/// with no indentation, unless it follows a paragraph's line outside any
/// item and its number is not 1 (it continues the paragraph, as in
/// Markdown). It ends at a heading, at the next item, at the skipped lines,
/// and at a line outside a fenced block that is not blank and not indented:
/// a wrapped line that starts at the margin, as `#2351 says.` inside an
/// item, ends it for the release too, so the guard reads the lines after it
/// as no item's. A line inside a fenced block does not end it, but the
/// fence that closes the block is read outside it, so it needs its indent.
fn items<'a>(lines: &[&'a str]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for range in next_release_ranges(lines) {
        let section = lines[range.start].trim_end();
        let skipped = skipped_ranges(lines, range.start, range.end);
        let mut sub = String::new();
        let mut fenced = false;
        let mut number = 0;
        let mut text: Vec<&str> = Vec::new();
        let mut prev_prose = false;
        for (i, &line) in lines.iter().enumerate().take(range.end).skip(range.start + 1) {
            if skipped.iter().any(|r| r.contains(&i)) {
                if number > 0 {
                    out.push(Item { section, sub: sub.clone(), lines: std::mem::take(&mut text) });
                    number = 0;
                }
                prev_prose = false;
                continue;
            }
            if is_fence(line) {
                fenced = !fenced;
            }
            let level = if fenced { 0 } else { heading_level(line) };
            let found = if fenced { None } else { item_number(line) };
            let starts = found.is_some_and(|n| n == 1 || !prev_prose);
            let blank = line.trim().is_empty();
            let ends = level > 0 || starts || (!fenced && !blank && !line.starts_with(' '));
            if ends && number > 0 {
                out.push(Item { section, sub: sub.clone(), lines: std::mem::take(&mut text) });
                number = 0;
            }
            if level == 3 {
                sub = line.trim_end().to_string();
            }
            if let Some(n) = found.filter(|_| starts) {
                number = n;
                text = vec![line];
                prev_prose = false;
            } else if number > 0 {
                text.push(line);
            } else {
                prev_prose = !blank && level == 0;
            }
        }
        if number > 0 {
            out.push(Item { section, sub, lines: text });
        }
    }
    out
}

/// What a `Loud: ` line names in backticks: a tests/errors or tests/help
/// program, a test file, or a test in the test file named before it.
enum Named {
    Program(String),
    TestFile(String),
    Test { file: String, name: String },
}

fn named(text: &str) -> Vec<Named> {
    let mut out = Vec::new();
    let mut file: Option<String> = None;
    for s in text.split('`').skip(1).step_by(2) {
        if (s.starts_with("tests/errors/") || s.starts_with("tests/help/")) && s.ends_with(".lsc") {
            out.push(Named::Program(s.to_string()));
        } else if s.starts_with("tests/") && s.ends_with(".rs") && !s[6..].contains('/') {
            file = Some(s.to_string());
            out.push(Named::TestFile(s.to_string()));
        } else if let Some(file) = &file
            && s.contains('_')
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            out.push(Named::Test { file: file.clone(), name: s.to_string() });
        }
    }
    out
}

/// The `"..."` quotes in `text`, white space runs read as one space, so a
/// quote wrapped across the guide's lines reads as the error prints it.
fn quotes(text: &str) -> Vec<String> {
    text.split('"').skip(1).step_by(2).map(|q| q.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

/// What is wrong with the text of a `Loud: ` or `Loud, in part: ` line
/// (`label`), up to the entry's `Not loud: ` line or its end, or `None`.
/// Each program it names must exist and have an `// error:` line, and
/// where it quotes the error, one of those lines must start with each
/// quote.
fn loud_problem(loud: &str, label: &str, root: &Path) -> Option<String> {
    let loud = &loud[..loud.find("Not loud: ").unwrap_or(loud.len())];
    let named = named(loud);
    if !named.iter().any(|n| matches!(n, Named::Program(_) | Named::Test { .. })) {
        return Some(format!(
            "its `{label}` line names no tests/errors or tests/help program, or test, in backticks"
        ));
    }
    let mut errors: Vec<String> = Vec::new();
    for n in &named {
        match n {
            Named::Program(fixture) => {
                let Ok(source) = std::fs::read_to_string(root.join(fixture)) else {
                    return Some(format!("`{fixture}` does not exist"));
                };
                let lines: Vec<String> = source
                    .lines()
                    .filter_map(|l| comments::directive(l, " error: "))
                    .map(|e| e.split_whitespace().collect::<Vec<_>>().join(" "))
                    .collect();
                if lines.is_empty() {
                    return Some(format!("`{fixture}` has no `// error:` line"));
                }
                errors.extend(lines);
            }
            Named::TestFile(file) => {
                if !root.join(file).is_file() {
                    return Some(format!("`{file}` does not exist"));
                }
            }
            Named::Test { file, name } => {
                let source = std::fs::read_to_string(root.join(file)).unwrap_or_default();
                if !source.contains(&format!("fn {name}(")) {
                    return Some(format!("`{file}` has no test `{name}`"));
                }
            }
        }
    }
    if !errors.is_empty() {
        for quote in quotes(loud) {
            if !errors.iter().any(|e| e.starts_with(&quote)) {
                return Some(format!(
                    "its `{label}` line quotes \"{quote}\", but no `// error:` line of a program it names starts \
                     with that"
                ));
            }
        }
    }
    None
}

/// What is wrong with one entry of the list, or `None`. A `Loud, in part: `
/// line's programs are checked as a `Loud: ` line's, and the entry still
/// needs its `Not loud: ` line for the rest.
fn entry_problem(entry: &[&str], root: &Path) -> Option<String> {
    let text = entry.join("\n");
    if let Some(loud) = text.find("Loud: ") {
        return loud_problem(&text[loud..], "Loud: ", root);
    }
    if let Some(part) = text.find("Loud, in part: ")
        && let Some(problem) = loud_problem(&text[part..], "Loud, in part: ", root)
    {
        return Some(problem);
    }
    if let Some(not_loud) = text.find("Not loud: ") {
        let why = &text[not_loud..];
        if !why.contains('☑') && !why.contains('✅') {
            return Some("its `Not loud: ` line names no ☑️ or ✅ call that accepted it".to_string());
        }
        return None;
    }
    Some(
        "no `Loud: ` line naming the error that makes it loud, and no `Not loud: ` line saying why none can"
            .to_string(),
    )
}

/// The problems of a guide's text: one line each. The items it checks are
/// those the release reads under `### Behaviour changes that compile
/// unchanged` in any `## Next release...` section (`items`).
fn problems(guide: &str, root: &Path) -> Vec<String> {
    let lines: Vec<&str> = guide.lines().collect();
    let Some(next) = next_release(&lines) else {
        return vec!["no `## Next release` section: add one, even with nothing in it yet".to_string()];
    };
    let mut fenced = false;
    let has_list = lines[next].iter().any(|line| {
        if is_fence(line) {
            fenced = !fenced;
        }
        !fenced && heading_level(line) == 3 && line.trim_end() == BEHAVIOUR_LIST
    });
    if !has_list {
        return vec![
            "`## Next release` has no `### Behaviour changes that compile unchanged` list: add one, even if \
             it says there are none"
                .to_string(),
        ];
    }
    items(&lines)
        .iter()
        .filter(|item| item.sub == BEHAVIOUR_LIST)
        .filter_map(|item| {
            entry_problem(&item.lines, root)
                .map(|problem| format!("entry \"{}\": {problem}", item.lines[0].trim()))
        })
        .collect()
}

/// The value of `key` in a file's front matter, the lines between its
/// first two `---` lines, as tools/upgrade-guide.lsc reads it: after the
/// first `:`, trimmed, and without a ` #` comment.
fn front_value<'a>(lines: &[&'a str], key: &str) -> Option<&'a str> {
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return None;
    }
    lines[1..].iter().take_while(|l| l.trim_end() != "---").find_map(|l| {
        let (k, v) = l.split_once(':')?;
        let comment = v.find(" #").into_iter().chain(v.find("\t#")).min().unwrap_or(v.len());
        (k.trim() == key).then(|| v[..comment].trim())
    })
}

/// An entry's `## Behaviour change` section, as the release finds it: a
/// level-2 heading outside a fenced block, so a `####` one in the text is
/// no such section. `None` when there is none or it holds only blank lines.
fn behaviour_section<'a>(lines: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut fenced = false;
    let start = lines.iter().position(|l| {
        if is_fence(l) {
            fenced = !fenced;
            return false;
        }
        !fenced && l.trim_end() == "## Behaviour change"
    })?;
    section(&lines[start..], "Behaviour change").filter(|item| item.iter().any(|l| !l.trim().is_empty()))
}

/// Whether `path` names an entry of docs/upgrading/next/.
fn is_entry(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".md") && name != "README.md" && !name.starts_with('.')
}

/// The problems of the entries in `dir` (docs/upgrading/next/) that the
/// release will add to "Behaviour changes that compile unchanged": each
/// entry's `## Behaviour change` section, whatever its `kind:` (the
/// release copies any entry's; tools/upgrade-guide.lsc, `assemble`), and
/// a `kind: behaviour` entry with no `n:` yet and no section, which the
/// tool's `check` refuses too. No directory, as after a release deletes
/// every entry and git keeps no empty one, is no entries.
fn next_problems(dir: &Path, root: &Path) -> Vec<String> {
    let read = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        read => read.unwrap_or_else(|e| panic!("{}: {e}", dir.display())),
    };
    // An entry is a `.md` file other than README.md and a dotfile, as
    // tools/upgrade-guide.lsc's `isEntryName` reads next/.
    let mut files: Vec<PathBuf> = read.map(|e| e.unwrap().path()).filter(|p| is_entry(p)).collect();
    files.sort();
    let mut out = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let name = format!("next/{}", file.file_name().unwrap().to_string_lossy());
        match behaviour_section(&lines) {
            Some(item) => {
                if let Some(problem) = entry_problem(&item, root) {
                    out.push(format!("{name}: {problem}"));
                }
            }
            None if front_value(&lines, "kind") == Some("behaviour")
                && front_value(&lines, "n").is_none() =>
            {
                out.push(format!("{name}: `kind: behaviour` with no `## Behaviour change` section"));
            }
            None => {}
        }
    }
    out
}

#[test]
fn every_change_that_compiles_unchanged_names_its_loud_mechanism() {
    let guide = newest_guide();
    let text = std::fs::read_to_string(&guide).unwrap();
    let mut problems = problems(&text, &root());
    problems.extend(next_problems(&root().join("docs/upgrading/next"), &root()));
    assert!(
        problems.is_empty(),
        "{} and docs/upgrading/next/: each behaviour change that would compile unchanged needs a compile \
         error that says what to write (AGENTS.md, principle 4):\n{}",
        guide.display(),
        problems.join("\n")
    );
}

/// A root of the guard's own for its unit tests, so they
/// hang on no program of tests/errors: `tests/errors/await-block.lsc` with
/// one `// error:` line, and a `tests/upgrade_guide_loud.rs` that holds
/// the test `the_guard_refuses_an_entry_without_its_loud_line`.
fn fixture_root(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("upgrade-guide-loud")
        .join(format!("{name}-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("tests/errors")).unwrap();
    std::fs::write(
        root.join("tests/errors/await-block.lsc"),
        "// error: `await:` is now `tasks.all:` or `tasks.settle:`, which say what a failure does\nfn main():\n  pass\n",
    )
    .unwrap();
    std::fs::write(
        root.join("tests/upgrade_guide_loud.rs"),
        "#[test]\nfn the_guard_refuses_an_entry_without_its_loud_line() {}\n",
    )
    .unwrap();
    root
}

/// The next release's entries, in a directory of small ones.
#[test]
fn the_guard_reads_the_next_releases_behaviour_entries() {
    let root = fixture_root("next");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("upgrade-guide-loud")
        .join(format!("next-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = |name: &str, front: &str, body: &str| {
        std::fs::write(dir.join(name), format!("---\n{front}pr: 1\n---\n\n# A change\n\nText.\n{body}"))
            .unwrap();
    };
    let behaviour = "\n## Behaviour change\n\n`x` changed.\n";
    let accepted = format!("{behaviour}\nNot loud: ☑️ nothing can tell.\n");
    entry("accepted.md", "kind: behaviour\nfix: none\n", &accepted);
    entry(
        "break-loud.md",
        "kind: break\nfix: lsc fix\n",
        &format!("{behaviour}\nLoud: `tests/errors/await-block.lsc`.\n"),
    );
    entry("break-plain.md", "kind: break\nfix: lsc fix\n", "");
    entry("break-silent.md", "kind: break\nfix: none\n", behaviour);
    entry("commented.md", "kind: behaviour   # a note\nfix: none\n", "");
    entry(
        "deeper.md",
        "kind: behaviour\nfix: none\n",
        "\n#### Behaviour change\n\nNot loud: ☑️ a sub-heading.\n",
    );
    entry("fenced.md", "kind: behaviour\nfix: none\n", "\n```\n## Behaviour change\n```\n");
    entry("numbered.md", "n: 7\nkind: behaviour\nfix: none\n", behaviour);
    entry("numbered-plain.md", "n: 8\nkind: behaviour\nfix: none\n", "");
    // Not entries, as the tool reads next/: a README and a dotfile.
    entry("README.md", "kind: behaviour\nfix: none\n", behaviour);
    entry(".draft.md", "kind: behaviour\nfix: none\n", behaviour);
    entry("silent.md", "kind: behaviour\nfix: none\n", behaviour);
    // A line that starts with an issue number is text, not a heading that
    // ends the section before its `Not loud: ` line.
    entry(
        "wrapped.md",
        "kind: behaviour\nfix: none\n",
        "\n## Behaviour change\n\n`x` changed, as\n#2351 says.\n\nNot loud: ☑️ nothing can tell.\n",
    );
    entry(
        "unaccepted.md",
        "kind: behaviour\nfix: none\n",
        &format!("{behaviour}\nNot loud: nothing can tell.\n"),
    );
    // A `Loud, in part: ` line's program is checked as a `Loud: ` line's
    // and its `Not loud: ` line still covers the rest.
    entry(
        "in-part.md",
        "kind: behaviour\nfix: none\n",
        &format!("{behaviour}\nLoud, in part: `tests/errors/await-block.lsc`.\n\nNot loud: ☑️ the rest.\n"),
    );
    entry(
        "in-part-missing.md",
        "kind: behaviour\nfix: none\n",
        &format!(
            "{behaviour}\nLoud, in part: `tests/errors/no-such-program.lsc`.\n\nNot loud: ☑️ the rest.\n"
        ),
    );
    // A quote that no `// error:` line of the program starts with.
    entry(
        "misquoted.md",
        "kind: break\nfix: lsc fix\n",
        &format!("{behaviour}\nLoud: \"`await:` is gone\" (`tests/errors/await-block.lsc`).\n"),
    );
    let found = next_problems(&dir, &root);
    let want = [
        ("break-silent.md", "no `Loud: ` line"),
        ("commented.md", "no `## Behaviour change`"),
        ("deeper.md", "no `## Behaviour change`"),
        ("fenced.md", "no `## Behaviour change`"),
        ("in-part-missing.md", "`tests/errors/no-such-program.lsc` does not exist"),
        ("misquoted.md", "quotes \"`await:` is gone\""),
        ("numbered.md", "no `Loud: ` line"),
        ("silent.md", "no `Loud: ` line"),
        ("unaccepted.md", "no ☑️ or ✅ call"),
    ];
    assert_eq!(found.len(), want.len(), "{found:?}");
    for (problem, (file, says)) in found.iter().zip(want) {
        assert!(problem.starts_with(&format!("next/{file}: ")) && problem.contains(says), "{found:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    // After a release, git keeps no next/.
    assert!(next_problems(&dir, &root).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

/// The checks themselves, on small guides.
#[test]
fn the_guard_refuses_an_entry_without_its_loud_line() {
    let root = fixture_root("guide");
    let guide = |list: &str| {
        format!(
            "# Guide\n\n## Next release\n\n### N1. Something\n\nText.\n\n### Behaviour changes that compile \
             unchanged\n\n{list}\n## After\n"
        )
    };
    assert!(problems(&guide("None.\n"), &root).is_empty());
    let loud = "1. `x` changed.\n   Loud: an error (`tests/errors/await-block.lsc`).\n";
    assert!(problems(&guide(loud), &root).is_empty());
    let silent = "1. `x` changed.\n   Look for it by hand.\n2. `y` changed.\n   Loud: an error (`tests/errors/await-block.lsc`).\n";
    let found = problems(&guide(silent), &root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("no `Loud: ` line"), "{found:?}");
    // A quote of the error, wrapped across lines, starts the program's
    // `// error:` line; one that does not is refused.
    let quoted = "1. `x` changed.\n   Loud: \"`await:` is now `tasks.all:` or\n   `tasks.settle:`\" (`tests/errors/await-block.lsc`).\n";
    assert!(problems(&guide(quoted), &root).is_empty(), "{:?}", problems(&guide(quoted), &root));
    let misquoted = "1. `x` changed.\n   Loud: \"`await:` is gone\" (`tests/errors/await-block.lsc`).\n";
    assert!(problems(&guide(misquoted), &root)[0].contains("quotes \"`await:` is gone\""));
    let missing = "1. `x` changed.\n   Loud: an error (`tests/errors/no-such-program.lsc`).\n";
    assert!(problems(&guide(missing), &root)[0].contains("does not exist"));
    let unnamed = "1. `x` changed.\n   Loud: an error.\n";
    assert!(problems(&guide(unnamed), &root)[0].contains("names no tests/errors"));
    let test = "1. `x` changed.\n   Loud: an error (`tests/upgrade_guide_loud.rs`,\n   `the_guard_refuses_an_entry_without_its_loud_line`).\n";
    assert!(problems(&guide(test), &root).is_empty());
    let no_test = "1. `x` changed.\n   Loud: an error (`tests/upgrade_guide_loud.rs`, `no_such_test`).\n";
    assert!(problems(&guide(no_test), &root)[0].contains("has no test `no_such_test`"));
    let file_only = "1. `x` changed.\n   Loud: an error (`tests/upgrade_guide_loud.rs`).\n";
    assert!(problems(&guide(file_only), &root)[0].contains("names no tests/errors"));
    let accepted = "1. `x` changed.\n   Not loud: ☑️ nothing can tell (the maintainers, Nov 5).\n";
    assert!(problems(&guide(accepted), &root).is_empty());
    let unaccepted = "1. `x` changed.\n   Not loud: nothing can tell.\n";
    assert!(problems(&guide(unaccepted), &root)[0].contains("no ☑️ or ✅ call"));
    // A `#` line in a code block ends no list.
    let fenced = "1. `x` changed.\n   Loud: an error (`tests/errors/await-block.lsc`).\n\n   ```\n# not a heading\n   ```\n2. `y` changed.\n";
    assert!(problems(&guide(fenced), &root)[0].contains("entry \"2. `y` changed.\""));
    assert!(problems("# Guide\n\n## Next release\n\nText.\n", &root)[0].contains("has no `### Behaviour"));
    assert!(problems("# Guide\n", &root)[0].contains("no `## Next release`"));

    // As tools/upgrade-guide.lsc reads the guide.
    let silent_item = "1. `x` changed.\n   Look for it by hand.\n";
    // 1. A level-1 heading does not end `## Next release`: only a level-2
    // one does (`sectionRange`).
    let level_one =
        format!("# Guide\n\n## Next release\n\n# Aside\n\n{BEHAVIOUR_LIST}\n\n{silent_item}\n## After\n");
    let found = problems(&level_one, &root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("no `Loud: ` line"), "{found:?}");
    // 2. The section's heading is exactly `## Next release`, trailing white
    // space aside (`sectionRange`) ...
    let spaced = format!("# Guide\n\n##  Next release\n\n{BEHAVIOUR_LIST}\n\n{loud}\n## After\n");
    assert!(problems(&spaced, &root)[0].contains("no `## Next release`"));
    let trailing = format!("# Guide\n\n## Next release  \n\n{BEHAVIOUR_LIST}\n\n{loud}\n## After\n");
    assert!(problems(&trailing, &root).is_empty());
    // ... and the behaviour items are those of every `## Next release...`
    // section (`nextReleaseRanges`, `itemsOf`).
    let two = format!(
        "# Guide\n\n## Next release\n\n{BEHAVIOUR_LIST}\n\n{loud}\n## Next release: friction-log fixes\n\n\
         {BEHAVIOUR_LIST}\n\n{silent_item}\n## After\n"
    );
    let found = problems(&two, &root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("entry \"1. `x` changed.\": no `Loud: ` line"), "{found:?}");
    // 3. An item runs on through a fenced block, whose lines need no indent
    // and start no item (the closing fence, read outside the block, does
    // need its indent) ...
    let code = "1. `x` changed:\n\n   ```\nlet y = x\n3. a numbered line in code\n   ```\n\n   Loud: an error \
                (`tests/errors/await-block.lsc`).\n";
    assert!(problems(&guide(code), &root).is_empty(), "{:?}", problems(&guide(code), &root));
    // ... a numbered line right after a paragraph's line continues the
    // paragraph, unless its number is 1, and five digits make no item ...
    let prose = "Items 2 to 4 changed what code does, as item\n2. says.\n\n12345. A number, not an item.\n";
    assert!(problems(&guide(prose), &root).is_empty(), "{:?}", problems(&guide(prose), &root));
    // ... but a wrapped line that starts at the margin ends the item, for the
    // release as for the guard: the `Loud: ` line after it is no item's.
    let wrapped = "1. `x` changed, as\n#2351 says.\n   Loud: an error (`tests/errors/await-block.lsc`).\n";
    assert!(problems(&guide(wrapped), &root)[0].contains("no `Loud: ` line"));
    std::fs::remove_dir_all(&root).unwrap();
}

/// The guard counts the items of each `## Next release...` section as the
/// release does: the block's first line records the counts that
/// `tools/upgrade-guide.lsc` read (`frozenCounts`, by each section's
/// heading), which its `check` (the upgrade-guide test) holds the guide
/// to. The guide is the one that holds the block, the first by name
/// (`blockGuide`), and the record is read as `frozenOf` reads it.
#[test]
fn the_guard_counts_the_guides_items_as_the_release_does() {
    let dir = root().join("docs/upgrading");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && n != "README.md")
        .collect();
    names.sort();
    for name in names {
        let text = std::fs::read_to_string(dir.join(&name)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let Some(block) = block_range(&lines) else {
            continue;
        };
        let begin = lines[block.start];
        let words = "; frozen items: ";
        let frozen: Vec<usize> = begin
            .find(words)
            .map(|at| &begin[at + words.len()..])
            .and_then(|rest| rest.find(';').map(|end| &rest[..end]))
            .map(|counts| counts.split(',').filter_map(|n| n.trim().parse().ok()).collect())
            .unwrap_or_default();
        let all = items(&lines);
        let counted: Vec<usize> = next_release_ranges(&lines)
            .iter()
            .map(|range| {
                let section = lines[range.start].trim_end();
                all.iter().filter(|item| item.section == section).count()
            })
            .collect();
        assert_eq!(counted, frozen, "{name}: {begin}");
        return;
    }
}
